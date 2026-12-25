//! The Lean core `ratsol setup` installs: ratsol-lean at one exact commit, built.
//!
//! The commit is part of this command, so that the command and the core that states and checks the
//! theorems always belong together. A tag could be moved; a commit cannot change.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// Where the core comes from.
const REPOSITORY: &str = "https://github.com/RatSOL-labs/ratsol-lean";

/// The commit of ratsol-lean that this version of the command runs.
pub const COMMIT: &str = "30f05de17b70b86952f5faf927197cece6611606";

/// The Lake targets that `ratsol verify` needs: the executable it runs, with the solver, and the
/// library. The executable does not import every module of the library that the proofs it writes do.
const TARGETS: [&str; 2] = ["ratsol-core", "Ratsol"];

/// The variables that point git at another repository than the one it is run for, as they do in a
/// git hook. Lake runs git too, for the core's dependencies.
const GIT_VARIABLES: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
];

/// `program`, to run in `dir`.
fn command(program: impl AsRef<OsStr>, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(dir);
    for variable in GIT_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// git on the repository whose top directory is `dir`, never on one that `dir` is inside of.
fn git(dir: &Path) -> Command {
    let mut git = command("git", dir);
    // relative to `dir`, where it runs
    git.args(["--git-dir", ".git", "--work-tree", "."]);
    git
}

/// Runs `command`, which prints its progress itself; `what` names it in an error.
fn run(command: &mut Command, what: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("cannot run {what}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed ({status})"))
    }
}

