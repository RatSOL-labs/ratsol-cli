//! Running the Lean core, `lake exe ratsol-core`, from a checkout of ratsol-lean.
//!
//! The core gets the raw inputs: solc's output as solc wrote it, the specification file and the
//! contract's name. It reads them, states and proves the theorem, computes the hashes and writes
//! the result as JSON. Running it with `lake exe` from ratsol-lean gives it the pinned Lean
//! toolchain and the Ratsol library its proof imports.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::lean_core;

/// The ratsol-lean checkout: `flag` (`--lean-dir`), else `env` (`RATSOL_LEAN_DIR`), else
/// `installed`, where `ratsol setup` installs the core. One that is given must hold the core's
/// sources; the installed one must be complete, and the one for this version of the command.
pub fn locate(
    flag: Option<&Path>,
    env: Option<PathBuf>,
    installed: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let Some(dir) = flag.map(Path::to_path_buf).or(env) else {
        return match installed.filter(|dir| dir.is_dir()) {
            Some(dir) if lean_core::is_installed(&dir) => Ok(dir),
            Some(dir) => Err(format!(
                "the Lean core in {} is incomplete, or not the one this version of ratsol runs: \
                 run `ratsol setup`",
                dir.display()
            )),
            None => Err(
                "no Lean core found: run `ratsol setup`, or pass --lean-dir or set \
                 RATSOL_LEAN_DIR to a checkout of ratsol-lean built with `ratsol setup --lean-dir`"
                    .to_string(),
            ),
        };
    };
    if !dir
        .join("Ratsol")
        .join("Verify")
        .join("Main.lean")
        .is_file()
    {
        return Err(format!(
            "{} is not a checkout of ratsol-lean with ratsol-core (no Ratsol/Verify/Main.lean)",
            dir.display()
        ));
    }
    Ok(dir)
}

/// What the core is asked to verify. Paths must be absolute: the core runs in the checkout.
pub struct Request<'a> {
    /// solc's standard JSON output.
    pub solc_output: &'a Path,
    /// The directory solc ran in, where the core finds the sources for the lines in a reason.
    pub source_dir: &'a Path,
    pub contract: &'a str,
    pub spec: &'a Path,
    /// Where the core writes the Lean file and the texts it reads.
    pub work_dir: &'a Path,
    /// Where the core writes the result.
    pub output: &'a Path,
    pub max_heartbeats: u64,
    /// The cvc5 to ask for counterexamples, if any.
    pub cvc5: Option<&'a Path>,
}

/// The arguments of `lake` for `request`.
pub fn arguments(request: &Request) -> Vec<String> {
    let path = |p: &Path| p.display().to_string();
    let mut args: Vec<String> = vec![
        "exe".into(),
        "ratsol-core".into(),
        "verify".into(),
        "--solc-output".into(),
        path(request.solc_output),
        "--source-dir".into(),
        path(request.source_dir),
        "--contract".into(),
        request.contract.into(),
        "--spec".into(),
        path(request.spec),
        "--work-dir".into(),
        path(request.work_dir),
        "--output".into(),
        path(request.output),
        "--max-heartbeats".into(),
        request.max_heartbeats.to_string(),
    ];
    if let Some(cvc5) = request.cvc5 {
        args.extend(["--cvc5".into(), path(cvc5)]);
    }
    args
}

/// The last `n` lines of `text`.
fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.trim().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The arguments of `lake` for a skeleton specification of `contract`, from solc's output
/// `solc_output`, which it wrote in `source_dir`. The core writes its result to `output`. Paths must be
/// absolute.
pub fn spec_new_arguments(
    solc_output: &Path,
    source_dir: &Path,
    contract: &str,
    output: &Path,
) -> Vec<String> {
    let path = |p: &Path| p.display().to_string();
    vec![
        "exe".into(),
        "ratsol-core".into(),
        "spec-new".into(),
        "--solc-output".into(),
        path(solc_output),
        "--source-dir".into(),
        path(source_dir),
        "--contract".into(),
        contract.into(),
        "--output".into(),
        path(output),
    ]
}

