use anyhow::{Context, Result, bail};
use jiff::ToSpan;
use jiff::civil::Date;

/// Inclusive calendar date range `[start, end]` used by analytics commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateRange {
    pub start: Date,
    pub end: Date,
    kind: PeriodKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeriodKind {
    FullMonth,
    MonthToDate,
    Rolling,
}

impl DateRange {
    pub fn start_iso(&self) -> String {
        self.start.to_string()
    }

    pub fn end_iso(&self) -> String {
        self.end.to_string()
    }

    /// Inclusive number of calendar days in this range.
    pub fn day_count(&self) -> i64 {
        let span_days = self
            .start
            .until(self.end)
            .map(|s| s.get_days() as i64)
            .unwrap_or(0);
        span_days + 1
    }

    /// Return every calendar day in `[start, end]` in ascending order.
    pub fn iter_days(&self) -> Vec<Date> {
        let mut days = Vec::with_capacity(self.day_count().max(0) as usize);
        let mut cur = self.start;
        while cur <= self.end {
            days.push(cur);
            match cur.tomorrow() {
                Ok(next) => cur = next,
                Err(_) => break,
            }
        }
        days
    }

    /// Compute the apples-to-apples prior comparison period:
    /// - Full calendar month (`YYYY-MM`) -> full previous calendar month
    /// - Month-to-date (`month`) -> same elapsed day range in previous month (clamped to month end)
    /// - Rolling window (`today`, `week`, `Nd`, `year`) -> immediately preceding equal-length window
    pub fn previous_period(&self) -> Result<DateRange> {
        match self.kind {
            PeriodKind::FullMonth => {
                let prev_end = self
                    .start
                    .yesterday()
                    .context("could not compute previous month end")?;
                let prev_start = prev_end.first_of_month();
                Ok(DateRange {
                    start: prev_start,
                    end: prev_end,
                    kind: PeriodKind::FullMonth,
                })
            }
            PeriodKind::MonthToDate => {
                let prev_month_end = self
                    .start
                    .yesterday()
                    .context("could not compute previous month")?;
                let prev_start = prev_month_end.first_of_month();
                let clamped_day = self.end.day().min(prev_month_end.days_in_month());
                let prev_end = Date::new(prev_start.year(), prev_start.month(), clamped_day)
                    .context("could not construct prior MTD end date")?;
                Ok(DateRange {
                    start: prev_start,
                    end: prev_end,
                    kind: PeriodKind::MonthToDate,
                })
            }
            PeriodKind::Rolling => {
                let len = self.day_count();
                let prev_end = self
                    .start
                    .yesterday()
                    .context("could not compute prior period end")?;
                let prev_start = prev_end
                    .checked_sub((len - 1).days())
                    .context("could not compute prior period start")?;
                Ok(DateRange {
                    start: prev_start,
                    end: prev_end,
                    kind: PeriodKind::Rolling,
                })
            }
        }
    }
}

/// Parse a user-supplied transaction date into canonical `YYYY-MM-DD`.
///
/// Supported inputs:
/// - `None` or `"today"` -> `today`
/// - `"yesterday"` -> `today - 1 day`
/// - `"YYYY-MM-DD"` -> validated calendar date
pub fn parse_occurred_on(input: Option<&str>, today: Date) -> Result<String> {
    let Some(raw) = input.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(today.to_string());
    };

    if raw.eq_ignore_ascii_case("today") {
        return Ok(today.to_string());
    }

    if raw.eq_ignore_ascii_case("yesterday") {
        let yesterday = today
            .yesterday()
            .context("could not compute yesterday's date")?;
        return Ok(yesterday.to_string());
    }

    let parsed = Date::strptime("%Y-%m-%d", raw).map_err(|_| {
        anyhow::anyhow!("invalid date '{raw}' (expected 'today', 'yesterday', or YYYY-MM-DD)")
    })?;

    if parsed.year() < 1000 || parsed.year() > 9999 {
        bail!("date year out of supported range: '{raw}'");
    }

    Ok(parsed.to_string())
}

