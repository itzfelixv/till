use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::Database;

/// An independent savings progress goal (amounts in `base_currency` minor units).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    pub id: i64,
    pub name: String,
    pub target_amount: i64,
    pub saved_amount: i64,
    pub deadline_on: Option<String>,
    pub created_at: i64,
}

fn map_goal(row: &Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get(0)?,
        name: row.get(1)?,
        target_amount: row.get(2)?,
        saved_amount: row.get(3)?,
        deadline_on: row.get(4)?,
        created_at: row.get(5)?,
    })
}

impl Database {
    /// Create a new savings goal. Fails if `target_amount <= 0` or `name` already exists.
    pub fn create_goal(
        &self,
        name: &str,
        target_amount: i64,
        deadline_on: Option<&str>,
        created_at: i64,
    ) -> Result<i64> {
        let cleaned = name.trim();
        if cleaned.is_empty() {
            bail!("goal name cannot be empty");
        }
        if target_amount <= 0 {
            bail!("goal target amount must be positive");
        }
        if self.get_goal_by_name(cleaned)?.is_some() {
            bail!("a goal named '{cleaned}' already exists");
        }

        self.conn().execute(
            "INSERT INTO goals (name, target_amount, saved_amount, deadline_on, created_at)
             VALUES (?1, ?2, 0, ?3, ?4)",
            params![cleaned, target_amount, deadline_on, created_at],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Look up a goal by name (case-insensitive).
    pub fn get_goal_by_name(&self, name: &str) -> Result<Option<Goal>> {
        let goal = self
            .conn()
            .query_row(
                "SELECT id, name, target_amount, saved_amount, deadline_on, created_at
                 FROM goals WHERE LOWER(name) = LOWER(?1)",
                params![name.trim()],
                map_goal,
            )
            .optional()?;
        Ok(goal)
    }

    /// List all savings goals ordered by deadline (soonest first), then creation order.
    pub fn list_goals(&self) -> Result<Vec<Goal>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, target_amount, saved_amount, deadline_on, created_at
             FROM goals
             ORDER BY CASE WHEN deadline_on IS NULL THEN 1 ELSE 0 END, deadline_on ASC, id ASC",
        )?;
        let rows = stmt.query_map([], map_goal)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Adjust a goal's `saved_amount` by `delta_amount` (clamping at `>= 0`).
    pub fn fund_goal(&self, name: &str, delta_amount: i64) -> Result<Goal> {
        let Some(goal) = self.get_goal_by_name(name)? else {
            bail!("goal '{}' not found", name.trim());
        };
        let new_saved = goal.saved_amount.saturating_add(delta_amount).max(0);
        self.conn().execute(
            "UPDATE goals SET saved_amount = ?1 WHERE id = ?2",
            params![new_saved, goal.id],
        )?;
        Ok(Goal {
            saved_amount: new_saved,
            ..goal
        })
    }

    /// Delete a goal by name (case-insensitive). Returns `true` if deleted.
    pub fn delete_goal(&self, name: &str) -> Result<bool> {
        let affected = self.conn().execute(
            "DELETE FROM goals WHERE LOWER(name) = LOWER(?1)",
            params![name.trim()],
        )?;
        Ok(affected > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_crud_and_clamping() {
        let db = Database::open_in_memory().unwrap();
        db.create_goal("laptop", 150_000, Some("2027-06-01"), 100)
            .unwrap();
        assert!(db.create_goal("Laptop", 100_000, None, 101).is_err());

        let g = db.fund_goal("laptop", 50_000).unwrap();
        assert_eq!(g.saved_amount, 50_000);

        // Over-withdrawing clamps cleanly to 0
        let g = db.fund_goal("LAPTOP", -999_999).unwrap();
        assert_eq!(g.saved_amount, 0);

        assert_eq!(db.list_goals().unwrap().len(), 1);
        assert!(db.delete_goal("laptop").unwrap());
        assert!(db.list_goals().unwrap().is_empty());
    }
}
