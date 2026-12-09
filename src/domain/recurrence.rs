use anyhow::{Context, Result, bail};
use jiff::ToSpan;
use jiff::civil::Date;

const MAX_CATCHUP_OCCURRENCES: usize = 1000;

/// Supported recurrence intervals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    Days(u32),
    Weeks(u32),
    Months(u32),
    Years(u32),
}

impl Cadence {
    /// Parse a user-friendly or canonical cadence string:
    /// - `daily` / `day`, `weekly` / `week`, `monthly` / `month`, `yearly` / `year`
    /// - `<N>d`, `<N>w`, `<N>m`, `<N>y` (e.g. `14d`, `2w`, `3m`, `1y`)
    /// - `every:<N>:days|weeks|months|years`
    pub fn parse(input: &str) -> Result<Self> {
        let raw = input.trim().to_ascii_lowercase();
        if raw.is_empty() {
            bail!("cadence cannot be empty");
        }

        match raw.as_str() {
            "daily" | "day" => return Ok(Self::Days(1)),
            "weekly" | "week" => return Ok(Self::Weeks(1)),
            "biweekly" => return Ok(Self::Weeks(2)),
            "monthly" | "month" => return Ok(Self::Months(1)),
            "quarterly" => return Ok(Self::Months(3)),
            "yearly" | "year" | "annually" => return Ok(Self::Years(1)),
            _ => {}
        }

        if let Some(rest) = raw.strip_prefix("every:") {
            let parts: Vec<&str> = rest.split(':').collect();
            if parts.len() == 2 {
                let n: u32 = parts[0]
                    .parse()
                    .with_context(|| format!("invalid cadence multiplier in '{input}'"))?;
                if n == 0 {
                    bail!("cadence multiplier must be >= 1");
                }
                return match parts[1] {
                    "day" | "days" => Ok(Self::Days(n)),
                    "week" | "weeks" => Ok(Self::Weeks(n)),
                    "month" | "months" => Ok(Self::Months(n)),
                    "year" | "years" => Ok(Self::Years(n)),
                    _ => bail!("unsupported cadence unit in '{input}'"),
                };
            }
        }

        if raw.len() >= 2 {
            let (num_str, unit) = raw.split_at(raw.len() - 1);
            if num_str.chars().all(|c| c.is_ascii_digit()) {
                let n: u32 = num_str
                    .parse()
                    .with_context(|| format!("invalid cadence multiplier in '{input}'"))?;
                if n == 0 {
                    bail!("cadence multiplier must be >= 1");
                }
                return match unit {
                    "d" => Ok(Self::Days(n)),
                    "w" => Ok(Self::Weeks(n)),
                    "m" => Ok(Self::Months(n)),
                    "y" => Ok(Self::Years(n)),
                    _ => bail!(
                        "invalid cadence '{input}' (expected daily, weekly, monthly, yearly, or <N>d/w/m/y)"
                    ),
                };
            }
        }

        bail!(
            "invalid cadence '{input}' (expected daily, weekly, monthly, yearly, or <N>d/w/m/y)"
        )
    }

    /// Canonical string persisted in SQLite.
    pub fn to_canonical(&self) -> String {
        match *self {
            Self::Days(1) => "daily".to_string(),
            Self::Weeks(1) => "weekly".to_string(),
            Self::Months(1) => "monthly".to_string(),
            Self::Years(1) => "yearly".to_string(),
            Self::Days(n) => format!("every:{n}:days"),
            Self::Weeks(n) => format!("every:{n}:weeks"),
            Self::Months(n) => format!("every:{n}:months"),
            Self::Years(n) => format!("every:{n}:years"),
        }
    }

