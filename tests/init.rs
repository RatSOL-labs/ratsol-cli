//! `ratsol init` end to end.
//!
//! The test that is ignored by default needs solc 0.8.39 (solc-select's copy, or `RATSOL_SOLC`), a
//! ratsol-lean checkout built with `ratsol setup --lean-dir` (`RATSOL_LEAN_DIR`, or `../ratsol-lean`)
//! and ratsol-examples (`RATSOL_EXAMPLES_DIR`, or `../ratsol-examples`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

/// What `forge init` writes, and a setting of another tool.
const FORGE: &str = "[profile.default]\nsrc = \"src\"\nout = \"out\"\nlibs = [\"lib\"]\n\n\
                     # See more config options\n\n[fmt]\nline_length = 100 # wide\n";

const ADDED: &str = "solc_version = \"0.8.39\"\nvia_ir = true\nevm_version = \"cancun\"\n\
                     optimizer = true\noptimizer_runs = 200\n";

fn sibling(env: &str, name: &str) -> PathBuf {
    std::env::var_os(env).map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(name)
    })
}

/// A directory with `files`, each a path and a text.
fn dir(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// The files in `dir`, by their paths from it.
fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(next) = dirs.pop() {
        for entry in std::fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                found.insert(name, std::fs::read_to_string(path).unwrap());
            }
        }
    }
    found
}

fn ratsol(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ratsol"))
        .args(args)
        .current_dir(cwd)
        .env("RATSOL_LEAN_DIR", sibling("RATSOL_LEAN_DIR", "ratsol-lean"))
        .env_remove("RATSOL_CVC5")
        .env_remove("FOUNDRY_PROFILE")
        // nothing that `ratsol setup` installed
        .env(
            "RATSOL_HOME",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-home"),
        )
        .output()
        .expect("ratsol runs")
}

/// What `ratsol init` with `args` in `cwd` prints to stdout and stderr. It must succeed.
fn init(cwd: &Path, args: &[&str]) -> (String, String) {
    let out = ratsol(cwd, &[&["init"], args].concat());
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    (text(&out.stdout), text(&out.stderr))
}

/// Why `ratsol init` with `args` in `cwd` fails. It must leave every file there as it is.
fn refused(cwd: &Path, args: &[&str]) -> String {
    let before = files(cwd);
    let out = ratsol(cwd, &[&["init"], args].concat());
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(files(cwd), before);
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn sets_up_an_empty_directory() {
    let dir = dir(&[]);
    let next = "\nNext: write a contract in src/, then start its specification: \
                ratsol spec new <Contract>\n";
    let (out, err) = init(dir.path(), &[]);
    assert_eq!(
        out,
        format!(
            "created  foundry.toml    solc 0.8.39, via IR, EVM cancun, optimizer on (200 runs)\n\
             created  src/\ncreated  ratsol.toml\ncreated  spec/.gitkeep\n{next}"
        )
    );
    assert_eq!(err, "");
    let written = files(dir.path());
    let names: Vec<_> = written.keys().collect();
    assert_eq!(names, ["foundry.toml", "ratsol.toml", "spec/.gitkeep"]);
    assert_eq!(
        written["foundry.toml"],
        format!("[profile.default]\nsrc = \"src\"\nout = \"out\"\nlibs = [\"lib\"]\n{ADDED}")
    );
    assert_eq!(
        written["ratsol.toml"],
        "[project]\nsrc = \"src\"\nspec = \"spec\"\n"
    );
    assert!(dir.path().join("src").is_dir());

    // again, there is nothing to do
    let (out, _) = init(dir.path(), &[]);
    assert_eq!(
        out,
        format!("exists   foundry.toml\nexists   ratsol.toml\nexists   spec/\n{next}")
    );
    assert_eq!(files(dir.path()), written);
}

#[test]
fn writes_the_example_to_a_new_directory() {
    let dir = dir(&[]);
    let (out, _) = init(dir.path(), &["a b/hello", "--example"]);
    assert_eq!(
        out,
        "created  a b/hello/foundry.toml    solc 0.8.39, via IR, EVM cancun, optimizer on (200 \
         runs)\n\
         created  a b/hello/ratsol.toml\n\
         created  a b/hello/src/Owner.sol\n\
         created  a b/hello/spec/Owner.spec\n\n\
         Next: cd 'a b/hello' && ratsol verify\n"
    );
    let written = files(dir.path());
    assert_eq!(written.len(), 4);
    let (out, _) = init(&dir.path().join("a b/hello"), &["--example"]);
    assert_eq!(
        out,
        "exists   foundry.toml\nexists   ratsol.toml\nexists   src/Owner.sol\n\
         exists   spec/Owner.spec\n\nNext: ratsol verify\n"
    );
    assert_eq!(files(dir.path()), written);
    // also after a change to the specification
    std::fs::write(
        dir.path().join("a b/hello/spec/Owner.spec"),
        "spec Owner {}",
    )
    .unwrap();
    init(dir.path(), &["a b/hello", "--example"]);
}

#[test]
fn completes_a_foundry_project() {
    let dir = dir(&[
        ("foundry.toml", FORGE),
        ("src/Counter.sol", "contract Counter {}"),
        ("src/A.sol", "contract A {}"),
        ("src/old/A.sol", "contract A {}"),
        ("test/Counter.t.sol", "contract CounterTest {}"),
    ]);
    let (out, err) = init(dir.path(), &[]);
    assert_eq!(
        out,
        "updated  foundry.toml    added solc_version = \"0.8.39\", via_ir = true, \
         evm_version = \"cancun\", optimizer = true, optimizer_runs = 200\n\
         created  ratsol.toml\ncreated  spec/.gitkeep\n\n\
         Contracts in src/ without a specification:\n\
        \x20 A          ratsol spec new A --source src/A.sol\n\
        \x20 A          ratsol spec new A --source src/old/A.sol\n\
        \x20 Counter    ratsol spec new Counter\n"
    );
    assert_eq!(err, "");
    let text = &files(dir.path())["foundry.toml"];
    assert_eq!(
        *text,
        FORGE.replace("[\"lib\"]\n", &format!("[\"lib\"]\n{ADDED}"))
    );
}

#[test]
fn warns_of_a_setting_and_leaves_it() {
    let text = "[profile.default]\nsolc = \"0.8.39\"\nvia_ir = false # slow\n\
                evm_version = \"cancun\"\noptimizer = false\n";
    let dir = dir(&[("foundry.toml", text)]);
    let (out, err) = init(dir.path(), &[]);
    assert!(out.starts_with("exists   foundry.toml\n"), "{out}");
    assert_eq!(
        err,
        "warning: foundry.toml sets via_ir = false; ratsol verify needs via_ir = true and gives \
         ERROR until it is changed\n"
    );
    assert_eq!(files(dir.path())["foundry.toml"], text);
}

#[test]
fn warns_of_a_setting_in_the_chosen_profile() {
    let text = "[profile.default]\n[profile.ci]\nvia_ir = false\n";
    for (profile, warns) in [("ci", true), ("", false)] {
        let out = Command::new(env!("CARGO_BIN_EXE_ratsol"))
            .arg("init")
            .current_dir(dir(&[("foundry.toml", text)]).path())
            .env("FOUNDRY_PROFILE", profile)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err.contains("sets via_ir = false"), warns, "{err}");
    }
}

