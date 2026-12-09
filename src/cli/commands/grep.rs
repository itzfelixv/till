use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::cli::commands::ls::write_tx_table;
use crate::db::transactions::TransactionFilter;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Substring to match against transaction notes or categories (case-insensitive)
    pub query: String,

    /// Maximum number of matching transactions to show
    #[arg(short = 'n', long)]
    pub limit: Option<usize>,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let rows = ctx.db.list_transactions(&TransactionFilter {
        category: None,
        search: Some(args.query.clone()),
        limit: args.limit,
    })?;

    if rows.is_empty() {
        writeln!(ctx.out, "No transactions matching '{}'.", args.query)?;
        return Ok(());
    }

    write_tx_table(ctx.out, &rows, base_cur)?;
    let subtotal: i64 = rows.iter().map(|tx| tx.base_amount).sum();
    writeln!(
        ctx.out,
        "--- {} match(es), total: {}",
        rows.len(),
        format_minor_units(subtotal, base_cur)
    )?;
    Ok(())
}
