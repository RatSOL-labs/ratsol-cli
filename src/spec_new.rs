//! `ratsol spec new`: a skeleton specification for a contract.
//!
//! The Lean core writes the text, from solc's output for the contract. This module writes it
//! to the specification's file, never over one that is there and never outside the project, whose
//! `ratsol.toml` says where that file is.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

/// Why `path` is not written when it is there.
fn exists(path: &Path) -> String {
    format!(
        "{} exists, and ratsol spec new does not overwrite a file",
        path.display()
    )
}

/// The path that `path`, given from the directory `root`, leads to: absolute and without links or
/// `..`. What does not exist yet is kept as written. A `..` after a link is resolved as the system
/// does, from where the link leads.
fn followed(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let cannot =
        |at: &Path, e| format!("cannot follow {} to {}: {e}", path.display(), at.display());
    let mut out = std::fs::canonicalize(root).map_err(|e| cannot(root, e))?;
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => {
                out.push(c);
                match out.symlink_metadata() {
                    // this fails for a broken link
                    Ok(_) => out = std::fs::canonicalize(&out).map_err(|e| cannot(&out, e))?,
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => return Err(cannot(&out, e)),
                }
            }
        }
    }
    Ok(out)
}

/// Where to write the specification `spec` of the project in `root`: its path from the root, without
/// links or `..`. Fails if that is outside the project or not a `.spec` file. Creates nothing.
pub fn destination(root: &Path, spec: &Path) -> Result<PathBuf, String> {
    let path = followed(root, spec)?;
    let root = followed(root, Path::new(""))?;
    let Ok(inside) = path.strip_prefix(&root) else {
        return Err(format!(
            "{} is outside the project ({}), and ratsol spec new only writes inside it",
            spec.display(),
            root.display()
        ));
    };
    if inside.extension().is_none_or(|e| e != "spec") {
        return Err(format!(
            "{} is not a .spec file, and ratsol spec new writes no other",
            spec.display()
        ));
    }
    Ok(inside.to_path_buf())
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

    /// A directory with an empty project `p` and a directory `out` next to it.
    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(dir.path().join("out")).unwrap();
        (dir, root)
    }

    #[test]
    fn writes_inside_the_project() {
        let (_dir, root) = project();
        std::fs::create_dir_all(root.join("real/deep")).unwrap();
        std::os::unix::fs::symlink("real/deep", root.join("link")).unwrap();
        let absolute = root.join("spec/C.spec");
        for (spec, to) in [
            ("spec/C.spec", "spec/C.spec"),
            ("C.spec", "C.spec"),
            ("./new/../spec/C.spec", "spec/C.spec"),
            ("../p/spec/C.spec", "spec/C.spec"),
            (absolute.to_str().unwrap(), "spec/C.spec"),
            ("link/C.spec", "real/deep/C.spec"),
            // `..` is the parent of the directory the link leads to
            ("link/../C.spec", "real/C.spec"),
        ] {
            assert_eq!(destination(&root, Path::new(spec)), Ok(to.into()), "{spec}");
        }
        // the project itself may be reached through a link
        let other = root.with_file_name("q");
        std::os::unix::fs::symlink(&root, &other).unwrap();
        for spec in [other.join("C.spec"), root.join("C.spec")] {
            assert_eq!(destination(&other, &spec), Ok("C.spec".into()));
        }
    }

    #[test]
    fn writes_nowhere_else() {
        let (dir, root) = project();
        let link = |to: &Path, name: &str| std::os::unix::fs::symlink(to, root.join(name)).unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir(out.join("deep")).unwrap();
        std::fs::write(out.join("there.spec"), "").unwrap();
        link(&out, "link");
        link(Path::new("link"), "link2");
        link(&out.join("deep"), "deep");
        link(&out.join("there.spec"), "there.spec");
        let absolute = out.join("C.spec");
        for spec in [
            absolute.to_str().unwrap(),
            "../out/C.spec",
            "../C.spec",
            "new/../../C.spec",
            // a name that only starts like the project's
            "../p2/C.spec",
            "link/C.spec",
            "link/new/C.spec",
            "link2/C.spec",
            // by name alone, this one is in the project
            "deep/../C.spec",
            "there.spec",
        ] {
            let err = destination(&root, Path::new(spec)).unwrap_err();
            assert!(err.contains("is outside the project"), "{spec}: {err}");
        }
        link(&out.join("gone"), "broken");
        link(&out.join("gone.spec"), "broken.spec");
        link(Path::new("loop"), "loop");
        for spec in ["broken/C.spec", "broken.spec", "loop/C.spec"] {
            let err = destination(&root, Path::new(spec)).unwrap_err();
            assert!(err.starts_with("cannot follow "), "{spec}: {err}");
        }
    }

    #[test]
    fn writes_only_spec_files() {
        let (_dir, root) = project();
        for spec in [
            ".envrc",
            "C",
            "C.spec.sh",
            ".spec",
            "C.SPEC",
            "a.spec/..",
            "C.spec/x",
            "",
        ] {
            let err = destination(&root, Path::new(spec)).unwrap_err();
            assert!(err.contains("is not a .spec file"), "{spec}: {err}");
        }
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
