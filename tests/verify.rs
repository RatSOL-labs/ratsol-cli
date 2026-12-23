//! `ratsol verify` end to end.
//!
//! Most of these tests need solc 0.8.39 (solc-select's copy, or `RATSOL_SOLC`) and a ratsol-lean
//! checkout built with `lake build ratsol-core` (`RATSOL_LEAN_DIR`, or `../ratsol-lean` next to
//! this repository), and they read the examples of ratsol-examples (`RATSOL_EXAMPLES_DIR`, or
//! `../ratsol-examples`). They are ignored by default; run them with
//!
//! ```text
//! cargo test -- --ignored
//! ```
//!
//! Each proof takes several seconds and up to 2.3 GB of memory, so they run one at a time. Every
//! JSON result is checked against the schema in the ratsol-lean checkout.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use serde_json::Value;

/// One Lean run at a time.
static LEAN: Mutex<()> = Mutex::new(());

fn sibling(env: &str, name: &str) -> PathBuf {
    std::env::var_os(env).map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(name)
    })
}

fn lean_dir() -> PathBuf {
    sibling("RATSOL_LEAN_DIR", "ratsol-lean")
}

fn examples_dir() -> PathBuf {
    sibling("RATSOL_EXAMPLES_DIR", "ratsol-examples")
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// Runs `ratsol verify` in `cwd` with `args`; returns the exit code and what it printed.
fn ratsol(cwd: &Path, args: &[&str]) -> (i32, String) {
    let _lean = LEAN.lock().unwrap_or_else(|e| e.into_inner());
    let out = Command::new(env!("CARGO_BIN_EXE_ratsol"))
        .arg("verify")
        .args(args)
        .arg("--lean-dir")
        .arg(lean_dir())
        .current_dir(cwd)
        .output()
        .expect("ratsol runs");
    (
        out.status.code().expect("ratsol exits"),
        String::from_utf8(out.stdout).expect("UTF-8 output"),
    )
}

/// The JSON result of `ratsol verify --json` in `cwd`, checked against the schema.
fn verify_json(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let mut all = args.to_vec();
    all.push("--json");
    let (code, out) = ratsol(cwd, &all);
    let result: Value = serde_json::from_str(&out).expect("the result is JSON");
    let schema_path = lean_dir()
        .join("schema")
        .join("verify-result.v0.schema.json");
    let schema: Value =
        serde_json::from_str(&std::fs::read_to_string(schema_path).unwrap()).unwrap();
    if let Err(e) = jsonschema::validate(&schema, &result) {
        panic!("the result does not follow the schema: {e}\n{result:#}");
    }
    (code, result)
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn owner_is_proved() {
    let (code, r) = verify_json(
        &examples_dir(),
        &["src/Owner.sol", "--spec", "spec/Owner.spec"],
    );
    assert_eq!(r["status"], "PROVED", "{r:#}");
    assert_eq!(code, 0);
    assert_eq!(r["reason"], Value::Null);
    assert_eq!(
        r["contract"],
        serde_json::json!({ "source": "src/Owner.sol", "name": "Owner" })
    );
    assert_eq!(r["compiler"]["version"], "0.8.39+commit.ce47f2c8");
    let sigs: Vec<_> = r["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["signature"].as_str().unwrap(),
                f["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        sigs,
        [("setOwner(address)", "proved"), ("owner()", "proved")]
    );
    assert_eq!(
        r["theorem"]["axioms"],
        serde_json::json!(["propext", "Classical.choice", "Quot.sound"])
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn the_report_names_the_status() {
    let (code, out) = ratsol(
        &examples_dir(),
        &["src/Owner.sol", "--spec", "spec/Owner.spec"],
    );
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Owner (src/Owner.sol) against spec/Owner.spec: PROVED\n"),
        "{out}"
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn any_source_path_is_proved() {
    // a directory whose name ends with a hyphen: the source unit's name holds the characters that
    // end a Lean comment
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("x-")).unwrap();
    std::fs::copy(
        examples_dir().join("src").join("Owner.sol"),
        dir.path().join("x-").join("Owner.sol"),
    )
    .unwrap();
    let spec = examples_dir().join("spec").join("Owner.spec");
    let (code, r) = verify_json(
        dir.path(),
        &["x-/Owner.sol", "--spec", spec.to_str().unwrap()],
    );
    assert_eq!(r["status"], "PROVED", "{r:#}");
    assert_eq!(code, 0);
    assert_eq!(r["contract"]["source"], "x-/Owner.sol");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_mutant_is_not_proved() {
    // Owner's specification, for the mutant without the access check
    let spec = std::fs::read_to_string(examples_dir().join("spec").join("Owner.spec"))
        .unwrap()
        .replace("spec Owner {", "spec OwnerBuggy {");
    let dir = tempfile::tempdir().unwrap();
    let spec_path = dir.path().join("OwnerBuggy.spec");
    std::fs::write(&spec_path, spec).unwrap();
    let (code, r) = verify_json(
        &examples_dir(),
        &[
            "src/mutants/OwnerBuggy.sol",
            "--spec",
            spec_path.to_str().unwrap(),
        ],
    );
    assert_eq!(r["status"], "UNKNOWN", "{r:#}");
    assert_eq!(code, 1);
    assert_eq!(
        r["reason"],
        "1 of 2 functions not proved: setOwner(address)"
    );
    let set_owner = &r["functions"][0];
    assert_eq!(set_owner["status"], "open");
    assert_eq!(
        set_owner["open"][0]["requirement"],
        "when reverts_if holds, the call must revert"
    );
    assert!(
        set_owner["open"][0]["goals"][0]
            .as_str()
            .unwrap()
            .ends_with("⊢ False")
    );
    assert_eq!(r["functions"][1]["status"], "proved");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_specification_for_another_contract_is_an_error() {
    let (code, r) = verify_json(
        &examples_dir(),
        &["src/mutants/OwnerBuggy.sol", "--spec", "spec/Owner.spec"],
    );
    assert_eq!(r["status"], "ERROR", "{r:#}");
    assert_eq!(code, 1);
    assert!(
        r["reason"]
            .as_str()
            .unwrap()
            .contains("this specification is for 'Owner', but the contract is 'OwnerBuggy'")
    );
    // known before the proof: the hashes
    assert!(r["hashes"]["yul"]["sha256"].is_string());
    assert!(r["hashes"]["runtimeBytecode"]["keccak256"].is_string());
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn inheritance_is_unsupported() {
    let spec = examples_dir().join("spec").join("Owner.spec");
    let (code, r) = verify_json(
        &fixture(""),
        &["Inherits.sol", "--spec", spec.to_str().unwrap()],
    );
    assert_eq!(r["status"], "UNSUPPORTED", "{r:#}");
    assert_eq!(code, 1);
    assert!(
        r["reason"]
            .as_str()
            .unwrap()
            .contains("inherits from other contracts")
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_compile_error_is_an_error() {
    let spec = examples_dir().join("spec").join("Owner.spec");
    let (code, r) = verify_json(
        &fixture(""),
        &["Broken.sol", "--spec", spec.to_str().unwrap()],
    );
    assert_eq!(r["status"], "ERROR", "{r:#}");
    assert_eq!(code, 1);
    assert!(
        r["reason"]
            .as_str()
            .unwrap()
            .starts_with("solc reported errors:")
    );
}

#[test]
#[ignore = "needs a ratsol-lean checkout"]
fn a_solc_that_is_not_the_pinned_binary_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("solc");
    std::fs::write(&fake, "not solc").unwrap();
    let (code, r) = verify_json(
        &examples_dir(),
        &[
            "src/Owner.sol",
            "--spec",
            "spec/Owner.spec",
            "--solc",
            fake.to_str().unwrap(),
        ],
    );
    assert_eq!(r["status"], "ERROR", "{r:#}");
    assert_eq!(code, 1);
    assert!(
        r["reason"]
            .as_str()
            .unwrap()
            .contains("is not the official solc 0.8.39 binary")
    );
}
