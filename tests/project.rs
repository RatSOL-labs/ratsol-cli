//! `ratsol verify` without a source file, end to end, on the project in `tests/fixtures/project`.
//!
//! The tests that are ignored by default need solc 0.8.39 (solc-select's copy, or `RATSOL_SOLC`) and
//! a ratsol-lean checkout built with `ratsol setup --lean-dir` (`RATSOL_LEAN_DIR`, or
//! `../ratsol-lean`). The one proof they run is of a small contract.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

fn manifest_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn lean_dir() -> PathBuf {
    std::env::var_os("RATSOL_LEAN_DIR").map_or_else(
        || manifest_dir().parent().unwrap().join("ratsol-lean"),
        PathBuf::from,
    )
}

/// `ratsol verify` with `args` in `cwd`, without anything that `ratsol setup` installed.
fn verify(cwd: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ratsol"));
    command
        .arg("verify")
        .args(args)
        .current_dir(cwd)
        .env("RATSOL_LEAN_DIR", lean_dir())
        .env(
            "RATSOL_HOME",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-home"),
        )
        .env_remove("RATSOL_CVC5")
        .env_remove("FOUNDRY_PROFILE");
    command
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// A copy of the fixture project, in a directory that no other project is around.
fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(
        &manifest_dir()
            .join("tests")
            .join("fixtures")
            .join("project"),
        dir.path(),
    );
    dir
}

/// What `out` holds as JSON, checked against the project's schema and, for each result, the core's.
fn results(out: &Output) -> Value {
    let read = |path: PathBuf| -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    };
    let json: Value = serde_json::from_slice(&out.stdout).expect("the output is JSON");
    let schema = manifest_dir().join("schema/project-result.v2.schema.json");
    jsonschema::validate(&read(schema), &json).unwrap();
    let schema = read(lean_dir().join("schema/verify-result.v1.schema.json"));
    for result in json["results"].as_array().unwrap() {
        jsonschema::validate(&schema, result).unwrap();
    }
    json
}

#[test]
fn needs_a_project_or_a_source() {
    let dir = tempfile::tempdir().unwrap();
    let out = verify(dir.path(), &[]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no foundry.toml or ratsol.toml"));
}

#[test]
fn a_project_without_specifications_does_not_pass() {
    let dir = project();
    std::fs::remove_dir_all(dir.path().join("spec")).unwrap();
    let out = verify(dir.path(), &[]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("  Best (src/Best.sol)\n"), "{text}");
}

#[test]
fn a_missing_file_is_named() {
    let dir = project();
    std::fs::remove_file(dir.path().join("spec/Store.spec")).unwrap();
    for (source, says) in [
        ("src/Gone.sol", "cannot read src/Gone.sol"),
        (
            "src/Store.sol",
            "Store has no specification at spec/Store.spec",
        ),
    ] {
        let out = verify(dir.path(), &[source]).output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(says), "{text}");
    }
}

