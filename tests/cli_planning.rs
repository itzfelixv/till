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
        bail!("network should not be called in planning tests")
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
            "till_planning_{name}_{}_{}",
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

    fn run(&mut self, args: &[&str]) -> Result<(String, String)> {
        self.clock += 10;
        let db_str = self.db_path.to_str().unwrap().to_string();
        let mut argv = vec!["till".to_string(), "--db".to_string(), db_str];
        argv.extend(args.iter().map(|s| s.to_string()));

        let cli = Cli::try_parse_from(argv)?;
        let mut out = Vec::new();
        let mut err = Vec::new();
        run_with(cli, &NoopFx, self.today, self.clock, &mut out, &mut err)?;
        Ok((
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        ))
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
fn recurring_lazy_catchup_and_lifecycle() {
    let mut h = Harness::new("every");

    // Seed starting balance
    h.run(&["add", "+1000", "initial"]).unwrap();

    // Add a monthly bill starting 2 months ago -> immediately posts Oct 1, Nov 1, Dec 1 (3x $100)
    let (out, _) = h
        .run(&[
            "every",
            "add",
            "monthly",
            "-100",
            "gym",
            "#health",
            "--start",
            "2026-10-01",
        ])
        .unwrap();
    assert!(out.contains("Added recurring #1: monthly -$100.00 (2026-10-01) [health] gym"));
    assert!(out.contains("immediately posted 3 due transaction(s)"));

    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$700.00");

    // Advance clock to Jan 5, 2027 -> next `till bal` lazily posts Jan 1 automatically!
    h.today = Date::new(2027, 1, 5).unwrap();
    let (bal2, err2) = h.run(&["bal"]).unwrap();
    assert!(err2.contains("Applied 1 due recurring transaction."));
    assert_eq!(bal2.trim(), "$600.00");

    // Pause and verify `every ls` hides paused unless `--all`
    h.run(&["every", "pause", "1"]).unwrap();
    let (ls_active, _) = h.run(&["every", "ls"]).unwrap();
    assert!(ls_active.contains("No recurring rules."));
    let (ls_all, _) = h.run(&["every", "ls", "--all"]).unwrap();
    assert!(ls_all.contains("[paused]"));
}

#[test]
fn goals_track_progress_independently_of_balance() {
    let mut h = Harness::new("goals");

    h.run(&["add", "+500", "starting cash"]).unwrap();
    let (out, _) = h
        .run(&["goal", "add", "laptop", "1000", "--by", "2027-01-08"])
        .unwrap();
    assert!(out.contains("Created goal 'laptop': target $1,000.00 (by 2027-01-08)"));

    let (fund_out, _) = h.run(&["goal", "fund", "laptop", "400"]).unwrap();
    assert!(fund_out.contains("Goal 'laptop': $400.00 / $1,000.00 (40.0%)"));

    let (ls_out, _) = h.run(&["goal", "ls"]).unwrap();
    assert!(ls_out.contains("laptop"));
    assert!(ls_out.contains("40.0%"));
    assert!(ls_out.contains("30d left"));

    // Balance is completely unaffected by goal funding
    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$500.00");

    h.run(&["goal", "rm", "laptop"]).unwrap();
    let (ls_empty, _) = h.run(&["goal", "ls"]).unwrap();
    assert!(ls_empty.contains("No goals yet."));
}

#[test]
fn afford_runway_and_forecast_work_together() {
    let mut h = Harness::new("projections");

    // Balance: $500.00; variable spend: $300 over 30d = $10/day
    h.run(&["add", "+800", "paycheck", "-d", "2026-12-01"])
        .unwrap();
    h.run(&["add", "-300", "groceries", "-d", "2026-12-05"])
        .unwrap();

    // Upcoming rent -$450 on Dec 15
    h.run(&[
        "every",
        "add",
        "monthly",
        "-450",
        "rent",
        "--start",
        "2026-12-15",
    ])
    .unwrap();

    // Afford $300 -> Caution (rent hits in 6 days!)
    let (caution, _) = h.run(&["afford", "300"]).unwrap();
    assert!(caution.contains("Afford $300.00? Caution"));
    assert!(caution.contains("Lowest projected: -$250.00 (on 2026-12-15)"));

    // Afford -$40 (negative input accepted too) -> Yes
    let (yes, _) = h.run(&["afford", "-40"]).unwrap();
    assert!(yes.contains("Afford $40.00? Yes"));

    // Afford $600 -> No
    let (no, _) = h.run(&["afford", "600"]).unwrap();
    assert!(no.contains("Afford $600.00? No"));

    // Runway
    let (runway, _) = h.run(&["runway"]).unwrap();
    assert!(runway.contains("Runway: 6 days (until 2026-12-15)"));
    assert!(runway.contains("Avg variable burn: $10.00/day"));

    // Forecast 10d
    let (fc, _) = h.run(&["forecast", "10d"]).unwrap();
    assert!(fc.contains("Forecast (2026-12-09..2026-12-19, 10d, recurring + variable burn):"));
    assert!(fc.contains("Start: $500.00  ->  End: -$50.00"));
}

#[test]
fn recurring_catchup_cap_and_overflow_never_lock_out_user() {
    let mut h = Harness::new("safety");

    // 1. Adding a daily rule >1000 days in the past fails cleanly and does NOT persist the rule.
    let err = h
        .run(&["every", "add", "daily", "-1", "ancient", "--start", "2000-01-01"])
        .unwrap_err();
    assert!(err.to_string().contains("safety cap"));

    // Subsequent commands remain completely usable
    let (ls, _) = h.run(&["every", "ls"]).unwrap();
    assert!(ls.contains("No recurring rules."));
    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$0.00");

    // 2. Recurring cannot bypass i64 overflow check
    h.run(&["add", "92233720368547758.07", "max"]).unwrap();
    let overflow_err = h
        .run(&["every", "add", "daily", "0.01", "boom"])
        .unwrap_err();
    assert!(overflow_err.to_string().contains("overflow"));
    // Rule was rolled back and bal still works
    let (ls2, _) = h.run(&["every", "ls"]).unwrap();
    assert!(ls2.contains("No recurring rules."));
    let (bal2, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal2.trim(), "$92,233,720,368,547,758.07");

    // 3. Even if an existing valid rule later exceeds 1000 days due to clock jump,
    //    `till` warns on stderr and still lets the user run `bal` and `every rm`.
    h.run(&["every", "add", "daily", "-1", "sub", "--start", "2026-12-10"])
        .unwrap();
    h.today = Date::new(2031, 1, 1).unwrap();
    let (bal3, err3) = h.run(&["bal"]).unwrap();
    assert!(err3.contains("Warning: skipped due recurring rules"));
    assert_eq!(bal3.trim(), "$92,233,720,368,547,758.07");

    let (rm_out, _) = h.run(&["every", "rm", "3"]).unwrap_or_else(|_| h.run(&["every", "rm", "2"]).unwrap());
    assert!(rm_out.contains("Deleted recurring rule"));
}
