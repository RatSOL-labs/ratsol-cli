//! `ratsol doctor`: checking what `ratsol verify` uses.
//!
//! It looks for each dependency where `ratsol verify` does, so what it reports is what a proof
//! runs with, whether `ratsol setup` installed it or the environment names another copy.

use std::path::{Path, PathBuf};

use crate::paths::{Home, find_program, variable};
use crate::releases::{self, Release};
use crate::verify::working_dir;
use crate::{cvc5, lean, lean_core, project, solc};

/// One dependency, as a line of the report.
#[derive(Debug, PartialEq, Eq)]
struct Line {
    name: &'static str,
    /// Where it is, or should be.
    path: Option<PathBuf>,
    version: String,
    state: String,
    /// What is wrong with it, for a dependency that is missing or wrong.
    problem: Option<String>,
}

impl Line {
    fn good(name: &'static str, path: PathBuf, version: &str, state: &str) -> Line {
        Line {
            name,
            path: Some(path),
            version: version.into(),
            state: state.into(),
            problem: None,
        }
    }

    fn bad(name: &'static str, path: Option<PathBuf>, state: &str, problem: String) -> Line {
        Line {
            name,
            path,
            version: "-".into(),
            state: state.into(),
            problem: Some(problem),
        }
    }
}

/// The Lean core. One that `RATSOL_LEAN_DIR` names may be at any commit, since whoever works on the
/// core uses it so, but the report says if it is not the one this command is made for.
fn core_line(given: Option<PathBuf>, installed: PathBuf) -> Line {
    const NAME: &str = "lean core";
    let is_given = given.is_some();
    let path = given.clone().unwrap_or_else(|| installed.clone());
    let dir = match lean::locate(None, given, Some(installed)) {
        Ok(dir) => dir,
        Err(e) => {
            let state = if path.is_dir() { "wrong" } else { "missing" };
            return Line::bad(NAME, Some(path), state, e);
        }
    };
    let is_pinned = lean_core::is_pinned(&dir);
    if !is_given && !is_pinned {
        let problem = "its files are not the ones `ratsol setup` installed: run it again";
        return Line::bad(NAME, Some(dir), "wrong", problem.into());
    }
    if !lean_core::is_built(&dir) {
        let problem = if is_given {
            "it is not built, or not up to date: run `ratsol setup --lean-dir` on it"
        } else {
            "it is not built, or not up to date: run `ratsol setup`"
        };
        return Line::bad(NAME, Some(dir), "not built", problem.into());
    }
    let commit = lean_core::head(&dir).unwrap_or_default();
    let version = commit.get(..7).unwrap_or("unknown").to_string();
    let state = if is_pinned {
        "built"
    } else {
        "built, not the commit this ratsol is made for"
    };
    Line::good(NAME, dir, &version, state)
}

/// Lean, as the core in `core` runs it.
fn lean_line(lean: Option<PathBuf>, core: Option<&Path>) -> Line {
    const NAME: &str = "lean";
    let Some(path) = lean else {
        let problem = "lean not found on PATH: install elan from \
                       https://github.com/leanprover/elan";
        return Line::bad(NAME, None, "missing", problem.into());
    };
    let Some(core) = core else {
        return Line::good(NAME, path, "-", "found; the Lean core decides its version");
    };
    let wanted = lean_core::wanted_lean(core);
    let version = lean_core::lean_version(&path, core);
    match (wanted, version) {
        (Some(wanted), Some(version)) if wanted == version => {
            Line::good(NAME, path, &version, "the version the core needs")
        }
        (wanted, version) => {
            let or_unknown = |v: Option<String>| v.unwrap_or_else(|| "an unknown version".into());
            let problem = format!(
                "it is {}, and the core needs {}: put elan's lean first on PATH",
                or_unknown(version),
                or_unknown(wanted)
            );
            Line::bad(NAME, Some(path), "wrong", problem)
        }
    }
}

/// The solc for a project that sets `wanted`, if it sets a release.
fn solc_line(
    given: Option<PathBuf>,
    installed: impl Fn(&Release) -> PathBuf,
    user_home: Option<&Path>,
    wanted: Result<Option<&'static Release>, String>,
) -> Line {
    const NAME: &str = "solc";
    let wanted = match wanted {
        Ok(wanted) => wanted,
        Err(e) => return Line::bad(NAME, None, "unknown", e),
    };
    let release = wanted.unwrap_or_else(releases::latest);
    let installed = installed(release);
    match solc::locate(None, given, Some(installed.clone()), user_home, release) {
        Err(e) => Line::bad(NAME, Some(installed), "missing", e),
        Ok(path) => match solc::check(&path, wanted) {
            Ok(found) => Line::good(NAME, path, &found.long_version, "sha256 ok"),
            Err(e) => bad_binary(NAME, path, &installed, e),
        },
    }
}

fn cvc5_line(given: Option<PathBuf>, installed: PathBuf, path: Option<&std::ffi::OsStr>) -> Line {
    const NAME: &str = "cvc5";
    match cvc5::locate(None, given, Some(installed.clone()), path) {
        None => {
            let problem = format!(
                "no cvc5 {} found: run `ratsol setup` or set RATSOL_CVC5",
                cvc5::VERSION
            );
            Line::bad(NAME, Some(installed), "missing", problem)
        }
        Some((path, _)) => binary_line(NAME, path, &installed, cvc5::VERSION, cvc5::check),
    }
}

/// A pinned binary that is at `path` or should be. `ratsol setup` puts right the one at `installed`.
fn binary_line(
    name: &'static str,
    path: PathBuf,
    installed: &Path,
    version: &str,
    check: fn(&Path) -> Result<(), String>,
) -> Line {
    match check(&path) {
        Ok(()) => Line::good(name, path, version, "sha256 ok"),
        Err(e) => bad_binary(name, path, installed, e),
    }
}