#[test]
fn a_misspelled_setting_is_an_error() {
    let dir = project();
    let config = dir.path().join("ratsol.toml");
    std::fs::write(config, "[verify]\nmax_heartbeat = 1\n").unwrap();
    let out = verify(dir.path(), &[]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unknown field `max_heartbeat`"), "{err}");
}

/// The end of the notes if `n` were skipped and not allowed.
fn refusal(n: usize) -> String {
    format!(
        "\nFailed, whatever the results are: {n} skipped without permission, as listed above. Have \
         each verified, or allow it with --allow-skipped <file or directory>.\n"
    )
}

/// The notes on specifications hold whatever the results are, so these tests need no solc: without
/// one, every result is an ERROR.
fn verify_without_solc(cwd: &Path, args: &[&str]) -> Output {
    let args = [args, &["--solc", "gone"]].concat();
    verify(cwd, &args).output().unwrap()
}

#[test]
fn a_specification_that_is_not_verified_is_named() {
    let dir = project();
    let notes =
        "Specifications that were not verified:\n  spec/Store.spec\n".to_string() + &refusal(1);
    let config = "[[contract]]\nname = \"Best\"\n";
    std::fs::write(dir.path().join("ratsol.toml"), config).unwrap();
    let out = verify_without_solc(dir.path(), &[]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.ends_with(&format!("\n\n{notes}")), "{text}");
    // also when the report goes to a file
    assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
    // and for a person who reads the JSON's log
    let out = verify_without_solc(dir.path(), &["--json"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let schema = manifest_dir().join("schema/project-result.v2.schema.json");
    let schema = serde_json::from_str(&std::fs::read_to_string(schema).unwrap()).unwrap();
    jsonschema::validate(&schema, &json).unwrap();
    assert_eq!(json["results"].as_array().unwrap().len(), 1);
    assert_eq!(
        json["unspecified"],
        json!([{ "source": "src/Store.sol", "name": "Free" }])
    );
    assert_eq!(
        json["skipped"],
        json!([skipped_json("specification", "spec/Store.spec", false)])
    );
}

/// The entry of the JSON for what was skipped at `path` and is not a contract.
fn skipped_json(kind: &str, path: &str, allowed: bool) -> Value {
    json!({ "kind": kind, "path": path, "through": null, "contract": null, "verified": null, "allowed": allowed })
}

#[test]
fn what_is_allowed_is_still_named() {
    let dir = project();
    let config = "[[contract]]\nname = \"Best\"\n";
    std::fs::write(dir.path().join("ratsol.toml"), config).unwrap();
    std::fs::create_dir(dir.path().join("src/core")).unwrap();
    let copy = dir.path().join("src/core/Best.t.sol");
    std::fs::copy(dir.path().join("src/Best.sol"), copy).unwrap();
    let specs = "Specifications that were not verified:\n  spec/Store.spec\n";
    let contracts = "Verified, but another contract has the same name:\n  \
                     Best: src/Best.sol, not src/core/Best.t.sol\n";
    let allowed = "Allowed with --allow-skipped: ";
    let (spec, core) = ("spec/Store.spec", "src/core");
    for (paths, notes) in [
        (vec![], format!("{specs}\n{contracts}{}", refusal(2))),
        (
            vec![spec],
            format!("{contracts}\n{allowed}{specs}{}", refusal(1)),
        ),
        (
            vec![core, spec],
            format!("{allowed}{specs}\n{allowed}{contracts}"),
        ),
        (
            vec![core, spec, "src/cor"],
            format!(
                "{allowed}{specs}\n{allowed}{contracts}\n\
                 Given with --allow-skipped, but nothing was skipped there:\n  src/cor\n"
            ),
        ),
    ] {
        let args: Vec<_> = paths.iter().flat_map(|p| ["--allow-skipped", p]).collect();
        let out = verify_without_solc(dir.path(), &args);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.ends_with(&format!("\n\n{notes}")), "{text}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
        let out = verify_without_solc(dir.path(), &[&args[..], &["--json"]].concat());
        assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        let contract = json!({
            "kind": "contract",
            "path": "src/core/Best.t.sol",
            "through": null,
            "contract": "Best",
            "verified": "src/Best.sol",
            "allowed": paths.contains(&core),
        });
        let spec = skipped_json("specification", spec, paths.contains(&spec));
        assert_eq!(json["skipped"], json!([spec, contract]));
    }
}

/// Whoever wrote the project must not be able to allow what it makes `ratsol` skip.
#[test]
fn the_project_cannot_allow_what_is_skipped() {
    let dir = project();
    let write = |path: &str, text: &str| std::fs::write(dir.path().join(path), text).unwrap();
    let entry = "[[contract]]\nname = \"Best\"\n";
    for key in ["allow_skipped", "allow-skipped"] {
        let setting = format!("{key} = [\"spec/Store.spec\"]\n");
        for config in [
            format!("{setting}{entry}"),
            format!("[project]\n{setting}{entry}"),
            format!("[verify]\n{setting}{entry}"),
            format!("{entry}{setting}"),
        ] {
            write("ratsol.toml", &config);
            let out = verify_without_solc(dir.path(), &["--json"]);
            assert_eq!(out.status.code(), Some(1));
            let json: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(json["ok"], false);
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains(&format!("unknown field `{key}`")), "{err}");
        }
        // Foundry's file may have any key
        write("ratsol.toml", entry);
        let foundry = dir.path().join("foundry.toml");
        let text = std::fs::read_to_string(&foundry).unwrap();
        write("foundry.toml", &format!("{text}\n{setting}"));
        let out = verify_without_solc(dir.path(), &["--json"]);
        write("foundry.toml", &text);
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["skipped"][0]["allowed"], false, "{json:#}");
    }
}

#[test]
fn a_path_that_allows_everything_is_a_usage_error() {
    let dir = project();
    for args in [
        &["--allow-skipped", "."][..],
        &["--allow-skipped", "/"],
        &["--allow-skipped", ""],
        &["--allow-skipped"],
        // one contract is named, so nothing is skipped
        &["src/Best.sol", "--allow-skipped", "lib"],
    ] {
        let out = verify_without_solc(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
    }
}

/// With `src = "."`, the contracts of the libraries are in the source directory.
#[test]
fn a_library_in_the_source_directory_can_be_allowed() {
    let dir = project();
    let foundry = dir.path().join("foundry.toml");
    let text = std::fs::read_to_string(&foundry).unwrap();
    let text = text.replace("src = \"src\"", "src = \".\"");
    std::fs::write(&foundry, text).unwrap();
    let from = dir.path().join("src/Best.sol");
    std::fs::copy(from, dir.path().join("lib/helpers/Best.sol")).unwrap();
    for (args, allowed) in [
        (&["--json"][..], false),
        (&["--json", "--allow-skipped", "lib"], true),
    ] {
        let out = verify_without_solc(dir.path(), args);
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["skipped"].as_array().unwrap().len(), 1, "{json:#}");
        assert_eq!(json["skipped"][0]["path"], "lib/helpers/Best.sol");
        assert_eq!(json["skipped"][0]["allowed"], allowed);
    }
}

/// A directory with a `lake` that writes the result of a proof, whatever it is asked to verify.
#[cfg(unix)]
fn lake_that_proves() -> TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let lake = dir.path().join("lake");
    let proved = manifest_dir().join("tests/fixtures/owner-proved.json");
    let text = format!(
        "#!/bin/sh\nwhile [ \"$1\" != --output ]; do shift; done\ncp '{}' \"$2\"\n",
        proved.display()
    );
    std::fs::write(&lake, text).unwrap();
    std::fs::set_permissions(&lake, PermissionsExt::from_mode(0o755)).unwrap();
    let core = dir.path().join("Ratsol/Verify");
    std::fs::create_dir_all(&core).unwrap();
    std::fs::write(core.join("Main.lean"), "").unwrap();
    dir
}