    /// Advance `from` by one cadence interval, clamping month-end dates cleanly
    /// (e.g., `2026-01-31 + 1 month` -> `2026-02-28`).
    pub fn next_date(&self, from: Date) -> Result<Date> {
        match *self {
            Self::Days(n) => from
                .checked_add((n as i64).days())
                .context("date overflow advancing days"),
            Self::Weeks(n) => from
                .checked_add(((n as i64) * 7).days())
                .context("date overflow advancing weeks"),
            Self::Months(n) => add_months_clamped(from, n as i32),
            Self::Years(n) => add_months_clamped(from, (n as i32).saturating_mul(12)),
        }
    }
}

fn add_months_clamped(from: Date, months_to_add: i32) -> Result<Date> {
    let total_months = (from.year() as i32) * 12 + (from.month() as i32 - 1) + months_to_add;
    let new_year = total_months.div_euclid(12);
    let new_month = (total_months.rem_euclid(12) + 1) as i8;

    let first_of_target = Date::new(new_year as i16, new_month, 1)
        .context("date overflow advancing months")?;
    let clamped_day = from.day().min(first_of_target.days_in_month());
    Date::new(new_year as i16, new_month, clamped_day)
        .context("failed to construct clamped month-end date")
}

/// Collect all due dates in `[next_due_on, up_to]` and return `(due_dates, new_next_due_on)`.
pub fn due_occurrences(
    next_due_on: Date,
    cadence: &Cadence,
    up_to: Date,
) -> Result<(Vec<Date>, Date)> {
    let mut due = Vec::new();
    let mut cursor = next_due_on;

    while cursor <= up_to {
        if due.len() >= MAX_CATCHUP_OCCURRENCES {
            bail!(
                "recurring rule exceeded safety cap of {MAX_CATCHUP_OCCURRENCES} catch-up occurrences"
            );
        }
        due.push(cursor);
        cursor = cadence.next_date(cursor)?;
    }

    Ok((due, cursor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_friendly_and_canonical_cadences() {
        assert_eq!(Cadence::parse("daily").unwrap(), Cadence::Days(1));
        assert_eq!(Cadence::parse("weekly").unwrap(), Cadence::Weeks(1));
        assert_eq!(Cadence::parse("biweekly").unwrap(), Cadence::Weeks(2));
        assert_eq!(Cadence::parse("monthly").unwrap(), Cadence::Months(1));
        assert_eq!(Cadence::parse("yearly").unwrap(), Cadence::Years(1));
        assert_eq!(Cadence::parse("14d").unwrap(), Cadence::Days(14));
        assert_eq!(Cadence::parse("3m").unwrap(), Cadence::Months(3));
        assert_eq!(
            Cadence::parse(&Cadence::Weeks(2).to_canonical()).unwrap(),
            Cadence::Weeks(2)
        );
        assert!(Cadence::parse("0d").is_err());
        assert!(Cadence::parse("bogus").is_err());
    }

    #[test]
    fn month_end_clamping_handles_february_and_leap_years() {
        let jan31 = Date::new(2026, 1, 31).unwrap();
        assert_eq!(
            Cadence::Months(1).next_date(jan31).unwrap(),
            Date::new(2026, 2, 28).unwrap()
        );

        let leap_jan31 = Date::new(2028, 1, 31).unwrap();
        assert_eq!(
            Cadence::Months(1).next_date(leap_jan31).unwrap(),
            Date::new(2028, 2, 29).unwrap()
        );

        let feb29 = Date::new(2028, 2, 29).unwrap();
        assert_eq!(
            Cadence::Years(1).next_date(feb29).unwrap(),
            Date::new(2029, 2, 28).unwrap()
        );
    }

    #[test]
    fn due_occurrences_catches_up_multiple_months() {
        let start = Date::new(2026, 10, 1).unwrap();
        let today = Date::new(2026, 12, 9).unwrap();
        let (due, next) = due_occurrences(start, &Cadence::Months(1), today).unwrap();
        assert_eq!(
            due,
            vec![
                Date::new(2026, 10, 1).unwrap(),
                Date::new(2026, 11, 1).unwrap(),
                Date::new(2026, 12, 1).unwrap(),
            ]
        );
        assert_eq!(next, Date::new(2027, 1, 1).unwrap());
    }
}
