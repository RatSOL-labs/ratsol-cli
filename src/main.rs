//! `ratsol`: the command-line interface of Ratsol.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod lean;
mod report;
mod result;
mod solc;

use result::{Status, VerifyResult};

#[derive(Parser)]
#[command(
    name = "ratsol",
    version,
    about = "Proofs that Solidity contracts meet their specification"
)]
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

    /// The heartbeat limit for the proof (Lean's maxHeartbeats); 0 means no limit.
    #[arg(long, default_value_t = 4_000_000)]
    max_heartbeats: u64,
}

/// The source unit's name for solc and the report: the path as given, without a leading `./`.
fn source_name(path: &Path) -> String {
    let name = path.display().to_string();
    name.strip_prefix("./").map(str::to_string).unwrap_or(name)
}

/// The contract to verify: `--contract`, else the source file's name without its extension.
fn contract_name(args: &VerifyArgs) -> Option<String> {
    args.contract.clone().or_else(|| {
        args.source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
    })
}

/// Compiles the contract with the pinned solc, runs the Lean core on the output and returns its
/// result, parsed and as written, or why it could not.
fn run_verify(
    args: &VerifyArgs,
    contract: &str,
    work: &Path,
) -> Result<(VerifyResult, String), String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let solc_path = solc::locate(
        args.solc.as_deref(),
        std::env::var_os("RATSOL_SOLC").map(PathBuf::from),
        home.as_deref(),
    )?;
    solc::check(&solc_path)?;
    let lean_dir = lean::locate(
        args.lean_dir.as_deref(),
        std::env::var_os("RATSOL_LEAN_DIR").map(PathBuf::from),
    )?;
    let content = std::fs::read_to_string(&args.source)
        .map_err(|e| format!("cannot read {}: {e}", args.source.display()))?;
    let spec = std::fs::canonicalize(&args.spec)
        .map_err(|e| format!("cannot read {}: {e}", args.spec.display()))?;

    let input = solc::standard_json_input(&source_name(&args.source), &content);
    let output = solc::compile(&solc_path, &input)?;
    let solc_output = work.join("solc-output.json");
    std::fs::write(&solc_output, output)
        .map_err(|e| format!("cannot write {}: {e}", solc_output.display()))?;
    let lean_work = work.join("lean");
    std::fs::create_dir(&lean_work)
        .map_err(|e| format!("cannot create {}: {e}", lean_work.display()))?;

    let text = lean::run(
        &lean_dir,
        &lean::Request {
            solc_output: &solc_output,
            contract,
            spec: &spec,
            work_dir: &lean_work,
            output: &work.join("result.json"),
            max_heartbeats: args.max_heartbeats,
        },
    )?;
    let result = VerifyResult::parse(&text)?;
    Ok((result, text))
}

fn verify(args: &VerifyArgs) -> ExitCode {
    let contract = contract_name(args).unwrap_or_default();
    let work = tempfile::Builder::new().prefix("ratsol-verify-").tempdir();
    let (result, raw) = match &work {
        Err(e) => (
            VerifyResult::error(format!("cannot create a working directory: {e}")),
            None,
        ),
        Ok(work) => match run_verify(args, &contract, work.path()) {
            Ok((result, raw)) => (result, Some(raw)),
            Err(reason) => (VerifyResult::error(reason), None),
        },
    };
    if args.keep_work_dir
        && let Ok(work) = work
    {
        eprintln!("working directory: {}", work.keep().display());
    }

    if args.json {
        // the core's result as it wrote it; a result of the CLI's own otherwise
        let text = raw.unwrap_or_else(|| {
            serde_json::to_string_pretty(&result).expect("a result serializes") + "\n"
        });
        print!("{text}");
    } else {
        let source = source_name(&args.source);
        let spec = args.spec.display().to_string();
        let subject = report::Subject {
            contract: &contract,
            source: &source,
            spec: &spec,
        };
        print!("{}", report::render(&subject, &result));
    }
    if result.status == Status::Proved {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Verify(args) => verify(&args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_source_and_the_contract() {
        assert_eq!(source_name(Path::new("./src/Owner.sol")), "src/Owner.sol");
        assert_eq!(source_name(Path::new("/abs/Owner.sol")), "/abs/Owner.sol");
        let args = Cli::parse_from(["ratsol", "verify", "src/Owner.sol", "--spec", "s.spec"]);
        let Command::Verify(args) = args.command;
        assert_eq!(contract_name(&args).as_deref(), Some("Owner"));
        let args = Cli::parse_from([
            "ratsol",
            "verify",
            "src/Owner.sol",
            "--spec",
            "s.spec",
            "--contract",
            "Other",
        ]);
        let Command::Verify(args) = args.command;
        assert_eq!(contract_name(&args).as_deref(), Some("Other"));
    }
}
