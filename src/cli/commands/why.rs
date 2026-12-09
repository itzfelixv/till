use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::cli::commands::diff::{
    compute_category_deltas, format_pct_change, format_signed_delta,
};
use crate::domain::date::parse_period;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Period: 'today', 'week', 'month', 'year', '<N>d', or 'YYYY-MM' (default: month)
    pub period: Option<String>,

    /// Number of top movers and largest expenses to display
    #[arg(short = 'n', long, default_value_t = 5)]
    pub limit: usize,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let cur_range = parse_period(args.period.as_deref(), "month", ctx.today)?;
    let prev_range = cur_range.previous_period()?;

    let cur_start = cur_range.start_iso();
    let cur_end = cur_range.end_iso();
    let prev_start = prev_range.start_iso();
    let prev_end = prev_range.end_iso();

    let cur_sum = ctx.db.period_summary(&cur_start, &cur_end)?;
    let prev_sum = ctx.db.period_summary(&prev_start, &prev_end)?;

    writeln!(
        ctx.out,
        "Why ({cur_start}..{cur_end} vs {prev_start}..{prev_end}):"
    )?;
    writeln!(
        ctx.out,
        "  Spent:  {} ({}, {} vs prior)",
        format_minor_units(cur_sum.total_spent, base_cur),
        format_signed_delta(cur_sum.total_spent - prev_sum.total_spent, base_cur),
        format_pct_change(cur_sum.total_spent, prev_sum.total_spent)
    )?;
    writeln!(
        ctx.out,
        "  Income: {}  Net: {}",
        format_minor_units(cur_sum.total_income, base_cur),
        format_minor_units(cur_sum.net, base_cur)
    )?;

    let cur_cats = ctx.db.spending_by_category(&cur_start, &cur_end)?;
    let prev_cats = ctx.db.spending_by_category(&prev_start, &prev_end)?;
    let movers: Vec<_> = compute_category_deltas(&cur_cats, &prev_cats)
        .into_iter()
        .filter(|d| d.delta != 0)
        .take(args.limit)
        .collect();

    if !movers.is_empty() {
        writeln!(ctx.out, "\nBiggest category movers:")?;
        let cat_width = movers
            .iter()
            .map(|d| d.category.len())
            .max()
            .unwrap_or(8)
            .max(8);
        for d in movers {
            writeln!(
                ctx.out,
                "  {:<cat_width$}  {} ({}, {})",
                d.category,
                format_minor_units(d.current, base_cur),
                format_signed_delta(d.delta, base_cur),
                format_pct_change(d.current, d.previous)
            )?;
        }
    }

    let largest = ctx.db.largest_expenses(&cur_start, &cur_end, args.limit)?;
    if !largest.is_empty() {
        writeln!(ctx.out, "\nLargest expenses:")?;
        for tx in largest {
            let cat = tx
                .category
                .as_deref()
                .map(|c| format!(" [{c}]"))
                .unwrap_or_default();
            writeln!(
                ctx.out,
                "  #{}  {}  {}{cat}  {}",
                tx.id,
                tx.occurred_on,
                format_minor_units(tx.base_amount, base_cur),
                tx.note
            )?;
        }
    } else {
        writeln!(ctx.out, "\nNo expenses recorded in this period.")?;
    }

    Ok(())
}
