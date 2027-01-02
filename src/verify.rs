//! `ratsol verify`: compiling a contract, running the Lean core on it and reporting the result, for
//! one source file or for every specified contract of a project.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::paths::{Home, find_program, variable};
use crate::project::{self, Project, Target};
use crate::releases::Release;
use crate::report::Note;
use crate::result::{Contract, ProjectResult, Status, VerifyResult};
use crate::skipped::{Allowed, Kind, Skipped};
use crate::sources::Declared;
use crate::{cvc5, foundry, lean, lean_core, releases, report, solc};

#[derive(clap::Args)]
pub struct VerifyArgs {
    /// The Solidity source file. Without one, every contract of the project that has a
    /// specification is verified, or those that ratsol.toml lists.
    source: Option<PathBuf>,

    /// The specification file (.spec). Defaults to spec/<CONTRACT>.spec in the project.
    #[arg(long, requires = "source")]
    spec: Option<PathBuf>,

    /// The contract to verify. Defaults to the source file's name without its extension.
    #[arg(long, requires = "source")]
    contract: Option<String>,

    /// The solc binary: the official one of a release from 0.8.20 to 0.8.39, and of the one that
    /// foundry.toml sets, if it sets one. Defaults to $RATSOL_SOLC, then to the one `ratsol setup`
    /// installed, then to solc-select's copy.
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

    /// Print the result as JSON (schema/verify-result.v1.schema.json in ratsol-lean), or without a
    /// source file, the results of the project (schema/project-result.v2.schema.json in ratsol-cli).
    #[arg(long)]
    json: bool,

    /// A file or directory that the verification of a project may skip, from the working directory.
    /// Give the option once for each path. Without it, the command fails if it skipped a
    /// specification, a contract with the name of a verified one, or a directory that may have one.
    /// What is allowed is still reported. Nothing in the project can allow it instead.
    #[arg(long, value_name = "PATH", conflicts_with = "source")]
    allow_skipped: Vec<PathBuf>,

    /// Keep the working directory (solc's output, the Lean file) and print its path.
    #[arg(long)]
    keep_work_dir: bool,

    /// The heartbeat limit for the proof (Lean's maxHeartbeats); 0 means no limit. Defaults to
    /// verify.max_heartbeats in ratsol.toml, then to 10000000.
    #[arg(long)]
    max_heartbeats: Option<u64>,
}

/// The heartbeat limit if neither the command line nor the project gives one.
const DEFAULT_MAX_HEARTBEATS: u64 = 10_000_000;

/// The name of a source file that is in no project: the path as given, without a leading `./`.
fn source_name(path: &Path) -> String {
    let name = path.display().to_string();
    name.strip_prefix("./").map(str::to_string).unwrap_or(name)
}

