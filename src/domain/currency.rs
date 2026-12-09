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

/// Built-in ISO-4217 fiat currency table synced with Frankfurter v2 (161 currencies),
/// with exact ISO-4217 minor-unit decimal exponents (0, 2, or 3).
pub const CURRENCIES: &[Currency] = &[
    cur("AED", 2, "AED ", "United Arab Emirates Dirham"),
    cur("AFN", 2, "؋", "Afghan Afghani"),
    cur("ALL", 2, "L", "Albanian Lek"),
    cur("AMD", 2, "֏", "Armenian Dram"),
    cur("ANG", 2, "ƒ", "Netherlands Antillean Guilder"),
    cur("AOA", 2, "Kz ", "Angolan Kwanza"),
    cur("ARS", 2, "$", "Argentine Peso"),
    cur("AUD", 2, "A$", "Australian Dollar"),
    cur("AWG", 2, "ƒ", "Aruban Florin"),
    cur("AZN", 2, "₼", "Azerbaijani Manat"),
    cur("BAM", 2, "КМ", "Bosnia and Herzegovina Convertible Mark"),
    cur("BBD", 2, "$", "Barbadian Dollar"),
    cur("BDT", 2, "৳", "Bangladeshi Taka"),
    cur("BHD", 3, "BD", "Bahraini Dinar"),
    cur("BIF", 0, "Fr ", "Burundian Franc"),
    cur("BMD", 2, "$", "Bermudian Dollar"),
    cur("BND", 2, "$", "Brunei Dollar"),
    cur("BOB", 2, "Bs. ", "Bolivian Boliviano"),
    cur("BRL", 2, "R$", "Brazilian Real"),
    cur("BSD", 2, "$", "Bahamian Dollar"),
    cur("BTN", 2, "Nu. ", "Bhutanese Ngultrum"),
    cur("BWP", 2, "P", "Botswana Pula"),
    cur("BYN", 2, "Br ", "Belarusian Ruble"),
    cur("BZD", 2, "$", "Belize Dollar"),
    cur("CAD", 2, "C$", "Canadian Dollar"),
    cur("CDF", 2, "Fr ", "Congolese Franc"),
    cur("CHF", 2, "CHF ", "Swiss Franc"),
    cur("CLP", 0, "$", "Chilean Peso"),
    cur("CMD", 2, "CMD ", "COMESA Dollar"),
    cur("CNH", 2, "¥", "Chinese Renminbi Yuan Offshore"),
    cur("CNY", 2, "¥", "Chinese Renminbi Yuan"),
    cur("COP", 2, "$", "Colombian Peso"),
    cur("CRC", 2, "₡", "Costa Rican Colón"),
    cur("CUP", 2, "$", "Cuban Peso"),
    cur("CVE", 2, "$", "Cape Verdean Escudo"),
    cur("CZK", 2, "Kč ", "Czech Koruna"),
    cur("DJF", 0, "Fdj ", "Djiboutian Franc"),
    cur("DKK", 2, "kr ", "Danish Krone"),
    cur("DOP", 2, "$", "Dominican Peso"),
    cur("DZD", 2, "د.ج", "Algerian Dinar"),
    cur("EGP", 2, "ج.م", "Egyptian Pound"),
    cur("ERN", 2, "Nfk ", "Eritrean Nakfa"),
    cur("ETB", 2, "Br ", "Ethiopian Birr"),
    cur("EUR", 2, "€", "Euro"),
    cur("FJD", 2, "$", "Fijian Dollar"),
    cur("FKP", 2, "£", "Falkland Pound"),
    cur("GBP", 2, "£", "British Pound"),
    cur("GEL", 2, "₾", "Georgian Lari"),
    cur("GGP", 2, "£", "Guernsey Pound"),
    cur("GHS", 2, "₵", "Ghanaian Cedi"),
    cur("GIP", 2, "£", "Gibraltar Pound"),
    cur("GMD", 2, "D", "Gambian Dalasi"),
    cur("GNF", 0, "Fr ", "Guinean Franc"),
    cur("GTQ", 2, "Q", "Guatemalan Quetzal"),
    cur("GYD", 2, "$", "Guyanese Dollar"),
    cur("HKD", 2, "HK$", "Hong Kong Dollar"),
    cur("HNL", 2, "L", "Honduran Lempira"),
    cur("HTG", 2, "G", "Haitian Gourde"),
    cur("HUF", 2, "Ft ", "Hungarian Forint"),
    cur("IDR", 2, "Rp", "Indonesian Rupiah"),
    cur("ILS", 2, "₪", "Israeli New Shekel"),
    cur("IMP", 2, "£", "Isle of Man Pound"),
    cur("INR", 2, "₹", "Indian Rupee"),
    cur("IQD", 3, "ع.د", "Iraqi Dinar"),
    cur("IRR", 2, "﷼", "Iranian Rial"),
    cur("ISK", 0, "kr ", "Icelandic Króna"),
    cur("JEP", 2, "£", "Jersey Pound"),
    cur("JMD", 2, "$", "Jamaican Dollar"),
    cur("JOD", 3, "د.ا", "Jordanian Dinar"),
    cur("JPY", 0, "¥", "Japanese Yen"),
    cur("KES", 2, "KSh ", "Kenyan Shilling"),
    cur("KGS", 2, "som ", "Kyrgyzstani Som"),
    cur("KHR", 2, "៛", "Cambodian Riel"),
    cur("KMF", 0, "Fr ", "Comorian Franc"),
    cur("KPW", 2, "₩", "North Korean Won"),
    cur("KRW", 0, "₩", "South Korean Won"),
    cur("KWD", 3, "KD", "Kuwaiti Dinar"),
    cur("KYD", 2, "$", "Cayman Islands Dollar"),
    cur("KZT", 2, "₸", "Kazakhstani Tenge"),
    cur("LAK", 2, "₭", "Lao Kip"),
    cur("LBP", 2, "ل.ل", "Lebanese Pound"),
    cur("LKR", 2, "₨", "Sri Lankan Rupee"),
    cur("LRD", 2, "$", "Liberian Dollar"),
    cur("LSL", 2, "L", "Lesotho Loti"),
    cur("LYD", 3, "ل.د", "Libyan Dinar"),
    cur("MAD", 2, "د.م.", "Moroccan Dirham"),
    cur("MDL", 2, "L", "Moldovan Leu"),
    cur("MGA", 2, "Ar ", "Malagasy Ariary"),
    cur("MKD", 2, "ден", "Macedonian Denar"),
    cur("MMK", 2, "K", "Myanmar Kyat"),
    cur("MNT", 2, "₮", "Mongolian Tögrög"),
    cur("MOP", 2, "P", "Macanese Pataca"),
    cur("MRU", 2, "UM ", "Mauritanian Ouguiya"),
    cur("MUR", 2, "₨", "Mauritian Rupee"),
    cur("MVR", 2, "MVR ", "Maldivian Rufiyaa"),
    cur("MWK", 2, "MK ", "Malawian Kwacha"),
    cur("MXN", 2, "MX$", "Mexican Peso"),
    cur("MYR", 2, "RM", "Malaysian Ringgit"),
    cur("MZN", 2, "MTn ", "Mozambican Metical"),
    cur("NAD", 2, "$", "Namibian Dollar"),
    cur("NGN", 2, "₦", "Nigerian Naira"),
    cur("NIO", 2, "C$", "Nicaraguan Córdoba"),
    cur("NOK", 2, "kr ", "Norwegian Krone"),
    cur("NPR", 2, "Rs. ", "Nepalese Rupee"),
    cur("NZD", 2, "NZ$", "New Zealand Dollar"),
    cur("OMR", 3, "OMR ", "Omani Rial"),
    cur("PAB", 2, "B/.", "Panamanian Balboa"),
    cur("PEN", 2, "S/", "Peruvian Sol"),
    cur("PGK", 2, "K", "Papua New Guinean Kina"),
    cur("PHP", 2, "₱", "Philippine Peso"),
    cur("PKR", 2, "₨", "Pakistani Rupee"),
    cur("PLN", 2, "zł", "Polish Złoty"),
    cur("PYG", 0, "₲", "Paraguayan Guaraní"),
    cur("QAR", 2, "ر.ق", "Qatari Riyal"),
    cur("RON", 2, "lei ", "Romanian Leu"),
    cur("RSD", 2, "RSD ", "Serbian Dinar"),
    cur("RUB", 2, "₽", "Russian Ruble"),
    cur("RWF", 0, "FRw ", "Rwandan Franc"),
    cur("SAR", 2, "SAR ", "Saudi Riyal"),
    cur("SBD", 2, "$", "Solomon Islands Dollar"),
    cur("SCR", 2, "₨", "Seychellois Rupee"),
    cur("SDG", 2, "£", "Sudanese Pound"),
    cur("SEK", 2, "kr ", "Swedish Krona"),
    cur("SGD", 2, "S$", "Singapore Dollar"),
    cur("SHP", 2, "£", "Saint Helenian Pound"),
    cur("SLE", 2, "Le ", "New Leone"),
    cur("SOS", 2, "Sh ", "Somali Shilling"),
    cur("SRD", 2, "$", "Surinamese Dollar"),
    cur("SSP", 2, "£", "South Sudanese Pound"),
    cur("STN", 2, "Db ", "São Tomé and Príncipe Second Dobra"),
    cur("SVC", 2, "₡", "Salvadoran Colón"),
    cur("SYP", 2, "£S", "Syrian Pound"),
    cur("SZL", 2, "E", "Swazi Lilangeni"),
    cur("THB", 2, "฿", "Thai Baht"),
    cur("TJS", 2, "ЅМ", "Tajikistani Somoni"),
    cur("TMT", 2, "m", "Turkmenistani Manat"),
    cur("TND", 3, "د.ت", "Tunisian Dinar"),
    cur("TOP", 2, "T$", "Tongan Paʻanga"),
    cur("TRY", 2, "₺", "Turkish Lira"),
    cur("TTD", 2, "$", "Trinidad and Tobago Dollar"),
    cur("TWD", 2, "NT$", "New Taiwan Dollar"),
    cur("TZS", 2, "Sh ", "Tanzanian Shilling"),
    cur("UAH", 2, "₴", "Ukrainian Hryvnia"),
    cur("UGX", 0, "USh ", "Ugandan Shilling"),
    cur("USD", 2, "$", "United States Dollar"),
    cur("UYU", 2, "$U", "Uruguayan Peso"),
    cur("UZS", 2, "so'm", "Uzbekistan Som"),
    cur("VES", 2, "Bs ", "Venezuelan Bolívar Soberano"),
    cur("VND", 0, "₫", "Vietnamese Đồng"),
    cur("VUV", 0, "Vt ", "Vanuatu Vatu"),
    cur("WST", 2, "T", "Samoan Tala"),
    cur("XAF", 0, "CFA ", "Central African CFA Franc"),
    cur("XCD", 2, "$", "East Caribbean Dollar"),
    cur("XCG", 2, "Cg ", "Caribbean Guilder"),
    cur("XDR", 2, "SDR ", "Special Drawing Rights"),
    cur("XOF", 0, "Fr ", "West African CFA Franc"),
    cur("XPF", 0, "₣", "CFP Franc"),
    cur("YER", 2, "﷼", "Yemeni Rial"),
    cur("ZAR", 2, "R", "South African Rand"),
    cur("ZMW", 2, "K", "Zambian Kwacha"),
    cur("ZWG", 2, "ZiG ", "Zimbabwe Gold"),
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

    /// Return the default currency (USD).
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
