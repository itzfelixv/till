use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, Row, params, types::Value};

use crate::db::Database;

/// A persisted ledger transaction row.
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    pub id: i64,
    pub occurred_on: String,
    pub orig_amount: i64,
    pub orig_currency: String,
    pub base_amount: i64,
    pub base_currency: String,
    pub fx_rate: f64,
    pub note: String,
    pub category: Option<String>,
    pub recurring_id: Option<i64>,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
}

/// Input payload for inserting a new transaction.
#[derive(Debug, Clone)]
pub struct NewTransaction {
    pub occurred_on: String,
    pub orig_amount: i64,
    pub orig_currency: String,
    pub base_amount: i64,
    pub base_currency: String,
    pub fx_rate: f64,
    pub note: String,
    pub category: Option<String>,
    pub recurring_id: Option<i64>,
    pub created_at: i64,
}

/// Partial update for an existing active transaction.
///
/// For `category`, `None` leaves it unchanged, `Some(None)` clears it, and `Some(Some(c))` sets it.
#[derive(Debug, Default, Clone)]
pub struct TransactionUpdate {
    pub occurred_on: Option<String>,
    pub orig_amount: Option<i64>,
    pub orig_currency: Option<String>,
    pub base_amount: Option<i64>,
    pub base_currency: Option<String>,
    pub fx_rate: Option<f64>,
    pub note: Option<String>,
    pub category: Option<Option<String>>,
}

/// Indicates whether the most recent ledger mutation was an insert or a soft-delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastActivity {
    Insert,
    Delete,
}

/// Filter criteria for listing active transactions.
#[derive(Debug, Default, Clone)]
pub struct TransactionFilter {
    pub category: Option<String>,
    pub search: Option<String>,
    pub limit: Option<usize>,
}

pub(crate) fn map_transaction(row: &Row<'_>) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: row.get(0)?,
        occurred_on: row.get(1)?,
        orig_amount: row.get(2)?,
        orig_currency: row.get(3)?,
        base_amount: row.get(4)?,
        base_currency: row.get(5)?,
        fx_rate: row.get(6)?,
        note: row.get(7)?,
        category: row.get(8)?,
        recurring_id: row.get(9)?,
        created_at: row.get(10)?,
        deleted_at: row.get(11)?,
    })
}

pub(crate) const SELECT_TX_COLS: &str = "id, occurred_on, orig_amount, orig_currency, base_amount,
    base_currency, fx_rate, note, category, recurring_id, created_at, deleted_at";

