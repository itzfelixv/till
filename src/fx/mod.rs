use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use ureq::Agent;

use crate::db::Database;
use crate::domain::currency::Currency;

/// Cache TTL for Frankfurter exchange rates (24 hours).
pub const FX_CACHE_TTL_SECS: i64 = 86_400;

const FRANKFURTER_RATES_URL: &str = "https://api.frankfurter.dev/v2/rates";

/// Source of a resolved exchange rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxSource {
    SameCurrency,
    ManualOverride,
    FreshCache,
    LiveFetch,
    StaleCacheFallback,
}

/// Resolved exchange rate (`1 unit of from = rate units of to`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxResolution {
    pub rate: f64,
    pub source: FxSource,
}

/// Trait abstracting live FX rate fetching so CLI & unit tests can mock HTTP cleanly.
pub trait FxClient {
    fn fetch_rates(&self, base: &str) -> Result<HashMap<String, f64>>;
}

/// Blocking HTTP client for https://frankfurter.dev/ using `ureq`.
pub struct FrankfurterClient {
    agent: Agent,
}

#[derive(Deserialize)]
struct FrankfurterRateEntry {
    quote: String,
    rate: f64,
}

impl Default for FrankfurterClient {
    fn default() -> Self {
        Self::new()
    }
}

impl FrankfurterClient {
    pub fn new() -> Self {
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .build()
            .into();
        Self { agent }
    }
}

impl FxClient for FrankfurterClient {
    fn fetch_rates(&self, base: &str) -> Result<HashMap<String, f64>> {
        let url = format!("{FRANKFURTER_RATES_URL}?base={base}");
        let entries: Vec<FrankfurterRateEntry> = self
            .agent
            .get(&url)
            .call()
            .with_context(|| format!("failed to fetch exchange rates from {url}"))?
            .body_mut()
            .read_json()
            .context("failed to parse Frankfurter v2 JSON response")?;
        Ok(entries
            .into_iter()
            .map(|e| (e.quote.to_ascii_uppercase(), e.rate))
            .collect())
    }
}

