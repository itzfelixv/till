use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::cli::commands::forecast::{build_projection_input, format_runway};
use crate::domain::money::format_minor_units;
use crate::domain::projection::compute_runway;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Historical lookback days for estimating daily variable burn
    #[arg(long, default_value_t = 30)]
    pub window: i64,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let input = build_projection_input(ctx, args.window)?;
    let res = compute_runway(&input, 3650)?;

    writeln!(ctx.out, "Runway: {}", format_runway(res))?;
    writeln!(
        ctx.out,
        "  Current balance:   {}",
        format_minor_units(input.current_balance, base_cur)
    )?;
    writeln!(
        ctx.out,
        "  Avg variable burn: {}/day ({}d window)",
        format_minor_units(input.avg_daily_variable_spend, base_cur),
        args.window.max(1)
    )?;
    writeln!(
        ctx.out,
        "  Active recurring:  {} rule(s)",
        input.rules.len()
    )?;
    Ok(())
}