/// Parse an analytics period specification into a `DateRange`.
///
/// Supported specs:
/// - `today` -> `[today, today]`
/// - `week`  -> last 7 days `[today - 6d, today]`
/// - `month` -> month-to-date `[first_of_month(today), today]`
/// - `year`  -> year-to-date `[YYYY-01-01, today]`
/// - `<N>d`  -> last N days `[today - (N-1)d, today]` (N >= 1)
/// - `YYYY-MM` -> full calendar month
pub fn parse_period(input: Option<&str>, default_period: &str, today: Date) -> Result<DateRange> {
    let raw = input
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_period);

    let lower = raw.to_ascii_lowercase();

    match lower.as_str() {
        "today" => Ok(DateRange {
            start: today,
            end: today,
            kind: PeriodKind::Rolling,
        }),
        "week" => {
            let start = today
                .checked_sub(6.days())
                .context("could not compute week start")?;
            Ok(DateRange {
                start,
                end: today,
                kind: PeriodKind::Rolling,
            })
        }
        "month" => Ok(DateRange {
            start: today.first_of_month(),
            end: today,
            kind: PeriodKind::MonthToDate,
        }),
        "year" => {
            let start = Date::new(today.year(), 1, 1).context("could not compute year start")?;
            Ok(DateRange {
                start,
                end: today,
                kind: PeriodKind::Rolling,
            })
        }
        _ => {
            if let Some(days_str) = lower.strip_suffix('d')
                && !days_str.is_empty()
                && days_str.chars().all(|c| c.is_ascii_digit())
            {
                let n: i64 = days_str
                    .parse()
                    .with_context(|| format!("invalid day count in period '{raw}'"))?;
                if !(1..=3660).contains(&n) {
                    bail!("period day count must be between 1 and 3660, got '{raw}'");
                }
                let start = today
                    .checked_sub((n - 1).days())
                    .context("could not compute rolling start date")?;
                return Ok(DateRange {
                    start,
                    end: today,
                    kind: PeriodKind::Rolling,
                });
            }

            // Try YYYY-MM full calendar month
            if raw.len() == 7 && raw.as_bytes()[4] == b'-' {
                let first_day_str = format!("{raw}-01");
                if let Ok(first) = Date::strptime("%Y-%m-%d", &first_day_str) {
                    return Ok(DateRange {
                        start: first,
                        end: first.last_of_month(),
                        kind: PeriodKind::FullMonth,
                    });
                }
            }

            bail!(
                "invalid period '{raw}' (expected 'today', 'week', 'month', 'year', '<N>d', or 'YYYY-MM')"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_today_yesterday_and_iso_dates() {
        let today = Date::new(2026, 12, 9).unwrap();
        assert_eq!(parse_occurred_on(None, today).unwrap(), "2026-12-09");
        assert_eq!(
            parse_occurred_on(Some("today"), today).unwrap(),
            "2026-12-09"
        );
        assert_eq!(
            parse_occurred_on(Some("Yesterday"), today).unwrap(),
            "2026-12-08"
        );
        assert_eq!(
            parse_occurred_on(Some("2026-01-15"), today).unwrap(),
            "2026-01-15"
        );
    }

    #[test]
    fn rejects_invalid_dates() {
        let today = Date::new(2026, 12, 9).unwrap();
        assert!(parse_occurred_on(Some("2026-02-30"), today).is_err());
        assert!(parse_occurred_on(Some("not-a-date"), today).is_err());
        assert!(parse_occurred_on(Some("12/09/2026"), today).is_err());
    }

    #[test]
    fn parses_periods_and_computes_previous_periods() {
        let today = Date::new(2026, 12, 9).unwrap();

        // Month-to-date: Dec 1..9 -> prior Nov 1..9
        let mtd = parse_period(None, "month", today).unwrap();
        assert_eq!(mtd.start_iso(), "2026-12-01");
        assert_eq!(mtd.end_iso(), "2026-12-09");
        let prev_mtd = mtd.previous_period().unwrap();
        assert_eq!(prev_mtd.start_iso(), "2026-11-01");
        assert_eq!(prev_mtd.end_iso(), "2026-11-09");

        // Full month: 2026-03 -> prior 2026-02 (28 days)
        let full = parse_period(Some("2026-03"), "month", today).unwrap();
        assert_eq!(full.start_iso(), "2026-03-01");
        assert_eq!(full.end_iso(), "2026-03-31");
        let prev_full = full.previous_period().unwrap();
        assert_eq!(prev_full.start_iso(), "2026-02-01");
        assert_eq!(prev_full.end_iso(), "2026-02-28");

        // MTD month-end clamping: Mar 31 MTD -> Feb 1..28
        let mar31 = Date::new(2026, 3, 31).unwrap();
        let mar_mtd = parse_period(Some("month"), "month", mar31).unwrap();
        let feb_mtd = mar_mtd.previous_period().unwrap();
        assert_eq!(feb_mtd.start_iso(), "2026-02-01");
        assert_eq!(feb_mtd.end_iso(), "2026-02-28");

        // Rolling 7d / week
        let week = parse_period(Some("week"), "month", today).unwrap();
        assert_eq!(week.day_count(), 7);
        assert_eq!(week.start_iso(), "2026-12-03");
        let prev_week = week.previous_period().unwrap();
        assert_eq!(prev_week.start_iso(), "2026-11-26");
        assert_eq!(prev_week.end_iso(), "2026-12-02");
        assert_eq!(prev_week.day_count(), 7);

        // Rolling 30d
        let d30 = parse_period(Some("30d"), "month", today).unwrap();
        assert_eq!(d30.day_count(), 30);
        assert_eq!(d30.iter_days().len(), 30);
    }

    #[test]
    fn rejects_invalid_periods() {
        let today = Date::new(2026, 12, 9).unwrap();
        assert!(parse_period(Some("0d"), "month", today).is_err());
        assert!(parse_period(Some("2026-13"), "month", today).is_err());
        assert!(parse_period(Some("bogus"), "month", today).is_err());
    }
}
