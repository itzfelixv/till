use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {}

pub fn exec(_args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    ctx.maybe_print_first_run_hint()?;

    let base_cur = ctx.db.base_currency()?;
    let bal = ctx.db.balance()?;
    writeln!(ctx.out, "{}", format_minor_units(bal, base_cur))?;
    Ok(())
}
