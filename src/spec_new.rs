//! `ratsol spec new`: a skeleton specification for a contract.
//!
//! The Lean core writes the text, from solc's output for the contract. This module writes it
//! to the specification's file, never over one that is there.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::Path;

use serde::Deserialize;

/// Why `path` is not written when it is there.
fn exists(path: &Path) -> String {
    format!(
        "{} exists, and ratsol spec new does not overwrite a file",
        path.display()
    )
}

/// Fails if there is something at `path`, a broken link included.
pub fn check_free(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(_) => Err(exists(path)),
        Err(_) => Ok(()),
    }
}

/// What `ratsol-core spec-new` writes: the skeleton, or a status and a reason.
#[derive(Deserialize)]
struct CoreResult {
    text: Option<String>,
    status: Option<String>,
    reason: Option<String>,
}

/// The skeleton in the core's result `json`, or why there is none.
pub fn parse(json: &str) -> Result<String, String> {
    let r: CoreResult = serde_json::from_str(json)
        .map_err(|e| format!("cannot read the result of ratsol-core: {e}"))?;
    if let Some(text) = r.text {
        return Ok(text);
    }
    let reason = r
        .reason
        .unwrap_or_else(|| "ratsol-core gave no reason".into());
    // an ERROR says no more than that there is no skeleton
    Err(match r.status.as_deref() {
        None | Some("ERROR") => reason,
        Some(status) => format!("{status}: {reason}"),
    })
}

/// Writes `text` to the new file `path`, and creates its directory if there is none. A file that
/// could not be written in full is removed, so that it does not stand in the way of the next run.
pub fn write_new(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => exists(path),
            _ => format!("cannot create {}: {e}", path.display()),
        })?;
    file.write_all(text.as_bytes()).map_err(|e| {
        // the write's error is the one to report
        let _ = std::fs::remove_file(path);
        format!("cannot write {}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("spec").join("C.spec");
        assert_eq!(check_free(&path), Ok(()));
        assert_eq!(write_new(&path, "first"), Ok(()));
        assert!(check_free(&path).unwrap_err().contains("exists"));
        assert!(write_new(&path, "second").unwrap_err().contains("exists"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    }

    #[test]
    fn reads_the_result_of_the_core() {
        let ok = r#"{"text": "spec C {\n}\n", "status": null, "reason": null}"#;
        assert_eq!(parse(ok).as_deref(), Ok("spec C {\n}\n"));
        let no = r#"{"text": null, "status": "UNSUPPORTED", "reason": "why"}"#;
        assert_eq!(parse(no).unwrap_err(), "UNSUPPORTED: why");
        let error = r#"{"text": null, "status": "ERROR", "reason": "why"}"#;
        assert_eq!(parse(error).unwrap_err(), "why");
        assert!(parse("").is_err());
    }
}
