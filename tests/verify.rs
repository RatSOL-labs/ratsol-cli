//! `ratsol verify` end to end.
//!
//! Most of these tests need solc 0.8.39 (solc-select's copy, or `RATSOL_SOLC`), one needs solc-select's
//! copies of 0.8.20 and 0.8.24 and no `RATSOL_SOLC`, and they need a ratsol-lean
//! checkout built with `ratsol setup --lean-dir` (`RATSOL_LEAN_DIR`, or `../ratsol-lean` next to
//! this repository), and they read the examples of ratsol-examples (`RATSOL_EXAMPLES_DIR`, or
//! `../ratsol-examples`). They are ignored by default; run them with
//!
//! ```text
//! cargo test -- --ignored
//! ```
//!
//! The tests that look for counterexamples also need the official cvc5 1.5.0 binary, given in
//! `RATSOL_CVC5`. Every other test runs without cvc5, whatever `RATSOL_CVC5` and `PATH` hold. No
//! test uses what `ratsol setup` installed.
//!
//! A proof takes from several seconds to about 7 minutes, and up to 4.5 GB of memory, both for
//! ERC20, so they run one at a time. Every JSON result is checked against the schema in the
//! ratsol-lean checkout.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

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

/// The official cvc5 1.5.0 binary, from `RATSOL_CVC5`.
fn cvc5() -> String {
    std::env::var("RATSOL_CVC5")
        .expect("set RATSOL_CVC5 to the official cvc5 1.5.0 binary to run this test")
}

/// `path` with no `cvc5`, but every other program it holds. Each directory that holds a `cvc5`
/// is replaced by a directory under `shadows` with a link to each of its other entries, so that
/// `lake`, and what it runs, are still found when they sit next to `cvc5`. A directory that
/// cannot be read, or, off Unix, any directory that holds a `cvc5`, is left out. Every directory
/// is made absolute from the current one, since `ratsol` runs in another.
fn hide_cvc5(path: &OsStr, shadows: &Path) -> OsString {
    let dirs = std::env::split_paths(path)
        .enumerate()
        .filter_map(|(i, dir)| {
            // an empty entry is the current directory
            let dir = std::path::absolute(if dir.as_os_str().is_empty() {
                Path::new(".")
            } else {
                &dir
            })
            .ok()?;
            if !dir.join("cvc5").exists() {
                return Some(dir);
            }
            let shadow = shadows.join(i.to_string());
            link_all_but_cvc5(&dir, &shadow).then_some(shadow)
        });
    std::env::join_paths(dirs).unwrap()
}

/// Links each entry of `dir` but `cvc5` into a new directory `shadow`; false if it cannot.
#[cfg(unix)]
fn link_all_but_cvc5(dir: &Path, shadow: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    std::fs::create_dir_all(shadow).unwrap();
    for entry in entries.flatten() {
        if entry.file_name() != "cvc5" {
            std::os::unix::fs::symlink(entry.path(), shadow.join(entry.file_name())).unwrap();
        }
    }
    true
}

#[cfg(not(unix))]
fn link_all_but_cvc5(_dir: &Path, _shadow: &Path) -> bool {
    false
}

/// This process's `PATH` with no `cvc5`, so that only `--cvc5` gives one (`hide_cvc5`). The
/// links are made once, in a directory of this process's own under Cargo's temporary directory
/// for tests, so that two runs of the tests do not share one; `cargo clean` removes them.
fn path_without_cvc5() -> &'static OsStr {
    static PATH: OnceLock<OsString> = OnceLock::new();
    PATH.get_or_init(|| {
        let shadows = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("path-without-cvc5")
            .join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&shadows);
        hide_cvc5(&std::env::var_os("PATH").unwrap_or_default(), &shadows)
    })
}

