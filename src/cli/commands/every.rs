use anyhow::{Result, bail};
use clap::{Args as ClapArgs, Subcommand};
use jiff::civil::Date;

use crate::cli::RunContext;
use crate::db::recurring::NewRecurringRule;
use crate::domain::currency::Currency;
use crate::domain::date::parse_occurred_on;
use crate::domain::money::{extract_note_and_category, format_minor_units, parse_minor_units};
use crate::domain::recurrence::{Cadence, due_occurrences};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Create a recurring rule (e.g. `till every add monthly -199.99 "claude sub" #software`)
    Add {
        /// Cadence: daily, weekly, biweekly, monthly, quarterly, yearly, or <N>d/w/m/y
        cadence: String,

        /// Amount per occurrence (negative for bill/expense, positive for income)
        #[arg(allow_hyphen_values = true)]
        amount: String,

        /// Description / note (supports inline #category shorthand)
        note: Vec<String>,

        /// Explicit category
        #[arg(short = 'c', long = "cat")]
        category: Option<String>,

        /// Currency code (defaults to preferred currency)
        #[arg(long = "cur")]
        currency: Option<String>,

        /// First due date: 'today', 'yesterday', or YYYY-MM-DD (defaults to today)
        #[arg(long = "start")]
        start: Option<String>,
    },
    /// List recurring rules
    Ls {
        /// Include paused rules
        #[arg(short = 'a', long)]
        all: bool,
    },
    /// Pause a recurring rule
    Pause { id: i64 },
    /// Resume a paused recurring rule
    Resume { id: i64 },
    /// Permanently delete a recurring rule (keeps already-posted transactions)
    Rm { id: i64 },
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    match args.action {
        Action::Add {
            cadence,
            amount,
            note,
            category,
            currency,
            start,
        } => {
            ctx.maybe_print_first_run_hint()?;
            let parsed_cadence = Cadence::parse(&cadence)?;
            let base_cur = ctx.db.base_currency()?;
            let rule_cur = match currency.as_deref() {
                Some(code) => Currency::from_code(code)?,
                None => base_cur,
            };
            let minor = parse_minor_units(&amount, rule_cur)?;
            let start_date = parse_occurred_on(start.as_deref(), ctx.today)?;
            let start_parsed = Date::strptime("%Y-%m-%d", &start_date)?;
            // Pre-validate catch-up cap before persisting so a bad start date never locks the DB.
            let _ = due_occurrences(start_parsed, &parsed_cadence, ctx.today)?;

            let raw_note = note.join(" ");
            let (cleaned_note, cat) = extract_note_and_category(&raw_note, category.as_deref());

            let id = ctx.db.insert_recurring(&NewRecurringRule {
                amount: minor,
                currency: rule_cur.code.to_string(),
                note: cleaned_note.clone(),
                category: cat.clone(),
                cadence: parsed_cadence.to_canonical(),
                next_due_on: start_date.clone(),
                created_at: ctx.now_epoch,
            })?;

            // If start_date <= today, immediately materialize due occurrences so balance reflects it right away.
            // If materialization fails (e.g. ledger overflow), remove the rule so it doesn't stay broken.
            let posted = match ctx
                .db
                .materialize_due_recurring(ctx.today, ctx.now_epoch, ctx.fx_client)
            {
                Ok(n) => n,
                Err(e) => {
                    let _ = ctx.db.delete_recurring(id);
                    return Err(e);
                }
            };

            let cat_str = cat.as_deref().map(|c| format!(" [{c}]")).unwrap_or_default();
            writeln!(
                ctx.out,
                "Added recurring #{id}: {} {} ({}){cat_str} {cleaned_note}",
                parsed_cadence.to_canonical(),
                format_minor_units(minor, rule_cur),
                start_date
            )?;
            if posted > 0 {
                writeln!(ctx.out, "  (immediately posted {posted} due transaction(s))")?;
            }
            Ok(())
        }
        Action::Ls { all } => {
            let rules = ctx.db.list_recurring(all)?;
            if rules.is_empty() {
                writeln!(ctx.out, "No recurring rules.")?;
                return Ok(());
            }
            for r in rules {
                let cur = Currency::from_code(&r.currency)?;
                let status = if r.active { "" } else { " [paused]" };
                let cat = r
                    .category
                    .as_deref()
                    .map(|c| format!(" [{c}]"))
                    .unwrap_or_default();
                writeln!(
                    ctx.out,
                    "#{}  {:10}  {:>12}  next: {}{status}{cat}  {}",
                    r.id,
                    r.cadence,
                    format_minor_units(r.amount, cur),
                    r.next_due_on,
                    r.note
                )?;
            }
            Ok(())
        }
        Action::Pause { id } => {
            if !ctx.db.set_recurring_active(id, false)? {
                bail!("recurring rule #{id} not found");
            }
            writeln!(ctx.out, "Paused recurring rule #{id}.")?;
            Ok(())
        }
        Action::Resume { id } => {
            if !ctx.db.set_recurring_active(id, true)? {
                bail!("recurring rule #{id} not found");
            }
            writeln!(ctx.out, "Resumed recurring rule #{id}.")?;
            Ok(())
        }
        Action::Rm { id } => {
            if !ctx.db.delete_recurring(id)? {
                bail!("recurring rule #{id} not found");
            }
            writeln!(ctx.out, "Deleted recurring rule #{id}.")?;
            Ok(())
        }
    }
}
