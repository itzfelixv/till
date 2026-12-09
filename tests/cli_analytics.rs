use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Parser;
use jiff::civil::Date;
use till::cli::{Cli, run_with};
use till::fx::FxClient;

struct NoopFx;

impl FxClient for NoopFx {
    fn fetch_rates(&self, _base: &str) -> Result<HashMap<String, f64>> {
        bail!("network should not be called in analytics tests")
    }
}

struct Harness {
    db_path: PathBuf,
    today: Date,
    clock: i64,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "till_analytics_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        Self {
            db_path: dir.join("till.db"),
            today: Date::new(2026, 12, 9).unwrap(),
            clock: 1_700_000_000,
        }
    }

    fn run(&mut self, args: &[&str]) -> Result<String> {
        self.clock += 10;
        let db_str = self.db_path.to_str().unwrap().to_string();
        let mut argv = vec!["till".to_string(), "--db".to_string(), db_str];
        argv.extend(args.iter().map(|s| s.to_string()));

        let cli = Cli::try_parse_from(argv)?;
        let mut out = Vec::new();
        let mut err = Vec::new();
        run_with(cli, &NoopFx, self.today, self.clock, &mut out, &mut err)?;
        Ok(String::from_utf8(out).unwrap())
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        if let Some(parent) = self.db_path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }
}

#[test]
fn top_diff_spark_and_why_on_seeded_ledger() {
    let mut h = Harness::new("full");

    // Prior MTD (Nov 1..9)
    h.run(&["add", "+1000", "nov salary", "-c", "income", "-d", "2026-11-01"])
        .unwrap();
    h.run(&["add", "-100", "groceries", "-c", "food", "-d", "2026-11-03"])
        .unwrap();

    // Current MTD (Dec 1..9)
    h.run(&["add", "+1200", "dec salary", "-c", "income", "-d", "2026-12-01"])
        .unwrap();
    h.run(&["add", "-200", "claude sub", "-c", "software", "-d", "2026-12-02"])
        .unwrap();
    h.run(&["add", "-150", "dinner", "-c", "food", "-d", "2026-12-05"])
        .unwrap();
    h.run(&["add", "-50", "misc item", "-d", "2026-12-09"]).unwrap();

    // 1. `till top`
    let top_out = h.run(&["top"]).unwrap();
    assert!(top_out.contains("Top spending (2026-12-01..2026-12-09) — total: $400.00"));
    assert!(top_out.contains("software"));
    assert!(top_out.contains("50.0%"));
    assert!(top_out.contains("food"));
    assert!(top_out.contains("uncategorized"));

    // 2. `till diff` (Dec 1..9 vs Nov 1..9)
    let diff_out = h.run(&["diff"]).unwrap();
    assert!(diff_out.contains("Diff: 2026-12-01..2026-12-09 vs 2026-11-01..2026-11-09"));
    assert!(diff_out.contains("Spent:  $400.00 vs $100.00 (+$300.00, +300.0%)"));
    assert!(diff_out.contains("software"));
    assert!(diff_out.contains("new"));

    // 3. `till spark 7d` (daily spending)
    let spark_spend = h.run(&["spark", "7d"]).unwrap();
    assert!(spark_spend.contains("Daily spending (2026-12-03..2026-12-09, 7d):"));
    assert!(spark_spend.contains("total: $200.00"));
    assert!(spark_spend.contains("max: $150.00"));

    // 4. `till spark 7d --balance`
    // Opening before Dec 3: +1000 - 100 + 1200 - 200 = $1,900.00
    // Ending Dec 9: $1,900 - $150 - $50 = $1,700.00
    let spark_bal = h.run(&["spark", "7d", "--balance"]).unwrap();
    assert!(spark_bal.contains("Balance (2026-12-03..2026-12-09, 7d):"));
    assert!(spark_bal.contains("start: $1,900.00"));
    assert!(spark_bal.contains("end: $1,700.00"));

    // 5. `till why`
    let why_out = h.run(&["why"]).unwrap();
    assert!(why_out.contains("Biggest category movers:"));
    assert!(why_out.contains("Largest expenses:"));
    assert!(why_out.contains("claude sub"));
    assert!(why_out.contains("dinner"));
}

#[test]
fn analytics_commands_handle_empty_db_gracefully() {
    let mut h = Harness::new("empty");

    let top_out = h.run(&["top"]).unwrap();
    assert!(top_out.contains("No expenses"));

    let diff_out = h.run(&["diff"]).unwrap();
    assert!(diff_out.contains("Spent:  $0.00 vs $0.00 ($0.00, 0.0%)"));

    let spark_out = h.run(&["spark", "7d"]).unwrap();
    assert!(spark_out.contains("▁▁▁▁▁▁▁"));

    let why_out = h.run(&["why"]).unwrap();
    assert!(why_out.contains("No expenses recorded in this period."));
}