/// The contract to verify: `--contract`, else the source file's name without its extension.
fn contract_name(args: &VerifyArgs, source: &Path) -> String {
    args.contract.clone().unwrap_or_else(|| {
        source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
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

/// A solc binary that was found and checked.
pub struct Solc {
    path: PathBuf,
    release: &'static Release,
}

/// The solc to compile `project` with: `flag` (`--solc`), else `RATSOL_SOLC`, else the one installed in
/// `home`, else solc-select's copy. It must be the release the project sets. If it sets none, one that
/// is given may be any supported release, and the latest is looked for otherwise.
pub fn find_solc(
    flag: Option<&Path>,
    home: Option<&Home>,
    project: &Project,
) -> Result<Solc, String> {
    let settings = project.settings.as_ref().map_err(String::clone)?;
    let release = settings.solc.unwrap_or_else(releases::latest);
    let path = solc::locate(
        flag,
        variable("RATSOL_SOLC"),
        home.map(|home| home.solc(release)),
        variable("HOME").as_deref(),
        release,
    )?;
    let release = solc::check(&path, settings.solc)?;
    foundry::check_release(settings, release)?;
    Ok(Solc { path, release })
}

/// What a verification runs, found and checked.
struct Tools {
    solc: Solc,
    /// The cvc5 to look for counterexamples with, or why there is none.
    cvc5: Result<PathBuf, String>,
    lean_dir: PathBuf,
}

impl Tools {
    fn find(args: &VerifyArgs, project: &Project) -> Result<Tools, String> {
        let home = Home::from_env().ok();
        Ok(Tools {
            solc: find_solc(args.solc.as_deref(), home.as_ref(), project)?,
            cvc5: solver(args, home.as_ref())?,
            lean_dir: lean::locate(
                args.lean_dir.as_deref(),
                variable("RATSOL_LEAN_DIR"),
                home.as_ref().map(Home::lean_core),
            )?,
        })
    }
}

/// The project that `dir` is in, if it is in one, with the Foundry profile and the forge that the
/// environment gives.
pub fn project_in(dir: &Path) -> Result<Option<Project>, String> {
    let Some(root) = project::find_root(dir) else {
        return Ok(None);
    };
    let profile = foundry::chosen_profile();
    let forge = find_program("forge", std::env::var_os("PATH").as_deref());
    Project::read(&root, profile.as_deref(), forge.as_deref()).map(Some)
}

/// The project that holds the source file `path`, given from the working directory, and the file's
/// name in it. A file that is not in the project of the working directory, or that has none, is
/// named by its path as given, and compiled with the default settings.
pub fn project_of(path: &Path) -> Result<(Project, PathBuf), String> {
    let dir = working_dir()?;
    if let Some(project) = project_in(&dir)?
        && let Some(name) = project.source_name(&dir, path)
    {
        return Ok((project, name));
    }
    Ok((Project::none(&dir), source_name(path).into()))
}

/// Compiles `source`, named from the root of `project`, with `solc` and the project's settings,
/// and writes solc's output into `work`. Returns the output's path.
pub fn compile(
    solc: &Solc,
    project: &Project,
    source: &Path,
    work: &Path,
) -> Result<PathBuf, String> {
    let settings = project.settings.as_ref().map_err(String::clone)?;
    let content = std::fs::read_to_string(project.root.join(source))
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    let input = solc::standard_json_input(
        &source.display().to_string(),
        &content,
        solc.release,
        settings,
    );
    let output = solc::compile(&solc.path, &input, &project.root, &settings.allowed)?;
    let path = work.join("solc-output.json");
    std::fs::write(&path, output).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// The working directory.
pub fn working_dir() -> Result<PathBuf, String> {
    std::env::current_dir().map_err(|e| format!("cannot find the working directory: {e}"))
}

/// A contract to verify.
struct Job<'a> {
    project: &'a Project,
    contract: &'a str,
    /// The source file, from the project's root.
    source: &'a Path,
    /// The specification, absolute or from the working directory.
    spec: &'a Path,
}

/// A verification's result.
struct Outcome {
    result: VerifyResult,
    /// The result as the core wrote it, unless it is one of the CLI's own.
    raw: Option<String>,
}

impl Outcome {
    /// An ERROR result of the CLI's own.
    fn error(reason: String) -> Outcome {
        Outcome {
            result: VerifyResult::error(reason),
            raw: None,
        }
    }

    /// The JSON of the result.
    fn json(self) -> String {
        self.raw.unwrap_or_else(|| {
            serde_json::to_string_pretty(&self.result).expect("a result serializes") + "\n"
        })
    }
}

/// Compiles the contract, runs the Lean core on the output in the directory `work` and returns its
/// result, or why it could not.
fn run_in(args: &VerifyArgs, tools: &Tools, job: &Job, work: &Path) -> Result<Outcome, String> {
    let spec = std::fs::canonicalize(job.spec)
        .map_err(|e| format!("cannot read {}: {e}", job.spec.display()))?;
    let solc_output = compile(&tools.solc, job.project, job.source, work)?;
    let lean_work = work.join("lean");
    std::fs::create_dir(&lean_work)
        .map_err(|e| format!("cannot create {}: {e}", lean_work.display()))?;

    let output = work.join("result.json");
    let request = lean::Request {
        solc_output: &solc_output,
        source_dir: &job.project.root,
        contract: job.contract,
        spec: &spec,
        work_dir: &lean_work,
        output: &output,
        max_heartbeats: args
            .max_heartbeats
            .or(job.project.max_heartbeats)
            .unwrap_or(DEFAULT_MAX_HEARTBEATS),
        cvc5: tools.cvc5.as_deref().ok(),
    };
    let text = lean::run(&tools.lean_dir, &lean::arguments(&request), &output)?;
    Ok(Outcome {
        result: VerifyResult::parse(&text)?,
        raw: Some(text),
    })
}

/// Verifies `job` and returns the result. Prints on stderr what the result does not say: why no
/// counterexample was looked for, why an import may be missing, and the working directory if it is
/// kept.
fn run(args: &VerifyArgs, tools: &Result<Tools, String>, job: &Job) -> Outcome {
    let tools = match tools {
        Ok(tools) => tools,
        Err(e) => return Outcome::error(e.clone()),
    };
    let work = match tempfile::Builder::new().prefix("ratsol-verify-").tempdir() {
        Ok(work) => work,
        Err(e) => return Outcome::error(format!("cannot create a working directory: {e}")),
    };
    let outcome = run_in(args, tools, job, work.path()).unwrap_or_else(Outcome::error);
    let result = &outcome.result;
    if result.status == Status::Unknown
        && result.has_open_goals()
        && let Err(why) = &tools.cvc5
    {
        eprintln!("no counterexample was looked for: {why}");
    }
    if job.project.without_forge && result.has_missing_import() {
        eprintln!(
            "forge is not on PATH, so only the remappings in foundry.toml and remappings.txt were \
             used, not those Foundry infers from the libraries"
        );
    }
    if args.keep_work_dir {
        eprintln!("working directory: {}", work.keep().display());
    }
    outcome
}

/// What `ratsol.toml` changes about where a specification is: for each of `verified`, a contract and
/// its specification, the usual place if it is another one.
fn moved_specs<'a>(
    project: &Project,
    verified: impl IntoIterator<Item = (&'a str, &'a Path)>,
) -> Note {
    let mut items: Vec<_> = verified
        .into_iter()
        .filter_map(|(contract, spec)| {
            let usual = project.usual_spec(contract, spec)?;
            Some(format!(
                "{contract}: {}, not {}",
                spec.display(),
                usual.display()
            ))
        })
        .collect();
    items.dedup();
    Note {
        title: "Verified against a specification that is not at the usual place".into(),
        items,
    }
}

/// What the verification of `targets` passed over in the project, of whose contracts `declared` are
/// known.
fn skipped(
    project: &Project,
    declared: &[Declared],
    targets: &[Target],
    allowed: &Allowed,
) -> Vec<Skipped> {
    let specs = project.skipped(targets);
    let (namesakes, unsearched) = project.namesakes(declared, targets);
    let all = |kind, paths: Vec<PathBuf>| {
        paths
            .into_iter()
            .map(move |path| allowed.skipped(kind, &path))
    };
    let namesakes = namesakes.into_iter().map(|n| Skipped {
        contract: Some(n.contract),
        verified: Some(n.verified.display().to_string()),
        ..allowed.skipped(Kind::Contract, &n.other)
    });
    all(Kind::Specification, specs.specs)
        .chain(all(Kind::UnsearchedForSpecifications, specs.unsearched))
        .chain(namesakes)
        .chain(all(Kind::UnsearchedForContracts, unsearched))
        .collect()
}

/// What the results of `targets` do not say about the project: what was `skipped`, and what
/// `ratsol.toml` changes.
fn project_notes(
    project: &Project,
    targets: &[Target],
    skipped: &[Skipped],
    allowed: &Allowed,
) -> Vec<Note> {
    let of_kind = |kind, is_allowed| {
        let title = match kind {
            Kind::Specification => "Specifications that were not verified",
            Kind::UnsearchedForSpecifications => {
                "Not searched for specifications, outside the project or unreadable"
            }
            Kind::Contract => "Verified, but another contract has the same name",
            Kind::UnsearchedForContracts => {
                "Not searched for contracts of the same name, outside the project or unreadable"
            }
        };
        let skipped = skipped
            .iter()
            .filter(|s| s.kind == kind && s.allowed == is_allowed);
        let items = skipped.map(|s| match (&s.contract, &s.verified) {
            (Some(contract), Some(verified)) => {
                format!("{contract}: {verified}, not {}", s.shown())
            }
            _ => s.shown(),
        });
        Note {
            title: if is_allowed {
                format!("Allowed with --allow-skipped: {title}")
            } else {
                title.into()
            },
            items: items.collect(),
        }
    };
    let other_src = project
        .other_src()
        .map(|(src, foundry)| format!("{}, not {}", src.display(), foundry.display()));
    vec![
        Note {
            title: "Contracts were looked for in another directory than Foundry's".into(),
            items: other_src.into_iter().collect(),
        },
        of_kind(Kind::Specification, false),
        of_kind(Kind::UnsearchedForSpecifications, false),
        moved_specs(
            project,
            targets.iter().map(|t| (t.contract.as_str(), &*t.spec)),
        ),
        of_kind(Kind::Contract, false),
        of_kind(Kind::UnsearchedForContracts, false),
        of_kind(Kind::Specification, true),
        of_kind(Kind::UnsearchedForSpecifications, true),
        of_kind(Kind::Contract, true),
        of_kind(Kind::UnsearchedForContracts, true),
        Note {
            title: "Given with --allow-skipped, but nothing was skipped there".into(),
            items: allowed.unused(skipped),
        },
    ]
}

/// Why the command fails whatever the results are, if something in `skipped` is not allowed.
fn refusal(skipped: &[Skipped]) -> String {
    match skipped.iter().filter(|s| !s.allowed).count() {
        0 => String::new(),
        n => format!(
            "\nFailed, whatever the results are: {n} skipped without permission, as listed above. \
             Have each verified, or allow it with --allow-skipped <file or directory>.\n"
        ),
    }
}

/// Prints `notes` and then `last` at the end of the report, unless the output is JSON, which has no
/// place for all of them, and on stderr, so that they are seen when the output goes to a file. A
/// terminal that shows both gets them once.
fn print_notes(args: &VerifyArgs, notes: &[Note], last: &str) {
    let text = report::render_notes(notes) + last;
    if !args.json {
        print!("{text}");
    }
    if args.json || !(std::io::stdout().is_terminal() && std::io::stderr().is_terminal()) {
        eprint!("{}", text.trim_start());
    }
}

/// Verifies the contract in the source file `source`.
fn verify_source(args: &VerifyArgs, source: &Path) -> ExitCode {
    let contract = contract_name(args, source);
    let mut notes = Vec::new();
    let (name, spec, outcome) = match project_of(source) {
        Err(e) => {
            let spec = args.spec.clone().unwrap_or_default();
            (source_name(source).into(), spec, Outcome::error(e))
        }
        Ok((project, name)) => {
            let by_convention = project.spec_of(&contract, Some(&name));
            if args.spec.is_none() {
                notes.push(moved_specs(&project, [(&*contract, &*by_convention)]));
            }
            let path = match &args.spec {
                Some(spec) => spec.clone(),
                None => project.root.join(&by_convention),
            };
            let outcome = if let Err(e) = std::fs::metadata(project.root.join(&name)) {
                Outcome::error(format!("cannot read {}: {e}", name.display()))
            } else if args.spec.is_none() && !path.is_file() {
                Outcome::error(format!(
                    "{contract} has no specification at {}: write one, or pass --spec",
                    by_convention.display()
                ))
            } else {
                let job = Job {
                    project: &project,
                    contract: &contract,
                    source: &name,
                    spec: &path,
                };
                run(args, &Tools::find(args, &project), &job)
            };
            (name, args.spec.clone().unwrap_or(by_convention), outcome)
        }
    };
    let proved = outcome.result.status == Status::Proved;
    if args.json {
        print!("{}", outcome.json());
    } else {
        let subject = report::Subject {
            contract: &contract,
            source: &name.display().to_string(),
            spec: &spec.display().to_string(),
        };
        print!("{}", report::render(&subject, &outcome.result));
    }
    print_notes(args, &notes, "");
    exit_code(proved)
}

/// 0 if everything is `proved`, else 1.
fn exit_code(proved: bool) -> ExitCode {
    if proved {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Verifies `target` of `project`, and prints its report unless the result is to be JSON.
fn verify_target(
    args: &VerifyArgs,
    tools: &Result<Tools, String>,
    project: &Project,
    target: &Target,
) -> Outcome {
    let spec = target.spec.display().to_string();
    let source = match &target.source {
        Ok(source) => source,
        Err(e) => {
            let outcome = Outcome::error(format!("{spec}: {e}"));
            if !args.json {
                println!("{}", report::render_without_contract(&spec, e));
            }
            return outcome;
        }
    };
    let job = Job {
        project,
        contract: &target.contract,
        source,
        spec: &project.root.join(&target.spec),
    };
    let mut outcome = run(args, tools, &job);
    let source = source.display().to_string();
    if !args.json {
        let subject = report::Subject {
            contract: &target.contract,
            source: &source,
            spec: &spec,
        };
        println!("{}", report::render(&subject, &outcome.result));
    }
    if outcome.raw.is_none() {
        // among other results, one of the CLI's own must say what it is about
        outcome.result.contract = Some(Contract {
            source,
            name: target.contract.clone(),
        });
    }
    outcome
}

/// Verifies the contracts of `project`. Returns whether there is one, every one is proved and nothing
/// was passed over that is not `allowed`, or why nothing could be verified.
fn verify_project(args: &VerifyArgs, project: &Project, allowed: &Allowed) -> Result<bool, String> {
    let declared = project.declared()?;
    let targets = project.targets(&declared)?;
    let unspecified = project.unspecified(&declared, &targets);
    if targets.is_empty() {
        eprintln!(
            "no contract of the project has a specification: start one with `ratsol spec new \
             <CONTRACT>`"
        );
    }
    let tools = Tools::find(args, project);
    let mut statuses = Vec::new();
    let mut results = Vec::new();
    for target in &targets {
        let outcome = verify_target(args, &tools, project, target);
        statuses.push(outcome.result.status);
        if args.json {
            results.push((outcome.result.status, outcome.json()));
        }
    }
    let skipped = skipped(project, &declared, &targets, allowed);
    let notes = project_notes(project, &targets, &skipped, allowed);
    let refusal = refusal(&skipped);
    if args.json {
        print_notes(args, &notes, &refusal);
        let core = tools.ok().and_then(|t| lean_core::head(&t.lean_dir));
        let unspecified = unspecified.into_iter().map(|d| Contract {
            source: d.source.display().to_string(),
            name: d.name.clone(),
        });
        let result = ProjectResult::new(core, results, unspecified.collect(), skipped)?;
        print_json(&result);
        return Ok(result.ok);
    }
    if !statuses.is_empty() {
        println!("{}", report::count(&statuses));
    }
    let unspecified = unspecified
        .iter()
        .map(|d| format!("{} ({})", d.name, d.source.display()));
    let unspecified = Note {
        title: "Not verified, without a specification".into(),
        items: unspecified.collect(),
    };
    print!("{}", report::render_notes(&[unspecified]));
    print_notes(args, &notes, &refusal);
    Ok(!statuses.is_empty()
        && statuses.iter().all(|s| *s == Status::Proved)
        && skipped.iter().all(|s| s.allowed))
}

fn print_json(result: &ProjectResult) {
    let text = serde_json::to_string_pretty(result).expect("a result serializes");
    println!("{text}");
}

pub fn verify(args: &VerifyArgs) -> ExitCode {
    if let Some(source) = &args.source {
        return verify_source(args, source);
    }
    let found = working_dir().and_then(|dir| Ok((project_in(&dir)?, dir)));
    let project = match found {
        Ok((Some(project), dir)) => match Allowed::new(&project.root, &dir, &args.allow_skipped) {
            Ok(allowed) => Ok((project, allowed)),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
        },
        Ok((None, _)) => {
            eprintln!(
                "error: there is no foundry.toml or ratsol.toml in this directory or above it: run \
                 ratsol verify in a project, or give it a source file"
            );
            return ExitCode::from(2);
        }
        Err(e) => Err(e),
    };
    match project.and_then(|(project, allowed)| verify_project(args, &project, &allowed)) {
        Ok(proved) => exit_code(proved),
        Err(e) => {
            eprintln!("error: {e}");
            if args.json {
                let error = Outcome::error(e);
                let results = vec![(Status::Error, error.json())];
                let result = ProjectResult::new(None, results, vec![], vec![]);
                print_json(&result.expect("the result is JSON"));
            }
            ExitCode::FAILURE
        }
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
        assert_eq!(contract_name(&args, Path::new("src/Owner.sol")), "Owner");
        let args = parse(&["src/Owner.sol", "--spec", "s.spec", "--contract", "Other"]);
        assert_eq!(contract_name(&args, Path::new("src/Owner.sol")), "Other");
    }

    #[test]
    fn needs_a_source_for_the_options_about_one() {
        assert_eq!(parse(&[]).source, None);
        for args in [["--spec", "s.spec"], ["--contract", "C"]] {
            assert!(Verify::try_parse_from([&["verify"], &args[..]].concat()).is_err());
        }
    }
}
