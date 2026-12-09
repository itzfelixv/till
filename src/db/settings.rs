use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};

use crate::db::Database;
use crate::domain::currency::Currency;
use crate::domain::money::convert_minor_units;

const KEY_BASE_CURRENCY: &str = "base_currency";
const KEY_FIRST_RUN_HINT_SHOWN: &str = "first_run_hint_shown";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchCurrencyReport {
    pub old_currency: &'static Currency,
    pub new_currency: &'static Currency,
    pub updated_transactions: usize,
    pub updated_goals: usize,
}

impl Database {
    /// Fetch a raw setting value by key.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let val = self
            .conn()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    /// Upsert a raw setting key/value.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Return the configured preferred currency, defaulting to `USD` if never set.
    pub fn base_currency(&self) -> Result<&'static Currency> {
        match self.get_setting(KEY_BASE_CURRENCY)? {
            Some(code) => Currency::from_code(&code),
            None => Ok(Currency::default_currency()),
        }
    }

    /// Returns `true` if the user has neither configured a currency nor seen the first-run hint yet.
    pub fn first_run_hint_needed(&self) -> Result<bool> {
        let has_currency = self.get_setting(KEY_BASE_CURRENCY)?.is_some();
        let hint_shown = self.get_setting(KEY_FIRST_RUN_HINT_SHOWN)?.is_some();
        Ok(!has_currency && !hint_shown)
    }

    /// Mark the one-time first-run currency hint as shown.
    pub fn mark_first_run_hint_shown(&self) -> Result<()> {
        self.set_setting(KEY_FIRST_RUN_HINT_SHOWN, "1")
    }

    /// Returns `true` if there are any transactions (including soft-deleted) or goals to convert.
    pub fn has_convertible_records(&self) -> Result<bool> {
        let tx_count: i64 =
            self.conn()
                .query_row("SELECT COUNT(*) FROM transactions", [], |row| row.get(0))?;
        if tx_count > 0 {
            return Ok(true);
        }
        let goal_count: i64 =
            self.conn()
                .query_row("SELECT COUNT(*) FROM goals", [], |row| row.get(0))?;
        Ok(goal_count > 0)
    }

    /// Atomically switch the ledger's preferred base currency and re-base all stored
    /// `transactions` (including soft-deleted rows so `undo` stays consistent) and `goals`.
    ///
    /// For any transaction whose `orig_currency == new_currency.code`, `orig_amount` is
    /// restored directly (`fx_rate = 1.0`) to prevent round-trip rounding drift.
    pub fn switch_base_currency(
        &mut self,
        new_currency: &'static Currency,
        rate_from_old_to_new: f64,
    ) -> Result<SwitchCurrencyReport> {
        if !rate_from_old_to_new.is_finite() || rate_from_old_to_new <= 0.0 {
            bail!(
                "exchange rate must be finite and positive, got {rate_from_old_to_new}"
            );
        }

        let old_currency = self.base_currency()?;
        let tx = self.conn_mut().transaction()?;

        if old_currency.code == new_currency.code {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![KEY_BASE_CURRENCY, new_currency.code],
            )?;
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, '1')
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![KEY_FIRST_RUN_HINT_SHOWN],
            )?;
            tx.commit()?;
            return Ok(SwitchCurrencyReport {
                old_currency,
                new_currency,
                updated_transactions: 0,
                updated_goals: 0,
            });
        }

        // 1. Re-base all transactions (including soft-deleted so undo stays in sync).
        let tx_rows: Vec<(i64, i64, String, i64, f64, bool)> = {
            let mut stmt = tx.prepare(
                "SELECT id, orig_amount, orig_currency, base_amount, fx_rate, deleted_at IS NULL
                 FROM transactions",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, f64>(4)?,
                    row.get::<_, bool>(5)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };

        {
            let mut update_stmt = tx.prepare(
                "UPDATE transactions
                 SET base_amount = ?1, base_currency = ?2, fx_rate = ?3
                 WHERE id = ?4",
            )?;

            let mut active_pos: i128 = 0;
            let mut active_neg: i128 = 0;
            let max_i64 = i64::MAX as i128;

            for &(id, orig_amount, ref orig_currency, base_amount, old_fx_rate, is_active) in
                &tx_rows
            {
                let (new_base_amount, new_fx_rate) = if orig_currency == new_currency.code {
                    (orig_amount, 1.0)
                } else {
                    let converted = convert_minor_units(
                        base_amount,
                        old_currency,
                        new_currency,
                        rate_from_old_to_new,
                    )?;
                    (converted, old_fx_rate * rate_from_old_to_new)
                };

                if new_base_amount == i64::MIN {
                    bail!("converted transaction amount overflows 64-bit integer bounds");
                }
                if is_active {
                    if new_base_amount > 0 {
                        active_pos += new_base_amount as i128;
                    } else if new_base_amount < 0 {
                        active_neg += -(new_base_amount as i128);
                    }
                    if active_pos > max_i64 || active_neg > max_i64 {
                        bail!(
                            "converting ledger to {} would overflow maximum 64-bit balance",
                            new_currency.code
                        );
                    }
                }

                update_stmt.execute(params![
                    new_base_amount,
                    new_currency.code,
                    new_fx_rate,
                    id
                ])?;
            }
        }

        // 2. Re-base all goals.
        let goal_rows: Vec<(i64, i64, i64)> = {
            let mut stmt = tx.prepare("SELECT id, target_amount, saved_amount FROM goals")?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };

        {
            let mut update_goal = tx.prepare(
                "UPDATE goals SET target_amount = ?1, saved_amount = ?2 WHERE id = ?3",
            )?;
            for &(id, target_amount, saved_amount) in &goal_rows {
                let new_target = convert_minor_units(
                    target_amount,
                    old_currency,
                    new_currency,
                    rate_from_old_to_new,
                )?;
                let new_saved = convert_minor_units(
                    saved_amount,
                    old_currency,
                    new_currency,
                    rate_from_old_to_new,
                )?;
                update_goal.execute(params![new_target, new_saved, id])?;
            }
        }

        // 3. Persist new base_currency and silence first-run hint.
        tx.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![KEY_BASE_CURRENCY, new_currency.code],
        )?;
        tx.execute(
            "INSERT INTO settings (key, value) VALUES (?1, '1')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![KEY_FIRST_RUN_HINT_SHOWN],
        )?;

        tx.commit()?;

        Ok(SwitchCurrencyReport {
            old_currency,
            new_currency,
            updated_transactions: tx_rows.len(),
            updated_goals: goal_rows.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::transactions::NewTransaction;

    #[test]
    fn default_currency_and_first_run_hint() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.base_currency().unwrap().code, "USD");
        assert!(db.first_run_hint_needed().unwrap());

        db.mark_first_run_hint_shown().unwrap();
        assert!(!db.first_run_hint_needed().unwrap());
    }

    #[test]
    fn switch_base_currency_restores_original_losslessly_and_converts_goals() {
        let mut db = Database::open_in_memory().unwrap();
        let usd = Currency::from_code("USD").unwrap();
        let jpy = Currency::from_code("JPY").unwrap();

        // 1. Original USD transaction: -$19.99 (-1999 cents)
        let id_usd = db
            .insert_transaction(&NewTransaction {
                occurred_on: "2026-12-09".into(),
                orig_amount: -1999,
                orig_currency: "USD".into(),
                base_amount: -1999,
                base_currency: "USD".into(),
                fx_rate: 1.0,
                note: "subscription".into(),
                category: Some("software".into()),
                recurring_id: None,
                created_at: 1000,
            })
            .unwrap();

        // 2. Original JPY transaction: -5,000 JPY recorded while base was USD (~-$33.33)
        let id_jpy = db
            .insert_transaction(&NewTransaction {
                occurred_on: "2026-12-09".into(),
                orig_amount: -5000,
                orig_currency: "JPY".into(),
                base_amount: -3333,
                base_currency: "USD".into(),
                fx_rate: 1.0 / 150.0,
                note: "ramen".into(),
                category: Some("food".into()),
                recurring_id: None,
                created_at: 1001,
            })
            .unwrap();

        // 3. Seed a goal: $1,000.00 target, $250.00 saved
        db.conn()
            .execute(
                "INSERT INTO goals (name, target_amount, saved_amount, created_at)
                 VALUES ('laptop', 100000, 25000, 1000)",
                [],
            )
            .unwrap();

        // Switch USD -> JPY at 150.0
        let report = db.switch_base_currency(jpy, 150.0).unwrap();
        assert_eq!(report.old_currency.code, "USD");
        assert_eq!(report.new_currency.code, "JPY");
        assert_eq!(report.updated_transactions, 2);
        assert_eq!(report.updated_goals, 1);
        assert_eq!(db.base_currency().unwrap().code, "JPY");
        assert!(!db.first_run_hint_needed().unwrap());

        let tx_usd = db.get_transaction(id_usd).unwrap().unwrap();
        assert_eq!(tx_usd.base_currency, "JPY");
        assert_eq!(tx_usd.base_amount, -2999); // -19.99 * 150 = -2998.5 -> -2999

        let tx_jpy = db.get_transaction(id_jpy).unwrap().unwrap();
        assert_eq!(tx_jpy.base_currency, "JPY");
        // Exact lossless restore of orig_amount (-5000), not -33.33 * 150 = -4999.5
        assert_eq!(tx_jpy.base_amount, -5000);
        assert_eq!(tx_jpy.fx_rate, 1.0);

        let (target, saved): (i64, i64) = db
            .conn()
            .query_row(
                "SELECT target_amount, saved_amount FROM goals WHERE name = 'laptop'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(target, 150_000);
        assert_eq!(saved, 37_500);

        // Switch back JPY -> USD at 1/150: original USD tx must restore exact -1999!
        db.switch_base_currency(usd, 1.0 / 150.0).unwrap();
        let tx_usd_back = db.get_transaction(id_usd).unwrap().unwrap();
        assert_eq!(tx_usd_back.base_amount, -1999);
        assert_eq!(tx_usd_back.fx_rate, 1.0);
    }
}
