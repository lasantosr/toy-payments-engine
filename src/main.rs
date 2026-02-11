use anyhow::{Context, anyhow};
use std::env;
use std::fs::File;
use std::io::{self, BufReader};
use tracing_subscriber::EnvFilter;

use toy_payments_engine::prelude::*;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            // Defaults to INFO but can be overridden by RUST_LOG environment variable
            EnvFilter::builder()
                .with_default_directive(tracing::Level::INFO.into())
                .from_env_lossy(),
        )
        // Since output goes to stdout, we log to stderr to avoid corrupting the CSV output
        .with_writer(io::stderr)
        .init();

    // Manual argument parsing instead of clap for simplicity
    let input_file = env::args()
        .nth(1)
        .ok_or_else(|| anyhow!("Usage: toy-payments-engine <input_csv>"))?;

    tracing::debug!("Opening input file: {input_file}");
    let file = File::open(&input_file)
        .with_context(|| format!("Failed to open input file: {input_file}"))?;

    let reader = BufReader::new(file);
    let mut engine = PaymentsEngine::new();

    for result in read_transactions(reader)? {
        match result {
            Ok(tx) => {
                if let Err(err) = engine.process_transaction(tx) {
                    match err {
                        EngineError::DuplicateTransaction => {
                            tracing::debug!(
                                client_id = %tx.client_id.0,
                                tx_type = ?tx.kind,
                                "Ignoring duplicated transaction",
                            );
                        }
                        _ => {
                            tracing::warn!(
                                client_id = %tx.client_id.0,
                                tx_type = ?tx.kind,
                                "Failed to process transaction: {err:#}"
                            );
                        }
                    }
                }
            }
            Err(err) => {
                tracing::error!("Failed to parse CSV record: {err:#}");
            }
        }
    }

    write_accounts(io::stdout(), engine.into_accounts())
        .context("Failed to write account records")?;

    Ok(())
}
