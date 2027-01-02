//! `ratsol`: the command-line interface of Ratsol.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod cvc5;
mod doctor;
mod files;
mod foundry;
mod init;
mod install;
mod lean;
mod lean_core;
mod paths;
mod project;
mod releases;
mod report;
mod result;
mod setup;
mod skipped;
mod solc;
mod sources;
mod spec_new;
mod specs;
mod verify;

use init::InitArgs;
use paths::{Home, variable};
use project::Project;
use verify::{VerifyArgs, compile, find_solc, project_in, project_of, verify, working_dir};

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
    /// Set a directory up as a project.
    ///
    /// Writes a foundry.toml with the compiler settings that `ratsol verify` needs, or adds the ones
    /// that are missing to the one that is there, and writes a ratsol.toml and the directory spec/ for
    /// specifications. Then lists the contracts without a specification. Never overwrites a file or
    /// changes a setting that is there: a setting that `ratsol verify` rejects gives a warning. Exits
    /// with 0 if everything is in place, also with a warning, and with 1 otherwise.
    Init(InitArgs),

    /// Verify contracts against their specifications.
    ///
    /// With a source file, verifies one contract. Without one, verifies every contract of the
    /// Foundry project around the working directory that has a specification.
    ///
    /// Compiles each contract once via IR, with the solc (0.8.20 to 0.8.39), optimizer and remappings of
    /// the project's foundry.toml, for the EVM version cancun, or shanghai with a solc before 0.8.24,
    /// which does not know cancun. Then asks the Lean core (ratsol-lean)
    /// to prove that the contract's Yul meets the specification. If the proof leaves goals open, the
    /// core asks the pinned cvc5 (1.5.0) for a counterexample and replays it. Exits with 0 if every
    /// result is PROVED and, for a project, nothing was skipped that --allow-skipped does not allow,
    /// and with 1 otherwise.
    Verify(VerifyArgs),

    /// Work with specifications.
    #[command(subcommand)]
    Spec(SpecCommand),

    /// Install what `ratsol verify` needs.
    ///
    /// Installs into $RATSOL_HOME (~/.ratsol by default) the Lean core (ratsol-lean) at the commit
    /// this version of the command is made for, built with elan and Lake, and the official solc and
    /// cvc5 1.5.0 binaries, checked by their SHA-256. The solc is the release that the foundry.toml of
    /// the project around the working directory sets, or 0.8.39. Running it again redoes only what is
    /// missing or wrong.
    Setup(SetupArgs),

    /// Check what `ratsol verify` uses.
    ///
    /// Prints where the Lean core, Lean, solc, cvc5 and Foundry's forge are, their versions, and
    /// whether each is right: the core at its commit and built, the binaries by their SHA-256, and
    /// solc as the release that the project around the working directory needs.
    /// Exits with 1 if any is missing or wrong, except forge, which is optional.
    Doctor,
}

#[derive(clap::Args)]
struct SetupArgs {
    /// Build the core in this checkout of ratsol-lean, instead of installing the Lean core.
    #[arg(long)]
    lean_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum SpecCommand {
    /// Write a skeleton specification for a contract to spec/<CONTRACT>.spec in the project.
    ///
    /// Compiles the contract with solc and asks the Lean core, both found as `ratsol
    /// verify` finds them, for a skeleton: a block for every function a call reaches by selector,
    /// public getters included, each with a TODO comment in place of its clauses. Never overwrites
    /// a file, and writes only a .spec file inside the project. Exits with 0 if the file was written
    /// and with 1 otherwise.
    New(SpecNewArgs),
}

#[derive(clap::Args)]
struct SpecNewArgs {
    /// The contract to specify.
    contract: String,

    /// The source file that holds the contract. Defaults to the only file in the project's source
    /// directory that declares it.
    #[arg(long)]
    source: Option<PathBuf>,
}

/// Exits with 1 and prints why if `done` is an error.
fn exit(done: Result<(), String>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Writes a skeleton specification for the contract and returns the file's path, from the project's
/// root if that is the working directory.
fn run_spec_new(args: &SpecNewArgs) -> Result<PathBuf, String> {
    let dir = working_dir()?;
    let (project, given) = match &args.source {
        Some(source) => project_of(source).map(|(project, name)| (project, Some(name)))?,
        None => {
            let project = project_in(&dir)?.unwrap_or_else(|| Project::none(&dir));
            let listed = project.listed_source(&args.contract);
            (project, listed)
        }
    };
    let from_root = spec_new::destination(
        &project.root,
        &project.spec_of(&args.contract, given.as_deref()),
    )?;
    let path = if project.root == dir {
        from_root
    } else {
        project.root.join(from_root)
    };
    files::check_free(&path)?;
    let source = match given {
        Some(source) => source,
        None => project.source_of(
            &args.contract,
            &project.declared()?,
            "pass the one to use with --source",
        )?,
    };
    let home = Home::from_env().ok();
    let solc = find_solc(None, home.as_ref(), &project)?;
    let lean_dir = lean::locate(
        None,
        variable("RATSOL_LEAN_DIR"),
        home.as_ref().map(Home::lean_core),
    )?;
    let work = tempfile::Builder::new()
        .prefix("ratsol-spec-new-")
        .tempdir()
        .map_err(|e| format!("cannot create a working directory: {e}"))?;
    let solc_output = compile(&solc, &project, &source, work.path())?;
    let output = work.path().join("result.json");
    let request = lean::spec_new_arguments(&solc_output, &project.root, &args.contract, &output);
    let text = spec_new::parse(&lean::run(&lean_dir, &request, &output)?)?;
    files::write_new(&path, &text)?;
    Ok(path)
}

fn spec_new(args: &SpecNewArgs) -> ExitCode {
    match run_spec_new(args) {
        Ok(path) => {
            println!("created  {}", path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Init(args) => exit(init::run(&args)),
        Command::Verify(args) => verify(&args),
        Command::Spec(SpecCommand::New(args)) => spec_new(&args),
        Command::Doctor => exit(Home::from_env().and_then(|home| doctor::run(&home))),
        Command::Setup(args) => {
            exit(Home::from_env().and_then(|home| setup::run(&home, args.lean_dir.as_deref())))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn reads_spec_new() {
        let args = Cli::parse_from(["ratsol", "spec", "new", "C", "--source", "src/a.sol"]);
        let Command::Spec(SpecCommand::New(args)) = args.command else {
            panic!("not spec new")
        };
        assert_eq!(args.contract, "C");
        assert_eq!(args.source.as_deref(), Some(Path::new("src/a.sol")));
    }
}