#[cfg(unix)]
#[test]
#[ignore = "needs solc 0.8.39"]
fn what_is_skipped_decides_the_exit_code_if_all_is_proved() {
    let (dir, lake) = (project(), lake_that_proves());
    let config = "[[contract]]\nname = \"Best\"\n";
    std::fs::write(dir.path().join("ratsol.toml"), config).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = [lake.path().to_path_buf()]
        .into_iter()
        .chain(std::env::split_paths(&path));
    let path = std::env::join_paths(path).unwrap();
    for (allowed, code) in [
        (&[][..], 1),
        (&["--allow-skipped", "spec/Best.spec"], 1),
        (&["--allow-skipped", "spec/Store.spec"], 0),
    ] {
        for json in [&[][..], &["--json"]] {
            let out = verify(dir.path(), &[allowed, json].concat())
                .env("PATH", &path)
                .env("RATSOL_LEAN_DIR", lake.path())
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(code), "{out:?}");
            if !json.is_empty() {
                let json: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(json["ok"], code == 0);
                assert_eq!(json["summary"]["PROVED"], 1);
            }
        }
    }
}

#[test]
fn a_project_whose_specifications_are_all_verified_gets_no_note() {
    let dir = project();
    let all = "[[contract]]\nname = \"Store\"\n[[contract]]\nname = \"Best\"\n";
    for config in ["", all] {
        std::fs::write(dir.path().join("ratsol.toml"), config).unwrap();
        for args in [&[][..], &["src/Best.sol"]] {
            let out = verify_without_solc(dir.path(), args);
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(!text.to_lowercase().contains("specifications"), "{text}");
            assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{config}");
            let out = verify_without_solc(dir.path(), &[args, &["--json"]].concat());
            assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{config}");
        }
    }
}

