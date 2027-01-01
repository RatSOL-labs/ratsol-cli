//! What the verification of a project passed over, and which of it the person who runs the command
//! allows with `--allow-skipped`.
//!
//! Only the command line can allow it: whoever wrote the project decides what its files say.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::project::resolved;
use crate::specs::{real, same_file};

/// Why something that was passed over matters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A specification that no contract was verified against.
    Specification,
    /// A contract with the name of a verified one.
    Contract,
    /// A directory where there may be more specifications.
    UnsearchedForSpecifications,
    /// A directory or a file where there may be more contracts with the name of a verified one.
    UnsearchedForContracts,
}

/// Something that was passed over.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skipped {
    pub kind: Kind,
    /// Where it is, from the project's root, and not through a link to a directory of the project.
    pub path: String,
    /// The path it was found at, if that leads through such a link.
    pub through: Option<String>,
    /// The contract's name, for a contract.
    pub contract: Option<String>,
    /// The file of the contract of that name that was verified, for a contract.
    pub verified: Option<String>,
    /// Whether `--allow-skipped` allows it.
    pub allowed: bool,
    /// The absolute paths that allow it, or a directory above one of them.
    #[serde(skip)]
    pub places: Vec<PathBuf>,
}

impl Skipped {
    /// The path for a person: where it is, and how it was found if that is another path.
    pub fn shown(&self) -> String {
        match &self.through {
            Some(through) => format!("{} (through {through})", self.path),
            None => self.path.clone(),
        }
    }
}

/// Where `path` is: in which directory, without links, and its name there. What a link of that name
/// leads to does not matter.
fn place(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => real(dir).join(name),
        _ => real(path),
    }
}

/// Whether the path `allowed` is one of `places` or a directory above one.
fn allows(allowed: &Path, places: &[PathBuf]) -> bool {
    places.iter().any(|place| place.starts_with(allowed))
}

/// The paths given with `--allow-skipped`.
#[derive(Debug)]
pub struct Allowed {
    root: PathBuf,
    /// The project's root, without links.
    real_root: PathBuf,
    /// Each path as given, and where it is.
    paths: Vec<(PathBuf, PathBuf)>,
}

impl Allowed {
    /// The paths `given` from the directory `dir`, for the project in `root`. One that is the whole
    /// project, or has it inside, is an error: it would allow whatever is added later.
    ///
    /// A link inside the project is not followed: the project could make it lead to what the path
    /// is not meant to allow.
    pub fn new(root: &Path, dir: &Path, given: &[PathBuf]) -> Result<Allowed, String> {
        let real_root = real(root);
        let mut paths = Vec::new();
        for path in given {
            let full = resolved(&dir.join(path));
            // the outermost one, since a link in the project may lead to the root again
            let above = full.ancestors().filter(|a| same_file(a, root)).last();
            let at = match above.and_then(|a| full.strip_prefix(a).ok()) {
                Some(name) => real_root.join(name),
                None => place(&full),
            };
            if real_root.starts_with(&at) {
                return Err(format!(
                    "--allow-skipped {} is the whole project: name the files or directories to \
                     allow",
                    path.display()
                ));
            }
            paths.push((path.clone(), at));
        }
        Ok(Allowed {
            root: root.to_path_buf(),
            real_root,
            paths,
        })
    }

    /// What was passed over at `path`, from the project's root.
    pub fn skipped(&self, kind: Kind, path: &Path) -> Skipped {
        let full = self.root.join(path);
        let at = place(&full);
        let from_root = |p: &Path, root: &Path| p.strip_prefix(root).ok().map(Path::to_path_buf);
        let shown = from_root(&at, &self.real_root).unwrap_or_else(|| path.to_path_buf());
        let named = from_root(&resolved(&full), &self.root).unwrap_or_else(|| path.to_path_buf());
        let mut places = vec![at];
        if !places[0].starts_with(&self.real_root) {
            // outside the project, the path to it is enough: it does not hide a part of the project
            places.push(self.real_root.join(&named));
        }
        Skipped {
            kind,
            through: (shown != named && shown != path).then(|| path.display().to_string()),
            path: shown.display().to_string(),
            contract: None,
            verified: None,
            allowed: self.paths.iter().any(|(_, p)| allows(p, &places)),
            places,
        }
    }

