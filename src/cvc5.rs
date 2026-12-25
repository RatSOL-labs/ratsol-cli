//! The pinned cvc5: finding it and checking that it is the official binary.
//!
//! When the proof leaves goals open, the Lean core asks cvc5 for a call that breaks the
//! specification, and replays the call on the semantics before it reports it. So the solver is not
//! trusted: a wrong answer is a call the replay does not confirm. It is pinned all the same, like
//! solc, so that a result can be reproduced: the SHA-256 of the file must be the one of `bin/cvc5`
//! in the official static release of the pinned version for this platform
//! (github.com/cvc5/cvc5/releases/tag/cvc5-1.5.0).

use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::install;
use crate::paths::find_program;
use crate::solc::hex;

/// The pinned version.
pub const VERSION: &str = "1.5.0";

/// The SHA-256 of `bin/cvc5` in the official static release of the pinned version for an
/// operating system and an architecture (`std::env::consts::OS` and `ARCH`).
pub fn pinned_sha256(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        // cvc5-macOS-arm64-static.zip
        ("macos", "aarch64") => {
            Some("01df574e56dd007d8752fc493c1a0297f72e999d56310592e3537ca6b04f476a")
        }
        // cvc5-macOS-x86_64-static.zip
        ("macos", "x86_64") => {
            Some("c78474dc9f93b7611dfa32ebf5f62c2881f3a70ada72278a5e56c888872c0354")
        }
        // cvc5-Linux-x86_64-static.zip
        ("linux", "x86_64") => {
            Some("f8ddc08a292b0d21ff0ec68371c742c14abe09df3a118ba913ec7e47459b602c")
        }
        _ => None,
    }
}

/// The name of the official static release of the pinned version for an operating system and an
/// architecture. The archive is this name with `.zip`, and holds one directory of this name.
pub fn release(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Some("cvc5-macOS-arm64-static"),
        ("macos", "x86_64") => Some("cvc5-macOS-x86_64-static"),
        ("linux", "x86_64") => Some("cvc5-Linux-x86_64-static"),
        _ => None,
    }
}

/// Downloads the official static release for this platform and writes its `bin/cvc5` to `to`. The
/// binary is not checked here: see `check`.
pub fn download(to: &Path) -> Result<(), String> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let name = release(os, arch)
        .ok_or_else(|| format!("there is no official cvc5 {VERSION} binary for {os} on {arch}"))?;
    let url = format!("https://github.com/cvc5/cvc5/releases/download/cvc5-{VERSION}/{name}.zip");
    let dir = tempfile::tempdir().map_err(|e| format!("cannot create a directory: {e}"))?;
    let archive = dir.path().join("cvc5.zip");
    install::download(&url, &archive)?;
    extract(&archive, &format!("{name}/bin/cvc5"), to).map_err(|e| format!("{url}: {e}"))
}

/// Writes the file `entry` of the zip archive `archive` to `to`.
fn extract(archive: &Path, entry: &str, to: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut from = zip
        .by_name(entry)
        .map_err(|e| format!("cannot read {entry}: {e}"))?;
    let mut to = File::create(to).map_err(|e| e.to_string())?;
    std::io::copy(&mut from, &mut to)
        .map(|_| ())
        .map_err(|e| format!("cannot extract {entry}: {e}"))
}

/// How the cvc5 to use was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// Given with `--cvc5` or `RATSOL_CVC5`, or installed by `ratsol setup`: it must be the pinned
    /// binary.
    Chosen,
    /// Found on `PATH`: used only if it is the pinned binary.
    OnPath,
}

/// The cvc5 binary to use: `flag` (`--cvc5`), else `env` (`RATSOL_CVC5`), else the first of these
/// there is: `installed`, where `ratsol setup` installs it, and a file named `cvc5` in one of the
/// directories of `path` (`PATH`).
pub fn locate(
    flag: Option<&Path>,
    env: Option<PathBuf>,
    installed: Option<PathBuf>,
    path: Option<&OsStr>,
) -> Option<(PathBuf, Found)> {
    if let Some(p) = flag {
        return Some((p.to_path_buf(), Found::Chosen));
    }
    if let Some(p) = env {
        return Some((p, Found::Chosen));
    }
    if let Some(p) = installed.filter(|p| p.is_file()) {
        return Some((p, Found::Chosen));
    }
    find_program("cvc5", path).map(|p| (p, Found::OnPath))
}

