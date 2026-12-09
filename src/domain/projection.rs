use std::collections::HashMap;

use anyhow::Result;
use jiff::ToSpan;
use jiff::civil::Date;

use crate::domain::recurrence::Cadence;

/// A single future scheduled recurring event (in base currency minor units).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledItem {
    pub date: Date,
    pub base_amount: i64,
    pub note: String,
}

/// Active recurring rule already converted into base currency minor units for projection.
#[derive(Debug, Clone)]
pub struct ProjectedRule {
    pub base_amount: i64,
    pub note: String,
    pub cadence: Cadence,
    pub next_due_on: Date,
}

/// Pure, deterministic inputs for `forecast`, `runway`, and `afford`.
#[derive(Debug, Clone)]
pub struct ProjectionInput {
    pub current_balance: i64,
    pub today: Date,
    /// Historical average daily non-recurring spending (positive minor units/day).
    pub avg_daily_variable_spend: i64,
    pub rules: Vec<ProjectedRule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForecastResult {
    pub start_balance: i64,
    pub end_balance: i64,
    pub min_balance: i64,
    pub min_balance_date: Date,
    pub recurring_net: i64,
    pub recurring_bills_total: i64,
    pub variable_spend_total: i64,
    pub scheduled_events: Vec<ScheduledItem>,
    pub daily_balances: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunwayResult {
    /// Balance is already `<= 0` today.
    DepletedNow,
    /// Balance drops `<= 0` in `days` days on `zero_date`.
    Depleted { days: i64, zero_date: Date },
    /// Balance stays positive for the entire simulation horizon.
    Sustainable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AffordVerdict {
    /// Enough cash now AND projected balance stays >= 0 over the lookahead window.
    Yes,
    /// Enough cash right now, but upcoming bills/spend push balance negative during lookahead.
    Caution,
    /// Not enough cash right now (`current_balance < purchase_amount`).
    No,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffordResult {
    pub verdict: AffordVerdict,
    pub balance_after_now: i64,
    pub min_balance_over_lookahead: i64,
    pub min_balance_date: Date,
    pub upcoming_bills_total: i64,
    pub runway_before: RunwayResult,
    pub runway_after: RunwayResult,
}

/// Expand all active rules into concrete scheduled occurrences in `(today, end_date]`.
pub fn expand_rules(
    rules: &[ProjectedRule],
    after_date: Date,
    end_date: Date,
) -> Result<Vec<ScheduledItem>> {
    let mut events = Vec::new();
    for rule in rules {
        let mut cursor = rule.next_due_on;
        // Advance past `after_date` if needed (normally already > today after lazy catch-up)
        while cursor <= after_date {
            cursor = rule.cadence.next_date(cursor)?;
        }
        while cursor <= end_date {
            events.push(ScheduledItem {
                date: cursor,
                base_amount: rule.base_amount,
                note: rule.note.clone(),
            });
            cursor = rule.cadence.next_date(cursor)?;
        }
    }
    events.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.note.cmp(&b.note)));
    Ok(events)
}

/// Simulate daily balances for `horizon_days` starting tomorrow `(today + 1 ..= today + horizon_days)`.
pub fn forecast_balance(
    input: &ProjectionInput,
    horizon_days: i64,
    include_variable_spend: bool,
) -> Result<ForecastResult> {
    let horizon = horizon_days.max(1);
    let end_date = input.today.checked_add(horizon.days())?;
    let events = expand_rules(&input.rules, input.today, end_date)?;

    let mut by_date: HashMap<Date, i64> = HashMap::new();
    let mut recurring_net = 0_i64;
    let mut recurring_bills_total = 0_i64;
    for ev in &events {
        *by_date.entry(ev.date).or_default() += ev.base_amount;
        recurring_net = recurring_net.saturating_add(ev.base_amount);
        if ev.base_amount < 0 {
            recurring_bills_total =
                recurring_bills_total.saturating_add(ev.base_amount.saturating_neg());
        }
    }

    let daily_var = if include_variable_spend {
        input.avg_daily_variable_spend.max(0)
    } else {
        0
    };

    let mut running = input.current_balance;
    let mut min_balance = running;
    let mut min_balance_date = input.today;
    let mut daily_balances = Vec::with_capacity(horizon as usize);
    let mut variable_spend_total = 0_i64;

    let mut cursor = input.today;
    for _ in 0..horizon {
        cursor = cursor.tomorrow()?;
        if let Some(&delta) = by_date.get(&cursor) {
            running = running.saturating_add(delta);
        }
        if daily_var > 0 {
            running = running.saturating_sub(daily_var);
            variable_spend_total = variable_spend_total.saturating_add(daily_var);
        }
        if running < min_balance {
            min_balance = running;
            min_balance_date = cursor;
        }
        daily_balances.push(running);
    }

    Ok(ForecastResult {
        start_balance: input.current_balance,
        end_balance: running,
        min_balance,
        min_balance_date,
        recurring_net,
        recurring_bills_total,
        variable_spend_total,
        scheduled_events: events,
        daily_balances,
    })
}

/// Simulate forward up to `max_days` (e.g. 3650 = 10 years) to estimate when balance hits `<= 0`.
pub fn compute_runway(input: &ProjectionInput, max_days: i64) -> Result<RunwayResult> {
    if input.current_balance <= 0 {
        return Ok(RunwayResult::DepletedNow);
    }

    let horizon = max_days.max(1);
    let end_date = input.today.checked_add(horizon.days())?;
    let events = expand_rules(&input.rules, input.today, end_date)?;

    let mut by_date: HashMap<Date, i64> = HashMap::new();
    for ev in &events {
        *by_date.entry(ev.date).or_default() += ev.base_amount;
    }

    let daily_var = input.avg_daily_variable_spend.max(0);
    if daily_var == 0 && by_date.values().all(|&v| v >= 0) {
        return Ok(RunwayResult::Sustainable);
    }

    let mut running = input.current_balance;
    let mut cursor = input.today;
    for day in 1..=horizon {
        cursor = cursor.tomorrow()?;
        if let Some(&delta) = by_date.get(&cursor) {
            running = running.saturating_add(delta);
        }
        running = running.saturating_sub(daily_var);
        if running <= 0 {
            return Ok(RunwayResult::Depleted {
                days: day,
                zero_date: cursor,
            });
        }
    }

    Ok(RunwayResult::Sustainable)
}

/// Evaluate whether `purchase_amount` (positive minor units) is affordable given current balance,
/// upcoming recurring commitments over `lookahead_days`, and runway impact.
pub fn evaluate_afford(
    input: &ProjectionInput,
    purchase_amount: i64,
    lookahead_days: i64,
) -> Result<AffordResult> {
    let cost = purchase_amount.abs();
    let runway_before = compute_runway(input, 3650)?;

    let mut after_input = input.clone();
    after_input.current_balance = input.current_balance.saturating_sub(cost);

    // Check deterministic upcoming recurring bills over lookahead (no variable burn noise
    // for the binary Caution check, while runway_after reflects full burn + recurring).
    let lookahead_forecast = forecast_balance(&after_input, lookahead_days, false)?;
    let runway_after = compute_runway(&after_input, 3650)?;

    let verdict = if input.current_balance < cost {
        AffordVerdict::No
    } else if lookahead_forecast.min_balance < 0 {
        AffordVerdict::Caution
    } else {
        AffordVerdict::Yes
    };

    Ok(AffordResult {
        verdict,
        balance_after_now: after_input.current_balance,
        min_balance_over_lookahead: lookahead_forecast.min_balance,
        min_balance_date: lookahead_forecast.min_balance_date,
        upcoming_bills_total: lookahead_forecast.recurring_bills_total,
        runway_before,
        runway_after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn afford_detects_upcoming_rent_trap() {
        let today = Date::new(2026, 12, 9).unwrap();
        let input = ProjectionInput {
            current_balance: 50_000, // $500.00
            today,
            avg_daily_variable_spend: 1_000, // $10/day
            rules: vec![ProjectedRule {
                base_amount: -45_000, // -$450 rent in 3 days
                note: "rent".into(),
                cadence: Cadence::Months(1),
                next_due_on: Date::new(2026, 12, 12).unwrap(),
            }],
        };

        // Buying $300 now leaves $200, then $450 rent hits -> -$250 -> Caution!
        let res = evaluate_afford(&input, 30_000, 30).unwrap();
        assert_eq!(res.verdict, AffordVerdict::Caution);
        assert_eq!(res.balance_after_now, 20_000);
        assert_eq!(res.min_balance_over_lookahead, -25_000);
        assert_eq!(res.min_balance_date, Date::new(2026, 12, 12).unwrap());

        // Buying $600 now -> No
        let too_much = evaluate_afford(&input, 60_000, 30).unwrap();
        assert_eq!(too_much.verdict, AffordVerdict::No);

        // Buying $40 now leaves $460, after $450 rent still +$10 -> Yes
        let ok = evaluate_afford(&input, 4_000, 30).unwrap();
        assert_eq!(ok.verdict, AffordVerdict::Yes);
    }

    #[test]
    fn runway_computes_depletion_and_sustainable_cases() {
        let today = Date::new(2026, 12, 9).unwrap();

        let burning = ProjectionInput {
            current_balance: 10_000, // $100
            today,
            avg_daily_variable_spend: 2_500, // $25/day -> 4 days
            rules: vec![],
        };
        assert_eq!(
            compute_runway(&burning, 365).unwrap(),
            RunwayResult::Depleted {
                days: 4,
                zero_date: Date::new(2026, 12, 13).unwrap(),
            }
        );

        let sustainable = ProjectionInput {
            current_balance: 100_000,
            today,
            avg_daily_variable_spend: 1_000, // $300/mo
            rules: vec![ProjectedRule {
                base_amount: 100_000, // +$1,000/mo salary
                note: "salary".into(),
                cadence: Cadence::Months(1),
                next_due_on: Date::new(2026, 12, 15).unwrap(),
            }],
        };
        assert_eq!(
            compute_runway(&sustainable, 365).unwrap(),
            RunwayResult::Sustainable
        );
    }
}
