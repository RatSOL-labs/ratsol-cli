//! solc: finding it, checking that it is an official binary, and compiling with it.
//!
//! Ratsol's proofs are about the Yul one exact solc release produces, so `ratsol verify` uses only
//! the releases it supports, and only the official binaries of them: the SHA-256 of the file must be
//! one that binaries.soliditylang.org lists for this platform. The contract is compiled once, with
//! standard JSON, so that the Yul the Lean core verifies and the bytecode it reports come from the
//! same run.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::install;
use crate::releases::{self, Release};

/// Downloads the official binary of `release` for this platform to `to`. It is not checked here: see
/// `check`.
pub fn download(release: &Release, to: &Path) -> Result<(), String> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let url = release.url(os, arch).ok_or_else(|| {
        format!(
            "there is no official solc {} binary for {os} on {arch}",
            release.version
        )
    })?;
    install::download(&url, to)
}

/// Where solc-select keeps `release` under the home directory `home`.
fn solc_select_path(home: &Path, release: &Release) -> PathBuf {
    let name = format!("solc-{}", release.version);
    home.join(".solc-select")
        .join("artifacts")
        .join(&name)
        .join(&name)
}

/// The solc binary to use: `flag` (`--solc`), else `env` (`RATSOL_SOLC`), else the first of these
/// there is: `installed`, where `ratsol setup` installs `release`, and solc-select's copy of
/// `release` under `home`.
pub fn locate(
    flag: Option<&Path>,
    env: Option<PathBuf>,
    installed: Option<PathBuf>,
    home: Option<&Path>,
    release: &Release,
) -> Result<PathBuf, String> {
    if let Some(path) = flag {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = env {
        return Ok(path);
    }
    [installed, home.map(|home| solc_select_path(home, release))]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .ok_or_else(|| {
            format!(
                "no solc {} found: run `ratsol setup` in the directory of the project, pass --solc \
                 or set RATSOL_SOLC",
                release.version
            )
        })
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The release that `path` is the official binary of for this platform, by its SHA-256. It must be
/// `wanted`, if that is given, and say so itself (`--version`).
pub fn check(path: &Path, wanted: Option<&Release>) -> Result<&'static Release, String> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    if releases::latest().sha256(os, arch).is_none() {
        return Err(format!(
            "ratsol verify has no SHA-256 of solc for {os} on {arch}; it runs on macOS and on Linux \
             x86-64"
        ));
    }
    let bytes =
        std::fs::read(path).map_err(|e| format!("cannot read solc at {}: {e}", path.display()))?;
    let actual = hex(&Sha256::digest(&bytes));
    let found = releases::all()
        .iter()
        .find(|r| r.sha256(os, arch) == Some(&actual));
    let release = match (found, wanted) {
        (Some(found), None) => found,
        (Some(found), Some(wanted)) if found == wanted => found,
        (Some(found), Some(wanted)) => {
            return Err(format!(
                "{} is solc {}, not {}",
                path.display(),
                found.version,
                wanted.version
            ));
        }
        (None, Some(wanted)) => {
            return Err(format!(
                "{} is not the official solc {} binary for {os}: its SHA-256 is {actual}, expected {}",
                path.display(),
                wanted.version,
                wanted.sha256(os, arch).unwrap_or("none")
            ));
        }
        (None, None) => {
            return Err(format!(
                "{} is not the official binary of a solc from {} for {os}: its SHA-256 is {actual}",
                path.display(),
                releases::range()
            ));
        }
    };
    let out = Command::new(path)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", path.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !stdout.contains(&format!("Version: {}", release.long_version)) {
        return Err(format!(
            "{} --version does not say {}:\n{}",
            path.display(),
            release.long_version,
            stdout.trim()
        ));
    }
    Ok(release)
}

/// The settings of a compilation that a project may choose. The contract is always compiled via IR, for
/// the EVM version of the release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The release to compile with, if the project names one.
    pub solc: Option<&'static Release>,
    /// The EVM version, if the project names one. It must be the one of the release.
    pub evm_version: Option<String>,
    pub optimizer: bool,
    pub optimizer_runs: u64,
    /// As solc takes them: `[context:]prefix=target`.
    pub remappings: Vec<String>,
    /// The directories, besides the base directory, that solc may read imports from.
    pub allowed: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            solc: None,
            evm_version: None,
            optimizer: true,
            optimizer_runs: 200,
            remappings: Vec::new(),
            allowed: Vec::new(),
        }
    }
}

/// The standard JSON input that compiles `content`, the source unit `name`, with `release` and
/// `settings`, and asks for what the Lean core reads: the AST of every source, and for each contract
/// of this one the optimized Yul, the storage layout, the selectors, both bytecodes and the metadata
/// (where solc records its version and settings).
pub fn standard_json_input(
    name: &str,
    content: &str,
    release: &Release,
    settings: &Settings,
) -> Value {
    json!({
        "language": "Solidity",
        "sources": { name: { "content": content } },
        "settings": {
            "viaIR": true,
            "optimizer": { "enabled": settings.optimizer, "runs": settings.optimizer_runs },
            "evmVersion": release.evm_version,
            "remappings": settings.remappings,
            "outputSelection": {
                "*": { "": ["ast"] },
                name: {
                    "*": [
                        "irOptimized",
                        "storageLayout",
                        "evm.methodIdentifiers",
                        "evm.bytecode.object",
                        "evm.deployedBytecode.object",
                        "metadata"
                    ]
                }
            }
        }
    })
}

