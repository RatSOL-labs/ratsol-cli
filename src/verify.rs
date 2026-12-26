//! `ratsol verify`: compiling a contract, running the Lean core on it and reporting the result.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::paths::{Home, variable};
use crate::result::{Status, VerifyResult};
use crate::{cvc5, lean, report, solc};

#[derive(clap::Args)]
pub struct VerifyArgs {
    /// The Solidity source file.
    source: PathBuf,

    /// The specification file (.spec).
    #[arg(long)]
    spec: PathBuf,

    /// The contract to verify. Defaults to the source file's name without its extension.
    #[arg(long)]
    contract: Option<String>,

    /// The solc 0.8.39 binary. Defaults to $RATSOL_SOLC, then to the one `ratsol setup` installed,
    /// then to solc-select's copy of 0.8.39.
    #[arg(long)]
    solc: Option<PathBuf>,

    /// The cvc5 1.5.0 binary, to look for a counterexample when the proof leaves goals open.
    /// Defaults to $RATSOL_CVC5, then to the one `ratsol setup` installed, then to cvc5 on PATH if
    /// it is the official 1.5.0 binary.
    #[arg(long)]
    cvc5: Option<PathBuf>,

    /// A built checkout of ratsol-lean. Defaults to $RATSOL_LEAN_DIR, then to the core `ratsol
    /// setup` installed.
    #[arg(long)]
    lean_dir: Option<PathBuf>,

    /// Print the result as JSON (schema/verify-result.v1.schema.json in ratsol-lean).
    #[arg(long)]
    json: bool,

    /// Keep the working directory (solc's output, the Lean file) and print its path.
    #[arg(long)]
    keep_work_dir: bool,

