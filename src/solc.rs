//! The pinned solc: finding it, checking that it is the official binary, and compiling with it.
//!
//! Ratsol's proofs are about the Yul one exact solc version produces, so `ratsol verify` uses only
//! that version, and only the official binary of it: the SHA-256 of the file must be the one
//! binaries.soliditylang.org lists for this platform. The contract is compiled once, with standard
//! JSON, so that the Yul the Lean core verifies and the bytecode it reports come from the same run.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::install;

/// The pinned version.
pub const VERSION: &str = "0.8.39";

/// The EVM version it compiles for, the one the semantics of the Lean core models.
pub const EVM_VERSION: &str = "cancun";

/// The pinned version as `solc --version` prints it.
pub const LONG_VERSION: &str = "0.8.39+commit.ce47f2c8";

/// The SHA-256 of the official binary of the pinned version for an operating system and an
/// architecture (`std::env::consts::OS` and `ARCH`), from binaries.soliditylang.org.
pub fn pinned_sha256(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        // macosx-amd64: one universal binary for Intel and Apple silicon
        ("macos", "x86_64" | "aarch64") => {
            Some("6134d77c433e3b714b64b4101a6147cacff93d50137c0b66ab80825fb274ef51")
        }
        // linux-amd64
        ("linux", "x86_64") => {
            Some("b8b0642d46838575d3177628b685564b52f51f2aee546cb4dce781951d23c666")
        }
        _ => None,
    }
}

/// Where binaries.soliditylang.org has the official binary of the pinned version for an operating
/// system and an architecture.
pub fn url(os: &str, arch: &str) -> Option<String> {
    let platform = match (os, arch) {
        ("macos", "x86_64" | "aarch64") => "macosx-amd64",
        ("linux", "x86_64") => "linux-amd64",
        _ => return None,
    };
    Some(format!(
        "https://binaries.soliditylang.org/{platform}/solc-{platform}-v{LONG_VERSION}"
    ))
}

/// Downloads the official binary for this platform to `to`. It is not checked here: see `check`.
pub fn download(to: &Path) -> Result<(), String> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let url = url(os, arch)
        .ok_or_else(|| format!("there is no official solc {VERSION} binary for {os} on {arch}"))?;
    install::download(&url, to)
}

/// Where solc-select keeps the pinned version under the home directory `home`.
pub fn solc_select_path(home: &Path) -> PathBuf {
    home.join(".solc-select")
        .join("artifacts")
        .join(format!("solc-{VERSION}"))
        .join(format!("solc-{VERSION}"))
}

/// The solc binary to use: `flag` (`--solc`), else `env` (`RATSOL_SOLC`), else the first of these
/// there is: `installed`, where `ratsol setup` installs it, and solc-select's copy of the pinned
/// version under `home`.
pub fn locate(
    flag: Option<&Path>,
    env: Option<PathBuf>,
    installed: Option<PathBuf>,
    home: Option<&Path>,
) -> Result<PathBuf, String> {
    if let Some(path) = flag {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = env {
        return Ok(path);
    }
    [installed, home.map(solc_select_path)]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .ok_or_else(|| {
            format!("no solc {VERSION} found: run `ratsol setup`, pass --solc or set RATSOL_SOLC")
        })
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks that `path` is the official binary of the pinned version for this platform, by its
/// SHA-256, and that it says so (`--version`).
pub fn check(path: &Path) -> Result<(), String> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let expected = pinned_sha256(os, arch).ok_or_else(|| {
        format!(
            "ratsol verify has no pinned SHA-256 of solc {VERSION} for {os} on {arch}; \
             it runs on macOS and on Linux x86-64"
        )
    })?;
    let bytes =
        std::fs::read(path).map_err(|e| format!("cannot read solc at {}: {e}", path.display()))?;
    let actual = hex(&Sha256::digest(&bytes));
    if actual != expected {
        return Err(format!(
            "{} is not the official solc {VERSION} binary for {os}: its SHA-256 is {actual}, \
             expected {expected}",
            path.display()
        ));
    }
    let out = Command::new(path)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", path.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !stdout.contains(&format!("Version: {LONG_VERSION}")) {
        return Err(format!(
            "{} --version does not say {LONG_VERSION}:\n{}",
            path.display(),
            stdout.trim()
        ));
    }
    Ok(())
}

