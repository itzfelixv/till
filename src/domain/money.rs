use anyhow::{Context, Result, bail};

use crate::domain::currency::Currency;

/// Parse a human-entered decimal amount (e.g. `"-199.99"`, `"+500"`, `"1,234.50"`, `".50"`)
/// into exact `i64` minor units for `currency`, without using floating-point arithmetic.
pub fn parse_minor_units(input: &str, currency: &Currency) -> Result<i64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("amount cannot be empty");
    }

    let (negative, rest) = if let Some(s) = trimmed.strip_prefix('-') {
        (true, s)
    } else if let Some(s) = trimmed.strip_prefix('+') {
        (false, s)
    } else {
        (false, trimmed)
    };

    if rest.is_empty() {
        bail!("invalid amount: '{input}'");
    }

    let mut parts = rest.split('.');
    let int_part_raw = parts.next().unwrap_or("");
    let frac_part_raw = parts.next();
    if parts.next().is_some() {
        bail!("invalid amount (multiple decimal points): '{input}'");
    }

    // Strip thousands commas from integer part, ensuring no stray non-digits.
    let int_digits: String = int_part_raw
        .chars()
        .filter(|&c| c != ',')
        .collect();
    if !int_digits.chars().all(|c| c.is_ascii_digit()) {
        bail!("invalid amount: '{input}'");
    }
    if int_part_raw.starts_with(',') || int_part_raw.ends_with(',') || int_part_raw.contains(",,") {
        bail!("invalid comma placement in amount: '{input}'");
    }

    let frac_digits = frac_part_raw.unwrap_or("");
    if !frac_digits.chars().all(|c| c.is_ascii_digit()) {
        bail!("invalid amount: '{input}'");
    }
    if int_digits.is_empty() && frac_digits.is_empty() {
        bail!("invalid amount: '{input}'");
    }

    let decimals = currency.decimals as usize;
    if frac_digits.len() > decimals {
        if decimals == 0 {
            bail!(
                "{} does not support decimal places: '{input}'",
                currency.code
            );
        } else {
            bail!(
                "{} supports at most {decimals} decimal places: '{input}'",
                currency.code
            );
        }
    }

    let int_val: i128 = if int_digits.is_empty() {
        0
    } else {
        int_digits
            .parse::<i128>()
            .with_context(|| format!("amount out of range: '{input}'"))?
    };

    let factor = currency.minor_unit_factor() as i128;
    let scaled_int = int_val
        .checked_mul(factor)
        .ok_or_else(|| anyhow::anyhow!("amount out of range: '{input}'"))?;

    let frac_val: i128 = if frac_digits.is_empty() {
        0
    } else {
        let mut padded = String::with_capacity(decimals);
        padded.push_str(frac_digits);
        for _ in frac_digits.len()..decimals {
            padded.push('0');
        }
        padded
            .parse::<i128>()
            .with_context(|| format!("amount out of range: '{input}'"))?
    };

    let total_abs = scaled_int
        .checked_add(frac_val)
        .ok_or_else(|| anyhow::anyhow!("amount out of range: '{input}'"))?;

    let signed = if negative {
        total_abs
            .checked_neg()
            .ok_or_else(|| anyhow::anyhow!("amount out of range: '{input}'"))?
    } else {
        total_abs
    };

    i64::try_from(signed).map_err(|_| anyhow::anyhow!("amount out of range: '{input}'"))
}

/// Format minor units into a readable currency string with sign, symbol, and thousands separators.
///
/// Examples:
/// - `-19999` USD -> `"-$199.99"`
/// - `123456` USD -> `"$1,234.56"`
/// - `-5000` JPY  -> `"-¥5,000"`
/// - `500` KWD    -> `"KD0.500"`
pub fn format_minor_units(amount: i64, currency: &Currency) -> String {
    let negative = amount < 0;
    let abs = amount.unsigned_abs();
    let factor = currency.minor_unit_factor() as u64;

    let major = abs / factor;
    let minor = abs % factor;
    let major_str = format_with_commas(major);

    let sign = if negative { "-" } else { "" };
    if currency.decimals == 0 {
        format!("{sign}{}{major_str}", currency.symbol)
    } else {
        let width = currency.decimals as usize;
        format!("{sign}{}{major_str}.{minor:0width$}", currency.symbol)
    }
}