impl Database {
    /// Ensure adding `new_base` (optionally replacing `replaced_base`) keeps both positive
    /// and negative active totals within `i64::MAX` so SQLite `SUM()` can never overflow.
    fn check_ledger_bounds(
        &self,
        new_orig: i64,
        new_base: i64,
        replaced_base: Option<i64>,
    ) -> Result<()> {
        if new_orig == i64::MIN || new_base == i64::MIN {
            bail!("amount out of range (exceeds minimum supported value)");
        }

        let (pos_sum, neg_mag_sum): (i64, i64) = self.conn().query_row(
            "SELECT COALESCE(SUM(CASE WHEN base_amount > 0 THEN base_amount ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN base_amount < 0 THEN -base_amount ELSE 0 END), 0)
             FROM active_transactions",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        let mut next_pos: i128 = pos_sum as i128;
        let mut next_neg: i128 = neg_mag_sum as i128;

        if let Some(old) = replaced_base {
            if old > 0 {
                next_pos -= old as i128;
            } else if old < 0 {
                next_neg -= -(old as i128);
            }
        }

        if new_base > 0 {
            next_pos += new_base as i128;
        } else if new_base < 0 {
            next_neg += -(new_base as i128);
        }

        let max_i64 = i64::MAX as i128;
        if next_pos > max_i64 || next_neg > max_i64 {
            bail!("transaction would overflow ledger total (exceeds maximum 64-bit balance)");
        }

        Ok(())
    }

    /// Insert a new transaction and return its assigned row ID.
    pub fn insert_transaction(&self, tx: &NewTransaction) -> Result<i64> {
        self.check_ledger_bounds(tx.orig_amount, tx.base_amount, None)?;
        self.conn().execute(
            "INSERT INTO transactions (
                occurred_on, orig_amount, orig_currency, base_amount, base_currency,
                fx_rate, note, category, recurring_id, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                tx.occurred_on,
                tx.orig_amount,
                tx.orig_currency,
                tx.base_amount,
                tx.base_currency,
                tx.fx_rate,
                tx.note,
                tx.category,
                tx.recurring_id,
                tx.created_at,
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Fetch a single transaction by ID (including soft-deleted rows).
    pub fn get_transaction(&self, id: i64) -> Result<Option<Transaction>> {
        let sql = format!("SELECT {SELECT_TX_COLS} FROM transactions WHERE id = ?1");
        let tx = self
            .conn()
            .query_row(&sql, params![id], map_transaction)
            .optional()?;
        Ok(tx)
    }

    /// List active (non-deleted) transactions matching `filter`, newest first.
    pub fn list_transactions(&self, filter: &TransactionFilter) -> Result<Vec<Transaction>> {
        let mut sql = format!("SELECT {SELECT_TX_COLS} FROM active_transactions WHERE 1 = 1");
        let mut bind_values: Vec<Value> = Vec::new();

        if let Some(ref cat) = filter.category {
            sql.push_str(" AND LOWER(category) = LOWER(?)");
            bind_values.push(Value::Text(cat.clone()));
        }

        if let Some(ref query) = filter.search {
            sql.push_str(" AND (LOWER(note) LIKE LOWER(?) OR LOWER(COALESCE(category, '')) LIKE LOWER(?))");
            let pattern = format!("%{query}%");
            bind_values.push(Value::Text(pattern.clone()));
            bind_values.push(Value::Text(pattern));
        }

        sql.push_str(" ORDER BY occurred_on DESC, id DESC");

        if let Some(limit) = filter.limit {
            sql.push_str(" LIMIT ?");
            bind_values.push(Value::Integer(limit as i64));
        }

        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_values), map_transaction)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Compute the current ledger balance in `base_currency` minor units.
    pub fn balance(&self) -> Result<i64> {
        let total: i64 = self.conn().query_row(
            "SELECT COALESCE(SUM(base_amount), 0) FROM active_transactions",
            [],
            |row| row.get(0),
        )?;
        Ok(total)
    }

    /// Update fields on an active transaction. Returns `true` if a row was updated.
    pub fn update_transaction(&self, id: i64, patch: &TransactionUpdate) -> Result<bool> {
        let Some(existing) = self.get_transaction(id)? else {
            return Ok(false);
        };
        if existing.deleted_at.is_some() {
            return Ok(false);
        }

        let occurred_on = patch.occurred_on.as_deref().unwrap_or(&existing.occurred_on);
        let orig_amount = patch.orig_amount.unwrap_or(existing.orig_amount);
        let orig_currency = patch
            .orig_currency
            .as_deref()
            .unwrap_or(&existing.orig_currency);
        let base_amount = patch.base_amount.unwrap_or(existing.base_amount);
        let base_currency = patch
            .base_currency
            .as_deref()
            .unwrap_or(&existing.base_currency);
        let fx_rate = patch.fx_rate.unwrap_or(existing.fx_rate);
        self.check_ledger_bounds(orig_amount, base_amount, Some(existing.base_amount))?;
        let note = patch.note.as_deref().unwrap_or(&existing.note);
        let category: Option<&str> = match &patch.category {
            Some(opt) => opt.as_deref(),
            None => existing.category.as_deref(),
        };

        let affected = self.conn().execute(
            "UPDATE transactions
             SET occurred_on = ?1, orig_amount = ?2, orig_currency = ?3,
                 base_amount = ?4, base_currency = ?5, fx_rate = ?6,
                 note = ?7, category = ?8
             WHERE id = ?9 AND deleted_at IS NULL",
            params![
                occurred_on,
                orig_amount,
                orig_currency,
                base_amount,
                base_currency,
                fx_rate,
                note,
                category,
                id,
            ],
        )?;

        Ok(affected > 0)
    }

    /// Soft-delete an active transaction by setting `deleted_at`. Returns `true` if deleted.
    pub fn soft_delete_transaction(&self, id: i64, deleted_at: i64) -> Result<bool> {
        let affected = self.conn().execute(
            "UPDATE transactions
             SET deleted_at = ?1
             WHERE id = ?2 AND deleted_at IS NULL",
            params![deleted_at, id],
        )?;
        Ok(affected > 0)
    }

    /// Restore the most recently soft-deleted transaction, returning the restored row.
    pub fn undo_last_delete(&self) -> Result<Option<Transaction>> {
        let target_id: Option<i64> = self
            .conn()
            .query_row(
                "SELECT id FROM transactions
                 WHERE deleted_at IS NOT NULL
                 ORDER BY deleted_at DESC, id DESC
                 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;

        let Some(id) = target_id else {
            return Ok(None);
        };

        if let Some(tx) = self.get_transaction(id)? {
            self.check_ledger_bounds(tx.orig_amount, tx.base_amount, None)?;
        }

        self.conn().execute(
            "UPDATE transactions SET deleted_at = NULL WHERE id = ?1",
            params![id],
        )?;

        self.get_transaction(id)
    }

    /// Soft-delete the most recently inserted active transaction, returning the deleted row.
    pub fn undo_last_insert(&self, deleted_at: i64) -> Result<Option<Transaction>> {
        let target_id: Option<i64> = self
            .conn()
            .query_row(
                "SELECT id FROM active_transactions
                 ORDER BY created_at DESC, id DESC
                 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;

        let Some(id) = target_id else {
            return Ok(None);
        };

        self.soft_delete_transaction(id, deleted_at)?;
        self.get_transaction(id)
    }

    /// Determine whether the most recent ledger activity was an insert or a soft-delete.
    pub fn latest_activity(&self) -> Result<Option<LastActivity>> {
        let last_insert: Option<i64> = self.conn().query_row(
            "SELECT MAX(created_at) FROM active_transactions",
            [],
            |row| row.get(0),
        )?;
        let last_delete: Option<i64> = self.conn().query_row(
            "SELECT MAX(deleted_at) FROM transactions WHERE deleted_at IS NOT NULL",
            [],
            |row| row.get(0),
        )?;

        Ok(match (last_insert, last_delete) {
            (None, None) => None,
            (Some(_), None) => Some(LastActivity::Insert),
            (None, Some(_)) => Some(LastActivity::Delete),
            (Some(ins), Some(del)) => {
                if del >= ins {
                    Some(LastActivity::Delete)
                } else {
                    Some(LastActivity::Insert)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tx(amount: i64, note: &str, category: Option<&str>, date: &str, ts: i64) -> NewTransaction {
        NewTransaction {
            occurred_on: date.to_string(),
            orig_amount: amount,
            orig_currency: "USD".to_string(),
            base_amount: amount,
            base_currency: "USD".to_string(),
            fx_rate: 1.0,
            note: note.to_string(),
            category: category.map(str::to_string),
            recurring_id: None,
            created_at: ts,
        }
    }

    #[test]
    fn crud_balance_and_filters() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.balance().unwrap(), 0);

        let id1 = db
            .insert_transaction(&sample_tx(100_000, "paycheck", Some("income"), "2026-12-01", 100))
            .unwrap();
        let id2 = db
            .insert_transaction(&sample_tx(-550, "iced latte", Some("coffee"), "2026-12-02", 200))
            .unwrap();
        let _id3 = db
            .insert_transaction(&sample_tx(-19999, "claude subscription", Some("software"), "2026-12-03", 300))
            .unwrap();

        assert_eq!(db.balance().unwrap(), 100_000 - 550 - 19999);

        // List all (newest occurred_on first)
        let all = db.list_transactions(&TransactionFilter::default()).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].note, "claude subscription");
        assert_eq!(all[2].id, id1);

        // Filter by category (case-insensitive)
        let coffee = db
            .list_transactions(&TransactionFilter {
                category: Some("COFFEE".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(coffee.len(), 1);
        assert_eq!(coffee[0].id, id2);

        // Filter by search substring + limit
        let search = db
            .list_transactions(&TransactionFilter {
                search: Some("claude".into()),
                limit: Some(5),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].note, "claude subscription");

        // Update transaction note & clear category
        let updated = db
            .update_transaction(
                id2,
                &TransactionUpdate {
                    note: Some("oat latte".into()),
                    category: Some(None),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(updated);
        let fetched = db.get_transaction(id2).unwrap().unwrap();
        assert_eq!(fetched.note, "oat latte");
        assert_eq!(fetched.category, None);
    }

    #[test]
    fn soft_delete_and_undo_primitives() {
        let db = Database::open_in_memory().unwrap();
        let id1 = db
            .insert_transaction(&sample_tx(5000, "deposit", None, "2026-12-01", 100))
            .unwrap();
        let id2 = db
            .insert_transaction(&sample_tx(-1200, "lunch", Some("food"), "2026-12-02", 200))
            .unwrap();

        assert_eq!(db.balance().unwrap(), 3800);

        // Soft-delete lunch
        assert!(db.soft_delete_transaction(id2, 300).unwrap());
        assert_eq!(db.balance().unwrap(), 5000);
        // Deleting again returns false
        assert!(!db.soft_delete_transaction(id2, 301).unwrap());
        // Updating a soft-deleted row returns false
        assert!(
            !db.update_transaction(
                id2,
                &TransactionUpdate {
                    note: Some("nope".into()),
                    ..Default::default()
                }
            )
            .unwrap()
        );

        // Undo last delete restores lunch
        let restored = db.undo_last_delete().unwrap().unwrap();
        assert_eq!(restored.id, id2);
        assert_eq!(restored.deleted_at, None);
        assert_eq!(db.balance().unwrap(), 3800);

        // Undo last insert soft-deletes id2 (most recent created_at)
        let undone = db.undo_last_insert(400).unwrap().unwrap();
        assert_eq!(undone.id, id2);
        assert_eq!(undone.deleted_at, Some(400));
        assert_eq!(db.balance().unwrap(), 5000);

        // Remaining active tx is id1
        let active = db.list_transactions(&TransactionFilter::default()).unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, id1);
    }

    #[test]
    fn rejects_transactions_that_would_overflow_i64_balance() {
        let db = Database::open_in_memory().unwrap();

        // Inserting i64::MAX ($92,233,720,368,547,758.07) succeeds
        let id1 = db
            .insert_transaction(&sample_tx(i64::MAX, "tx", None, "2026-12-09", 100))
            .unwrap();
        assert_eq!(db.balance().unwrap(), i64::MAX);

        // Adding +0.01 must fail cleanly instead of corrupting `bal`
        let err = db
            .insert_transaction(&sample_tx(1, "tx 2", None, "2026-12-09", 101))
            .unwrap_err();
        assert!(err.to_string().contains("overflow"));
        assert_eq!(db.balance().unwrap(), i64::MAX);

        // i64::MIN is rejected so `-base_amount` never overflows SQLite
        assert!(
            db.insert_transaction(&sample_tx(i64::MIN, "min", None, "2026-12-09", 102))
                .is_err()
        );

        // Soft-delete id1, add +1, then undo_last_delete must be rejected because restoring id1 would overflow
        db.soft_delete_transaction(id1, 200).unwrap();
        db.insert_transaction(&sample_tx(1, "small", None, "2026-12-09", 201))
            .unwrap();
        assert!(db.undo_last_delete().is_err());
        assert_eq!(db.balance().unwrap(), 1);
    }
}
