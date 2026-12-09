use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::db::transactions::NewTransaction;
use crate::domain::currency::Currency;
use crate::domain::date::parse_occurred_on;
use crate::domain::money::{
    convert_minor_units, extract_note_and_category, format_minor_units, parse_minor_units,
};
use crate::fx::{FxSource, resolve_rate};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Transaction amount (negative for expense, positive for income, e.g. -199.99)
    #[arg(allow_hyphen_values = true)]
    pub amount: String,

    /// Description / note (supports inline #category shorthand)
    pub note: Vec<String>,

    /// Explicit category (overrides inline #category)
    #[arg(short = 'c', long = "cat")]
    pub category: Option<String>,

    /// Currency code for this entry (defaults to your preferred currency)
    #[arg(long = "cur")]
    pub currency: Option<String>,

    /// Manual exchange rate (1 entry currency = RATE base currency)
    #[arg(long)]
    pub rate: Option<f64>,

    /// Transaction date: 'today', 'yesterday', or YYYY-MM-DD
    #[arg(short = 'd', long)]
    pub date: Option<String>,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    ctx.maybe_print_first_run_hint()?;

    let base_cur = ctx.db.base_currency()?;
    let orig_cur = match args.currency.as_deref() {
        Some(code) => Currency::from_code(code)?,
        None => base_cur,
    };

    let orig_amount = parse_minor_units(&args.amount, orig_cur)?;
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
    let occurred_on = parse_occurred_on(args.date.as_deref(), ctx.today)?;
    let raw_note = args.note.join(" ");
    let (note, category) = extract_note_and_category(&raw_note, args.category.as_deref());

    let id = ctx.db.insert_transaction(&NewTransaction {
        occurred_on: occurred_on.clone(),
        orig_amount,
        orig_currency: orig_cur.code.to_string(),
        base_amount,
        base_currency: base_cur.code.to_string(),
        fx_rate: fx.rate,
        note: note.clone(),
        category: category.clone(),
        recurring_id: None,
        created_at: ctx.now_epoch,
    })?;

    let base_fmt = format_minor_units(base_amount, base_cur);
    let amount_display = if orig_cur.code != base_cur.code {
        format!("{base_fmt} ({})", format_minor_units(orig_amount, orig_cur))
    } else {
        base_fmt
    };

    let cat_display = category
        .as_deref()
        .map(|c| format!(" [{c}]"))
        .unwrap_or_default();
    let note_display = if note.is_empty() {
        String::new()
    } else {
        format!(" {note}")
    };

    writeln!(
        ctx.out,
        "Added #{id}: {occurred_on} {amount_display}{cat_display}{note_display}"
    )?;

    Ok(())
}
