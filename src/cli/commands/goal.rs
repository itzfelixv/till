use anyhow::{Result, bail};
use clap::{Args as ClapArgs, Subcommand};
use jiff::civil::Date;

use crate::cli::RunContext;
use crate::domain::date::parse_occurred_on;
use crate::domain::money::{format_minor_units, parse_minor_units};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Create a new savings goal
    Add {
        /// Unique goal name (e.g. laptop, emergency)
        name: String,

        /// Target amount in your preferred currency
        target: String,

        /// Optional target deadline (YYYY-MM-DD)
        #[arg(long = "by")]
        deadline: Option<String>,
    },
    /// Add or withdraw progress toward a goal (does not affect ledger balance)
    Fund {
        /// Goal name
        name: String,

        /// Amount to add (positive) or withdraw (negative)
        #[arg(allow_hyphen_values = true)]
        amount: String,
    },
    /// List all savings goals and progress
    Ls,
    /// Delete a savings goal
    Rm {
        /// Goal name
        name: String,
    },
}

fn render_progress_bar(saved: i64, target: i64, width: usize) -> String {
    if target <= 0 || width == 0 {
        return String::new();
    }
    let ratio = ((saved as f64) / (target as f64)).clamp(0.0, 1.0);
    let filled = (ratio * (width as f64)).round() as usize;
    let empty = width.saturating_sub(filled);
    format!(
        "{}{}",
        std::iter::repeat_n('█', filled).collect::<String>(),
        std::iter::repeat_n('░', empty).collect::<String>()
    )
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;

    match args.action {
        Action::Add {
            name,
            target,
            deadline,
        } => {
            let target_minor = parse_minor_units(&target, base_cur)?;
            let deadline_iso = match deadline.as_deref() {
                Some(d) => Some(parse_occurred_on(Some(d), ctx.today)?),
                None => None,
            };
            ctx.db
                .create_goal(&name, target_minor, deadline_iso.as_deref(), ctx.now_epoch)?;
            let by_str = deadline_iso
                .as_deref()
                .map(|d| format!(" (by {d})"))
                .unwrap_or_default();
            writeln!(
                ctx.out,
                "Created goal '{}': target {}{by_str}",
                name.trim(),
                format_minor_units(target_minor, base_cur)
            )?;
            Ok(())
        }
        Action::Fund { name, amount } => {
            let delta = parse_minor_units(&amount, base_cur)?;
            let updated = ctx.db.fund_goal(&name, delta)?;
            let pct = (updated.saved_amount as f64) * 100.0 / (updated.target_amount as f64);
            writeln!(
                ctx.out,
                "Goal '{}': {} / {} ({:.1}%)",
                updated.name,
                format_minor_units(updated.saved_amount, base_cur),
                format_minor_units(updated.target_amount, base_cur),
                pct
            )?;
            Ok(())
        }
        Action::Ls => {
            let goals = ctx.db.list_goals()?;
            if goals.is_empty() {
                writeln!(ctx.out, "No goals yet. Create one with: till goal add <name> <target>")?;
                return Ok(());
            }

            let name_width = goals.iter().map(|g| g.name.len()).max().unwrap_or(6).max(6);
            for g in goals {
                let pct = (g.saved_amount as f64) * 100.0 / (g.target_amount as f64);
                let bar = render_progress_bar(g.saved_amount, g.target_amount, 12);
                let remaining = (g.target_amount - g.saved_amount).max(0);

                let deadline_note = match g.deadline_on.as_deref() {
                    Some(dl) => {
                        if let Ok(dl_date) = Date::strptime("%Y-%m-%d", dl) {
                            let days_left = ctx
                                .today
                                .until(dl_date)
                                .map(|s| s.get_days() as i64)
                                .unwrap_or(0);
                            if remaining == 0 {
                                format!("  (by {dl}, complete!)")
                            } else if days_left > 0 {
                                let per_day =
                                    ((remaining as f64) / (days_left as f64)).ceil() as i64;
                                format!(
                                    "  (by {dl}, {days_left}d left, {}/day)",
                                    format_minor_units(per_day, base_cur)
                                )
                            } else {
                                format!("  (by {dl}, overdue)")
                            }
                        } else {
                            format!("  (by {dl})")
                        }
                    }
                    None => String::new(),
                };

                writeln!(
                    ctx.out,
                    "  {:<name_width$}  {bar} {:>5.1}%  {} / {}{deadline_note}",
                    g.name,
                    pct,
                    format_minor_units(g.saved_amount, base_cur),
                    format_minor_units(g.target_amount, base_cur),
                )?;
            }
            Ok(())
        }
        Action::Rm { name } => {
            if !ctx.db.delete_goal(&name)? {
                bail!("goal '{}' not found", name.trim());
            }
            writeln!(ctx.out, "Deleted goal '{}'.", name.trim())?;
            Ok(())
        }
    }
}
