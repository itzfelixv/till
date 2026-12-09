use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::db::transactions::LastActivity;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {}

pub fn exec(_args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;

    match ctx.db.latest_activity()? {
        None => {
            writeln!(ctx.out, "Nothing to undo.")?;
        }
        Some(LastActivity::Delete) => {
            if let Some(restored) = ctx.db.undo_last_delete()? {
                writeln!(
                    ctx.out,
                    "Restored #{}: {} {} {}",
                    restored.id,
                    restored.occurred_on,
                    format_minor_units(restored.base_amount, base_cur),
                    restored.note
                )?;
            }
        }
        Some(LastActivity::Insert) => {
            if let Some(removed) = ctx.db.undo_last_insert(ctx.now_epoch)? {
                writeln!(
                    ctx.out,
                    "Undid add #{}: {} {} {}",
                    removed.id,
                    removed.occurred_on,
                    format_minor_units(removed.base_amount, base_cur),
                    removed.note
                )?;
            }
        }
    }

    Ok(())
}
