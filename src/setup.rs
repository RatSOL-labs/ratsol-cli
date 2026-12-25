//! `ratsol setup`: installing what `ratsol verify` needs.

use std::path::Path;

use crate::cvc5;
use crate::install;
use crate::lean_core;
use crate::paths::{Home, find_program};
use crate::solc;

/// The programs `ratsol setup` runs, and where each comes from.
const PROGRAMS: [(&str, &str); 3] = [
    ("elan", "https://github.com/leanprover/elan"),
    ("git", "https://git-scm.com"),
    ("curl", "https://curl.se"),
];

/// Installs into `home` what is missing or wrong there.
pub fn run(home: &Home) -> Result<(), String> {
    let path = std::env::var_os("PATH");
    for (program, source) in PROGRAMS {
        if find_program(program, path.as_deref()).is_none() {
            return Err(format!(
                "{program} not found on PATH; install it from {source} and run ratsol setup again"
            ));
        }
    }
    let dir = home.lean_core();
    let state = match lean_core::install(&dir)? {
        true => "installed",
        false => "already installed",
    };
    println!("lean core: {state} at {}", dir.display());
    binary("solc", &home.solc(), solc::check, solc::download)?;
    binary("cvc5", &home.cvc5(), cvc5::check, cvc5::download)
}

/// Installs the binary `name` at `to` with `fetch`, unless `check` accepts the one there.
fn binary(
    name: &str,
    to: &Path,
    check: fn(&Path) -> Result<(), String>,
    fetch: fn(&Path) -> Result<(), String>,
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
