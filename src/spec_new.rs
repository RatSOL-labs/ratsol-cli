//! `ratsol spec new`: a skeleton specification for a contract.
//!
//! The Lean core writes the text, from solc's output for the contract. This module writes it
//! to the specification's file, never over one that is there and never outside the project, whose
//! `ratsol.toml` says where that file is.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::files::inside;

/// Where to write the specification `spec` of the project in `root`: its path from the root, without
/// links or `..`. Fails if that is outside the project or not a `.spec` file. Creates nothing.
pub fn destination(root: &Path, spec: &Path) -> Result<PathBuf, String> {
    let inside = inside(root, spec)?;
    if inside.extension().is_none_or(|e| e != "spec") {
        return Err(format!(
            "{} is not a .spec file, and ratsol writes specifications to no other",
            spec.display()
        ));
    }
    Ok(inside)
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

#[cfg(test)]
mod tests {
    use super::*;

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