/// A binary at `path` that is missing or wrong, as `problem` says.
fn bad_binary(name: &'static str, path: PathBuf, installed: &Path, problem: String) -> Line {
    let state = if path.is_file() { "wrong" } else { "missing" };
    let remedy = if path == installed {
        "run `ratsol setup`"
    } else {
        "use the official binary, or the one `ratsol setup` installs"
    };
    Line::bad(name, Some(path), state, format!("{problem}\n{remedy}"))
}

/// Foundry's `forge`, which a proof does not need.
fn foundry_line(forge: Option<PathBuf>) -> Line {
    let state = match forge {
        Some(_) => "forge found on PATH",
        None => "forge not found on PATH (optional)",
    };
    Line {
        name: "foundry",
        path: forge,
        version: "-".into(),
        state: state.into(),
        problem: None,
    }
}

/// `path` with `~` for the user's home directory.
fn short(path: &Path, user_home: Option<&Path>) -> String {
    match user_home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// The report: a line for each dependency in columns, then what is wrong.
fn render(lines: &[Line], user_home: Option<&Path>) -> String {
    let path = |l: &Line| {
        l.path
            .as_deref()
            .map_or("-".to_string(), |p| short(p, user_home))
    };
    let width = |f: &dyn Fn(&Line) -> String| {
        lines
            .iter()
            .map(|l| f(l).chars().count())
            .max()
            .unwrap_or(0)
    };
    let names = width(&|l| l.name.to_string());
    let paths = width(&path);
    let versions = width(&|l| l.version.clone());
    let mut report = String::new();
    for l in lines {
        report += &format!(
            "{:names$}  {:paths$}  {:versions$}  {}\n",
            l.name,
            path(l),
            l.version,
            l.state
        );
    }
    for l in lines {
        if let Some(problem) = &l.problem {
            report += &format!("\n{}: {problem}\n", l.name);
        }
    }
    report
}

/// Prints the report. Fails if a dependency is missing or wrong.
pub fn run(home: &Home) -> Result<(), String> {
    let user_home = variable("HOME");
    let user_home = user_home.as_deref();
    let path = std::env::var_os("PATH");
    let path = path.as_deref();

    let core = core_line(variable("RATSOL_LEAN_DIR"), home.lean_core());
    let core_dir = core.path.clone().filter(|_| core.problem.is_none());
    let lines = [
        core,
        lean_line(find_program("lean", path), core_dir.as_deref()),
        solc_line(
            variable("RATSOL_SOLC"),
            |release| home.solc(release),
            user_home,
            working_dir().and_then(|dir| project::solc_release(&dir)),
        ),
        cvc5_line(variable("RATSOL_CVC5"), home.cvc5(), path),
        foundry_line(find_program("forge", path)),
    ];
    println!("ratsol {}", env!("CARGO_PKG_VERSION"));
    print!("{}", render(&lines, user_home));
    let wrong: Vec<&str> = lines
        .iter()
        .filter(|l| l.problem.is_some())
        .map(|l| l.name)
        .collect();
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!("missing or wrong: {}", wrong.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let lines = [
            core_line(None, at("core")),
            lean_line(None, None),
            solc_line(None, |_| at("solc"), None, Ok(None)),
            cvc5_line(None, at("cvc5"), None),
        ];
        for line in &lines {
            assert_eq!(line.state, "missing", "{line:?}");
            assert!(line.problem.is_some(), "{line:?}");
        }
        assert_eq!(lines[2].path, Some(at("solc")));
        // a file that is named but is not there is missing too
        let named = solc_line(Some(at("named")), |_| at("solc"), None, Ok(None));
        assert_eq!(
            (named.path, named.state),
            (Some(at("named")), "missing".into())
        );
        // Foundry is optional
        assert_eq!(foundry_line(None).problem, None);
    }

    #[test]
    fn reports_what_is_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        for line in [
            core_line(None, dir.path().to_path_buf()),
            core_line(Some(dir.path().to_path_buf()), "/none".into()),
            solc_line(None, |_| file.clone(), None, Ok(None)),
            cvc5_line(Some(file.clone()), "/none".into(), None),
        ] {
            assert_eq!(line.state, "wrong", "{line:?}");
            assert!(line.problem.is_some(), "{line:?}");
        }
    }

    #[test]
    fn looks_for_the_solc_of_the_project() {
        let at = |release: &Release| Path::new("/none").join(&release.version);
        let line = solc_line(None, at, None, Ok(releases::find("0.8.24")));
        assert_eq!(line.path, Some("/none/0.8.24".into()));
        assert!(line.problem.unwrap().starts_with("no solc 0.8.24 found"));
        let line = solc_line(None, at, None, Err("not supported".into()));
        assert_eq!(line.problem, Some("not supported".into()));
    }

    #[test]
    fn says_how_to_put_a_binary_right() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        let problem = |line: Line| line.problem.unwrap();
        let installed = problem(cvc5_line(None, file.clone(), None));
        assert!(installed.ends_with("\nrun `ratsol setup`"), "{installed}");
        let named = problem(cvc5_line(Some(file), "/none".into(), None));
        assert!(named.contains("use the official binary"), "{named}");
    }

    #[test]
    fn renders_columns_and_problems() {
        let lines = [
            Line::good("solc", "/home/u/.ratsol/solc".into(), "0.8.39", "sha256 ok"),
            Line::bad("lean", None, "missing", "lean not found on PATH".into()),
        ];
        assert_eq!(
            render(&lines, Some(Path::new("/home/u"))),
            "solc  ~/.ratsol/solc  0.8.39  sha256 ok\n\
             lean  -               -       missing\n\
             \n\
             lean: lean not found on PATH\n"
        );
    }
}
