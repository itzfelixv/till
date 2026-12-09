use anyhow::{Context, Result, bail};
use jiff::civil::Date;
use rusqlite::{Row, params};

use crate::db::Database;
use crate::domain::currency::Currency;
use crate::domain::money::convert_minor_units;
use crate::domain::recurrence::{Cadence, due_occurrences};
use crate::fx::{FxClient, resolve_rate};

/// A persisted recurring rule row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringRule {
    pub id: i64,
    pub amount: i64,
    pub currency: String,
    pub note: String,
    pub category: Option<String>,
    pub cadence: String,
    pub next_due_on: String,
    pub active: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewRecurringRule {
    pub amount: i64,
    pub currency: String,
    pub note: String,
    pub category: Option<String>,
    pub cadence: String,
    pub next_due_on: String,
    pub created_at: i64,
}

fn map_rule(row: &Row<'_>) -> rusqlite::Result<RecurringRule> {
    Ok(RecurringRule {
        id: row.get(0)?,
        amount: row.get(1)?,
        currency: row.get(2)?,
        note: row.get(3)?,
        category: row.get(4)?,
        cadence: row.get(5)?,
        next_due_on: row.get(6)?,
        active: row.get::<_, i64>(7)? != 0,
        created_at: row.get(8)?,
    })
}

