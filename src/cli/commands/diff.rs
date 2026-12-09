use std::collections::BTreeMap;

use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::db::analytics::CategorySpend;
use crate::domain::currency::Currency;
use crate::domain::date::parse_period;
use crate::domain::money::format_minor_units;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Period: 'today', 'week', 'month', 'year', '<N>d', or 'YYYY-MM' (default: month)
    pub period: Option<String>,
}

pub(crate) struct CategoryDelta {
    pub category: String,
    pub current: i64,
    pub previous: i64,
    pub delta: i64,
}

pub(crate) fn compute_category_deltas(
    current: &[CategorySpend],
    previous: &[CategorySpend],
) -> Vec<CategoryDelta> {
    let mut map: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for c in current {
        map.entry(c.category.clone()).or_default().0 = c.total_spent;
    }
    for p in previous {
        map.entry(p.category.clone()).or_default().1 = p.total_spent;
    }

    let mut deltas: Vec<CategoryDelta> = map
        .into_iter()
        .map(|(category, (cur, prev))| CategoryDelta {
            category,
            current: cur,
            previous: prev,
            delta: cur - prev,
        })
        .collect();

    deltas.sort_by(|a, b| {
        b.delta
            .unsigned_abs()
            .cmp(&a.delta.unsigned_abs())
            .then_with(|| a.category.cmp(&b.category))
    });
    deltas
}

pub(crate) fn format_signed_delta(delta: i64, base_cur: &Currency) -> String {
    let formatted = format_minor_units(delta, base_cur);
    if delta > 0 {
        format!("+{formatted}")
    } else {
        formatted
    }
}

pub(crate) fn format_pct_change(current: i64, previous: i64) -> String {
    if previous == 0 {
        if current == 0 {
            "0.0%".to_string()
        } else {
            "new".to_string()
        }
    } else {
        let pct = ((current - previous) as f64) * 100.0 / (previous.unsigned_abs() as f64);
        if pct > 0.0 {
            format!("+{pct:.1}%")
        } else {
            format!("{pct:.1}%")
        }
    }
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let cur_range = parse_period(args.period.as_deref(), "month", ctx.today)?;
    let prev_range = cur_range.previous_period()?;

    let cur_sum = ctx
        .db
        .period_summary(&cur_range.start_iso(), &cur_range.end_iso())?;
    let prev_sum = ctx
        .db
        .period_summary(&prev_range.start_iso(), &prev_range.end_iso())?;

    writeln!(
        ctx.out,
        "Diff: {}..{} vs {}..{}",
        cur_range.start_iso(),
        cur_range.end_iso(),
        prev_range.start_iso(),
        prev_range.end_iso()
    )?;

    writeln!(
        ctx.out,
        "  Spent:  {} vs {} ({}, {})",
        format_minor_units(cur_sum.total_spent, base_cur),
        format_minor_units(prev_sum.total_spent, base_cur),
        format_signed_delta(cur_sum.total_spent - prev_sum.total_spent, base_cur),
        format_pct_change(cur_sum.total_spent, prev_sum.total_spent)
    )?;
    writeln!(
        ctx.out,
        "  Income: {} vs {} ({}, {})",
        format_minor_units(cur_sum.total_income, base_cur),
        format_minor_units(prev_sum.total_income, base_cur),
        format_signed_delta(cur_sum.total_income - prev_sum.total_income, base_cur),
        format_pct_change(cur_sum.total_income, prev_sum.total_income)
    )?;
    writeln!(
        ctx.out,
        "  Net:    {} vs {} ({})",
        format_minor_units(cur_sum.net, base_cur),
        format_minor_units(prev_sum.net, base_cur),
        format_signed_delta(cur_sum.net - prev_sum.net, base_cur)
    )?;

    let cur_cats = ctx
        .db
        .spending_by_category(&cur_range.start_iso(), &cur_range.end_iso())?;
    let prev_cats = ctx
        .db
        .spending_by_category(&prev_range.start_iso(), &prev_range.end_iso())?;
    let deltas = compute_category_deltas(&cur_cats, &prev_cats);

    if !deltas.is_empty() {
        writeln!(ctx.out, "\nBy category (spending):")?;
        let cat_width = deltas
            .iter()
            .map(|d| d.category.len())
            .max()
            .unwrap_or(8)
            .max(8);
        for d in deltas {
            writeln!(
                ctx.out,
                "  {:<cat_width$}  {} vs {} ({}, {})",
                d.category,
                format_minor_units(d.current, base_cur),
                format_minor_units(d.previous, base_cur),
                format_signed_delta(d.delta, base_cur),
                format_pct_change(d.current, d.previous)
            )?;
        }
    }

    Ok(())
}
