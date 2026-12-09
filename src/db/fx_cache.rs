use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use crate::db::Database;

/// A cached exchange rate row from `fx_cache`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CachedRate {
    pub rate: f64,
    pub fetched_at: i64,
}

impl Database {
    /// Look up a cached exchange rate for `base -> quote`.
    pub fn get_cached_fx_rate(&self, base: &str, quote: &str) -> Result<Option<CachedRate>> {
        let row = self
            .conn()
            .query_row(
                "SELECT rate, fetched_at FROM fx_cache
                 WHERE base_currency = ?1 AND quote_currency = ?2",
                params![base, quote],
                |row| {
                    Ok(CachedRate {
                        rate: row.get(0)?,
                        fetched_at: row.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Upsert a batch of quote rates for `base` inside a single SQLite transaction.
    pub fn upsert_fx_rates_batch(
        &mut self,
        base: &str,
        rates: &[(String, f64)],
        fetched_at: i64,
    ) -> Result<()> {
        let tx = self.conn_mut().transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO fx_cache (base_currency, quote_currency, rate, fetched_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(base_currency, quote_currency) DO UPDATE
                 SET rate = excluded.rate, fetched_at = excluded.fetched_at",
            )?;
            for (quote, rate) in rates {
                if rate.is_finite() && *rate > 0.0 {
                    stmt.execute(params![base, quote, rate, fetched_at])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fx_cache_roundtrip_and_upsert() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.get_cached_fx_rate("USD", "JPY").unwrap(), None);

        db.upsert_fx_rates_batch(
            "USD",
            &[("JPY".into(), 150.0), ("EUR".into(), 0.92)],
            1000,
        )
        .unwrap();

        let jpy = db.get_cached_fx_rate("USD", "JPY").unwrap().unwrap();
        assert_eq!(jpy.rate, 150.0);
        assert_eq!(jpy.fetched_at, 1000);

        // Overwrite with newer rate
        db.upsert_fx_rates_batch("USD", &[("JPY".into(), 155.5)], 2000)
            .unwrap();
        let updated = db.get_cached_fx_rate("USD", "JPY").unwrap().unwrap();
        assert_eq!(updated.rate, 155.5);
        assert_eq!(updated.fetched_at, 2000);
    }
}
