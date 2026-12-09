use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::domain::currency::Currency;
use crate::fx::{FxSource, resolve_rate};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Preferred ISO-4217 currency code (e.g. usd, jpy, eur)
    pub currency: String,

    /// Manual exchange rate (1 current base currency = RATE new currency)
    #[arg(long)]
    pub rate: Option<f64>,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let old_cur = ctx.db.base_currency()?;
    let new_cur = Currency::from_code(&args.currency)?;

    let rate = if old_cur.code == new_cur.code || !ctx.db.has_convertible_records()? {
        1.0
    } else {
        let fx = resolve_rate(
            ctx.db,
            ctx.fx_client,
            old_cur,
            new_cur,
            args.rate,
            ctx.now_epoch,
        )?;

        if fx.source == FxSource::StaleCacheFallback {
            writeln!(
                ctx.err,
                "Warning: offline — using cached {} -> {} rate ({:.6})",
                old_cur.code, new_cur.code, fx.rate
            )?;
        }
        fx.rate
    };

    let report = ctx.db.switch_base_currency(new_cur, rate)?;

    if report.old_currency.code == report.new_currency.code {
        writeln!(ctx.out, "Preferred currency set to {}.", new_cur.code)?;
    } else {
        writeln!(
            ctx.out,
            "Switched currency {} -> {} (updated {} transactions, {} goals).",
            report.old_currency.code,
            report.new_currency.code,
            report.updated_transactions,
            report.updated_goals
        )?;
    }

    Ok(())
}
