use std::io::Write;

use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::db::transactions::{Transaction, TransactionFilter};
use crate::domain::currency::Currency;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Maximum number of transactions to show
    #[arg(short = 'n', long, default_value_t = 20)]
    pub limit: usize,

    /// Show all transactions (ignores --limit)
    #[arg(short = 'a', long)]
    pub all: bool,

    /// Filter by category
    #[arg(short = 'c', long = "cat")]
    pub category: Option<String>,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let limit = if args.all { None } else { Some(args.limit) };
    let rows = ctx.db.list_transactions(&TransactionFilter {
        category: args.category,
        search: None,
        limit,
    })?;

    if rows.is_empty() {
        writeln!(ctx.out, "No transactions found.")?;
        return Ok(());
    }

    write_tx_table(ctx.out, &rows, base_cur)
}

/// Shared aligned table formatter used by `ls` and `grep`.
pub fn write_tx_table(
    out: &mut dyn Write,
    rows: &[Transaction],
    base_cur: &Currency,
) -> Result<()> {
    let formatted_amounts: Vec<String> = rows
        .iter()
        .map(|tx| format_minor_units(tx.base_amount, base_cur))
        .collect();
    let amount_width = formatted_amounts
        .iter()
        .map(String::len)
        .max()
        .unwrap_or(0)
        .max(6);

    let id_width = rows
        .iter()
        .map(|tx| tx.id.to_string().len() + 1)
        .max()
        .unwrap_or(2);

    let cat_width = rows
        .iter()
        .filter_map(|tx| tx.category.as_deref())
        .map(|c| c.len() + 2)
        .max()
        .unwrap_or(0);

    for (tx, amt_str) in rows.iter().zip(formatted_amounts.iter()) {
        let id_col = format!("#{}", tx.id);
        let cat_col = tx
            .category
            .as_deref()
            .map(|c| format!("[{c}]"))
            .unwrap_or_default();

        let foreign_suffix = if tx.orig_currency != tx.base_currency {
            if let Ok(orig_cur) = Currency::from_code(&tx.orig_currency) {
                format!(" ({})", format_minor_units(tx.orig_amount, orig_cur))
            } else {
                format!(" ({} {})", tx.orig_amount, tx.orig_currency)
            }
        } else {
            String::new()
        };

        if cat_width > 0 {
            writeln!(
                out,
                "{id_col:<id_width$}  {}  {amt_str:>amount_width$}  {cat_col:<cat_width$}  {}{foreign_suffix}",
                tx.occurred_on, tx.note
            )?;
        } else {
            writeln!(
                out,
                "{id_col:<id_width$}  {}  {amt_str:>amount_width$}  {}{foreign_suffix}",
                tx.occurred_on, tx.note
            )?;
        }
    }

    Ok(())
}
