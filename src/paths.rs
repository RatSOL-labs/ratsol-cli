//! Where `ratsol setup` installs, and finding programs on `PATH`.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use crate::releases::Release;

/// The path in an environment variable's value. An empty one counts as unset.
fn path_in(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The path in the environment variable `name`. An empty variable counts as unset.
pub fn variable(name: &str) -> Option<PathBuf> {
    path_in(std::env::var_os(name))
}

/// The directory `ratsol setup` installs into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home(PathBuf);

impl Home {
    /// `ratsol_home` (`RATSOL_HOME`), else `.ratsol` in the user's home directory `home` (`HOME`).
    /// An empty variable counts as unset. A relative path is taken from the current directory.
    pub fn locate(ratsol_home: Option<OsString>, home: Option<OsString>) -> Result<Home, String> {
        let dir = path_in(ratsol_home)
            .or_else(|| path_in(home).map(|h| h.join(".ratsol")))
            .ok_or("neither RATSOL_HOME nor HOME is set")?;
        std::path::absolute(&dir)
            .map(Home)
            .map_err(|e| format!("cannot find {}: {e}", dir.display()))
    }

    /// `locate`, from the environment.
    pub fn from_env() -> Result<Home, String> {
        Home::locate(std::env::var_os("RATSOL_HOME"), std::env::var_os("HOME"))
    }

    /// The installed ratsol-lean checkout for this version of the command.
    pub fn lean_core(&self) -> PathBuf {
        self.0.join("lean").join(env!("CARGO_PKG_VERSION"))
    }

    /// The installed solc of `release`.
    pub fn solc(&self, release: &Release) -> PathBuf {
        self.0.join("solc").join(&release.version).join("solc")
    }

    /// The installed cvc5.
    pub fn cvc5(&self) -> PathBuf {
        self.0.join("bin").join("cvc5")
    }
}

/// The file named `program` in the first of the directories of `path` (`PATH`) that has one, as an
/// absolute path, since it may be run in another directory.
pub fn find_program(program: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .and_then(|p| std::path::absolute(p).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_the_home() {
        let some = |s: &str| Some(OsString::from(s));
        let locate = |r, h| Home::locate(r, h).map(|h| h.0);
        assert_eq!(locate(some("/r"), some("/h")), Ok("/r".into()));
        assert_eq!(locate(None, some("/h")), Ok("/h/.ratsol".into()));
        assert_eq!(locate(some(""), some("/h")), Ok("/h/.ratsol".into()));
        assert!(locate(some("r"), None).unwrap().is_absolute());
        assert!(locate(None, None).is_err());
        assert!(locate(some(""), some("")).is_err());
    }

    #[test]
    fn finds_the_first_program() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for d in [&a, &b] {
            std::fs::create_dir(d).unwrap();
        }
        // a directory of that name is not the program
        std::fs::create_dir(a.join("lake")).unwrap();
        std::fs::write(b.join("lake"), "").unwrap();
        let path = std::env::join_paths([&a, &b]).unwrap();
        assert_eq!(find_program("lake", Some(&path)), Some(b.join("lake")));
        assert_eq!(find_program("elan", Some(&path)), None);
        assert_eq!(find_program("lake", None), None);
    }
}