/// Runs `solc --standard-json` on `input` and returns its output, unchanged. Imports are read from
/// the directory `base`, and from those in `allowed`. Errors in the contract are part of the output,
/// for the Lean core to report; this fails only if solc does.
pub fn compile(
    path: &Path,
    input: &Value,
    base: &Path,
    allowed: &[PathBuf],
) -> Result<Vec<u8>, String> {
    let mut command = Command::new(path);
    command.arg("--standard-json").arg("--base-path").arg(base);
    if !allowed.is_empty() {
        let dirs: Vec<_> = allowed.iter().map(|d| d.display().to_string()).collect();
        command.arg("--allow-paths").arg(dirs.join(","));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", path.display()))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    stdin
        .write_all(input.to_string().as_bytes())
        .map_err(|e| format!("cannot write to solc: {e}"))?;
    drop(stdin);
    let out = child
        .wait_with_output()
        .map_err(|e| format!("solc failed: {e}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!(
            "solc failed ({}):\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_in_order() {
        let home = tempfile::tempdir().unwrap();
        let flag = PathBuf::from("/flag/solc");
        let env = PathBuf::from("/env/solc");
        let installed = home.path().join("installed");
        let locate = |flag, env, installed: &PathBuf, home| {
            super::locate(flag, env, Some(installed.clone()), home, releases::latest())
        };
        let user = Some(home.path());
        assert_eq!(
            locate(Some(&flag), Some(env.clone()), &installed, user),
            Ok(flag.clone())
        );
        assert_eq!(locate(None, Some(env.clone()), &installed, user), Ok(env));
        assert!(locate(None, None, &installed, user).is_err());
        let old = &releases::all()[0];
        let err = super::locate(None, None, None, user, old).unwrap_err();
        assert!(err.starts_with("no solc 0.8.20 found"), "{err}");
        let selected = solc_select_path(home.path(), releases::latest());
        std::fs::create_dir_all(selected.parent().unwrap()).unwrap();
        std::fs::write(&selected, b"").unwrap();
        assert_eq!(locate(None, None, &installed, user), Ok(selected));
        // only the release that is asked for
        assert!(super::locate(None, None, None, user, old).is_err());
        std::fs::write(&installed, b"").unwrap();
        assert_eq!(locate(None, None, &installed, user), Ok(installed.clone()));
    }

    #[test]
    fn rejects_another_binary() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("solc");
        std::fs::write(
            &fake,
            b"#!/bin/sh\necho 'Version: 0.8.39+commit.ce47f2c8'\n",
        )
        .unwrap();
        for (wanted, says) in [
            (
                Some(releases::latest()),
                "is not the official solc 0.8.39 binary",
            ),
            (
                None,
                "is not the official binary of a solc from 0.8.20 to 0.8.39",
            ),
        ] {
            let err = check(&fake, wanted).unwrap_err();
            assert!(err.contains(says) || err.contains("no SHA-256"), "{err}");
            assert!(check(&dir.path().join("missing"), wanted).is_err());
        }
    }

    #[test]
    fn asks_for_what_the_core_reads() {
        let input = standard_json_input(
            "src/Owner.sol",
            "contract Owner {}",
            releases::latest(),
            &Settings::default(),
        );
        assert_eq!(
            input["sources"]["src/Owner.sol"]["content"],
            "contract Owner {}"
        );
        let settings = &input["settings"];
        assert_eq!(settings["viaIR"], true);
        assert_eq!(settings["evmVersion"], "cancun");
        assert_eq!(
            settings["optimizer"],
            json!({ "enabled": true, "runs": 200 })
        );
        assert_eq!(settings["remappings"], json!([]));
        // the AST of every source, but only this source's contracts
        let selection = &settings["outputSelection"];
        assert_eq!(selection["*"], json!({ "": ["ast"] }));
        assert_eq!(selection["src/Owner.sol"]["*"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn compiles_with_the_settings_it_is_given() {
        let settings = Settings {
            solc: None,
            evm_version: None,
            optimizer: false,
            optimizer_runs: 1,
            remappings: vec!["a/=lib/a/".into()],
            allowed: vec!["/lib".into()],
        };
        let input = standard_json_input("C.sol", "", &releases::all()[0], &settings);
        assert_eq!(input["settings"]["evmVersion"], "shanghai");
        assert_eq!(
            input["settings"]["optimizer"],
            json!({ "enabled": false, "runs": 1 })
        );
        assert_eq!(input["settings"]["remappings"], json!(["a/=lib/a/"]));
    }

    #[test]
    fn hex_is_lowercase() {
        assert_eq!(hex(&[0x00, 0xab, 0x10]), "00ab10");
    }
}
