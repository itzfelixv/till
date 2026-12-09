use std::collections::HashMap;

use anyhow::Result;
use clap::Args as ClapArgs;

use crate::cli::RunContext;
use crate::domain::date::parse_period;
use crate::domain::money::format_minor_units;
use crate::domain::sparkline::render_sparkline;

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Period: 'today', 'week', 'month', 'year', '<N>d', or 'YYYY-MM' (default: 30d)
    pub period: Option<String>,

    /// Plot running end-of-day balance instead of daily spending
    #[arg(long)]
    pub balance: bool,
}

pub fn exec(args: Args, ctx: &mut RunContext<'_>) -> Result<()> {
    let base_cur = ctx.db.base_currency()?;
    let range = parse_period(args.period.as_deref(), "30d", ctx.today)?;
    let start_iso = range.start_iso();
    let end_iso = range.end_iso();

    let daily = ctx.db.daily_totals(&start_iso, &end_iso)?;
    let by_date: HashMap<String, (i64, i64)> = daily
        .into_iter()
        .map(|d| (d.date, (d.spent, d.net)))
        .collect();

    let days = range.iter_days();

    if args.balance {
        let mut running = ctx.db.balance_before(&start_iso)?;
        let start_bal = running;
        let mut series = Vec::with_capacity(days.len());
        for day in &days {
            let key = day.to_string();
            if let Some(&(_, net)) = by_date.get(&key) {
                running += net;
            }
            series.push(running);
        }

        let end_bal = *series.last().unwrap_or(&start_bal);
        let min_bal = *series.iter().min().unwrap_or(&start_bal);
        let max_bal = *series.iter().max().unwrap_or(&start_bal);
        let line = render_sparkline(&series);

        writeln!(
            ctx.out,
            "Balance ({start_iso}..{end_iso}, {}d):",
            days.len()
        )?;
        writeln!(ctx.out, "  {line}")?;
        writeln!(
            ctx.out,
            "  start: {}  end: {}  min: {}  max: {}",
            format_minor_units(start_bal, base_cur),
            format_minor_units(end_bal, base_cur),
            format_minor_units(min_bal, base_cur),
            format_minor_units(max_bal, base_cur)
        )?;
    } else {
        let mut series = Vec::with_capacity(days.len());
        for day in &days {
            let key = day.to_string();
            let spent = by_date.get(&key).map(|&(s, _)| s).unwrap_or(0);
            series.push(spent);
        }

        let total: i64 = series.iter().sum();
        let min_v = *series.iter().min().unwrap_or(&0);
        let max_v = *series.iter().max().unwrap_or(&0);
        let avg_v = if series.is_empty() {
            0
        } else {
            ((total as f64) / (series.len() as f64)).round() as i64
        };
        let line = render_sparkline(&series);

        writeln!(
            ctx.out,
            "Daily spending ({start_iso}..{end_iso}, {}d):",
            days.len()
        )?;
        writeln!(ctx.out, "  {line}")?;
        writeln!(
            ctx.out,
            "  total: {}  avg/day: {}  min: {}  max: {}",
            format_minor_units(total, base_cur),
            format_minor_units(avg_v, base_cur),
            format_minor_units(min_v, base_cur),
            format_minor_units(max_v, base_cur)
        )?;
    }

    Ok(())
}