    /// The paths, as given, that allow none of `skipped`.
    pub fn unused(&self, skipped: &[Skipped]) -> Vec<String> {
        self.paths
            .iter()
            .filter(|(_, p)| !skipped.iter().any(|s| allows(p, &s.places)))
            .map(|(given, _)| given.display().to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    /// A project in `p`, with `files` in the directory around it.
    fn project(files: &[&str]) -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        for path in [&["p/foundry.toml"], files].concat() {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let root = real(dir.path()).join("p");
        (dir, root)
    }

    /// Whether `given`, from the directory `from` of the project, allows what was passed over at
    /// `path`.
    fn is_allowed(root: &Path, from: &str, given: &str, path: &str) -> bool {
        let allowed = Allowed::new(root, &root.join(from), &[given.into()]).unwrap();
        let skipped = allowed.skipped(Kind::Contract, Path::new(path));
        let unused = allowed.unused(std::slice::from_ref(&skipped));
        assert_eq!(unused.is_empty(), skipped.allowed);
        skipped.allowed
    }

    #[test]
    fn allows_a_file_or_a_directory() {
        let (_dir, root) = project(&[
            "p/lib/a/C.sol",
            "p/library/C.sol",
            "p/lib.sol",
            "p/src/C.sol",
        ]);
        let absolute = root.join("lib").display().to_string();
        for given in [
            "lib",
            "./lib/",
            "lib/a",
            "lib/a/C.sol",
            "src/../lib",
            "gone/../lib",
            &absolute,
        ] {
            assert!(is_allowed(&root, "", given, "lib/a/C.sol"), "{given}");
        }
        for given in [
            "li",
            "lib/a/C",
            "lib/a/C.sol/x",
            "lib.sol",
            "library",
            "src",
            "LIB",
            "../lib",
            "gone",
        ] {
            assert!(!is_allowed(&root, "", given, "lib/a/C.sol"), "{given}");
        }
        assert!(!is_allowed(&root, "", "lib", "library/C.sol"));
        assert!(!is_allowed(&root, "", "lib", "lib.sol"));
        // from the working directory, not from the root
        assert!(is_allowed(&root, "src", "../lib", "lib/a/C.sol"));
        assert!(!is_allowed(&root, "src", "lib", "lib/a/C.sol"));
        assert!(is_allowed(&root, "src", ".", "src/C.sol"));
    }

    #[test]
    fn the_whole_project_is_not_a_name() {
        let (_dir, root) = project(&["p/src/C.sol"]);
        let allowed = |from: &str, given: &str| {
            Allowed::new(&root, &root.join(from), &[given.into()]).map(|_| ())
        };
        let absolute = root.display().to_string();
        for (from, given) in [
            ("", "."),
            ("", "src/.."),
            ("", ".."),
            ("", "/"),
            ("src", ".."),
            ("", &absolute),
        ] {
            let err = allowed(from, given).unwrap_err();
            assert!(err.contains("is the whole project"), "{err}");
        }
        assert_eq!(allowed("", "../q"), Ok(()));
    }

    #[test]
    fn allows_what_is_outside_the_project() {
        let (_dir, root) = project(&["out/in/C.sol", "other/C.sol"]);
        assert!(is_allowed(&root, "", "../out", "../out/in/C.sol"));
        assert!(!is_allowed(&root, "", "../other", "../out/in/C.sol"));
        let allowed = Allowed::new(&root, &root, &[]).unwrap();
        let skipped = allowed.skipped(Kind::Contract, Path::new("../out/in/C.sol"));
        assert_eq!(skipped.shown(), "../out/in/C.sol");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_allow_what_it_leads_to() {
        let (_dir, root) = project(&["p/core/C.sol", "p/vendor/x/D.sol", "out/C.sol"]);
        let link = |to: &str, from: &str| {
            std::os::unix::fs::symlink(to, root.join(from)).unwrap();
        };
        link("core", "lib");
        link("../core", "vendor/core");
        link("../core/C.sol", "vendor/C.sol");
        link("../../out", "vendor/out");
        link(".", "loop");
        // a directory that is allowed has a link to one that is not, or is one
        assert!(!is_allowed(&root, "", "vendor", "vendor/core/C.sol"));
        assert!(!is_allowed(&root, "", "lib", "core/C.sol"));
        assert!(!is_allowed(&root, "", "lib", "lib/C.sol"));
        assert!(is_allowed(&root, "", "core", "vendor/core/C.sol"));
        // what is not followed is allowed by its own name: a link to a file, or out of the project
        assert!(is_allowed(&root, "", "vendor", "vendor/C.sol"));
        assert!(is_allowed(&root, "", "vendor/out", "vendor/out"));
        // a link to the project is not the project
        assert!(!is_allowed(&root, "", "loop/core", "core/C.sol"));
        // the report has the path to allow
        let allowed = Allowed::new(&root, &root, &[]).unwrap();
        let skipped = |path: &str| allowed.skipped(Kind::Contract, Path::new(path)).shown();
        assert_eq!(
            skipped("vendor/core/C.sol"),
            "core/C.sol (through vendor/core/C.sol)"
        );
        assert_eq!(skipped("./core/../core/C.sol"), "core/C.sol");
        assert_eq!(skipped("vendor/C.sol"), "vendor/C.sol");
    }

    #[cfg(unix)]
    #[test]
    fn what_a_link_leads_out_to_is_allowed_as_it_is_reported() {
        let (dir, root) = project(&["out/old/C.sol", "p/core/C.sol"]);
        let link = |to: &str, from: &Path| std::os::unix::fs::symlink(to, from).unwrap();
        link("../out", &root.join("src"));
        link("../p/core", &dir.path().join("out/back"));
        for given in ["src", "src/old", "src/old/C.sol", "../out/old"] {
            assert!(is_allowed(&root, "", given, "src/old/C.sol"), "{given}");
        }
        assert!(!is_allowed(&root, "", "core", "src/old/C.sol"));
        // unless it leads in again
        assert!(!is_allowed(&root, "", "src", "src/back/C.sol"));
        assert!(is_allowed(&root, "", "core", "src/back/C.sol"));
    }

    #[cfg(unix)]
    #[test]
    fn the_project_may_be_behind_a_link() {
        let (dir, root) = project(&["p/lib/C.sol"]);
        let other = dir.path().join("link");
        std::os::unix::fs::symlink(&root, &other).unwrap();
        let given = other.join("lib").display().to_string();
        assert!(is_allowed(&root, "", &given, "lib/C.sol"));
        assert!(is_allowed(&other, "", "lib", "lib/C.sol"));
    }
}