    /// The heartbeat limit for the proof (Lean's maxHeartbeats); 0 means no limit.
    #[arg(long, default_value_t = 10_000_000)]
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

/// The cvc5 for the core to ask for counterexamples, as an absolute path, or why there is none. A
/// cvc5 given with `--cvc5` or `RATSOL_CVC5`, or installed in `home`, must be the pinned binary; one
/// found on `PATH` is left out if it is not.
fn solver(args: &VerifyArgs, home: Option<&Home>) -> Result<Result<PathBuf, String>, String> {
    let found = cvc5::locate(
        args.cvc5.as_deref(),
        variable("RATSOL_CVC5"),
        home.map(Home::cvc5),
        std::env::var_os("PATH").as_deref(),
    );
    let path = match found {
        None => {
            return Ok(Err(format!(
                "no cvc5 {} found: run `ratsol setup`, pass --cvc5, set RATSOL_CVC5, or put the \
                 official binary on PATH",
                cvc5::VERSION
            )));
        }
        Some((path, cvc5::Found::Chosen)) => {
            cvc5::check(&path)?;
            path
        }
        Some((path, cvc5::Found::OnPath)) => match cvc5::check(&path) {
            Ok(()) => path,
            Err(e) => return Ok(Err(format!("the cvc5 on PATH is left out: {e}"))),
        },
    };
    std::fs::canonicalize(&path)
        .map(Ok)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// The pinned solc: `flag` (`--solc`), else `RATSOL_SOLC`, else the one installed in `home`, else
/// solc-select's copy.
pub fn pinned_solc(flag: Option<&Path>, home: Option<&Home>) -> Result<PathBuf, String> {
    let path = solc::locate(
        flag,
        variable("RATSOL_SOLC"),
        home.map(Home::solc),
        variable("HOME").as_deref(),
    )?;
    solc::check(&path)?;
    Ok(path)
}

/// Compiles `source`, whose text is `content`, with `solc_path` and writes solc's output into
/// `work`. Returns the output's path.
pub fn compile(
    solc_path: &Path,
    source: &Path,
    content: &str,
    work: &Path,
) -> Result<PathBuf, String> {
    let settings = solc::Settings::default();
    let input = solc::standard_json_input(&source_name(source), content, &settings);
    let output = solc::compile(solc_path, &input, &source_dir()?, &settings.allowed)?;
    let path = work.join("solc-output.json");
    std::fs::write(&path, output).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// The directory solc runs in, from which the names of the sources in its output are paths.
pub fn source_dir() -> Result<PathBuf, String> {
    std::env::current_dir().map_err(|e| format!("cannot find the working directory: {e}"))
}

/// The text of the source file `path`.
pub fn read_source(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// What `run_verify` returns: the core's result, parsed and as written, and why no counterexample
/// could be looked for, if none could.
type CoreResult = (VerifyResult, String, Option<String>);

/// Compiles the contract with the pinned solc, runs the Lean core on the output and returns its
/// result, or why it could not.
fn run_verify(args: &VerifyArgs, contract: &str, work: &Path) -> Result<CoreResult, String> {
    let home = Home::from_env().ok();
    let solc_path = pinned_solc(args.solc.as_deref(), home.as_ref())?;
    let cvc5 = solver(args, home.as_ref())?;
    let lean_dir = lean::locate(
        args.lean_dir.as_deref(),
        variable("RATSOL_LEAN_DIR"),
        home.as_ref().map(Home::lean_core),
    )?;
    let content = read_source(&args.source)?;
    let spec = std::fs::canonicalize(&args.spec)
        .map_err(|e| format!("cannot read {}: {e}", args.spec.display()))?;

    let solc_output = compile(&solc_path, &args.source, &content, work)?;
    let lean_work = work.join("lean");
    std::fs::create_dir(&lean_work)
        .map_err(|e| format!("cannot create {}: {e}", lean_work.display()))?;

    let output = work.join("result.json");
    let request = lean::Request {
        solc_output: &solc_output,
        source_dir: &source_dir()?,
        contract,
        spec: &spec,
        work_dir: &lean_work,
        output: &output,
        max_heartbeats: args.max_heartbeats,
        cvc5: cvc5.as_deref().ok(),
    };
    let text = lean::run(&lean_dir, &lean::arguments(&request), &output)?;
    let result = VerifyResult::parse(&text)?;
    Ok((result, text, cvc5.err()))
}

pub fn verify(args: &VerifyArgs) -> ExitCode {
    let contract = contract_name(args).unwrap_or_default();
    let work = tempfile::Builder::new().prefix("ratsol-verify-").tempdir();
    let (result, raw, no_search) = match &work {
        Err(e) => (
            VerifyResult::error(format!("cannot create a working directory: {e}")),
            None,
            None,
        ),
        Ok(work) => match run_verify(args, &contract, work.path()) {
            Ok((result, raw, no_search)) => (result, Some(raw), no_search),
            Err(reason) => (VerifyResult::error(reason), None, None),
        },
    };
    if result.status == Status::Unknown
        && result.has_open_goals()
        && let Some(why) = no_search
    {
        eprintln!("no counterexample was looked for: {why}");
    }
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

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Parser)]
    struct Verify {
        #[command(flatten)]
        args: VerifyArgs,
    }

    /// The arguments in `args`, which follow `ratsol verify`.
    fn parse(args: &[&str]) -> VerifyArgs {
        Verify::parse_from([&["verify"], args].concat()).args
    }

    #[test]
    fn names_the_source_and_the_contract() {
        assert_eq!(source_name(Path::new("./src/Owner.sol")), "src/Owner.sol");
        assert_eq!(source_name(Path::new("/abs/Owner.sol")), "/abs/Owner.sol");
        let args = parse(&["src/Owner.sol", "--spec", "s.spec"]);
        assert_eq!(contract_name(&args).as_deref(), Some("Owner"));
        let args = parse(&["src/Owner.sol", "--spec", "s.spec", "--contract", "Other"]);
        assert_eq!(contract_name(&args).as_deref(), Some("Other"));
    }
}
