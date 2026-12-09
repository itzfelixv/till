use anyhow::{Result, bail};
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Transaction ID to delete
    pub id: i64,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let Some(tx) = ctx.db.get_transaction(args.id)? else {
        bail!("transaction #{} not found", args.id);
    };
    if tx.deleted_at.is_some() {
        bail!("transaction #{} is already deleted", args.id);
    }

    ctx.db.soft_delete_transaction(args.id, ctx.now_epoch)?;
    writeln!(
        ctx.out,
        "Deleted #{}: {} {} {} (run `till undo` to restore)",
        tx.id,
        tx.occurred_on,
        format_minor_units(tx.base_amount, base_cur),
        tx.note
    )?;
    Ok(())
}