fn format_with_commas(n: u64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Convert `amount` in `from` minor units to `to` minor units using `rate`
/// (where `1 unit of from = rate units of to`).
pub fn convert_minor_units(
    amount: i64,
    from: &Currency,
    to: &Currency,
    rate: f64,
) -> Result<i64> {
    if !rate.is_finite() || rate <= 0.0 {
        bail!("exchange rate must be finite and positive, got {rate}");
    }

    if from.code == to.code && (rate - 1.0).abs() < f64::EPSILON {
        return Ok(amount);
    }

    let from_factor = from.minor_unit_factor() as f64;
    let to_factor = to.minor_unit_factor() as f64;
    // Multiply before dividing by `from_factor` to avoid premature binary-float drift
    // (e.g. `-1999.0 / 100.0 * 150.0` = `-2998.4999999999995` vs `-1999.0 * 150.0 / 100.0` = `-2998.5`).
    let converted = ((amount as f64) * rate * to_factor / from_factor).round();

    if !converted.is_finite() || converted < (i64::MIN as f64) || converted > (i64::MAX as f64) {
        bail!("converted amount overflows i64");
    }

    Ok(converted as i64)
}

/// Extract a single normalized category from either an explicit `-c`/`--cat` value
/// or the first `#tag` token inside `note`.
///
/// If an inline `#tag` is used, that token is removed from the returned note.
pub fn extract_note_and_category(
    note: &str,
    explicit_category: Option<&str>,
) -> (String, Option<String>) {
    if let Some(cat) = explicit_category {
        let normalized = normalize_category(cat);
        return (note.trim().to_string(), normalized);
    }

    let mut found_category: Option<String> = None;
    let mut kept_tokens: Vec<&str> = Vec::new();

    for token in note.split_whitespace() {
        if found_category.is_none()
            && let Some(raw_tag) = token.strip_prefix('#')
            && let Some(cat) = normalize_category(raw_tag)
        {
            found_category = Some(cat);
            continue;
        }
        kept_tokens.push(token);
    }

    (kept_tokens.join(" "), found_category)
}

pub fn normalize_category(raw: &str) -> Option<String> {
    let cleaned = raw.trim().trim_start_matches('#').trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cur(code: &str) -> &'static Currency {
        Currency::from_code(code).unwrap()
    }

    #[test]
    fn parse_usd_variants() {
        let usd = cur("USD");
        assert_eq!(parse_minor_units("-199.99", usd).unwrap(), -19999);
        assert_eq!(parse_minor_units("+500", usd).unwrap(), 50000);
        assert_eq!(parse_minor_units("1,234.5", usd).unwrap(), 123450);
        assert_eq!(parse_minor_units(".50", usd).unwrap(), 50);
        assert_eq!(parse_minor_units("-.05", usd).unwrap(), -5);
        assert_eq!(parse_minor_units("0", usd).unwrap(), 0);
        assert_eq!(parse_minor_units("-0.00", usd).unwrap(), 0);
    }

    #[test]
    fn parse_zero_and_three_decimal_currencies() {
        let jpy = cur("JPY");
        assert_eq!(parse_minor_units("-5000", jpy).unwrap(), -5000);
        assert_eq!(parse_minor_units("1,200", jpy).unwrap(), 1200);
        assert!(parse_minor_units("10.5", jpy).is_err());

        let kwd = cur("KWD");
        assert_eq!(parse_minor_units("12.345", kwd).unwrap(), 12345);
        assert_eq!(parse_minor_units("0.5", kwd).unwrap(), 500);
        assert!(parse_minor_units("1.2345", kwd).is_err());
    }

    #[test]
    fn parse_rejects_invalid_and_overflow() {
        let usd = cur("USD");
        assert!(parse_minor_units("", usd).is_err());
        assert!(parse_minor_units("-", usd).is_err());
        assert!(parse_minor_units(".", usd).is_err());
        assert!(parse_minor_units("1.234", usd).is_err());
        assert!(parse_minor_units("1.2.3", usd).is_err());
        assert!(parse_minor_units(",100", usd).is_err());
        assert!(parse_minor_units("abc", usd).is_err());
        assert!(parse_minor_units("99999999999999999999", usd).is_err());
    }

    #[test]
    fn format_variants_and_i64_min() {
        assert_eq!(format_minor_units(-19999, cur("USD")), "-$199.99");
        assert_eq!(format_minor_units(123456, cur("USD")), "$1,234.56");
        assert_eq!(format_minor_units(0, cur("USD")), "$0.00");
        assert_eq!(format_minor_units(-5000, cur("JPY")), "-¥5,000");
        assert_eq!(format_minor_units(500, cur("KWD")), "KD0.500");

        // Must not panic on i64::MIN
        let formatted_min = format_minor_units(i64::MIN, cur("USD"));
        assert!(formatted_min.starts_with("-$"));
    }

    #[test]
    fn convert_across_decimal_exponents() {
        let usd = cur("USD");
        let jpy = cur("JPY");
        let kwd = cur("KWD");

        // $10.00 -> 1,500 JPY at 150.0
        assert_eq!(convert_minor_units(1000, usd, jpy, 150.0).unwrap(), 1500);
        // -$19.99 -> -2,998.5 JPY -> rounds half away from zero to -2,999 JPY
        assert_eq!(convert_minor_units(-1999, usd, jpy, 150.0).unwrap(), -2999);
        // -1,500 JPY -> -$10.00 at 1/150
        assert_eq!(
            convert_minor_units(-1500, jpy, usd, 1.0 / 150.0).unwrap(),
            -1000
        );
        // $10.00 -> 3.070 KWD at 0.307
        assert_eq!(convert_minor_units(1000, usd, kwd, 0.307).unwrap(), 3070);
        // Same currency lossless fast-path
        assert_eq!(convert_minor_units(12345, usd, usd, 1.0).unwrap(), 12345);
    }

    #[test]
    fn convert_rejects_bad_rates() {
        let usd = cur("USD");
        let eur = cur("EUR");
        assert!(convert_minor_units(100, usd, eur, 0.0).is_err());
        assert!(convert_minor_units(100, usd, eur, -1.2).is_err());
        assert!(convert_minor_units(100, usd, eur, f64::NAN).is_err());
        assert!(convert_minor_units(100, usd, eur, f64::INFINITY).is_err());
    }

    #[test]
    fn extract_category_from_explicit_or_inline_hash() {
        assert_eq!(
            extract_note_and_category("iced latte #Coffee", None),
            ("iced latte".to_string(), Some("coffee".to_string()))
        );
        assert_eq!(
            extract_note_and_category("#food ramen #tokyo", None),
            ("ramen #tokyo".to_string(), Some("food".to_string()))
        );
        assert_eq!(
            extract_note_and_category("ramen #tokyo", Some("Dining")),
            ("ramen #tokyo".to_string(), Some("dining".to_string()))
        );
        assert_eq!(
            extract_note_and_category("claude subscription", None),
            ("claude subscription".to_string(), None)
        );
    }
}