/// Resolve an exchange rate from `from` -> `to` using:
/// 1. Same-currency fast-path (`1.0`)
/// 2. Explicit `--rate` override
/// 3. Fresh SQLite `fx_cache` (< 24h)
/// 4. Live fetch via `client` (batch-caching all returned quotes)
/// 5. Stale SQLite cache fallback if offline/unreachable
pub fn resolve_rate(
    db: &mut Database,
    client: &dyn FxClient,
    from: &Currency,
    to: &Currency,
    manual_rate: Option<f64>,
    now_epoch: i64,
) -> Result<FxResolution> {
    if from.code == to.code {
        return Ok(FxResolution {
            rate: 1.0,
            source: FxSource::SameCurrency,
        });
    }

    if let Some(rate) = manual_rate {
        if !rate.is_finite() || rate <= 0.0 {
            bail!("--rate must be a finite positive number, got {rate}");
        }
        return Ok(FxResolution {
            rate,
            source: FxSource::ManualOverride,
        });
    }

    let cached = db.get_cached_fx_rate(from.code, to.code)?;
    if let Some(entry) = cached
        && now_epoch.saturating_sub(entry.fetched_at) < FX_CACHE_TTL_SECS
    {
        return Ok(FxResolution {
            rate: entry.rate,
            source: FxSource::FreshCache,
        });
    }

    match client.fetch_rates(from.code) {
        Ok(rates) => {
            let pairs: Vec<(String, f64)> = rates
                .iter()
                .map(|(k, &v)| (k.to_ascii_uppercase(), v))
                .collect();
            db.upsert_fx_rates_batch(from.code, &pairs, now_epoch)?;

            if let Some(&rate) = rates.get(to.code)
                && rate.is_finite()
                && rate > 0.0
            {
                return Ok(FxResolution {
                    rate,
                    source: FxSource::LiveFetch,
                });
            }

            if let Some(entry) = cached {
                return Ok(FxResolution {
                    rate: entry.rate,
                    source: FxSource::StaleCacheFallback,
                });
            }

            bail!(
                "exchange rate {} -> {} is not available from Frankfurter; pass --rate <RATE> manually",
                from.code,
                to.code
            );
        }
        Err(fetch_err) => {
            if let Some(entry) = cached {
                return Ok(FxResolution {
                    rate: entry.rate,
                    source: FxSource::StaleCacheFallback,
                });
            }

            Err(fetch_err).with_context(|| {
                format!(
                    "could not resolve {} -> {} exchange rate offline; pass --rate <RATE> manually",
                    from.code, to.code
                )
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct MockFxClient {
        calls: Cell<usize>,
        response: Result<HashMap<String, f64>, String>,
    }

    impl MockFxClient {
        fn ok(pairs: &[(&str, f64)]) -> Self {
            let map = pairs.iter().map(|&(k, v)| (k.to_string(), v)).collect();
            Self {
                calls: Cell::new(0),
                response: Ok(map),
            }
        }

        fn err(msg: &str) -> Self {
            Self {
                calls: Cell::new(0),
                response: Err(msg.to_string()),
            }
        }
    }

    impl FxClient for MockFxClient {
        fn fetch_rates(&self, _base: &str) -> Result<HashMap<String, f64>> {
            self.calls.set(self.calls.get() + 1);
            match &self.response {
                Ok(m) => Ok(m.clone()),
                Err(msg) => bail!("{msg}"),
            }
        }
    }

    #[test]
    fn same_currency_and_manual_rate_skip_http() {
        let mut db = Database::open_in_memory().unwrap();
        let client = MockFxClient::err("should not be called");
        let usd = Currency::from_code("USD").unwrap();
        let jpy = Currency::from_code("JPY").unwrap();

        let same = resolve_rate(&mut db, &client, usd, usd, None, 1000).unwrap();
        assert_eq!(same.rate, 1.0);
        assert_eq!(same.source, FxSource::SameCurrency);
        assert_eq!(client.calls.get(), 0);

        let manual = resolve_rate(&mut db, &client, usd, jpy, Some(152.5), 1000).unwrap();
        assert_eq!(manual.rate, 152.5);
        assert_eq!(manual.source, FxSource::ManualOverride);
        assert_eq!(client.calls.get(), 0);
    }

    #[test]
    fn live_fetch_caches_for_24h_and_falls_back_when_offline() {
        let mut db = Database::open_in_memory().unwrap();
        let live = MockFxClient::ok(&[("JPY", 150.0), ("EUR", 0.92)]);
        let usd = Currency::from_code("USD").unwrap();
        let jpy = Currency::from_code("JPY").unwrap();
        let eur = Currency::from_code("EUR").unwrap();

        // First call fetches live and caches both JPY and EUR
        let r1 = resolve_rate(&mut db, &live, usd, jpy, None, 10_000).unwrap();
        assert_eq!(r1.rate, 150.0);
        assert_eq!(r1.source, FxSource::LiveFetch);
        assert_eq!(live.calls.get(), 1);

        // Second call within 24h for EUR hits FreshCache with 0 extra HTTP calls
        let r2 = resolve_rate(&mut db, &live, usd, eur, None, 10_000 + 3600).unwrap();
        assert_eq!(r2.rate, 0.92);
        assert_eq!(r2.source, FxSource::FreshCache);
        assert_eq!(live.calls.get(), 1);

        // After 24h, offline client falls back to StaleCacheFallback
        let offline = MockFxClient::err("no internet");
        let r3 = resolve_rate(
            &mut db,
            &offline,
            usd,
            jpy,
            None,
            10_000 + FX_CACHE_TTL_SECS + 1,
        )
        .unwrap();
        assert_eq!(r3.rate, 150.0);
        assert_eq!(r3.source, FxSource::StaleCacheFallback);
        assert_eq!(offline.calls.get(), 1);
    }

    #[test]
    fn offline_with_empty_cache_fails_with_rate_hint() {
        let mut db = Database::open_in_memory().unwrap();
        let offline = MockFxClient::err("network unreachable");
        let usd = Currency::from_code("USD").unwrap();
        let jpy = Currency::from_code("JPY").unwrap();

        let err = resolve_rate(&mut db, &offline, usd, jpy, None, 1000).unwrap_err();
        assert!(format!("{err:#}").contains("--rate"));
    }
}