#[test]
fn hides_only_cvc5() {
    let dir = tempfile::tempdir().unwrap();
    let (with, without) = (dir.path().join("with"), dir.path().join("without"));
    for (d, names) in [(&with, &["cvc5", "lake"][..]), (&without, &["solc"][..])] {
        std::fs::create_dir(d).unwrap();
        for n in names {
            std::fs::write(d.join(n), "").unwrap();
        }
    }
    let path = std::env::join_paths([&with, &without]).unwrap();
    let hidden: Vec<PathBuf> =
        std::env::split_paths(&hide_cvc5(&path, &dir.path().join("shadows"))).collect();
    assert_eq!(hidden.len(), 2);
    assert!(!hidden[0].join("cvc5").exists());
    assert!(hidden[0].join("lake").is_file());
    assert_eq!(hidden[1], without);
    // the directories themselves are unchanged
    assert!(with.join("cvc5").is_file());
}

#[test]
fn hides_cvc5_in_a_relative_directory() {
    // a directory of the current one, named relative to it
    let dir = tempfile::Builder::new().tempdir_in(".").unwrap();
    std::fs::write(dir.path().join("cvc5"), "").unwrap();
    std::fs::write(dir.path().join("lake"), "").unwrap();
    let relative = dir.path().file_name().unwrap();
    let shadows = tempfile::tempdir().unwrap();
    let hidden: Vec<PathBuf> =
        std::env::split_paths(&hide_cvc5(relative, shadows.path())).collect();
    assert_eq!(hidden.len(), 1);
    assert!(hidden[0].is_absolute());
    assert!(!hidden[0].join("cvc5").exists());
    assert!(hidden[0].join("lake").is_file());
    // an empty entry is the current directory, made absolute
    assert_eq!(
        std::env::split_paths(&hide_cvc5(OsStr::new(""), shadows.path())).collect::<Vec<_>>(),
        [std::env::current_dir().unwrap()]
    );
}