/// The settings of a compilation that a project may choose. The rest is pinned: via IR, for cancun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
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
            optimizer: true,
            optimizer_runs: 200,
            remappings: Vec::new(),
            allowed: Vec::new(),
        }
    }
}

/// The standard JSON input that compiles `content`, the source unit `name`, with `settings`, and
/// asks for what the Lean core reads: the AST of every source, and for each contract of this one the
/// optimized Yul, the storage layout, the selectors, both bytecodes and the metadata (where solc
/// records its version and settings).
pub fn standard_json_input(name: &str, content: &str, settings: &Settings) -> Value {
    json!({
        "language": "Solidity",
        "sources": { name: { "content": content } },
        "settings": {
            "viaIR": true,
            "optimizer": { "enabled": settings.optimizer, "runs": settings.optimizer_runs },
            "evmVersion": EVM_VERSION,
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
    fn pins_the_official_binaries() {
        let mac = pinned_sha256("macos", "aarch64");
        assert_eq!(mac, pinned_sha256("macos", "x86_64"));
        assert_eq!(
            mac,
            Some("6134d77c433e3b714b64b4101a6147cacff93d50137c0b66ab80825fb274ef51")
        );
        assert_eq!(
            pinned_sha256("linux", "x86_64"),
            Some("b8b0642d46838575d3177628b685564b52f51f2aee546cb4dce781951d23c666")
        );
        assert_eq!(pinned_sha256("linux", "aarch64"), None);
        assert_eq!(pinned_sha256("windows", "x86_64"), None);
    }

    #[test]
    fn downloads_what_it_pins() {
        for os in ["macos", "linux", "windows"] {
            for arch in ["x86_64", "aarch64"] {
                assert_eq!(
                    url(os, arch).is_some(),
                    pinned_sha256(os, arch).is_some(),
                    "{os} on {arch}"
                );
            }
        }
        assert_eq!(
            url("linux", "x86_64").as_deref(),
            Some(
                "https://binaries.soliditylang.org/linux-amd64/\
                 solc-linux-amd64-v0.8.39+commit.ce47f2c8"
            )
        );
    }

    #[test]
    fn locates_in_order() {
        let home = tempfile::tempdir().unwrap();
        let flag = PathBuf::from("/flag/solc");
        let env = PathBuf::from("/env/solc");
        let installed = home.path().join("installed");
        let locate = |flag, env, installed: &PathBuf, home| {
            super::locate(flag, env, Some(installed.clone()), home)
        };
        let user = Some(home.path());
        assert_eq!(
            locate(Some(&flag), Some(env.clone()), &installed, user),
            Ok(flag.clone())
        );
        assert_eq!(locate(None, Some(env.clone()), &installed, user), Ok(env));
        assert!(locate(None, None, &installed, user).is_err());
        assert!(super::locate(None, None, None, None).is_err());
        let selected = solc_select_path(home.path());
        std::fs::create_dir_all(selected.parent().unwrap()).unwrap();
        std::fs::write(&selected, b"").unwrap();
        assert_eq!(locate(None, None, &installed, user), Ok(selected));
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
        let err = check(&fake).unwrap_err();
        assert!(
            err.contains("is not the official solc 0.8.39 binary")
                || err.contains("no pinned SHA-256"),
            "{err}"
        );
        assert!(check(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn asks_for_what_the_core_reads() {
        let input = standard_json_input("src/Owner.sol", "contract Owner {}", &Settings::default());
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
            optimizer: false,
            optimizer_runs: 1,
            remappings: vec!["a/=lib/a/".into()],
            allowed: vec!["/lib".into()],
        };
        let input = standard_json_input("C.sol", "", &settings);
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
