use anyhow::{Context, Result, bail};
use jiff::civil::Date;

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

    let parsed = Date::strptime("%Y-%m-%d", raw)
        .map_err(|_| anyhow::anyhow!("invalid date '{raw}' (expected 'today', 'yesterday', or YYYY-MM-DD)"))?;

    if parsed.year() < 1000 || parsed.year() > 9999 {
        bail!("date year out of supported range: '{raw}'");
    }

    Ok(parsed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_today_yesterday_and_iso_dates() {
        let today = Date::new(2026, 12, 9).unwrap();
        assert_eq!(parse_occurred_on(None, today).unwrap(), "2026-12-09");
        assert_eq!(parse_occurred_on(Some("today"), today).unwrap(), "2026-12-09");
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
}