#[test]
fn warns_in_another_project() {
    let dir = dir(&[("foundry.toml", ""), ("src/a/C.sol", "contract C {}")]);
    let inner = dir.path().join("src/a");
    let (_, err) = init(&inner, &[]);
    assert!(
        err.starts_with("warning: this directory is in the project in "),
        "{err}"
    );
    // it is a project of its own now
    assert_eq!(init(&inner, &[]).1, "");
}

#[test]
fn follows_the_directories_of_the_project() {
    let dir = dir(&[
        ("foundry.toml", "[profile.default]\nsrc = \"contracts\"\n"),
        ("ratsol.toml", "[project]\nspec = \"specs\"\n"),
        ("contracts/C.sol", "contract C {}"),
    ]);
    let (out, _) = init(dir.path(), &["--example"]);
    for line in [
        "exists   ratsol.toml\n",
        "created  contracts/Owner.sol\n",
        "created  specs/Owner.spec\n",
        "\nContracts in contracts/ without a specification:\n  C    ratsol spec new C\n",
        "\nNext: ratsol verify\n",
    ] {
        assert!(out.contains(line), "{out}");
    }

    // without a setting, Foundry takes `contracts` if there is no `src`
    std::fs::remove_file(dir.path().join("foundry.toml")).unwrap();
    std::fs::remove_file(dir.path().join("ratsol.toml")).unwrap();
    init(dir.path(), &[]);
    let written = files(dir.path());
    for file in ["foundry.toml", "ratsol.toml"] {
        assert!(written[file].contains("\nsrc = \"contracts\"\n"), "{file}");
    }
    assert!(!dir.path().join("src").exists());
}

#[test]
fn takes_the_source_directory_from_ratsol_toml() {
    let config = ("ratsol.toml", "[project]\nsrc = \"src/core\"\n");
    // Foundry builds all of `src` if that is there, and must go on doing so
    for (files_there, src) in [
        (vec![config], "src/core"),
        (vec![config, ("src/A.sol", "contract A {}")], "src"),
    ] {
        let dir = dir(&files_there);
        init(dir.path(), &[]);
        let text = &files(dir.path())["foundry.toml"];
        assert!(text.contains(&format!("\nsrc = \"{src}\"\n")), "{text}");
        assert!(dir.path().join("src/core").is_dir());
    }
}

