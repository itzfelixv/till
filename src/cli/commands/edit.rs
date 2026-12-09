use anyhow::{Result, bail};
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::db::transactions::TransactionUpdate;
use crate::domain::currency::Currency;
use crate::domain::date::parse_occurred_on;
use crate::domain::money::{
    convert_minor_units, format_minor_units, normalize_category, parse_minor_units,
};
use crate::fx::{FxSource, resolve_rate};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Transaction ID to edit
    pub id: i64,

    /// New amount (negative for expense, positive for income)
    #[arg(short = 'a', long, allow_hyphen_values = true)]
    pub amount: Option<String>,

    /// New currency code for this transaction
    #[arg(long = "cur")]
    pub currency: Option<String>,

    /// Manual exchange rate (1 entry currency = RATE base currency)
    #[arg(long)]
    pub rate: Option<f64>,

    /// New note / description
    #[arg(short = 'n', long)]
    pub note: Option<String>,

    /// New category
    #[arg(short = 'c', long = "cat", conflicts_with = "clear_cat")]
    pub category: Option<String>,

    /// Remove the category from this transaction
    #[arg(long = "clear-cat")]
    pub clear_cat: bool,

    /// New transaction date: 'today', 'yesterday', or YYYY-MM-DD
    #[arg(short = 'd', long)]
    pub date: Option<String>,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let Some(existing) = ctx.db.get_transaction(args.id)? else {
        bail!("transaction #{} not found", args.id);
    };
    if existing.deleted_at.is_some() {
        bail!("transaction #{} is deleted; run `till undo` first", args.id);
    }

    let base_cur = ctx.db.base_currency()?;
    let mut patch = TransactionUpdate::default();

    if let Some(ref date_str) = args.date {
        patch.occurred_on = Some(parse_occurred_on(Some(date_str), ctx.today)?);
    }

    if let Some(note) = args.note {
        patch.note = Some(note.trim().to_string());
    }

    if args.clear_cat {
        patch.category = Some(None);
    } else if let Some(ref cat) = args.category {
        patch.category = Some(normalize_category(cat));
    }

    if args.amount.is_some() || args.currency.is_some() || args.rate.is_some() {
        let orig_cur = match args.currency.as_deref() {
            Some(code) => Currency::from_code(code)?,
            None => Currency::from_code(&existing.orig_currency)?,
        };
        let orig_amount = match args.amount.as_deref() {
            Some(amt_str) => parse_minor_units(amt_str, orig_cur)?,
            None => existing.orig_amount,
        };
        let fx = resolve_rate(
            ctx.db,
            ctx.fx_client,
            orig_cur,
            base_cur,
            args.rate,
            ctx.now_epoch,
        )?;
        if fx.source == FxSource::StaleCacheFallback {
            writeln!(
                ctx.err,
                "Warning: offline — using cached {} -> {} rate ({:.6})",
                orig_cur.code, base_cur.code, fx.rate
            )?;
        }
        let base_amount = convert_minor_units(orig_amount, orig_cur, base_cur, fx.rate)?;

        patch.orig_amount = Some(orig_amount);
        patch.orig_currency = Some(orig_cur.code.to_string());
        patch.base_amount = Some(base_amount);
        patch.base_currency = Some(base_cur.code.to_string());
        patch.fx_rate = Some(fx.rate);
    }

    ctx.db.update_transaction(args.id, &patch)?;
    let updated = ctx
        .db
        .get_transaction(args.id)?
        .expect("updated transaction must exist");

    writeln!(
        ctx.out,
        "Updated #{}: {} {} {}",
        updated.id,
        updated.occurred_on,
        format_minor_units(updated.base_amount, base_cur),
        updated.note
    )?;
    Ok(())
}
