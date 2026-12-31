//! `ratsol spec new` end to end.
//!
//! The tests that are ignored by default need solc 0.8.39 (solc-select's copy, or `RATSOL_SOLC`),
//! a ratsol-lean checkout built with `ratsol setup --lean-dir` (`RATSOL_LEAN_DIR`, or
//! `../ratsol-lean`) and ratsol-examples (`RATSOL_EXAMPLES_DIR`, or `../ratsol-examples`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

fn sibling(env: &str, name: &str) -> PathBuf {
    std::env::var_os(env).map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(name)
    })
}

/// A project with an empty `src/`.
fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    dir
}

/// A project with a copy of `file` in `src/`.
fn project_with(file: &Path) -> TempDir {
    let dir = project();
    let copy = dir.path().join("src").join(file.file_name().unwrap());
    std::fs::copy(file, copy).unwrap();
    dir
}

fn example(contract: &str) -> PathBuf {
    sibling("RATSOL_EXAMPLES_DIR", "ratsol-examples")
        .join("src")
        .join(format!("{contract}.sol"))
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn ratsol(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ratsol"))
        .args(args)
        .current_dir(cwd)
        .env("RATSOL_LEAN_DIR", sibling("RATSOL_LEAN_DIR", "ratsol-lean"))
        .env_remove("RATSOL_CVC5")
        // nothing that `ratsol setup` installed
        .env(
            "RATSOL_HOME",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-home"),
        )
        .output()
        .expect("ratsol runs")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Runs `ratsol spec new <contract>` in `dir` and returns the skeleton it wrote.
fn skeleton(dir: &Path, contract: &str) -> String {
    let out = ratsol(dir, &["spec", "new", contract]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("created  spec/{contract}.spec\n")
    );
    std::fs::read_to_string(dir.join("spec").join(format!("{contract}.spec"))).unwrap()
}

/// Runs `ratsol spec new` with `args` in `dir`, which must fail and write nothing; returns why.
fn refused(dir: &Path, args: &[&str]) -> String {
    let out = ratsol(dir, &[&["spec", "new"], args].concat());
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(!dir.join("spec").exists());
    stderr(&out)
}

#[test]
fn an_existing_specification_is_kept() {
    let dir = project();
    let spec = dir.path().join("spec").join("Owner.spec");
    std::fs::create_dir(spec.parent().unwrap()).unwrap();
    std::fs::write(&spec, "mine").unwrap();
    let out = ratsol(dir.path(), &["spec", "new", "Owner"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stderr(&out),
        "error: spec/Owner.spec exists, and ratsol spec new does not overwrite a file\n"
    );
    assert_eq!(std::fs::read_to_string(&spec).unwrap(), "mine");
}

#[test]
fn a_specification_outside_the_project_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir(dir.path().join("out")).unwrap();
    std::fs::write(root.join("src/C.sol"), "contract C {}").unwrap();
    std::os::unix::fs::symlink("../out", root.join("link")).unwrap();
    let absolute = dir.path().join("new/C.spec").display().to_string();
    let entry = |spec: &str| format!("[[contract]]\nname = \"C\"\nspec = \"{spec}\"\n");
    let folder = |spec: &str| format!("[project]\nspec = \"{spec}\"\n");
    for (config, why) in [
        (entry(&absolute), "is outside the project"),
        (entry("../new/C.spec"), "is outside the project"),
        (entry("link/new/C.spec"), "is outside the project"),
        (entry("new/.envrc"), "is not a .spec file"),
        (folder("../new"), "is outside the project"),
        (folder("link/new"), "is outside the project"),
    ] {
        std::fs::write(root.join("ratsol.toml"), &config).unwrap();
        for args in [&["C"][..], &["C", "--source", "src/C.sol"]] {
            let err = refused(&root, args);
            assert!(err.contains(why), "{config}: {err}");
            assert!(!root.join("new").exists(), "{config}");
            assert!(!dir.path().join("new").exists(), "{config}");
            let out = std::fs::read_dir(dir.path().join("out")).unwrap();
            assert_eq!(out.count(), 0, "{config}");
        }
    }
}

#[test]
fn a_missing_source_is_an_error() {
    let err = refused(project().path(), &["Owner"]);
    assert!(err.starts_with("error: no contract Owner in src"), "{err}");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn writes_a_skeleton_for_every_example() {
    // the core checks each one against the contract's interface before it returns it
    for (contract, functions) in [
        ("Owner", 2),
        ("Vault", 3),
        ("Tally", 4),
        ("Token", 3),
        ("Range", 6),
    ] {
        let dir = project_with(&example(contract));
        let text = skeleton(dir.path(), contract);
        assert_eq!(text.matches("  function ").count(), functions, "{text}");
        assert_eq!(text.matches("// TODO: ").count(), 2 * functions, "{text}");
    }
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn lists_receive_fallback_and_inherited_functions() {
    let blocks = |text: &str| -> Vec<String> {
        let lines = text.lines().filter(|l| l.ends_with(" {"));
        lines.skip(1).map(|l| l.trim().to_string()).collect()
    };
    let dir = project_with(&example("Receiver"));
    assert_eq!(
        blocks(&skeleton(dir.path(), "Receiver")),
        [
            "function received() returns (uint256) {",
            "function fallbackCalls() returns (uint256) {",
            "receive() {",
            "fallback() {",
        ]
    );
    let dir = project_with(&fixture("Inherits.sol"));
    assert_eq!(
        blocks(&skeleton(dir.path(), "Inherits")),
        [
            "function add(uint256 amount) {",
            "function total() returns (uint256) {",
        ]
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_skeleton_is_not_proved() {
    // no function of Owner is payable, and the skeleton says that they never revert
    let dir = project_with(&example("Owner"));
    skeleton(dir.path(), "Owner");
    let args = ["src/Owner.sol", "--spec", "spec/Owner.spec", "--json"];
    let out = ratsol(dir.path(), &[&["verify"], &args[..]].concat());
    assert_eq!(out.status.code(), Some(1));
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        r["status"] == "UNKNOWN" || r["status"] == "DISPROVED",
        "{r:#}"
    );
    let functions = r["functions"].as_array().unwrap();
    assert_eq!(functions.len(), 2);
    for f in functions {
        assert_eq!(f["status"], "open", "{f:#}");
    }
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn names_what_a_specification_cannot() {
    let dir = project_with(&fixture("Names.sol"));
    assert_eq!(
        skeleton(dir.path(), "Names"),
        "\
// Generated by `ratsol spec new Names` from src/Names.sol.
// Replace each TODO with the clauses the function must meet.
spec Names {
  function set(uint256 arg0, address arg1, bool arg2) {
    // TODO: reverts_if ...;
    // TODO: ensures ...;
  }

  function pair() returns (uint256 ret0, bool ret1) {
    // TODO: reverts_if ...;
    // TODO: ensures ...;
  }

  function allowance(address owner, address arg1) returns (uint256) {
    // TODO: reverts_if ...;
    // TODO: ensures ...;
  }

  function total() returns (uint256) {
    // TODO: reverts_if ...;
    // TODO: ensures ...;
  }
}
"
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_contract_without_a_skeleton_leaves_no_file() {
    let dir = project_with(&fixture("BaseSlot.sol"));
    let err = refused(dir.path(), &["BaseSlot"]);
    assert!(err.starts_with("error: UNSUPPORTED: "), "{err}");
    assert!(err.contains("sets its storage base slot"), "{err}");

    let err = refused(dir.path(), &["Other", "--source", "src/BaseSlot.sol"]);
    assert!(err.contains("has no contract named Other"), "{err}");

    let dir = project_with(&fixture("Broken.sol"));
    let err = refused(dir.path(), &["Broken"]);
    assert!(err.contains("solc reported errors"), "{err}");
}