#[test]
fn keeps_the_libraries_that_foundry_finds() {
    for (libs, line) in [
        (vec![("node_modules/a/A.sol", "")], "[\"node_modules\"]"),
        (
            vec![("node_modules/a/A.sol", ""), ("lib/b/B.sol", "")],
            "[\"lib\", \"node_modules\"]",
        ),
    ] {
        let dir = dir(&libs);
        init(dir.path(), &[]);
        let text = &files(dir.path())["foundry.toml"];
        assert!(text.contains(&format!("\nlibs = {line}\n")), "{text}");
    }
}

#[test]
fn writes_the_example_for_the_solc_of_the_project() {
    let dir = dir(&[("foundry.toml", "[profile.default]\nsolc = \"0.8.20\"\n")]);
    init(dir.path(), &["--example"]);
    let written = files(dir.path());
    assert!(written["src/Owner.sol"].contains("\npragma solidity 0.8.20;\n"));
    assert!(written["foundry.toml"].contains("\nevm_version = \"shanghai\"\n"));
    // the same source is still the example the second time
    let (out, _) = init(dir.path(), &["--example"]);
    assert!(out.contains("exists   spec/Owner.spec\n"), "{out}");
}

#[test]
fn does_not_specify_another_contract_with_the_example() {
    let source = "contract Owner { uint256 x; }";
    let dir = dir(&[("src/Owner.sol", source)]);
    let (out, _) = init(dir.path(), &["--example"]);
    assert!(out.contains("exists   src/Owner.sol\n"), "{out}");
    assert!(out.ends_with("  Owner    ratsol spec new Owner\n"), "{out}");
    let written = files(dir.path());
    assert_eq!(written["src/Owner.sol"], source);
    assert!(!written.contains_key("spec/Owner.spec"));
}

#[test]
fn refuses_an_example_that_would_not_be_proved() {
    let entry = "[[contract]]\nname = \"Owner\"\nspec = \".envrc\"\n";
    for (file, text, says) in [
        (
            "src/Auth.sol",
            "contract Owner {}",
            "src/Auth.sol declares a contract Owner already",
        ),
        (
            "ratsol.toml",
            "[[contract]]\nname = \"A\"\n",
            "is not one of them: add a [[contract]] entry",
        ),
        ("ratsol.toml", entry, ".envrc is not a .spec file"),
        (
            "spec/Owner.spec",
            "spec Owner {}",
            "spec/Owner.spec is there and is not the example's",
        ),
    ] {
        let err = refused(dir(&[(file, text)]).path(), &["--example"]);
        assert!(err.contains(says), "{err}");
    }
}

#[test]
fn changes_nothing_in_a_broken_project() {
    for (file, text) in [
        ("foundry.toml", "[profile"),
        ("foundry.toml", "[profile.default]\nsrc = 1\n"),
        ("ratsol.toml", "[project]\nspecs = \"a\"\n"),
    ] {
        let err = refused(dir(&[(file, text)]).path(), &[]);
        assert!(err.starts_with(&format!("error: {file}: ")), "{err}");
    }
    for file in ["src", "spec"] {
        let err = refused(dir(&[(file, "")]).path(), &[]);
        assert_eq!(err, format!("error: {file} is not a directory\n"));
    }
    let err = refused(dir(&[("file", "")]).path(), &["file"]);
    assert!(err.starts_with("error: cannot create file: "), "{err}");
}

#[test]
fn writes_nowhere_else() {
    let outside = "is outside the project";
    for (file, text) in [
        ("p/ratsol.toml", "[project]\nspec = \"../out\"\n"),
        ("p/ratsol.toml", "[project]\nsrc = \"../out\"\n"),
        ("p/foundry.toml", "[profile.default]\nsrc = \"../out\"\n"),
    ] {
        let err = refused(dir(&[(file, text)]).path(), &["p", "--example"]);
        assert!(err.contains(outside), "{file} {text}: {err}");
    }
    for file in ["foundry.toml", "ratsol.toml", "spec"] {
        let dir = dir(&[("p/src/C.sol", ""), ("out/foundry.toml", "")]);
        let to = if file == "spec" {
            "../out"
        } else {
            "../out/foundry.toml"
        };
        std::os::unix::fs::symlink(to, dir.path().join("p").join(file)).unwrap();
        let err = refused(dir.path(), &["p"]);
        assert!(err.contains(outside), "{file}: {err}");
    }
}

#[test]
#[ignore = "needs solc 0.8.39, a built ratsol-lean and ratsol-examples"]
fn the_example_is_proved() {
    let dir = dir(&[]);
    init(dir.path(), &["hello", "--example"]);
    let project = dir.path().join("hello");
    for file in ["src/Owner.sol", "spec/Owner.spec"] {
        let original = sibling("RATSOL_EXAMPLES_DIR", "ratsol-examples").join(file);
        assert_eq!(
            files(&project)[file],
            std::fs::read_to_string(original).unwrap()
        );
    }
    let out = ratsol(&project, &["verify"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("1 contract: 1 PROVED\n"), "{text}");
}