impl Database {
    /// Insert a new active recurring rule and return its ID.
    pub fn insert_recurring(&self, rule: &NewRecurringRule) -> Result<i64> {
        if rule.amount == i64::MIN {
            bail!("amount out of range (exceeds minimum supported value)");
        }
        self.conn().execute(
            "INSERT INTO recurring (amount, currency, note, category, cadence, next_due_on, active, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
            params![
                rule.amount,
                rule.currency,
                rule.note,
                rule.category,
                rule.cadence,
                rule.next_due_on,
                rule.created_at,
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// List recurring rules (active only by default, or all when `include_inactive` is `true`).
    pub fn list_recurring(&self, include_inactive: bool) -> Result<Vec<RecurringRule>> {
        let sql = if include_inactive {
            "SELECT id, amount, currency, note, category, cadence, next_due_on, active, created_at
             FROM recurring ORDER BY active DESC, next_due_on ASC, id ASC"
        } else {
            "SELECT id, amount, currency, note, category, cadence, next_due_on, active, created_at
             FROM recurring WHERE active = 1 ORDER BY next_due_on ASC, id ASC"
        };

        let mut stmt = self.conn().prepare(sql)?;
        let rows = stmt.query_map([], map_rule)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Pause (`active = false`) or resume (`active = true`) a recurring rule.
    pub fn set_recurring_active(&self, id: i64, active: bool) -> Result<bool> {
        let affected = self.conn().execute(
            "UPDATE recurring SET active = ?1 WHERE id = ?2",
            params![if active { 1_i64 } else { 0_i64 }, id],
        )?;
        Ok(affected > 0)
    }

    /// Permanently delete a recurring rule (already-posted transactions remain intact via ON DELETE SET NULL).
    pub fn delete_recurring(&self, id: i64) -> Result<bool> {
        let affected = self
            .conn()
            .execute("DELETE FROM recurring WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    /// Lazily materialize all due active recurring rules (`next_due_on <= today`) into `transactions`
    /// and advance `next_due_on` atomically. Returns the number of inserted transactions.
    pub fn materialize_due_recurring(
        &mut self,
        today: Date,
        now_epoch: i64,
        fx_client: &dyn FxClient,
    ) -> Result<usize> {
        let today_iso = today.to_string();
        let due_rules: Vec<RecurringRule> = {
            let mut stmt = self.conn().prepare(
                "SELECT id, amount, currency, note, category, cadence, next_due_on, active, created_at
                 FROM recurring
                 WHERE active = 1 AND next_due_on <= ?1
                 ORDER BY next_due_on ASC, id ASC",
            )?;
            let rows = stmt.query_map(params![today_iso], map_rule)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };

        if due_rules.is_empty() {
            return Ok(0);
        }

        let base_cur = self.base_currency()?;

        // Pre-resolve FX rates and compute due dates before opening the write transaction.
        let mut plan: Vec<(RecurringRule, Vec<Date>, Date, i64, f64)> = Vec::new();
        for rule in due_rules {
            let cadence = Cadence::parse(&rule.cadence)?;
            let next_due = Date::strptime("%Y-%m-%d", &rule.next_due_on)
                .with_context(|| format!("invalid next_due_on '{}' on rule #{}", rule.next_due_on, rule.id))?;
            let (dates, new_next_due) = due_occurrences(next_due, &cadence, today)?;
            if dates.is_empty() {
                continue;
            }

            let rule_cur = Currency::from_code(&rule.currency)?;
            let fx = resolve_rate(self, fx_client, rule_cur, base_cur, None, now_epoch)?;
            let base_amount = convert_minor_units(rule.amount, rule_cur, base_cur, fx.rate)?;
            plan.push((rule, dates, new_next_due, base_amount, fx.rate));
        }

        if plan.is_empty() {
            return Ok(0);
        }

        // Verify all planned occurrences stay within i64 active ledger bounds before writing.
        let (pos_sum, neg_mag_sum): (i64, i64) = self.conn().query_row(
            "SELECT COALESCE(SUM(CASE WHEN base_amount > 0 THEN base_amount ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN base_amount < 0 THEN -base_amount ELSE 0 END), 0)
             FROM active_transactions",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut next_pos: i128 = pos_sum as i128;
        let mut next_neg: i128 = neg_mag_sum as i128;
        let max_i64 = i64::MAX as i128;

        for (rule, dates, _, base_amount, _) in &plan {
            if rule.amount == i64::MIN || *base_amount == i64::MIN {
                bail!("recurring rule #{} amount exceeds minimum supported value", rule.id);
            }
            let count = dates.len() as i128;
            if *base_amount > 0 {
                next_pos += (*base_amount as i128) * count;
            } else if *base_amount < 0 {
                next_neg += (-(*base_amount as i128)) * count;
            }
            if next_pos > max_i64 || next_neg > max_i64 {
                bail!(
                    "recurring rule #{} would overflow ledger total (exceeds maximum 64-bit balance)",
                    rule.id
                );
            }
        }

        let tx = self.conn_mut().transaction()?;
        let mut inserted_count = 0usize;

        {
            let mut insert_stmt = tx.prepare(
                "INSERT INTO transactions (
                    occurred_on, orig_amount, orig_currency, base_amount, base_currency,
                    fx_rate, note, category, recurring_id, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            let mut advance_stmt =
                tx.prepare("UPDATE recurring SET next_due_on = ?1 WHERE id = ?2")?;

            for (rule, dates, new_next_due, base_amount, fx_rate) in plan {
                for due_date in dates {
                    insert_stmt.execute(params![
                        due_date.to_string(),
                        rule.amount,
                        rule.currency,
                        base_amount,
                        base_cur.code,
                        fx_rate,
                        rule.note,
                        rule.category,
                        rule.id,
                        now_epoch,
                    ])?;
                    inserted_count += 1;
                }
                advance_stmt.execute(params![new_next_due.to_string(), rule.id])?;
            }
        }

        tx.commit()?;
        Ok(inserted_count)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::db::transactions::TransactionFilter;

    struct NoopFx;
    impl FxClient for NoopFx {
        fn fetch_rates(&self, _base: &str) -> Result<HashMap<String, f64>> {
            anyhow::bail!("unexpected fx call")
        }
    }

    #[test]
    fn lazy_catchup_posts_missed_months_once_and_advances() {
        let mut db = Database::open_in_memory().unwrap();
        let id = db
            .insert_recurring(&NewRecurringRule {
                amount: -19999,
                currency: "USD".into(),
                note: "claude sub".into(),
                category: Some("software".into()),
                cadence: "monthly".into(),
                next_due_on: "2026-10-01".into(),
                created_at: 100,
            })
            .unwrap();

        let today = Date::new(2026, 12, 9).unwrap();
        let posted = db.materialize_due_recurring(today, 200, &NoopFx).unwrap();
        assert_eq!(posted, 3);
        assert_eq!(db.balance().unwrap(), -19999 * 3);

        // Running again on the same day must be a no-op (0 duplicates)
        let posted_again = db.materialize_due_recurring(today, 201, &NoopFx).unwrap();
        assert_eq!(posted_again, 0);

        let rules = db.list_recurring(false).unwrap();
        assert_eq!(rules[0].id, id);
        assert_eq!(rules[0].next_due_on, "2027-01-01");

        // All 3 transactions link back to recurring_id
        let txs = db.list_transactions(&TransactionFilter::default()).unwrap();
        assert_eq!(txs.len(), 3);
        assert!(txs.iter().all(|t| t.recurring_id == Some(id)));
    }
}