#[test]
fn a_specification_at_another_place_is_named() {
    let dir = project();
    let write = |path: &str, text: &str| std::fs::write(dir.path().join(path), text).unwrap();
    // the name of the directory would clear the terminal
    std::fs::create_dir(dir.path().join("weak\u{1b}[2J")).unwrap();
    write("weak\u{1b}[2J/Best.spec", "spec Best {\n}\n");
    let config = r#"
[[contract]]
name = "Best"
spec = "weak\u001b[2J/Best.spec"

[[contract]]
name = "Store"
"#;
    write("ratsol.toml", config);
    let moved = "Verified against a specification that is not at the usual place:\n  \
                 Best: weak\\u{1b}[2J/Best.spec, not spec/Best.spec\n";
    let skipped = "Specifications that were not verified:\n  spec/Best.spec\n\n";
    for (args, notes) in [
        (&[][..], format!("{skipped}{moved}{}", refusal(1))),
        (&["src/Best.sol"], moved.to_string()),
    ] {
        let out = verify_without_solc(dir.path(), args);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.ends_with(&notes), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
        let out = verify_without_solc(dir.path(), &[args, &["--json"]].concat());
        assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
    }
    // a specification that the command names is not a surprise
    let args = ["src/Best.sol", "--spec", "spec/Best.spec", "--json"];
    let out = verify_without_solc(dir.path(), &args);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

#[test]
fn another_contract_with_the_name_of_a_verified_one_is_named() {
    let dir = project();
    let copy = |to: &str| {
        let to = dir.path().join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(dir.path().join("src/Best.sol"), to).unwrap();
    };
    let notes = |other: &str| {
        format!(
            "Verified, but another contract has the same name:\n  Best: src/Best.sol, not {other}\n{}",
            refusal(1)
        )
    };
    let check = |notes: &str| {
        let out = verify_without_solc(dir.path(), &[]);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.ends_with(&format!("\n\n{notes}")), "{text}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
        let out = verify_without_solc(dir.path(), &["--json"]);
        assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["results"].as_array().unwrap().len(), 2);
    };
    copy("src/.core/Best.sol");
    check(&notes("src/.core/Best.sol"));
    std::fs::remove_dir_all(dir.path().join("src/.core")).unwrap();
    copy("src/core/Best.sol");
    let config = "[[contract]]\nname = \"Store\"\n\
                  [[contract]]\nname = \"Best\"\nsource = \"src/Best.sol\"\n";
    std::fs::write(dir.path().join("ratsol.toml"), config).unwrap();
    check(&notes("src/core/Best.sol"));
    // a source that the command names is not a surprise
    let out = verify_without_solc(dir.path(), &["src/Best.sol", "--json"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

#[test]
fn another_source_directory_than_foundrys_is_named() {
    let dir = project();
    let config = dir.path().join("ratsol.toml");
    std::fs::create_dir(dir.path().join("src/decoy")).unwrap();
    for name in ["Best.sol", "Store.sol"] {
        let to = dir.path().join("src/decoy").join(name);
        std::fs::copy(dir.path().join("src").join(name), to).unwrap();
    }
    std::fs::write(&config, "[project]\nsrc = \"src/decoy\"\n").unwrap();
    let notes = "Contracts were looked for in another directory than Foundry's:\n  \
                 src/decoy, not src\n\n\
                 Verified, but another contract has the same name:\n  \
                 Best: src/decoy/Best.sol, not src/Best.sol\n  \
                 Store: src/decoy/Store.sol, not src/Store.sol\n"
        .to_string()
        + &refusal(2);
    let out = verify_without_solc(dir.path(), &[]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.ends_with(&format!("\n\n{notes}")), "{text}");
    assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
    let out = verify_without_solc(dir.path(), &["--json"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), notes);
    // the same directory as Foundry's, written in another way
    std::fs::remove_dir_all(dir.path().join("src/decoy")).unwrap();
    std::fs::write(&config, "[project]\nsrc = \"./src/../src/\"\n").unwrap();
    let out = verify_without_solc(dir.path(), &["--json"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

/// solc ends a `//` comment at a carriage return too.
#[test]
fn a_carriage_return_does_not_hide_a_contract() {
    let dir = project();
    let text = std::fs::read_to_string(dir.path().join("src/Best.sol")).unwrap();
    let hidden = text.replace("contract Best", "// the vault\rcontract Best");
    assert_ne!(hidden, text);
    std::fs::write(dir.path().join("src/Real.sol"), hidden).unwrap();
    let out = verify_without_solc(dir.path(), &[]);
    let text = String::from_utf8_lossy(&out.stdout);
    let error = "several files declare a contract Best (src/Best.sol, src/Real.sol)";
    assert!(text.contains(error), "{text}");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn every_specified_contract_has_a_result() {
    let dir = project();
    let spec = dir.path().join("spec").join("Gone.spec");
    std::fs::write(spec, "spec Gone {\n}\n").unwrap();
    // from a directory inside the project
    let out = verify(&dir.path().join("src"), &["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let json = results(&out);
    assert_eq!(json["ok"], false);
    assert_eq!(
        json["summary"],
        json!({ "PROVED": 1, "DISPROVED": 0, "UNKNOWN": 0, "UNSUPPORTED": 1, "ERROR": 1 })
    );
    let [best, gone, store] = json["results"].as_array().unwrap().as_slice() else {
        panic!("not three results: {json:#}")
    };
    assert_eq!(best["status"], "PROVED", "{best:#}");
    // sources are named from the root, and compiled with the settings of foundry.toml
    assert_eq!(
        best["contract"],
        json!({ "source": "src/Best.sol", "name": "Best" })
    );
    assert_eq!(
        best["compiler"]["optimizer"],
        json!({ "enabled": true, "runs": 1000 })
    );
    assert_eq!(gone["contract"], Value::Null);
    assert_eq!(gone["reason"], "spec/Gone.spec: no contract Gone in src");
    assert_eq!(store["status"], "UNSUPPORTED", "{store:#}");
    assert_eq!(
        json["unspecified"],
        json!([{ "source": "src/Store.sol", "name": "Free" }])
    );
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn reports_only_the_listed_contracts() {
    let dir = project();
    let config = dir.path().join("ratsol.toml");
    std::fs::write(config, "[[contract]]\nname = \"Store\"\n").unwrap();
    let out = verify(dir.path(), &[]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    let first = "Store (src/Store.sol) against spec/Store.spec: UNSUPPORTED\n";
    assert!(text.starts_with(first), "{text}");
    let last = "\n\n1 contract: 1 UNSUPPORTED\n\nNot verified, without a specification:\n  \
                Free (src/Store.sol)\n\nSpecifications that were not verified:\n  \
                spec/Best.spec\n"
        .to_string()
        + &refusal(1);
    assert!(text.ends_with(&last), "{text}");
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn a_rejected_setting_is_named_in_every_result() {
    let dir = project();
    let out = verify(dir.path(), &["--json"])
        .env("FOUNDRY_PROFILE", "legacy")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let json = results(&out);
    for (result, name) in json["results"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["Best", "Store"])
    {
        assert_eq!(result["status"], "ERROR");
        assert_eq!(result["contract"]["name"], name);
        let reason = result["reason"].as_str().unwrap();
        assert!(reason.contains("sets via_ir = false"), "{reason}");
    }
}

#[test]
#[ignore = "needs solc 0.8.39 and a built ratsol-lean"]
fn one_contract_is_compiled_as_in_the_project() {
    // Store is UNSUPPORTED only after it was compiled, which takes its import
    let dir = project();
    let out = verify(dir.path(), &["src/Store.sol", "--json"])
        .output()
        .unwrap();
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["status"], "UNSUPPORTED", "{json:#}");
    assert_eq!(json["compiler"]["optimizer"]["runs"], 1000);
}
