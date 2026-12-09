use anyhow::{Context, Result, bail};
use clap::Args as ClapArgs;
use jiff::ToSpan;
use jiff::civil::Date;

use crate::cli::RunContext;
use crate::domain::currency::Currency;
use crate::domain::money::{convert_minor_units, format_minor_units};
use crate::domain::projection::{
    ProjectedRule, ProjectionInput, RunwayResult, forecast_balance,
};
use crate::domain::recurrence::Cadence;
use crate::domain::sparkline::render_sparkline;
use crate::fx::resolve_rate;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Horizon: 'week', 'month', 'year', or '<N>d' (default: 30d)
    pub horizon: Option<String>,

    /// Historical lookback days for estimating daily variable spending
    #[arg(long, default_value_t = 30)]
    pub window: i64,

    /// Project only scheduled `every` rules (ignore historical variable burn)
    #[arg(long = "recurring-only")]
    pub recurring_only: bool,
}

/// Build a `ProjectionInput` from current DB state (balance + non-recurring burn + active rules).
pub(crate) fn build_projection_input(
    ctx: &mut RunContext<'_>,
    window_days: i64,
) -> Result<ProjectionInput> {
    let window = window_days.max(1);
    let base_cur = ctx.db.base_currency()?;
    let current_balance = ctx.db.balance()?;

    let start_date = ctx.today.checked_sub((window - 1).days())?;
    let var_total = ctx
        .db
        .variable_spending_total(&start_date.to_string(), &ctx.today.to_string())?;
    let avg_daily_variable_spend = ((var_total as f64) / (window as f64)).round() as i64;

    let raw_rules = ctx.db.list_recurring(false)?;
    let mut rules = Vec::with_capacity(raw_rules.len());
    for r in raw_rules {
        let cadence = Cadence::parse(&r.cadence)?;
        let next_due_on = Date::strptime("%Y-%m-%d", &r.next_due_on)
            .with_context(|| format!("invalid next_due_on '{}' on rule #{}", r.next_due_on, r.id))?;
        let rule_cur = Currency::from_code(&r.currency)?;
        let fx = resolve_rate(ctx.db, ctx.fx_client, rule_cur, base_cur, None, ctx.now_epoch)?;
        let base_amount = convert_minor_units(r.amount, rule_cur, base_cur, fx.rate)?;
        rules.push(ProjectedRule {
            base_amount,
            note: r.note,
            cadence,
            next_due_on,
        });
    }

    Ok(ProjectionInput {
        current_balance,
        today: ctx.today,
        avg_daily_variable_spend,
        rules,
    })
}

pub(crate) fn format_runway(res: RunwayResult) -> String {
    match res {
        RunwayResult::DepletedNow => "0 days (already <= 0)".to_string(),
        RunwayResult::Depleted { days, zero_date } => {
            let unit = if days == 1 { "day" } else { "days" };
            format!("{days} {unit} (until {zero_date})")
        }
        RunwayResult::Sustainable => "Sustainable (positive cashflow)".to_string(),
    }
}

fn parse_horizon_days(input: Option<&str>) -> Result<i64> {
    let raw = input
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("30d");
    let lower = raw.to_ascii_lowercase();
    match lower.as_str() {
        "week" => Ok(7),
        "month" => Ok(30),
        "quarter" => Ok(90),
        "year" => Ok(365),
        _ => {
            let digits = lower.strip_suffix('d').unwrap_or(&lower);
            if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                let n: i64 = digits.parse()?;
                if (1..=3650).contains(&n) {
                    return Ok(n);
                }
            }
            bail!("invalid forecast horizon '{raw}' (expected 'week', 'month', 'year', or '<N>d')")
        }
    }
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let horizon_days = parse_horizon_days(args.horizon.as_deref())?;
    let input = build_projection_input(ctx, args.window)?;
    let res = forecast_balance(&input, horizon_days, !args.recurring_only)?;

    let end_date = ctx.today.checked_add(horizon_days.days())?;
    let mode_label = if args.recurring_only {
        "recurring only"
    } else {
        "recurring + variable burn"
    };

    writeln!(
        ctx.out,
        "Forecast ({}..{}, {horizon_days}d, {mode_label}):",
        ctx.today, end_date
    )?;
    writeln!(ctx.out, "  {}", render_sparkline(&res.daily_balances))?;
    writeln!(
        ctx.out,
        "  Start: {}  ->  End: {}",
        format_minor_units(res.start_balance, base_cur),
        format_minor_units(res.end_balance, base_cur)
    )?;
    writeln!(
        ctx.out,
        "  Lowest: {} (on {})",
        format_minor_units(res.min_balance, base_cur),
        res.min_balance_date
    )?;
    writeln!(
        ctx.out,
        "  Recurring net: {} ({} scheduled)  |  Est. variable spend: {}",
        format_minor_units(res.recurring_net, base_cur),
        res.scheduled_events.len(),
        format_minor_units(res.variable_spend_total, base_cur)
    )?;

    Ok(())
}
