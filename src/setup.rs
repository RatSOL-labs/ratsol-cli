//! `ratsol setup`: installing what `ratsol verify` needs.

use std::path::Path;

use crate::cvc5;
use crate::install;
use crate::lean;
use crate::lean_core;
use crate::paths::{Home, find_program};
use crate::project;
use crate::releases;
use crate::solc;
use crate::verify::working_dir;

/// The programs `ratsol setup` runs, and where each comes from.
const PROGRAMS: [(&str, &str); 3] = [
    ("elan", "https://github.com/leanprover/elan"),
    ("git", "https://git-scm.com"),
    ("curl", "https://curl.se"),
];

/// Installs into `home` what is missing or wrong there. With `lean_dir`, a ratsol-lean checkout,
/// builds the core in it instead of installing one, and changes nothing else in it.
pub fn run(home: &Home, lean_dir: Option<&Path>) -> Result<(), String> {
    let path = std::env::var_os("PATH");
    for (program, source) in PROGRAMS {
        if find_program(program, path.as_deref()).is_none() {
            return Err(format!(
                "{program} not found on PATH; install it from {source} and run ratsol setup again"
            ));
        }
    }
    match lean_dir {
        None => {
            let dir = home.lean_core();
            let state = match lean_core::install(&dir)? {
                true => "installed",
                false => "already installed",
            };
            println!("lean core: {state} at {}", dir.display());
        }
        Some(dir) => checkout(dir)?,
    }
    // the rest is installed also if the project asks for a solc that there is none of
    let release = working_dir().and_then(|dir| project::solc_release(&dir));
    let solc = release
        .clone()
        .ok()
        .flatten()
        .unwrap_or_else(releases::latest);
    binary(
        &format!("solc {}", solc.version),
        &home.solc(solc),
        |path| solc::check(path, Some(solc)).map(|_| ()),
        |path| solc::download(solc, path),
    )?;
    binary("cvc5", &home.cvc5(), cvc5::check, cvc5::download)?;
    release.map(|_| ())
}

/// Builds the core in the checkout `dir`, if it is not built, and says how to use it.
fn checkout(dir: &Path) -> Result<(), String> {
    let dir = lean::locate(Some(dir), None, None)?;
    let dir =
        std::fs::canonicalize(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    if lean_core::is_built(&dir) {
        println!("lean core: already built in {}", dir.display());
    } else {
        println!("lean core: building in {}", dir.display());
        lean_core::build(&dir)?;
        println!("lean core: built in {}", dir.display());
    }
    println!(
        "to use it, pass --lean-dir to ratsol verify, or set\n  export RATSOL_LEAN_DIR={}",
        shell_quoted(&dir.display().to_string())
    );
    Ok(())
}

/// `text` as one word of a POSIX shell.
fn shell_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Installs the binary `name` at `to` with `fetch`, unless `check` accepts the one there.
fn binary(
    name: &str,
    to: &Path,
    check: impl Fn(&Path) -> Result<(), String>,
    fetch: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if check(to).is_ok() {
        println!("{name}: already installed at {}", to.display());
        return Ok(());
    }
    println!("{name}: downloading");
    install::executable(to, fetch, check)?;
    println!("{name}: installed at {}", to.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_for_the_shell() {
        assert_eq!(shell_quoted("/my core"), "'/my core'");
        assert_eq!(shell_quoted("/it's"), r"'/it'\''s'");
    }
}
