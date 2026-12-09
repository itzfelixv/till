use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    till::cli::run(till::cli::Cli::parse())
}