/// Runs `lake` with `args` in `lean_dir` and returns the result the core wrote to `output`,
/// unchanged.
pub fn run(lean_dir: &Path, args: &[String], output: &Path) -> Result<String, String> {
    let out = Command::new("lake")
        .args(args)
        .current_dir(lean_dir)
        .output()
        .map_err(|e| format!("cannot run lake (is elan installed?): {e}"))?;
    if !out.status.success() {
        let printed = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return Err(format!(
            "ratsol-core failed ({}):\n{}",
            out.status,
            tail(&printed, 30)
        ));
    }
    std::fs::read_to_string(output)
        .map_err(|e| format!("ratsol-core wrote no result at {}: {e}", output.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_a_checkout_with_the_core() {
        let dir = tempfile::tempdir().unwrap();
        assert!(locate(None, None, None).is_err());
        let err = locate(Some(dir.path()), None, None).unwrap_err();
        assert!(err.contains("not a checkout of ratsol-lean"), "{err}");
        let main = dir.path().join("Ratsol").join("Verify");
        std::fs::create_dir_all(&main).unwrap();
        std::fs::write(main.join("Main.lean"), "").unwrap();
        assert_eq!(
            locate(None, Some(dir.path().to_path_buf()), None),
            Ok(dir.path().to_path_buf())
        );
        assert_eq!(
            locate(Some(dir.path()), Some("/elsewhere".into()), None),
            Ok(dir.path().to_path_buf())
        );
    }

    #[test]
    fn uses_the_installed_core_only_if_it_is_complete() {
        let dir = tempfile::tempdir().unwrap();
        let core = dir.path().join("core");
        let err = locate(None, None, Some(core.clone())).unwrap_err();
        assert!(err.starts_with("no Lean core found"), "{err}");
        std::fs::create_dir_all(core.join(".lake")).unwrap();
        let err = locate(None, None, Some(core.clone())).unwrap_err();
        assert!(err.contains("is incomplete"), "{err}");
        std::fs::write(core.join(".lake").join("ratsol-commit"), lean_core::COMMIT).unwrap();
        assert_eq!(locate(None, None, Some(core.clone())), Ok(core));
    }

    #[test]
    fn passes_every_input() {
        let args = arguments(&Request {
            solc_output: Path::new("/w/solc-output.json"),
            source_dir: Path::new("/p"),
            contract: "Owner",
            spec: Path::new("/s/Owner.spec"),
            work_dir: Path::new("/w/lean"),
            output: Path::new("/w/result.json"),
            max_heartbeats: 7,
            cvc5: None,
        });
        assert_eq!(
            args.join(" "),
            "exe ratsol-core verify --solc-output /w/solc-output.json --source-dir /p \
             --contract Owner --spec /s/Owner.spec --work-dir /w/lean --output /w/result.json \
             --max-heartbeats 7"
        );
        let args = arguments(&Request {
            solc_output: Path::new("/w/solc-output.json"),
            source_dir: Path::new("/p"),
            contract: "Owner",
            spec: Path::new("/s/Owner.spec"),
            work_dir: Path::new("/w/lean"),
            output: Path::new("/w/result.json"),
            max_heartbeats: 7,
            cvc5: Some(Path::new("/bin/cvc5")),
        });
        assert!(
            args.join(" ")
                .ends_with("--max-heartbeats 7 --cvc5 /bin/cvc5")
        );
    }

    #[test]
    fn asks_for_a_skeleton() {
        let args = spec_new_arguments(
            Path::new("/w/solc-output.json"),
            Path::new("/p"),
            "Owner",
            Path::new("/w/result.json"),
        );
        assert_eq!(
            args.join(" "),
            "exe ratsol-core spec-new --solc-output /w/solc-output.json --source-dir /p \
             --contract Owner --output /w/result.json"
        );
    }

    #[test]
    fn keeps_the_last_lines() {
        assert_eq!(tail("a\nb\nc\n", 2), "b\nc");
        assert_eq!(tail("a", 5), "a");
    }
}