/// Runs `ratsol verify` in `cwd` with `args`, with no cvc5 but the one `args` gives; returns the
/// exit code and what it printed.
fn ratsol(cwd: &Path, args: &[&str]) -> (i32, String) {
    let _lean = LEAN.lock().unwrap_or_else(|e| e.into_inner());
    let out = Command::new(env!("CARGO_BIN_EXE_ratsol"))
        .arg("verify")
        .args(args)
        .arg("--lean-dir")
        .arg(lean_dir())
        .current_dir(cwd)
        .env_remove("RATSOL_CVC5")
        // nothing that `ratsol setup` installed
        .env(
            "RATSOL_HOME",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-home"),
        )
        .env("PATH", path_without_cvc5())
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
        .join("verify-result.v1.schema.json");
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
    // the core tried its SMT solver on the open goal: the second line says why it did not close
    // it, in the solver's words, which may change with the solver or the time it had
    let reason = r["reason"].as_str().unwrap();
    let (first, solver) = reason.split_once('\n').expect(reason);
    assert_eq!(first, "1 of 2 functions not proved: setOwner(address)");
    assert!(
        solver.starts_with("setOwner(address): the solver did not close 1 goal: "),
        "{reason}"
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
fn a_storage_base_slot_is_unsupported() {
    let spec = examples_dir().join("spec").join("Owner.spec");
    let (code, r) = verify_json(
        &fixture(""),
        &["BaseSlot.sol", "--spec", spec.to_str().unwrap()],
    );
    assert_eq!(r["status"], "UNSUPPORTED", "{r:#}");
    assert_eq!(code, 1);
    assert!(r["reason"].as_str().unwrap().ends_with(
        "sets its storage base slot (`layout at`), which is outside the supported subset (BaseSlot.sol:5)"
    ));
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn loops_and_recursion_are_unsupported() {
    let spec = examples_dir().join("spec").join("Owner.spec");
    // the loop is in an imported file, whose other loop the contract does not call
    let contracts = [
        ("Sums", "a `for` loop (lib/Series.sol:7)"),
        ("Halves", "the recursive function `_log` (Loops.sol:22)"),
    ];
    for (contract, uses) in contracts {
        let (code, r) = verify_json(
            &fixture(""),
            &[
                "Loops.sol",
                "--contract",
                contract,
                "--spec",
                spec.to_str().unwrap(),
            ],
        );
        assert_eq!(r["status"], "UNSUPPORTED", "{contract}: {r:#}");
        assert_eq!(code, 1);
        assert_eq!(
            r["reason"],
            format!("the contract uses what ratsol verify does not support: {uses}"),
            "{contract}"
        );
    }
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_loop_in_the_constructor_matters_to_an_invariant_only() {
    let dir = tempfile::tempdir().unwrap();
    let verify = |invariant: &str| {
        let spec = dir.path().join("Starts.spec");
        let text = format!(
            "spec Starts {{\n{invariant}  function total() returns (uint256) {{\n    \
             reverts_if msg.value != 0;\n    ensures result == total;\n  }}\n}}\n"
        );
        std::fs::write(&spec, text).unwrap();
        let args = ["Loops.sol", "--contract", "Starts", "--spec"];
        verify_json(
            &fixture(""),
            &[&args[..], &[spec.to_str().unwrap()]].concat(),
        )
        .1
    };
    let r = verify("");
    assert_eq!(r["status"], "PROVED", "{r:#}");
    let r = verify("  invariant total <= 3;\n");
    assert_eq!(r["status"], "UNSUPPORTED", "{r:#}");
    assert_eq!(
        r["reason"],
        "the contract uses what ratsol verify does not support: a `for` loop (Loops.sol:32)"
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn what_the_model_leaves_out_is_unsupported() {
    // each contract of Environment.sol, and what the reason names
    let contracts = [
        ("Deadline", "`block.timestamp` (Environment.sol:12)"),
        ("CreatedAt", "`block.number` (Environment.sol:22)"),
        ("Creates", "`create` in assembly (Environment.sol:32)"),
        ("CodeHash", "`<address>.codehash` (Environment.sol:42)"),
        ("Origin", "`tx.origin` (Environment.sol:50)"),
        ("Balance", "`<address>.balance` (Environment.sol:58)"),
        ("Sends", "`call` (Environment.sol:67)"),
        (
            "Destroys",
            "`selfdestruct` in assembly (Environment.sol:78)",
        ),
    ];
    // the contract is refused before its specification is read
    let spec = examples_dir().join("spec").join("Owner.spec");
    for (contract, uses) in contracts {
        let (code, r) = verify_json(
            &fixture(""),
            &[
                "Environment.sol",
                "--contract",
                contract,
                "--spec",
                spec.to_str().unwrap(),
            ],
        );
        assert_eq!(r["status"], "UNSUPPORTED", "{contract}: {r:#}");
        assert_eq!(code, 1);
        assert_eq!(
            r["reason"],
            format!("the contract uses what ratsol verify does not support: {uses}"),
            "{contract}"
        );
    }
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

/// The oldest release, and the first one for cancun. The other tests use the latest.
#[test]
#[ignore = "needs solc 0.8.20 and 0.8.24 and a built ratsol-lean"]
fn older_releases_of_solc_are_proved() {
    let example = std::fs::read_to_string(examples_dir().join("src/Owner.sol")).unwrap();
    for (version, evm) in [("0.8.20", "shanghai"), ("0.8.24", "cancun")] {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "foundry.toml",
            &format!(
                "[profile.default]\nsolc_version = \"{version}\"\nevm_version = \"{evm}\"\n\
                 via_ir = true\noptimizer = true\n"
            ),
        );
        write("src/Owner.sol", &example.replace("0.8.39", version));
        let spec = std::fs::read_to_string(examples_dir().join("spec/Owner.spec")).unwrap();
        write("spec/Owner.spec", &spec);
        let (code, r) = verify_json(dir.path(), &["src/Owner.sol"]);
        assert_eq!(r["status"], "PROVED", "{r:#}");
        assert_eq!(code, 0);
        let compiler = &r["compiler"];
        let long_version = compiler["version"].as_str().unwrap();
        assert!(long_version.starts_with(version), "{long_version}");
        assert_eq!(compiler["evmVersion"], evm);
    }
}

#[test]
#[ignore = "needs a ratsol-lean checkout"]
fn supports_the_releases_of_solc_that_the_core_does() {
    let list = |dir: &Path| std::fs::read_to_string(dir.join("solc-versions.json")).unwrap();
    assert_eq!(
        list(Path::new(env!("CARGO_MANIFEST_DIR"))),
        list(&lean_dir())
    );
}

#[test]
#[ignore = "needs a ratsol-lean checkout"]
fn a_solc_that_is_not_an_official_binary_is_an_error() {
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
            .contains("is not the official solc 0.8.39 binary"),
        "{r:#}"
    );
}

/// The specification of `contract` (`spec/<contract>.spec` in ratsol-examples), for `mutant`.
fn mutant_spec(dir: &Path, contract: &str, mutant: &str) -> PathBuf {
    let spec =
        std::fs::read_to_string(examples_dir().join("spec").join(format!("{contract}.spec")))
            .unwrap()
            .replace(&format!("spec {contract} {{"), &format!("spec {mutant} {{"));
    let path = dir.join(format!("{mutant}.spec"));
    std::fs::write(&path, spec).unwrap();
    path
}

#[test]
#[ignore = "needs solc 0.8.39, a built ratsol-lean and cvc5 1.5.0"]
fn every_mutant_is_disproved() {
    // each mutant, its contract, the function it breaks and how
    let mutants = [
        (
            "OwnerBuggy",
            "Owner",
            "setOwner(address)",
            "reverts_if holds, but the call did not revert",
        ),
        (
            "VaultBuggy",
            "Vault",
            "withdraw(uint256)",
            "reverts_if holds, but the call did not revert",
        ),
        (
            "VaultUncheckedDeposit",
            "Vault",
            "deposit()",
            "reverts_if holds, but the call did not revert",
        ),
        (
            "TallyBuggy",
            "Tally",
            "add(uint256)",
            "reverts_if does not hold, but the call reverted",
        ),
        (
            "TokenBuggy",
            "Token",
            "transfer(address,uint256)",
            "reverts_if does not hold, but the call reverted",
        ),
        (
            "RangeBuggy",
            "Range",
            "include(uint128)",
            "reverts_if does not hold and the call returned, but ensures does not hold",
        ),
        (
            "ListingTruncatedPrice",
            "Listing",
            "raise(uint96)",
            "reverts_if holds, but the call did not revert",
        ),
        (
            "ListingWrongTag",
            "Listing",
            "describe(bytes4,bytes32)",
            "reverts_if does not hold and the call returned, but ensures does not hold",
        ),
        (
            "PositionBuggy",
            "Position",
            "settle(int256)",
            // a loss that does not fit in an int256
            "reverts_if holds, but the call did not revert",
        ),
        (
            "ERC20KeepsAllowance",
            "ERC20",
            "transferFrom(address,address,uint256)",
            "reverts_if does not hold and the call returned, but ensures does not hold",
        ),
        (
            "ERC20UncheckedAllowance",
            "ERC20",
            "transferFrom(address,address,uint256)",
            "reverts_if holds, but the call did not revert",
        ),
        (
            "ERC20SilentTransferFrom",
            "ERC20",
            "transferFrom(address,address,uint256)",
            "reverts_if does not hold and the call returned, but it did not emit exactly the events of emits",
        ),
        (
            "LendingBuggy",
            "Lending",
            "borrow(uint128)",
            "reverts_if holds, but the call did not revert",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let cvc5 = cvc5();
    for (mutant, contract, signature, violation) in mutants {
        let spec = mutant_spec(dir.path(), contract, mutant);
        let source = format!("src/mutants/{mutant}.sol");
        let (code, r) = verify_json(
            &examples_dir(),
            &[&source, "--spec", spec.to_str().unwrap(), "--cvc5", &cvc5],
        );
        assert_eq!(r["status"], "DISPROVED", "{mutant}: {r:#}");
        assert_eq!(code, 1);
        let functions = r["functions"].as_array().unwrap();
        let broken: Vec<_> = functions
            .iter()
            .filter(|f| !f["counterexample"].is_null())
            .collect();
        assert_eq!(broken.len(), 1, "{mutant}: {r:#}");
        assert_eq!(broken[0]["signature"], signature, "{mutant}");
        assert_eq!(
            broken[0]["counterexample"]["violation"], violation,
            "{mutant}"
        );
        // the half the requirement names is the one the violation breaks
        let requirement = broken[0]["counterexample"]["requirement"].as_str().unwrap();
        assert_eq!(
            requirement.starts_with("when reverts_if holds"),
            violation.starts_with("reverts_if holds"),
            "{mutant}: {requirement}"
        );
        let trusted = r["trusted"].as_array().unwrap();
        assert!(
            trusted
                .iter()
                .any(|t| t.as_str().unwrap().contains("replays the counterexample")),
            "{mutant}: the list for a counterexample"
        );
    }
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn every_example_with_an_invariant_is_proved() {
    // no constructor; a uint256 argument; a write to a mapping; two fields packed in one slot
    for contract in ["Vault", "Tally", "Token", "Range"] {
        let source = format!("src/{contract}.sol");
        let spec = format!("spec/{contract}.spec");
        let (code, r) = verify_json(&examples_dir(), &[&source, "--spec", &spec]);
        assert_eq!(r["status"], "PROVED", "{contract}: {r:#}");
        assert_eq!(code, 0);
        assert_eq!(r["reason"], Value::Null);
        let functions = r["functions"].as_array().unwrap();
        assert!(
            functions.iter().all(|f| f["status"] == "proved"),
            "{contract}: {r:#}"
        );
        // the deployment has a theorem of its own, on the same axioms
        let deployment = &r["deployment"];
        assert_eq!(deployment["status"], "proved", "{contract}: {r:#}");
        assert_eq!(
            deployment["theorem"]["axioms"],
            serde_json::json!(["propext", "Classical.choice", "Quot.sound"]),
            "{contract}"
        );
    }
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn erc20_is_proved() {
    // with the default heartbeat limit
    let (code, r) = verify_json(
        &examples_dir(),
        &["src/ERC20.sol", "--spec", "spec/ERC20.spec"],
    );
    assert_eq!(r["status"], "PROVED", "{r:#}");
    assert_eq!(code, 0);
    assert_eq!(r["reason"], Value::Null);
    let functions = r["functions"].as_array().unwrap();
    assert_eq!(functions.len(), 6, "{r:#}");
    assert!(functions.iter().all(|f| f["status"] == "proved"), "{r:#}");
    assert_eq!(
        r["theorem"]["axioms"],
        serde_json::json!(["propext", "Classical.choice", "Quot.sound"])
    );
    // no invariant, so there is nothing to prove about the deployment
    assert_eq!(r["deployment"], Value::Null, "{r:#}");
}

/// Interval.spec for `contract`, one of the contracts in Interval.sol, and the result of
/// `ratsol verify` on it.
fn verify_interval(contract: &str) -> (i32, Value) {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("Interval.spec");
    let text = std::fs::read_to_string(fixture("Interval.spec")).unwrap();
    std::fs::write(
        &spec,
        text.replace("spec Interval {", &format!("spec {contract} {{")),
    )
    .unwrap();
    verify_json(
        &fixture(""),
        &[
            "Interval.sol",
            "--contract",
            contract,
            "--spec",
            spec.to_str().unwrap(),
        ],
    )
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_constructor_that_breaks_the_invariant_is_unknown() {
    // with the check of the arguments, the deployment establishes the invariant
    let (code, r) = verify_interval("Interval");
    assert_eq!(r["status"], "PROVED", "{r:#}");
    assert_eq!(code, 0);

    // without it, only the deployment is not proved
    let (code, r) = verify_interval("IntervalUnchecked");
    assert_eq!(r["status"], "UNKNOWN", "{r:#}");
    assert_eq!(code, 1);
    assert_eq!(r["functions"][0]["status"], "proved", "{r:#}");
    let deployment = &r["deployment"];
    assert_eq!(deployment["status"], "open", "{r:#}");
    assert_eq!(
        deployment["open"][0]["requirement"],
        "a deployment that ends normally must leave the invariant true"
    );
    assert_eq!(
        r["reason"],
        "every function keeps the invariant, but that the deployment establishes it is not \
         proved: a deployment that ends normally must leave the invariant true (1 goal left open)"
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_constructor_with_a_string_is_unknown() {
    let (code, r) = verify_interval("IntervalNamed");
    assert_eq!(r["status"], "UNKNOWN", "{r:#}");
    assert_eq!(code, 1);
    assert_eq!(r["functions"][0]["status"], "proved", "{r:#}");
    assert_eq!(r["deployment"]["status"], "notTried", "{r:#}");
    // the reason names the type
    let reason = r["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("every function keeps the invariant, but that the deployment"),
        "{reason}"
    );
    assert!(reason.contains("string"), "{reason}");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_nested_mapping_is_proved() {
    let spec = fixture("Nested.spec");
    let (code, r) = verify_json(
        &fixture(""),
        &["Nested.sol", "--spec", spec.to_str().unwrap()],
    );
    assert_eq!(r["status"], "PROVED", "{r:#}");
    assert_eq!(code, 0);
}

#[test]
#[ignore = "needs solc 0.8.39, a built ratsol-lean and cvc5 1.5.0"]
fn a_nested_mapping_mutant_is_disproved() {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("NestedBuggy.spec");
    let text = std::fs::read_to_string(fixture("Nested.spec")).unwrap();
    std::fs::write(&spec, text.replace("spec Nested {", "spec NestedBuggy {")).unwrap();
    let (code, r) = verify_json(
        &fixture(""),
        &[
            "NestedBuggy.sol",
            "--spec",
            spec.to_str().unwrap(),
            "--cvc5",
            &cvc5(),
        ],
    );
    assert_eq!(r["status"], "DISPROVED", "{r:#}");
    assert_eq!(code, 1);
    let f = &r["functions"][1];
    assert_eq!(f["signature"], "clear(address)");
    let cx = &f["counterexample"];
    assert_eq!(
        cx["violation"], "reverts_if does not hold, but the call reverted",
        "{cx:#}"
    );
    // the word that makes it revert is the entry for the spender of the inner mapping, at the
    // slot keccak256 gives for the caller: not the outer mapping's slot 0. The caller, the outer
    // key, is shown as the caller, so it is no witness
    let storage = cx["storage"].as_array().unwrap();
    assert_eq!(storage.len(), 1, "{cx:#}");
    assert_ne!(storage[0]["mapping"], "0", "{cx:#}");
    assert_ne!(storage[0]["word"], "0", "{cx:#}");
    let key = hex_of_decimal(storage[0]["key"].as_str().unwrap());
    assert_eq!(format!("0x{key:0>40}"), cx["args"][0]["value"], "{cx:#}");
    assert_eq!(cx["witnesses"], serde_json::json!([]), "{cx:#}");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_contract_with_constants_is_proved() {
    let spec = fixture("Limits.spec");
    let (code, r) = verify_json(
        &fixture(""),
        &["Limits.sol", "--spec", spec.to_str().unwrap()],
    );
    assert_eq!(r["status"], "PROVED", "{r:#}");
    assert_eq!(code, 0);
    // the getter of the public constant is a function of its own; the private one has none
    let functions = r["functions"].as_array().unwrap();
    let signatures: Vec<_> = functions.iter().map(|f| &f["signature"]).collect();
    assert_eq!(signatures, ["set(uint256)", "MAX()"], "{r:#}");
}

#[test]
#[ignore = "needs solc 0.8.39, a built ratsol-lean and cvc5 1.5.0"]
fn a_wrong_value_of_a_constant_is_disproved() {
    // a wrong bound for the private constant, and a wrong value for the public one
    let mut text = std::fs::read_to_string(fixture("Limits.spec")).unwrap();
    for (right, wrong) in [("x < 10;", "x < 11;"), ("result == 100;", "result == 101;")] {
        assert!(text.contains(right), "{text}");
        text = text.replace(right, wrong);
    }
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("Limits.spec");
    std::fs::write(&spec, text).unwrap();
    let (code, r) = verify_json(
        &fixture(""),
        &[
            "Limits.sol",
            "--spec",
            spec.to_str().unwrap(),
            "--cvc5",
            &cvc5(),
        ],
    );
    assert_eq!(r["status"], "DISPROVED", "{r:#}");
    assert_eq!(code, 1);
    let set = &r["functions"][0]["counterexample"];
    assert_eq!(
        set["violation"], "reverts_if holds, but the call did not revert",
        "{r:#}"
    );
    // the only argument that the wrong bound refuses and the contract accepts
    assert_eq!(set["args"][0]["value"], "10", "{r:#}");
    assert_eq!(
        r["functions"][1]["counterexample"]["violation"],
        "reverts_if does not hold and the call returned, but ensures does not hold",
        "{r:#}"
    );
}

/// The decimal number `d` in lowercase hexadecimal, without leading zeros.
fn hex_of_decimal(d: &str) -> String {
    let mut digits: Vec<u32> = d.bytes().map(|b| u32::from(b - b'0')).collect();
    let mut hex = Vec::new();
    while digits.iter().any(|&x| x != 0) {
        // divide by 16, digit by digit
        let mut rest = 0;
        for x in &mut digits {
            let n = rest * 10 + *x;
            *x = n / 16;
            rest = n % 16;
        }
        hex.push(char::from_digit(rest, 16).unwrap());
    }
    if hex.is_empty() {
        hex.push('0');
    }
    hex.iter().rev().collect()
}

#[test]
fn hex_of_decimal_converts() {
    assert_eq!(hex_of_decimal("0"), "0");
    assert_eq!(hex_of_decimal("255"), "ff");
    assert_eq!(
        hex_of_decimal("1461501637330902918203684832716283019655932542975"),
        "ffffffffffffffffffffffffffffffffffffffff"
    );
}

#[test]
#[ignore = "needs solc 0.8.39, a built ratsol-lean and cvc5 1.5.0"]
fn the_report_shows_the_counterexample() {
    let dir = tempfile::tempdir().unwrap();
    let spec = mutant_spec(dir.path(), "Owner", "OwnerBuggy");
    let (code, out) = ratsol(
        &examples_dir(),
        &[
            "src/mutants/OwnerBuggy.sol",
            "--spec",
            spec.to_str().unwrap(),
            "--cvc5",
            &cvc5(),
        ],
    );
    assert_eq!(code, 1);
    assert!(out.contains(": DISPROVED\n"), "{out}");
    assert!(
        out.contains(
            "  open      setOwner(address)\n            counterexample: reverts_if holds, but the \
             call did not revert\n              caller       0x"
        ),
        "{out}"
    );
    assert!(out.contains("(address)\n"), "{out}");
    assert!(
        out.contains("This result relies on, without proof:"),
        "{out}"
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_cvc5_that_is_not_the_pinned_binary_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("cvc5");
    std::fs::write(&fake, "not cvc5").unwrap();
    let (code, r) = verify_json(
        &examples_dir(),
        &[
            "src/Owner.sol",
            "--spec",
            "spec/Owner.spec",
            "--cvc5",
            fake.to_str().unwrap(),
        ],
    );
    assert_eq!(r["status"], "ERROR", "{r:#}");
    assert_eq!(code, 1);
    assert!(
        r["reason"]
            .as_str()
            .unwrap()
            .contains("is not the official cvc5 1.5.0 binary")
    );
}
