# supported currency units
currency codes in `till` are **case-insensitive** (`till sc jpy` and `till sc JPY` are the same).

default currency on first run is `USD`. exchange rates are fetched from [frankfurter v2](https://frankfurter.dev/) and cached locally in sqlite for 24 hours (with offline fallback to the last cached rate, or manual `--rate <value>`).

all 161 iso-4217 fiat currencies supported by frankfurter v2 are built in:

## currency table

| code | symbol | decimals | name |
| :--- | :--- | :---: | :--- |
| `AED` | `AED` | 2 | United Arab Emirates Dirham |
| `AFN` | `؋` | 2 | Afghan Afghani |
| `ALL` | `L` | 2 | Albanian Lek |
| `AMD` | `֏` | 2 | Armenian Dram |
| `ANG` | `ƒ` | 2 | Netherlands Antillean Guilder |
| `AOA` | `Kz` | 2 | Angolan Kwanza |
| `ARS` | `$` | 2 | Argentine Peso |
| `AUD` | `A$` | 2 | Australian Dollar |
| `AWG` | `ƒ` | 2 | Aruban Florin |
| `AZN` | `₼` | 2 | Azerbaijani Manat |
| `BAM` | `КМ` | 2 | Bosnia and Herzegovina Convertible Mark |
| `BBD` | `$` | 2 | Barbadian Dollar |
| `BDT` | `৳` | 2 | Bangladeshi Taka |
| `BHD` | `BD` | 3 | Bahraini Dinar |
| `BIF` | `Fr` | 0 | Burundian Franc |
| `BMD` | `$` | 2 | Bermudian Dollar |
| `BND` | `$` | 2 | Brunei Dollar |
| `BOB` | `Bs.` | 2 | Bolivian Boliviano |
| `BRL` | `R$` | 2 | Brazilian Real |
| `BSD` | `$` | 2 | Bahamian Dollar |
| `BTN` | `Nu.` | 2 | Bhutanese Ngultrum |
| `BWP` | `P` | 2 | Botswana Pula |
| `BYN` | `Br` | 2 | Belarusian Ruble |
| `BZD` | `$` | 2 | Belize Dollar |
| `CAD` | `C$` | 2 | Canadian Dollar |
| `CDF` | `Fr` | 2 | Congolese Franc |
| `CHF` | `CHF` | 2 | Swiss Franc |
| `CLP` | `$` | 0 | Chilean Peso |
| `CMD` | `CMD` | 2 | COMESA Dollar |
| `CNH` | `¥` | 2 | Chinese Renminbi Yuan Offshore |
| `CNY` | `¥` | 2 | Chinese Renminbi Yuan |
| `COP` | `$` | 2 | Colombian Peso |
| `CRC` | `₡` | 2 | Costa Rican Colón |
| `CUP` | `$` | 2 | Cuban Peso |
| `CVE` | `$` | 2 | Cape Verdean Escudo |
| `CZK` | `Kč` | 2 | Czech Koruna |
| `DJF` | `Fdj` | 0 | Djiboutian Franc |
| `DKK` | `kr` | 2 | Danish Krone |
| `DOP` | `$` | 2 | Dominican Peso |
| `DZD` | `د.ج` | 2 | Algerian Dinar |
| `EGP` | `ج.م` | 2 | Egyptian Pound |
| `ERN` | `Nfk` | 2 | Eritrean Nakfa |
| `ETB` | `Br` | 2 | Ethiopian Birr |
| `EUR` | `€` | 2 | Euro |
| `FJD` | `$` | 2 | Fijian Dollar |
| `FKP` | `£` | 2 | Falkland Pound |
| `GBP` | `£` | 2 | British Pound |
| `GEL` | `₾` | 2 | Georgian Lari |
| `GGP` | `£` | 2 | Guernsey Pound |
| `GHS` | `₵` | 2 | Ghanaian Cedi |
| `GIP` | `£` | 2 | Gibraltar Pound |
| `GMD` | `D` | 2 | Gambian Dalasi |
| `GNF` | `Fr` | 0 | Guinean Franc |
| `GTQ` | `Q` | 2 | Guatemalan Quetzal |
| `GYD` | `$` | 2 | Guyanese Dollar |
| `HKD` | `HK$` | 2 | Hong Kong Dollar |
| `HNL` | `L` | 2 | Honduran Lempira |
| `HTG` | `G` | 2 | Haitian Gourde |
| `HUF` | `Ft` | 2 | Hungarian Forint |
| `IDR` | `Rp` | 2 | Indonesian Rupiah |
| `ILS` | `₪` | 2 | Israeli New Shekel |
| `IMP` | `£` | 2 | Isle of Man Pound |
| `INR` | `₹` | 2 | Indian Rupee |
| `IQD` | `ع.د` | 3 | Iraqi Dinar |
| `IRR` | `﷼` | 2 | Iranian Rial |
| `ISK` | `kr` | 0 | Icelandic Króna |
| `JEP` | `£` | 2 | Jersey Pound |
| `JMD` | `$` | 2 | Jamaican Dollar |
| `JOD` | `د.ا` | 3 | Jordanian Dinar |
| `JPY` | `¥` | 0 | Japanese Yen |
| `KES` | `KSh` | 2 | Kenyan Shilling |
| `KGS` | `som` | 2 | Kyrgyzstani Som |
| `KHR` | `៛` | 2 | Cambodian Riel |
| `KMF` | `Fr` | 0 | Comorian Franc |
| `KPW` | `₩` | 2 | North Korean Won |
| `KRW` | `₩` | 0 | South Korean Won |
| `KWD` | `KD` | 3 | Kuwaiti Dinar |
| `KYD` | `$` | 2 | Cayman Islands Dollar |
| `KZT` | `₸` | 2 | Kazakhstani Tenge |
| `LAK` | `₭` | 2 | Lao Kip |
| `LBP` | `ل.ل` | 2 | Lebanese Pound |
| `LKR` | `₨` | 2 | Sri Lankan Rupee |
| `LRD` | `$` | 2 | Liberian Dollar |
| `LSL` | `L` | 2 | Lesotho Loti |
| `LYD` | `ل.د` | 3 | Libyan Dinar |
| `MAD` | `د.م.` | 2 | Moroccan Dirham |
| `MDL` | `L` | 2 | Moldovan Leu |
| `MGA` | `Ar` | 2 | Malagasy Ariary |
| `MKD` | `ден` | 2 | Macedonian Denar |
| `MMK` | `K` | 2 | Myanmar Kyat |
| `MNT` | `₮` | 2 | Mongolian Tögrög |
| `MOP` | `P` | 2 | Macanese Pataca |
| `MRU` | `UM` | 2 | Mauritanian Ouguiya |
| `MUR` | `₨` | 2 | Mauritian Rupee |
| `MVR` | `MVR` | 2 | Maldivian Rufiyaa |
| `MWK` | `MK` | 2 | Malawian Kwacha |
| `MXN` | `MX$` | 2 | Mexican Peso |
| `MYR` | `RM` | 2 | Malaysian Ringgit |
| `MZN` | `MTn` | 2 | Mozambican Metical |
| `NAD` | `$` | 2 | Namibian Dollar |
| `NGN` | `₦` | 2 | Nigerian Naira |
| `NIO` | `C$` | 2 | Nicaraguan Córdoba |
| `NOK` | `kr` | 2 | Norwegian Krone |
| `NPR` | `Rs.` | 2 | Nepalese Rupee |
| `NZD` | `NZ$` | 2 | New Zealand Dollar |
| `OMR` | `OMR` | 3 | Omani Rial |
| `PAB` | `B/.` | 2 | Panamanian Balboa |
| `PEN` | `S/` | 2 | Peruvian Sol |
| `PGK` | `K` | 2 | Papua New Guinean Kina |
| `PHP` | `₱` | 2 | Philippine Peso |
| `PKR` | `₨` | 2 | Pakistani Rupee |
| `PLN` | `zł` | 2 | Polish Złoty |
| `PYG` | `₲` | 0 | Paraguayan Guaraní |
| `QAR` | `ر.ق` | 2 | Qatari Riyal |
| `RON` | `lei` | 2 | Romanian Leu |
| `RSD` | `RSD` | 2 | Serbian Dinar |
| `RUB` | `₽` | 2 | Russian Ruble |
| `RWF` | `FRw` | 0 | Rwandan Franc |
| `SAR` | `SAR` | 2 | Saudi Riyal |
| `SBD` | `$` | 2 | Solomon Islands Dollar |
| `SCR` | `₨` | 2 | Seychellois Rupee |
| `SDG` | `£` | 2 | Sudanese Pound |
| `SEK` | `kr` | 2 | Swedish Krona |
| `SGD` | `S$` | 2 | Singapore Dollar |
| `SHP` | `£` | 2 | Saint Helenian Pound |
| `SLE` | `Le` | 2 | New Leone |
| `SOS` | `Sh` | 2 | Somali Shilling |
| `SRD` | `$` | 2 | Surinamese Dollar |
| `SSP` | `£` | 2 | South Sudanese Pound |
| `STN` | `Db` | 2 | São Tomé and Príncipe Second Dobra |
| `SVC` | `₡` | 2 | Salvadoran Colón |
| `SYP` | `£S` | 2 | Syrian Pound |
| `SZL` | `E` | 2 | Swazi Lilangeni |
| `THB` | `฿` | 2 | Thai Baht |
| `TJS` | `ЅМ` | 2 | Tajikistani Somoni |
| `TMT` | `m` | 2 | Turkmenistani Manat |
| `TND` | `د.ت` | 3 | Tunisian Dinar |
| `TOP` | `T$` | 2 | Tongan Paʻanga |
| `TRY` | `₺` | 2 | Turkish Lira |
| `TTD` | `$` | 2 | Trinidad and Tobago Dollar |
| `TWD` | `NT$` | 2 | New Taiwan Dollar |
| `TZS` | `Sh` | 2 | Tanzanian Shilling |
| `UAH` | `₴` | 2 | Ukrainian Hryvnia |
| `UGX` | `USh` | 0 | Ugandan Shilling |
| `USD` | `$` | 2 | United States Dollar |
| `UYU` | `$U` | 2 | Uruguayan Peso |
| `UZS` | `so'm` | 2 | Uzbekistan Som |
| `VES` | `Bs` | 2 | Venezuelan Bolívar Soberano |
| `VND` | `₫` | 0 | Vietnamese Đồng |
| `VUV` | `Vt` | 0 | Vanuatu Vatu |
| `WST` | `T` | 2 | Samoan Tala |
| `XAF` | `CFA` | 0 | Central African CFA Franc |
| `XCD` | `$` | 2 | East Caribbean Dollar |
| `XCG` | `Cg` | 2 | Caribbean Guilder |
| `XDR` | `SDR` | 2 | Special Drawing Rights |
| `XOF` | `Fr` | 0 | West African CFA Franc |
| `XPF` | `₣` | 0 | CFP Franc |
| `YER` | `﷼` | 2 | Yemeni Rial |
| `ZAR` | `R` | 2 | South African Rand |
| `ZMW` | `K` | 2 | Zambian Kwacha |
| `ZWG` | `ZiG` | 2 | Zimbabwe Gold |

## examples
```shell
# set your preferred currency
$ till sc vnd

# add a foreign expense (auto-converts into your preferred currency)
$ till add -19.99 "domain renewal" --cur usd

# override the exchange rate manually (works offline)
$ till add -5000 "ramen" --cur jpy --rate 0.0065
```
