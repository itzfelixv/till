use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::cli::commands::forecast::{build_projection_input, format_runway};
use crate::domain::currency::Currency;
use crate::domain::money::{convert_minor_units, format_minor_units, parse_minor_units};
use crate::domain::projection::{AffordVerdict, evaluate_afford};
use crate::fx::resolve_rate;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Purchase amount to check (positive or negative, e.g. 300 or -300)
    #[arg(allow_hyphen_values = true)]
    pub amount: String,

    /// Currency code for the purchase (defaults to preferred currency)
    #[arg(long = "cur")]
    pub currency: Option<String>,

    /// Manual exchange rate (1 purchase currency = RATE base currency)
    #[arg(long)]
    pub rate: Option<f64>,

    /// Lookahead days for checking upcoming recurring bills
    #[arg(long, default_value_t = 30)]
    pub days: i64,

    /// Historical lookback days for estimating runway burn rate
    #[arg(long, default_value_t = 30)]
    pub window: i64,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let orig_cur = match args.currency.as_deref() {
        Some(code) => Currency::from_code(code)?,
        None => base_cur,
    };

    let orig_minor = parse_minor_units(&args.amount, orig_cur)?.abs();
    let fx = resolve_rate(
        ctx.db,
        ctx.fx_client,
        orig_cur,
        base_cur,
        args.rate,
        ctx.now_epoch,
    )?;
    let purchase_base = convert_minor_units(orig_minor, orig_cur, base_cur, fx.rate)?;

    let input = build_projection_input(ctx, args.window)?;
    let res = evaluate_afford(&input, purchase_base, args.days.max(1))?;

    let verdict_str = match res.verdict {
        AffordVerdict::Yes => "Yes",
        AffordVerdict::Caution => "Caution (upcoming bills would push balance negative)",
        AffordVerdict::No => "No (insufficient current balance)",
    };

    let cost_display = if orig_cur.code != base_cur.code {
        format!(
            "{} ({})",
            format_minor_units(purchase_base, base_cur),
            format_minor_units(orig_minor, orig_cur)
        )
    } else {
        format_minor_units(purchase_base, base_cur)
    };

    writeln!(ctx.out, "Afford {cost_display}? {verdict_str}")?;
    writeln!(
        ctx.out,
        "  Balance now: {}  ->  after purchase: {}",
        format_minor_units(input.current_balance, base_cur),
        format_minor_units(res.balance_after_now, base_cur)
    )?;
    writeln!(
        ctx.out,
        "  Next {}d bills: {}  |  Lowest projected: {} (on {})",
        args.days.max(1),
        format_minor_units(res.upcoming_bills_total, base_cur),
        format_minor_units(res.min_balance_over_lookahead, base_cur),
        res.min_balance_date
    )?;
    writeln!(
        ctx.out,
        "  Runway: {}  ->  {}",
        format_runway(res.runway_before),
        format_runway(res.runway_after)
    )?;

    Ok(())
}
