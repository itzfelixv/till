use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Parser;
use jiff::civil::Date;
use till::cli::{Cli, run_with};
use till::fx::FxClient;

struct StaticFx {
    /// Map of base -> Vec<(quote, rate)>
    rates: HashMap<&'static str, Vec<(&'static str, f64)>>,
}

impl StaticFx {
    fn new() -> Self {
        let mut rates = HashMap::new();
        rates.insert("USD", vec![("JPY", 150.0), ("EUR", 0.92)]);
        rates.insert("JPY", vec![("USD", 1.0 / 150.0), ("EUR", 0.006133)]);
        Self { rates }
    }
}

impl FxClient for StaticFx {
    fn fetch_rates(&self, base: &str) -> Result<HashMap<String, f64>> {
        match self.rates.get(base) {
            Some(pairs) => Ok(pairs.iter().map(|&(k, v)| (k.to_string(), v)).collect()),
            None => bail!("no mock rates for base {base}"),
        }
    }
}

struct TestHarness {
    db_path: PathBuf,
    fx: StaticFx,
    today: Date,
    clock: i64,
}

impl TestHarness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "till_e2e_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        Self {
            db_path: dir.join("till.db"),
            fx: StaticFx::new(),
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
        run_with(cli, &self.fx, self.today, self.clock, &mut out, &mut err)?;

        Ok((
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        ))
    }
}

impl Drop for TestHarness {
    fn drop(&mut self) {
        if let Some(parent) = self.db_path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }
}

#[test]
fn add_bal_ls_grep_and_first_run_hint() {
    let mut h = TestHarness::new("core_flow");

    // First command shows one-time USD default hint on stderr
    let (out, err) = h
        .run(&["add", "-199.99", "claude subscription", "#software"])
        .unwrap();
    assert!(out.contains("Added #1: 2026-12-09 -$199.99 [software] claude subscription"));
    assert!(err.contains("Default currency is USD"));

    // Second command does NOT repeat the first-run hint
    let (out, err) = h.run(&["bal"]).unwrap();
    assert_eq!(out.trim(), "-$199.99");
    assert!(err.is_empty());

    // Add income & foreign-currency expense
    h.run(&["add", "+1000", "freelance", "-c", "income", "-d", "yesterday"])
        .unwrap();
    let (out, _) = h
        .run(&["add", "-5000", "ramen", "--cur", "jpy", "-c", "food"])
        .unwrap();
    assert!(out.contains("-$33.33 (-¥5,000)"));

    // Check balance: 1000.00 - 199.99 - 33.33 = 766.68
    let (bal_out, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal_out.trim(), "$766.68");

    // ls shows foreign annotation
    let (ls_out, _) = h.run(&["ls"]).unwrap();
    assert!(ls_out.contains("(-¥5,000)"));
    assert!(ls_out.contains("claude subscription"));

    // grep filters and prints subtotal
    let (grep_out, _) = h.run(&["grep", "ramen"]).unwrap();
    assert!(grep_out.contains("ramen"));
    assert!(grep_out.contains("1 match(es), total: -$33.33"));
}

#[test]
fn sc_switches_currency_and_restores_exact_jpy() {
    let mut h = TestHarness::new("sc_flow");

    h.run(&["add", "-5000", "ramen", "--cur", "jpy"]).unwrap();
    h.run(&["add", "+100", "bonus"]).unwrap();

    let (sc_out, _) = h.run(&["sc", "jpy"]).unwrap();
    assert!(sc_out.contains("Switched currency USD -> JPY (updated 2 transactions, 0 goals)."));

    // 100 USD * 150 = 15,000 JPY; original -5,000 JPY restored losslessly -> net ¥10,000
    let (bal_out, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal_out.trim(), "¥10,000");
}

#[test]
fn edit_rm_and_undo_flows() {
    let mut h = TestHarness::new("edit_rm_undo");

    h.run(&["add", "+500", "deposit"]).unwrap();
    h.run(&["add", "-25.50", "typo coffee", "#food"]).unwrap();

    // Edit amount, note, and clear category
    let (edit_out, _) = h
        .run(&["edit", "2", "-a", "-5.50", "-n", "iced latte", "--clear-cat"])
        .unwrap();
    assert!(edit_out.contains("Updated #2: 2026-12-09 -$5.50 iced latte"));

    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$494.50");

    // Remove #2 -> balance returns to $500.00
    let (rm_out, _) = h.run(&["rm", "2"]).unwrap();
    assert!(rm_out.contains("Deleted #2"));
    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$500.00");

    // Undo restores #2 because delete was the most recent action
    let (undo_out, _) = h.run(&["undo"]).unwrap();
    assert!(undo_out.contains("Restored #2"));
    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$494.50");

    // Add a mistake and immediately undo -> soft-deletes the newly added entry
    h.run(&["add", "-999", "accidental"]).unwrap();
    let (undo2, _) = h.run(&["undo"]).unwrap();
    assert!(undo2.contains("Undid add #3"));
    let (bal, _) = h.run(&["bal"]).unwrap();
    assert_eq!(bal.trim(), "$494.50");
}
