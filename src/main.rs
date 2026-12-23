//! `ratsol`: the command-line interface of Ratsol.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod lean;
mod report;
mod result;
mod solc;

#[derive(Parser)]
#[command(name = "ratsol", version, about = "Proofs that Solidity contracts meet their specification")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Verify a contract against its specification.
    ///
    /// Compiles the contract once with the pinned solc (0.8.39, via IR, optimizer on with 200 runs,
    /// EVM version cancun), then asks the Lean core (ratsol-lean) to prove that the contract's Yul
    /// meets the specification. Exits with 0 if the result is PROVED and with 1 otherwise.
    Verify(VerifyArgs),
}

#[derive(clap::Args)]
struct VerifyArgs {
    /// The Solidity source file.
    source: PathBuf,

    /// The specification file (.spec).
    #[arg(long)]
    spec: PathBuf,

    /// The contract to verify. Defaults to the source file's name without its extension.
    #[arg(long)]
    contract: Option<String>,

    /// The solc 0.8.39 binary. Defaults to $RATSOL_SOLC, then to solc-select's copy of 0.8.39.
    #[arg(long)]
    solc: Option<PathBuf>,

    /// A built checkout of ratsol-lean. Defaults to $RATSOL_LEAN_DIR.
    #[arg(long)]
    lean_dir: Option<PathBuf>,

    /// Print the result as JSON (schema/verify-result.v0.schema.json in ratsol-lean).
    #[arg(long)]
    json: bool,

    /// Keep the working directory (solc's output, the Lean file) and print its path.
    #[arg(long)]
    keep_work_dir: bool,

    /// The heartbeat limit for the proof (Lean's maxHeartbeats).
    #[arg(long, default_value_t = 4_000_000)]
    max_heartbeats: u64,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Verify(_args) => {
            eprintln!("ratsol verify: not implemented yet");
            ExitCode::FAILURE
        }
    }
}
