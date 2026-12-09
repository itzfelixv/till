pub mod commands;

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use clap::{Parser, Subcommand};
use jiff::Zoned;
use jiff::civil::Date;

use crate::db::{Database, resolve_db_path};
use crate::fx::{FrankfurterClient, FxClient};

#[derive(Debug, Parser)]
#[command(name = "till", version, about)]
pub struct Cli {
    /// Override the SQLite database file path (or set TILL_DB)
    #[arg(long, global = true, value_name = "PATH")]
    pub db: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add an expense or income transaction
    Add(commands::add::Args),
    /// Show current balance
    Bal(commands::bal::Args),
    /// Set preferred currency and convert existing ledger
    Sc(commands::sc::Args),
    /// List recent transactions
    Ls(commands::ls::Args),
    /// Search transactions by note or category
    Grep(commands::grep::Args),
    /// Edit an existing transaction
    Edit(commands::edit::Args),
    /// Delete a transaction (reversible with `till undo`)
    Rm(commands::rm::Args),
    /// Undo the most recent delete or add
    Undo(commands::undo::Args),
    /// Show top spending categories for a period
    Top(commands::top::Args),
    /// Compare spending and income against the previous period
    Diff(commands::diff::Args),
    /// Render a daily spending or running balance sparkline
    Spark(commands::spark::Args),
    /// Explain what drove your spending and balance change
    Why(commands::why::Args),
    /// Manage recurring transactions (auto-posted when due)
    Every(commands::every::Args),
    /// Manage independent savings goals
    Goal(commands::goal::Args),
    /// Check if you can afford a purchase given upcoming bills and runway
    Afford(commands::afford::Args),
    /// Estimate how many days your current balance will last
    Runway(commands::runway::Args),
    /// Forecast future balance with upcoming recurring bills and burn rate
    Forecast(commands::forecast::Args),
}

/// Shared execution context passed to every command handler.
pub struct RunContext<'a> {
    pub db: &'a mut Database,
    pub fx_client: &'a dyn FxClient,
    pub today: Date,
    pub now_epoch: i64,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

impl RunContext<'_> {
    /// Print the one-time first-run USD default hint on stderr if needed.
    pub fn maybe_print_first_run_hint(&mut self) -> Result<()> {
        if self.db.first_run_hint_needed()? {
            writeln!(
                self.err,
                "Note: Default currency is USD. Change anytime with: till sc <currency>"
            )?;
            self.db.mark_first_run_hint_shown()?;
        }
        Ok(())
    }
}

pub fn run(cli: Cli) -> Result<()> {
    let fx_client = FrankfurterClient::new();
    let today = Zoned::now().date();
    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();

    run_with(cli, &fx_client, today, now_epoch, &mut stdout, &mut stderr)
}

pub fn run_with(
    cli: Cli,
    fx_client: &dyn FxClient,
    today: Date,
    now_epoch: i64,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<()> {
    let db_path = resolve_db_path(cli.db.as_deref())?;
    let mut db = Database::open(&db_path)?;

    match db.materialize_due_recurring(today, now_epoch, fx_client) {
        Ok(posted) if posted > 0 => {
            let label = if posted == 1 {
                "transaction"
            } else {
                "transactions"
            };
            writeln!(err, "Applied {posted} due recurring {label}.")?;
        }
        Ok(_) => {}
        Err(e) => {
            writeln!(
                err,
                "Warning: skipped due recurring rules: {e}. Run `till every ls` to inspect, pause, or remove them."
            )?;
        }
    }

    let mut ctx = RunContext {
        db: &mut db,
        fx_client,
        today,
        now_epoch,
        out,
        err,
    };

    match cli.command {
        Command::Add(args) => commands::add::exec(args, &mut ctx),
        Command::Bal(args) => commands::bal::exec(args, &mut ctx),
        Command::Sc(args) => commands::sc::exec(args, &mut ctx),
        Command::Ls(args) => commands::ls::exec(args, &mut ctx),
        Command::Grep(args) => commands::grep::exec(args, &mut ctx),
        Command::Edit(args) => commands::edit::exec(args, &mut ctx),
        Command::Rm(args) => commands::rm::exec(args, &mut ctx),
        Command::Undo(args) => commands::undo::exec(args, &mut ctx),
        Command::Top(args) => commands::top::exec(args, &mut ctx),
        Command::Diff(args) => commands::diff::exec(args, &mut ctx),
        Command::Spark(args) => commands::spark::exec(args, &mut ctx),
        Command::Why(args) => commands::why::exec(args, &mut ctx),
        Command::Every(args) => commands::every::exec(args, &mut ctx),
        Command::Goal(args) => commands::goal::exec(args, &mut ctx),
        Command::Afford(args) => commands::afford::exec(args, &mut ctx),
        Command::Runway(args) => commands::runway::exec(args, &mut ctx),
        Command::Forecast(args) => commands::forecast::exec(args, &mut ctx),
    }
}
