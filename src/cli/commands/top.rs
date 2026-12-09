use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::domain::date::parse_period;
use crate::domain::money::format_minor_units;
use crate::domain::sparkline::render_bar;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Period: 'today', 'week', 'month', 'year', '<N>d', or 'YYYY-MM' (default: month)
    pub period: Option<String>,

    /// Maximum number of categories to show
    #[arg(short = 'n', long, default_value_t = 10)]
    pub limit: usize,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let range = parse_period(args.period.as_deref(), "month", ctx.today)?;
    let rows = ctx
        .db
        .spending_by_category(&range.start_iso(), &range.end_iso())?;

    if rows.is_empty() {
        writeln!(
            ctx.out,
            "No expenses in {}..{}.",
            range.start_iso(),
            range.end_iso()
        )?;
        return Ok(());
    }

    let total_spent: i64 = rows.iter().map(|r| r.total_spent).sum();
    let max_spent = rows.first().map(|r| r.total_spent).unwrap_or(0);
    let shown: Vec<_> = rows.into_iter().take(args.limit).collect();

    let cat_width = shown
        .iter()
        .map(|r| r.category.len())
        .max()
        .unwrap_or(8)
        .max(8);
    let formatted_amounts: Vec<String> = shown
        .iter()
        .map(|r| format_minor_units(r.total_spent, base_cur))
        .collect();
    let amt_width = formatted_amounts
        .iter()
        .map(String::len)
        .max()
        .unwrap_or(6)
        .max(6);

    writeln!(
        ctx.out,
        "Top spending ({}..{}) — total: {}",
        range.start_iso(),
        range.end_iso(),
        format_minor_units(total_spent, base_cur)
    )?;

    for (row, amt_str) in shown.iter().zip(formatted_amounts.iter()) {
        let pct = if total_spent > 0 {
            (row.total_spent as f64) * 100.0 / (total_spent as f64)
        } else {
            0.0
        };
        let bar = render_bar(row.total_spent, max_spent, 16);
        let tx_label = if row.tx_count == 1 { "tx" } else { "txs" };
        writeln!(
            ctx.out,
            "  {:<cat_width$}  {:>amt_width$}  {:>5.1}%  ({} {tx_label})  {bar}",
            row.category, amt_str, pct, row.tx_count
        )?;
    }

    Ok(())
}
