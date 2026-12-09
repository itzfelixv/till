pub mod analytics;
pub mod fx_cache;
pub mod goals;
pub mod recurring;
pub mod settings;
pub mod transactions;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::BaseDirs;
use rusqlite::Connection;

const LATEST_SCHEMA_VERSION: u32 = 1;
const MIGRATION_0001: &str = include_str!("migrations/0001_init.sql");

/// Wrapper around the SQLite connection for `till`.
pub struct Database {
    conn: Connection,
}

/// Resolve the SQLite database path with precedence:
/// 1. Explicit `--db` CLI override
/// 2. `TILL_DB` environment variable (if non-empty)
/// 3. OS standard data directory (`<data_dir>/till/till.db`)
pub fn resolve_db_path(cli_override: Option<&Path>) -> Result<PathBuf> {
    let env_val = std::env::var("TILL_DB").ok();
    resolve_db_path_with_env(cli_override, env_val.as_deref())
}

fn resolve_db_path_with_env(
    cli_override: Option<&Path>,
    env_override: Option<&str>,
) -> Result<PathBuf> {
    if let Some(path) = cli_override {
        return Ok(path.to_path_buf());
    }

    if let Some(env_path) = env_override.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(env_path));
    }

    let base_dirs = BaseDirs::new()
        .ok_or_else(|| anyhow::anyhow!("could not determine OS user data directory"))?;
    Ok(base_dirs.data_dir().join("till").join("till.db"))
}

impl Database {
    /// Open (or create) the SQLite database at `path` and run pending migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).with_context(|| {
                format!(
                    "failed to create database directory '{}'",
                    parent.display()
                )
            })?;
        }

        let mut conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite database '{}'", path.display()))?;

        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;

        migrate(&mut conn)?;
        Ok(Self { conn })
    }

    /// Open an in-memory SQLite database with all migrations applied (ideal for tests).
    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()
            .context("failed to open in-memory SQLite database")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&mut conn)?;
        Ok(Self { conn })
    }

    /// Return the current SQLite `PRAGMA user_version`.
    pub fn schema_version(&self) -> Result<u32> {
        let version: u32 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        Ok(version)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let current_version: u32 =
        conn.pragma_query_value(None, "user_version", |row| row.get(0))?;

    if current_version > LATEST_SCHEMA_VERSION {
        anyhow::bail!(
            "database schema version {current_version} is newer than supported version {LATEST_SCHEMA_VERSION}"
        );
    }

    if current_version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(MIGRATION_0001)
            .context("failed to apply migration 0001_init.sql")?;
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_db_path_precedence() {
        let cli = Path::new("/custom/cli.db");
        assert_eq!(
            resolve_db_path_with_env(Some(cli), Some("/env/till.db")).unwrap(),
            PathBuf::from("/custom/cli.db")
        );

        assert_eq!(
            resolve_db_path_with_env(None, Some("/env/till.db")).unwrap(),
            PathBuf::from("/env/till.db")
        );

        // Blank env var falls back to OS data dir.
        let default_path = resolve_db_path_with_env(None, Some("   ")).unwrap();
        assert!(default_path.ends_with(Path::new("till").join("till.db")));
    }

    #[test]
    fn migration_is_idempotent_on_disk() {
        let dir = std::env::temp_dir().join(format!(
            "till_test_mig_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db_path = dir.join("nested").join("till.db");

        {
            let db = Database::open(&db_path).unwrap();
            assert_eq!(db.schema_version().unwrap(), 1);
            db.set_setting("probe", "ok").unwrap();
        }

        // Re-opening must preserve version and data without error.
        {
            let db = Database::open(&db_path).unwrap();
            assert_eq!(db.schema_version().unwrap(), 1);
            assert_eq!(db.get_setting("probe").unwrap().as_deref(), Some("ok"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