/// Checks that `path` is the official binary of the pinned version for this platform, by its
/// SHA-256, and that it says so (`--version`).
pub fn check(path: &Path) -> Result<(), String> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let expected = pinned_sha256(os, arch).ok_or_else(|| {
        format!(
            "ratsol verify has no pinned SHA-256 of cvc5 {VERSION} for {os} on {arch}; \
             it runs on macOS and on Linux x86-64"
        )
    })?;
    let bytes =
        std::fs::read(path).map_err(|e| format!("cannot read cvc5 at {}: {e}", path.display()))?;
    let actual = hex(&Sha256::digest(&bytes));
    if actual != expected {
        return Err(format!(
            "{} is not the official cvc5 {VERSION} binary for {os} on {arch}: its SHA-256 is \
             {actual}, expected {expected}",
            path.display()
        ));
    }
    let out = Command::new(path)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", path.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !stdout.starts_with(&format!("cvc5 {VERSION} ")) {
        return Err(format!(
            "{} --version does not say cvc5 {VERSION}:\n{}",
            path.display(),
            stdout.trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn pins_the_official_binaries() {
        assert_eq!(
            pinned_sha256("macos", "aarch64"),
            Some("01df574e56dd007d8752fc493c1a0297f72e999d56310592e3537ca6b04f476a")
        );
        assert_eq!(
            pinned_sha256("macos", "x86_64"),
            Some("c78474dc9f93b7611dfa32ebf5f62c2881f3a70ada72278a5e56c888872c0354")
        );
        assert_eq!(
            pinned_sha256("linux", "x86_64"),
            Some("f8ddc08a292b0d21ff0ec68371c742c14abe09df3a118ba913ec7e47459b602c")
        );
        assert_eq!(pinned_sha256("linux", "aarch64"), None);
        assert_eq!(pinned_sha256("windows", "x86_64"), None);
    }

    #[test]
    fn downloads_what_it_pins() {
        for os in ["macos", "linux", "windows"] {
            for arch in ["x86_64", "aarch64"] {
                assert_eq!(
                    release(os, arch).is_some(),
                    pinned_sha256(os, arch).is_some(),
                    "{os} on {arch}"
                );
            }
        }
    }

    #[test]
    fn extracts_one_file() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        for (name, text) in [("r/README", "no"), ("r/bin/cvc5", "yes")] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let to = dir.path().join("cvc5");
        extract(&archive, "r/bin/cvc5", &to).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "yes");
        assert!(extract(&archive, "r/bin/z3", &to).is_err());
        assert!(extract(&to, "r/bin/cvc5", &archive).is_err());
    }

    #[test]
    fn locates_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let flag = PathBuf::from("/flag/cvc5");
        let env = PathBuf::from("/env/cvc5");
        let installed = dir.path().join("installed");
        let path =
            std::env::join_paths([dir.path().join("empty"), dir.path().to_path_buf()]).unwrap();
        assert_eq!(
            locate(
                Some(&flag),
                Some(env.clone()),
                Some(installed.clone()),
                Some(&path)
            ),
            Some((flag, Found::Chosen))
        );
        assert_eq!(
            locate(
                None,
                Some(env.clone()),
                Some(installed.clone()),
                Some(&path)
            ),
            Some((env, Found::Chosen))
        );
        assert_eq!(
            locate(None, None, Some(installed.clone()), Some(&path)),
            None
        );
        assert_eq!(locate(None, None, None, None), None);
        let on_path = dir.path().join("cvc5");
        std::fs::write(&on_path, b"").unwrap();
        assert_eq!(
            locate(None, None, Some(installed.clone()), Some(&path)),
            Some((on_path, Found::OnPath))
        );
        std::fs::write(&installed, b"").unwrap();
        assert_eq!(
            locate(None, None, Some(installed.clone()), Some(&path)),
            Some((installed, Found::Chosen))
        );
    }

    #[test]
    fn rejects_another_binary() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("cvc5");
        std::fs::write(&fake, b"#!/bin/sh\necho 'cvc5 1.5.0 [git]'\n").unwrap();
        let err = check(&fake).unwrap_err();
        assert!(
            err.contains("is not the official cvc5 1.5.0 binary")
                || err.contains("no pinned SHA-256"),
            "{err}"
        );
        assert!(check(&dir.path().join("missing")).is_err());
    }
}
