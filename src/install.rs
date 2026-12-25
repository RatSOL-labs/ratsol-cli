//! Downloading a pinned binary and putting it in place.

use std::path::Path;
use std::process::Command;

/// Downloads `url` to the file `to`, over HTTPS only, redirects included.
pub fn download(url: &str, to: &Path) -> Result<(), String> {
    let out = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--retry", "3", "--output"])
        .arg(to)
        .arg(url)
        .output()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cannot download {url}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Installs an executable at `to`: `fetch` writes it to a temporary file next to `to`, which takes
/// its place only once `check` accepts it. So `to` is never a partial or a wrong file, and what
/// was there stays if anything fails.
pub fn executable(
    to: &Path,
    fetch: impl FnOnce(&Path) -> Result<(), String>,
    check: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let dir = to.parent().expect("an executable is in a directory");
    let failed = |e: std::io::Error| format!("cannot install {}: {e}", to.display());
    std::fs::create_dir_all(dir).map_err(failed)?;
    // closed at once: Linux does not run a file that is open for writing
    let file = tempfile::NamedTempFile::new_in(dir)
        .map_err(failed)?
        .into_temp_path();
    fetch(&file)?;
    make_executable(&file).map_err(failed)?;
    check(&file)?;
    file.persist(to).map_err(|e| failed(e.error))
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(text: &'static str) -> impl FnOnce(&Path) -> Result<(), String> {
        move |p| std::fs::write(p, text).map_err(|e| e.to_string())
    }

    #[test]
    fn installs_only_what_the_check_accepts() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("solc").join("0").join("solc");
        executable(&to, write("good"), |_| Ok(())).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "good");

        let rejected = executable(&to, write("bad"), |_| Err("wrong".into()));
        assert_eq!(rejected, Err("wrong".into()));
        let failed = executable(&to, |_| Err("offline".into()), |_| Ok(()));
        assert_eq!(failed, Err("offline".into()));
        // the first one is still there, and nothing else is
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "good");
        let entries = std::fs::read_dir(to.parent().unwrap()).unwrap();
        assert_eq!(entries.count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn makes_it_executable() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("hello");
        executable(&to, write("#!/bin/sh\necho hello\n"), |p| {
            let out = Command::new(p).output().map_err(|e| e.to_string())?;
            assert_eq!(out.stdout, b"hello\n");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn downloads_over_https_only() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("file://{}", dir.path().display());
        assert!(download(&url, &dir.path().join("out")).is_err());
    }
}
