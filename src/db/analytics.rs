use anyhow::Result;
use rusqlite::params;

use crate::db::Database;
use crate::db::transactions::{SELECT_TX_COLS, Transaction, map_transaction};

/// Aggregated spending for a single category (positive minor units).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategorySpend {
    pub category: String,
    pub total_spent: i64,
    pub tx_count: usize,
}

/// High-level income / spending / net summary for a date range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PeriodSummary {
    pub total_income: i64,
    pub total_spent: i64,
    pub net: i64,
    pub tx_count: usize,
}

/// Aggregated totals for a single calendar day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyTotal {
    pub date: String,
    pub income: i64,
    pub spent: i64,
    pub net: i64,
}

impl Database {
    /// Aggregate expenses (`base_amount < 0`) by category in `[start, end]`, highest spend first.
    pub fn spending_by_category(&self, start: &str, end: &str) -> Result<Vec<CategorySpend>> {
        let mut stmt = self.conn().prepare(
            "SELECT COALESCE(category, 'uncategorized') AS cat,
                    SUM(-base_amount) AS spent,
                    COUNT(*) AS cnt
             FROM active_transactions
             WHERE occurred_on >= ?1 AND occurred_on <= ?2
               AND base_amount < 0
             GROUP BY cat
             ORDER BY spent DESC, cat ASC",
        )?;

        let rows = stmt.query_map(params![start, end], |row| {
            Ok(CategorySpend {
                category: row.get(0)?,
                total_spent: row.get(1)?,
                tx_count: row.get::<_, i64>(2)? as usize,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Compute total income, total spending (positive magnitude), net change, and tx count in `[start, end]`.
    pub fn period_summary(&self, start: &str, end: &str) -> Result<PeriodSummary> {
        let summary = self.conn().query_row(
            "SELECT COALESCE(SUM(CASE WHEN base_amount > 0 THEN base_amount ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN base_amount < 0 THEN -base_amount ELSE 0 END), 0),
                    COALESCE(SUM(base_amount), 0),
                    COUNT(*)
             FROM active_transactions
             WHERE occurred_on >= ?1 AND occurred_on <= ?2",
            params![start, end],
            |row| {
                Ok(PeriodSummary {
                    total_income: row.get(0)?,
                    total_spent: row.get(1)?,
                    net: row.get(2)?,
                    tx_count: row.get::<_, i64>(3)? as usize,
                })
            },
        )?;
        Ok(summary)
    }

    /// Compute per-day income, spending (positive magnitude), and net totals in `[start, end]`.
    pub fn daily_totals(&self, start: &str, end: &str) -> Result<Vec<DailyTotal>> {
        let mut stmt = self.conn().prepare(
            "SELECT occurred_on,
                    COALESCE(SUM(CASE WHEN base_amount > 0 THEN base_amount ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN base_amount < 0 THEN -base_amount ELSE 0 END), 0),
                    COALESCE(SUM(base_amount), 0)
             FROM active_transactions
             WHERE occurred_on >= ?1 AND occurred_on <= ?2
             GROUP BY occurred_on
             ORDER BY occurred_on ASC",
        )?;

        let rows = stmt.query_map(params![start, end], |row| {
            Ok(DailyTotal {
                date: row.get(0)?,
                income: row.get(1)?,
                spent: row.get(2)?,
                net: row.get(3)?,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Sum of all active transactions strictly before `start_date` (opening balance for `--balance`).
    pub fn balance_before(&self, start_date: &str) -> Result<i64> {
        let bal: i64 = self.conn().query_row(
            "SELECT COALESCE(SUM(base_amount), 0)
             FROM active_transactions
             WHERE occurred_on < ?1",
            params![start_date],
            |row| row.get(0),
        )?;
        Ok(bal)
    }

    /// Top `limit` largest individual expenses (`base_amount < 0`) in `[start, end]`.
    pub fn largest_expenses(
        &self,
        start: &str,
        end: &str,
        limit: usize,
    ) -> Result<Vec<Transaction>> {
        let sql = format!(
            "SELECT {SELECT_TX_COLS}
             FROM active_transactions
             WHERE occurred_on >= ?1 AND occurred_on <= ?2
               AND base_amount < 0
             ORDER BY base_amount ASC, occurred_on DESC, id DESC
             LIMIT ?3"
        );
        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map(params![start, end, limit as i64], map_transaction)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Total non-recurring expenses (`base_amount < 0 AND recurring_id IS NULL`) in `[start, end]`,
    /// returned as positive minor units so projection burn rates never double-count recurring bills.
    pub fn variable_spending_total(&self, start: &str, end: &str) -> Result<i64> {
        let total: i64 = self.conn().query_row(
            "SELECT COALESCE(SUM(-base_amount), 0)
             FROM active_transactions
             WHERE occurred_on >= ?1 AND occurred_on <= ?2
               AND base_amount < 0
               AND recurring_id IS NULL",
            params![start, end],
            |row| row.get(0),
        )?;
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::transactions::NewTransaction;

    fn tx(amount: i64, note: &str, category: Option<&str>, date: &str, ts: i64) -> NewTransaction {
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
    fn analytics_queries_aggregate_correctly_and_ignore_deleted() {
        let db = Database::open_in_memory().unwrap();

        // Prior period transaction
        db.insert_transaction(&tx(100_000, "opening", Some("income"), "2026-11-15", 10))
            .unwrap();
        // Current period transactions
        db.insert_transaction(&tx(-20_000, "claude", Some("software"), "2026-12-01", 20))
            .unwrap();
        db.insert_transaction(&tx(-5_000, "dinner", Some("food"), "2026-12-01", 30))
            .unwrap();
        db.insert_transaction(&tx(-3_000, "lunch", Some("food"), "2026-12-03", 40))
            .unwrap();
        db.insert_transaction(&tx(-1_500, "mystery", None, "2026-12-03", 50))
            .unwrap();
        db.insert_transaction(&tx(50_000, "freelance", Some("income"), "2026-12-05", 60))
            .unwrap();
        // Soft-deleted expense must be excluded
        let del_id = db
            .insert_transaction(&tx(-99_999, "deleted", Some("food"), "2026-12-04", 70))
            .unwrap();
        db.soft_delete_transaction(del_id, 80).unwrap();

        assert_eq!(db.balance_before("2026-12-01").unwrap(), 100_000);

        let cats = db
            .spending_by_category("2026-12-01", "2026-12-09")
            .unwrap();
        assert_eq!(cats.len(), 3);
        assert_eq!(cats[0].category, "software");
        assert_eq!(cats[0].total_spent, 20_000);
        assert_eq!(cats[1].category, "food");
        assert_eq!(cats[1].total_spent, 8_000);
        assert_eq!(cats[1].tx_count, 2);
        assert_eq!(cats[2].category, "uncategorized");
        assert_eq!(cats[2].total_spent, 1_500);

        let summary = db.period_summary("2026-12-01", "2026-12-09").unwrap();
        assert_eq!(summary.total_income, 50_000);
        assert_eq!(summary.total_spent, 29_500);
        assert_eq!(summary.net, 20_500);
        assert_eq!(summary.tx_count, 5);

        let daily = db.daily_totals("2026-12-01", "2026-12-09").unwrap();
        assert_eq!(daily.len(), 3);
        assert_eq!(daily[0].date, "2026-12-01");
        assert_eq!(daily[0].spent, 25_000);
        assert_eq!(daily[1].date, "2026-12-03");
        assert_eq!(daily[1].spent, 4_500);

        let largest = db
            .largest_expenses("2026-12-01", "2026-12-09", 2)
            .unwrap();
        assert_eq!(largest.len(), 2);
        assert_eq!(largest[0].note, "claude");
        assert_eq!(largest[1].note, "dinner");
    }
}
