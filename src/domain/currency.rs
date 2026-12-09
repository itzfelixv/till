use anyhow::{Result, bail};

/// Static metadata for an ISO-4217 currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Currency {
    pub code: &'static str,
    pub decimals: u8,
    pub symbol: &'static str,
    pub name: &'static str,
}

const fn cur(
    code: &'static str,
    decimals: u8,
    symbol: &'static str,
    name: &'static str,
) -> Currency {
    Currency {
        code,
        decimals,
        symbol,
        name,
    }
}

/// Built-in ISO-4217 currency table covering all Frankfurter/ECB currencies
/// plus common global 0-, 2-, and 3-decimal currencies.
pub const CURRENCIES: &[Currency] = &[
    cur("USD", 2, "$", "US Dollar"),
    cur("EUR", 2, "€", "Euro"),
    cur("GBP", 2, "£", "British Pound"),
    cur("JPY", 0, "¥", "Japanese Yen"),
    cur("CNY", 2, "¥", "Chinese Yuan"),
    cur("KRW", 0, "₩", "South Korean Won"),
    cur("VND", 0, "₫", "Vietnamese Dong"),
    cur("THB", 2, "฿", "Thai Baht"),
    cur("SGD", 2, "S$", "Singapore Dollar"),
    cur("AUD", 2, "A$", "Australian Dollar"),
    cur("CAD", 2, "C$", "Canadian Dollar"),
    cur("CHF", 2, "CHF ", "Swiss Franc"),
    cur("HKD", 2, "HK$", "Hong Kong Dollar"),
    cur("INR", 2, "₹", "Indian Rupee"),
    cur("IDR", 2, "Rp", "Indonesian Rupiah"),
    cur("MYR", 2, "RM", "Malaysian Ringgit"),
    cur("PHP", 2, "₱", "Philippine Peso"),
    cur("TWD", 2, "NT$", "New Taiwan Dollar"),
    cur("NZD", 2, "NZ$", "New Zealand Dollar"),
    cur("SEK", 2, "kr ", "Swedish Krona"),
    cur("NOK", 2, "kr ", "Norwegian Krone"),
    cur("DKK", 2, "kr ", "Danish Krone"),
    cur("PLN", 2, "zł", "Polish Zloty"),
    cur("CZK", 2, "Kč ", "Czech Koruna"),
    cur("HUF", 2, "Ft ", "Hungarian Forint"),
    cur("RON", 2, "lei ", "Romanian Leu"),
    cur("BGN", 2, "лв", "Bulgarian Lev"),
    cur("ISK", 0, "kr ", "Icelandic Krona"),
    cur("TRY", 2, "₺", "Turkish Lira"),
    cur("BRL", 2, "R$", "Brazilian Real"),
    cur("MXN", 2, "MX$", "Mexican Peso"),
    cur("ZAR", 2, "R", "South African Rand"),
    cur("ILS", 2, "₪", "Israeli New Shekel"),
    cur("AED", 2, "AED ", "UAE Dirham"),
    cur("SAR", 2, "SAR ", "Saudi Riyal"),
    cur("KWD", 3, "KD", "Kuwaiti Dinar"),
    cur("BHD", 3, "BD", "Bahraini Dinar"),
    cur("OMR", 3, "OMR ", "Omani Rial"),
];

pub const DEFAULT_CURRENCY_CODE: &str = "USD";

impl Currency {
    /// Look up a currency by ISO-4217 code (case-insensitive, trimmed).
    pub fn from_code(code: &str) -> Result<&'static Self> {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            bail!("currency code cannot be empty");
        }
        CURRENCIES
            .iter()
            .find(|c| c.code.eq_ignore_ascii_case(trimmed))
            .ok_or_else(|| anyhow::anyhow!("unsupported currency code: '{trimmed}'"))
    }

    /// Return the default currency (`USD`).
    pub fn default_currency() -> &'static Self {
        Self::from_code(DEFAULT_CURRENCY_CODE).expect("USD must exist in CURRENCIES")
    }

    /// Return all supported currencies.
    pub fn all() -> &'static [Self] {
        CURRENCIES
    }

    /// Number of minor units per 1 major unit (e.g. 100 for USD, 1 for JPY, 1000 for KWD).
    pub const fn minor_unit_factor(&self) -> i64 {
        10_i64.pow(self.decimals as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_is_case_insensitive_and_trimmed() {
        let usd = Currency::from_code("  usd ").unwrap();
        assert_eq!(usd.code, "USD");
        assert_eq!(usd.decimals, 2);
        assert_eq!(usd.symbol, "$");

        let jpy = Currency::from_code("JpY").unwrap();
        assert_eq!(jpy.code, "JPY");
        assert_eq!(jpy.decimals, 0);
    }

    #[test]
    fn unknown_or_empty_code_fails() {
        assert!(Currency::from_code("").is_err());
        assert!(Currency::from_code("   ").is_err());
        assert!(Currency::from_code("XYZ").is_err());
    }

    #[test]
    fn minor_unit_factors_match_decimals() {
        assert_eq!(Currency::from_code("JPY").unwrap().minor_unit_factor(), 1);
        assert_eq!(Currency::from_code("USD").unwrap().minor_unit_factor(), 100);
        assert_eq!(Currency::from_code("KWD").unwrap().minor_unit_factor(), 1000);
    }

    #[test]
    fn registry_has_unique_uppercase_codes() {
        let mut seen = std::collections::HashSet::new();
        for c in Currency::all() {
            assert_eq!(c.code, c.code.to_ascii_uppercase());
            assert!(seen.insert(c.code), "duplicate currency code: {}", c.code);
        }
    }
}