/// The commit checked out in `dir`, if it is the top directory of a git repository with one.
pub fn head(dir: &Path) -> Option<String> {
    let out = git(dir).args(["rev-parse", "HEAD"]).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Whether every file of the commit checked out in `dir` is as the commit has it.
fn is_unmodified(dir: &Path) -> bool {
    git(dir)
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .is_ok_and(|out| out.status.success() && out.stdout.is_empty())
}

/// Whether `dir` holds the core's sources at `COMMIT`, unmodified.
pub fn is_pinned(dir: &Path) -> bool {
    head(dir).as_deref() == Some(COMMIT) && is_unmodified(dir)
}

/// Whether every dependency in the manifest of the core in `dir` is there, at the manifest's commit.
fn has_dependencies(dir: &Path) -> bool {
    let manifest = std::fs::read_to_string(dir.join("lake-manifest.json")).ok();
    let manifest: Option<Value> = manifest.and_then(|text| serde_json::from_str(&text).ok());
    let packages = manifest.as_ref().and_then(|m| m["packages"].as_array());
    packages.is_some_and(|packages| {
        packages.iter().all(|package| {
            // a name that is not a plain identifier is written in guillemets
            let name = package["name"].as_str().unwrap_or_default();
            let name = name.trim_matches(['«', '»']);
            let commit = head(&dir.join(".lake").join("packages").join(name));
            commit.is_some() && commit.as_deref() == package["rev"].as_str()
        })
    })
}

/// Whether the core in `dir` is built and up to date with its sources. Changes nothing.
pub fn is_built(dir: &Path) -> bool {
    // even with `--no-build`, Lake first fetches the dependencies that are not there
    has_dependencies(dir)
        && command("lake", dir)
            .args(["build", "--no-build"])
            .args(TARGETS)
            .output()
            .is_ok_and(|out| out.status.success())
}

/// The version of Lean that the core in `dir` is pinned to, as in `4.37.1`.
pub fn wanted_lean(dir: &Path) -> Option<String> {
    let toolchain = std::fs::read_to_string(dir.join("lean-toolchain")).ok()?;
    let (_, version) = toolchain.trim().rsplit_once(":v")?;
    Some(version.to_string())
}

/// The version of Lean that `lean` runs in `dir`; elan's `lean` chooses it by the directory.
pub fn lean_version(lean: &Path, dir: &Path) -> Option<String> {
    let out = command(lean, dir).arg("--version").output().ok()?;
    parse_lean_version(&String::from_utf8_lossy(&out.stdout))
}

/// The version in what `lean --version` prints: `Lean (version 4.37.1, …)`.
fn parse_lean_version(printed: &str) -> Option<String> {
    let (_, rest) = printed.split_once("(version ")?;
    let (version, _) = rest.split_once(',')?;
    Some(version.to_string())
}

/// Builds the core in `dir`, with Mathlib from its build cache.
pub fn build(dir: &Path) -> Result<(), String> {
    run(
        command("lake", dir).args(["exe", "cache", "get"]),
        "lake exe cache get",
    )?;
    run(
        command("lake", dir).arg("build").args(TARGETS),
        "lake build",
    )
}

/// The file in which `install` records, as its last step, the commit it built in `dir`.
fn record(dir: &Path) -> PathBuf {
    dir.join(".lake").join("ratsol-commit")
}

/// Whether `install` finished in `dir`, for `COMMIT`. Reads one file: `is_pinned` and `is_built`
/// look at the sources and the build themselves.
pub fn is_installed(dir: &Path) -> bool {
    std::fs::read_to_string(record(dir)).is_ok_and(|commit| commit == COMMIT)
}

/// Checks out `COMMIT` in `dir`, over whatever is there. What was built there stays, for Lake to
/// reuse.
fn fetch(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    run(command("git", dir).args(["init", "--quiet"]), "git init")?;
    run(
        git(dir).args(["fetch", "--quiet", "--depth", "1", REPOSITORY, COMMIT]),
        "git fetch",
    )?;
    run(
        git(dir).args(["checkout", "--quiet", "--force", "--detach", COMMIT]),
        "git checkout",
    )
}

/// Installs the core in `dir`: the steps that are not done yet, or not right. Returns whether there
/// were any.
pub fn install(dir: &Path) -> Result<bool, String> {
    let (pinned, installed) = (is_pinned(dir), is_installed(dir));
    if pinned && installed && is_built(dir) {
        return Ok(false);
    }
    if installed {
        std::fs::remove_file(record(dir))
            .map_err(|e| format!("cannot change {}: {e}", dir.display()))?;
    }
    if !pinned {
        println!("lean core: fetching ratsol-lean at {COMMIT}");
        fetch(dir)?;
    }
    if !is_built(dir) {
        println!("lean core: building; the first build takes a while");
        build(dir)?;
    }
    std::fs::write(record(dir), COMMIT)
        .map_err(|e| format!("cannot write to {}: {e}", dir.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository in `dir` with one commit of the file `a`.
    fn repository(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("a"), "1").unwrap();
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.org"];
        for args in [
            &["init", "--quiet"][..],
            &["add", "a"],
            &["-c", "commit.gpgsign=false", "commit", "-qm", "a"],
        ] {
            let mut git = command("git", dir);
            assert!(git.args(identity).args(args).status().unwrap().success());
        }
    }

    #[test]
    fn reads_the_commit_and_changes_to_it() {
        let dir = tempfile::tempdir().unwrap();
        repository(dir.path());
        let commit = head(dir.path()).unwrap();
        assert_eq!(commit.len(), COMMIT.len());
        assert!(is_unmodified(dir.path()));
        std::fs::write(dir.path().join("untracked"), "").unwrap();
        assert!(is_unmodified(dir.path()));
        std::fs::write(dir.path().join("a"), "2").unwrap();
        assert!(!is_unmodified(dir.path()));
        assert!(!is_pinned(dir.path()));
    }

    #[test]
    fn reads_a_repository_named_by_a_relative_path() {
        let dir = tempfile::Builder::new().tempdir_in(".").unwrap();
        repository(dir.path());
        let relative = Path::new(dir.path().file_name().unwrap());
        assert!(head(relative).is_some());
        assert!(is_unmodified(relative));
    }

    #[test]
    fn ignores_a_repository_around_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        repository(dir.path());
        let inside = dir.path().join("lean");
        assert_eq!(head(&inside), None);
        std::fs::create_dir(&inside).unwrap();
        assert_eq!(head(&inside), None);
        assert!(!is_unmodified(&inside));
    }

    #[test]
    fn needs_every_dependency_at_its_commit() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!has_dependencies(dir.path()));
        let package = dir.path().join(".lake").join("packages").join("a-b");
        let manifest = |commit: &str| {
            let text = serde_json::json!({ "packages": [{ "name": "«a-b»", "rev": commit }] });
            std::fs::write(dir.path().join("lake-manifest.json"), text.to_string()).unwrap();
        };
        manifest(COMMIT);
        assert!(!has_dependencies(dir.path()));
        repository(&package);
        assert!(!has_dependencies(dir.path()));
        manifest(&head(&package).unwrap());
        assert!(has_dependencies(dir.path()));
    }

    #[test]
    fn reads_lean_versions() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(wanted_lean(dir.path()), None);
        let toolchain = "leanprover/lean4:v4.37.1\n";
        std::fs::write(dir.path().join("lean-toolchain"), toolchain).unwrap();
        assert_eq!(wanted_lean(dir.path()).as_deref(), Some("4.37.1"));
        let printed = "Lean (version 4.37.1, arm64-apple-darwin24.6.0, commit 6be762c, Release)";
        assert_eq!(parse_lean_version(printed).as_deref(), Some("4.37.1"));
        assert_eq!(parse_lean_version("error: no such command"), None);
    }

    #[test]
    fn is_installed_once_the_commit_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_installed(dir.path()));
        assert!(!is_built(dir.path()));
        std::fs::create_dir(dir.path().join(".lake")).unwrap();
        std::fs::write(record(dir.path()), "another").unwrap();
        assert!(!is_installed(dir.path()));
        std::fs::write(record(dir.path()), COMMIT).unwrap();
        assert!(is_installed(dir.path()));
    }
}
