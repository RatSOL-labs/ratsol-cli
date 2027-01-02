//! Writing files into a project: never outside it, and never over one that is there.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

/// Why `path` is not written when it is there.
fn exists(path: &Path) -> String {
    format!(
        "{} exists, and ratsol does not overwrite a file",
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

/// Where `path`, given from the root `root` of a project, leads to: its path from the root, without
/// links or `..`. Fails if that is outside the project. Creates nothing.
pub fn inside(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let to = followed(root, path)?;
    let root = followed(root, Path::new(""))?;
    to.strip_prefix(&root).map(Path::to_path_buf).map_err(|_| {
        format!(
            "{} is outside the project ({}), and ratsol only writes inside it",
            path.display(),
            root.display()
        )
    })
}

/// Fails if there is something at `path`, a broken link included.
pub fn check_free(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(_) => Err(exists(path)),
        Err(_) => Ok(()),
    }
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
}
