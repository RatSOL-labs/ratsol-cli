//! `ratsol init`: setting a directory up as a project.
//!
//! Writes what is missing and never over a file that is there. Of a `foundry.toml`, it adds only the
//! settings that are missing.

use std::path::{Path, PathBuf};

use crate::files::{inside, write_new};
use crate::foundry::{self, Profile, chosen_profile};
use crate::project::{self, Project, default_src, find_root, read_optional, resolved};
use crate::releases::{self, Release};
use crate::sources::{Declared, plain};
use crate::spec_new::destination;
use crate::verify::working_dir;

/// The contract of the example, and its source and specification, as in ratsol-examples.
const EXAMPLE: &str = "Owner";
const EXAMPLE_SOURCE: &str = include_str!("example/Owner.sol");
const EXAMPLE_SPEC: &str = include_str!("example/Owner.spec");

#[derive(clap::Args)]
pub struct InitArgs {
    /// The directory to set up, created if it is not there. Defaults to the working directory.
    dir: Option<PathBuf>,

    /// Also write an example: the contract Owner and its specification.
    #[arg(long)]
    example: bool,
}

/// `text` as one word for a shell.
fn quoted(text: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@%".contains(c);
    if !text.is_empty() && text.chars().all(is_plain) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// A new `foundry.toml`, for contracts in `src` and libraries in `libs`.
fn new_foundry(src: &Path, libs: &[PathBuf]) -> Result<String, String> {
    let src = toml_edit::Value::from(src.display().to_string());
    let libs: toml_edit::Array = libs.iter().map(|l| l.display().to_string()).collect();
    let text = format!("[profile.default]\nsrc = {src}\nout = \"out\"\nlibs = {libs}\n");
    Ok(foundry::completed(&text)?.0)
}

/// A new `ratsol.toml`.
fn new_config(src: &Path, spec: &Path) -> String {
    let value = |path: &Path| toml_edit::Value::from(path.display().to_string());
    format!("[project]\nsrc = {}\nspec = {}\n", value(src), value(spec))
}

/// The command that starts the specification of `contract`, one of `declared`.
fn spec_new_command(contract: &Declared, declared: &[Declared]) -> String {
    let mut command = format!("ratsol spec new {}", quoted(&contract.name));
    if declared.iter().filter(|d| d.name == contract.name).count() > 1 {
        let source = contract.source.display().to_string();
        command += &format!(" --source {}", quoted(&source));
    }
    command
}

/// The directory that is set up.
struct Target {
    root: PathBuf,
    /// The directory as given, if it is not the working directory.
    given: PathBuf,
}

impl Target {
    /// How to name `path`, given from the root, in the output.
    fn name(&self, path: &Path) -> String {
        plain(&self.given.join(path)).display().to_string()
    }

    /// How to name the directory `path`, given from the root, in the output.
    fn dir_name(&self, path: &Path) -> String {
        match self.name(path) {
            name if name.is_empty() => "./".into(),
            name => format!("{}/", name.trim_end_matches('/')),
        }
    }

    /// `command`, to run in the root, as a command for the working directory.
    fn command(&self, command: &str) -> String {
        match self.name(Path::new("")) {
            dir if dir.is_empty() => command.to_string(),
            dir => format!("cd {} && {command}", quoted(&dir)),
        }
    }

    /// Writes `text` to `path`, given from the root, unless there is a file, and says which.
    fn write(&self, path: &Path, text: &str) -> Result<(), String> {
        let to = self.root.join(path);
        if to.exists() {
            println!("exists   {}", self.name(path));
        } else {
            write_new(&to, text)?;
            println!("created  {}", self.name(path));
        }
        Ok(())
    }

    /// Writes `foundry.toml`, for contracts in `src`, or adds what is missing to the one that is
    /// there, with the text `old`.
    fn set_up_foundry(&self, old: Option<&str>, src: &Path) -> Result<(), String> {
        let file = Path::new(foundry::FILE);
        let (path, name) = (self.root.join(file), self.name(file));
        let Some(old) = old else {
            write_new(
                &path,
                &new_foundry(src, &foundry::default_libs(&self.root))?,
            )?;
            let solc = releases::latest();
            println!(
                "created  {name}    solc {}, via IR, EVM {}, optimizer on (200 runs)",
                solc.version, solc.evm_version
            );
            return Ok(());
        };
        let (new, added) = foundry::completed(old)?;
        if added.is_empty() {
            println!("exists   {name}");
        } else {
            std::fs::write(&path, &new).map_err(|e| format!("cannot write {name}: {e}"))?;
            println!("updated  {name}    added {}", added.join(", "));
        }
        for warning in Profile::read(&new, chosen_profile().as_deref())?.warnings() {
            eprintln!("warning: {warning}");
        }
        Ok(())
    }

    /// Creates the directory `dir`, given from the root, with a file that makes Git keep it, unless
    /// there is something in it.
    fn set_up_dir(&self, dir: &Path) -> Result<(), String> {
        let is_used = std::fs::read_dir(self.root.join(dir))
            .is_ok_and(|mut entries| entries.next().is_some());
        if is_used {
            println!("exists   {}", self.dir_name(dir));
            return Ok(());
        }
        self.write(&dir.join(".gitkeep"), "")
    }

    /// Prints what there is to do next in the project.
    fn print_next(&self) -> Result<(), String> {
        let project = Project::read(&self.root, chosen_profile().as_deref(), None)?;
        let declared = project.declared()?;
        let targets = project.targets(&declared)?;
        let unspecified = project.unspecified(&declared, &targets);
        let src = self.dir_name(&project.src);
        if !unspecified.is_empty() {
            println!("\nContracts in {src} without a specification:");
        }
        let width = unspecified.iter().map(|d| d.name.len()).max().unwrap_or(0);
        for contract in &unspecified {
            let command = self.command(&spec_new_command(contract, &declared));
            println!("  {:width$}    {command}", contract.name);
        }
        if !targets.is_empty() {
            println!("\nNext: {}", self.command("ratsol verify"));
        } else if unspecified.is_empty() {
            println!(
                "\nNext: write a contract in {src}, then start its specification: {}",
                self.command("ratsol spec new <Contract>")
            );
        }
        Ok(())
    }
}

/// The source of the example, for a project that compiles with `release`.
fn example_source(release: &Release) -> String {
    let pragma = |version: &str| format!("pragma solidity {version};");
    EXAMPLE_SOURCE.replace(
        &pragma(&releases::latest().version),
        &pragma(&release.version),
    )
}

/// Fails if `ratsol verify` could not prove the example in `project`, with its contract in `source` and
/// its specification in `spec`, or if `spec` is no place for a specification.
fn check_example(project: &Project, source: &Path, spec: &Path) -> Result<(), String> {
    destination(&project.root, spec)?;
    if !project.includes(EXAMPLE) {
        return Err(format!(
            "{} lists the contracts to verify, and the example's, {EXAMPLE}, is not one of them: \
             add a [[contract]] entry for it, or leave out --example",
            project::FILE
        ));
    }
    // once both are written, either may be changed
    if !project.root.join(source).exists()
        && read_optional(&project.root.join(spec))?.is_some_and(|text| text != EXAMPLE_SPEC)
    {
        return Err(format!(
            "{} is there and is not the example's specification: leave out --example",
            spec.display()
        ));
    }
    let source = plain(source);
    match project
        .declared()?
        .iter()
        .find(|d| d.name == EXAMPLE && d.source != source)
    {
        None => Ok(()),
        Some(other) => Err(format!(
            "{} declares a contract {EXAMPLE} already, which is the name of the example's: leave \
             out --example",
            other.source.display()
        )),
    }
}

/// Sets the directory up, and prints what it did for each file.
pub fn run(args: &InitArgs) -> Result<(), String> {
    let given = args.dir.clone().unwrap_or_default();
    let root = resolved(&working_dir()?.join(&given));
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("cannot create {}: {e}", given.display()))?;
    let target = Target { root, given };
    let root = &target.root;

    let around = match find_root(root) {
        Some(found) if found != *root => Some(found),
        _ => None,
    };

    // everything that can be wrong with the project is found before the first file is written
    let project = Project::read(root, chosen_profile().as_deref(), None)?;
    let foundry_toml = read_optional(&root.join(foundry::FILE))?;
    let foundry_src = match &foundry_toml {
        Some(text) => Profile::read(text, None)?.src()?,
        None => None,
    }
    .unwrap_or_else(|| default_src(root));
    let config = Path::new(project::FILE);
    let src = if root.join(config).exists() {
        &project.src
    } else {
        &foundry_src
    };
    // a new foundry.toml must not take contracts from what Foundry builds without one
    let new_src = if root.join(&foundry_src).exists() {
        &foundry_src
    } else {
        src
    };
    let source = src.join(EXAMPLE).with_extension("sol");
    let spec = project.spec_of(EXAMPLE, Some(&plain(&source)));
    let mut written = vec![foundry::FILE.into(), config.into(), project.spec.clone()];
    if foundry_toml.is_none() {
        written.push(src.clone());
    }
    if args.example {
        written.extend([source.clone(), spec.clone()]);
    }
    for path in &written {
        inside(root, path)?;
    }
    for dir in [src, &project.spec] {
        let path = root.join(dir);
        if path.exists() && !path.is_dir() {
            return Err(format!("{} is not a directory", target.name(dir)));
        }
    }
    let release = match &foundry_toml {
        Some(text) => Profile::read(text, chosen_profile().as_deref())?.release(),
        None => Ok(None),
    };
    // a release that is not supported gives a warning, and the example does not change that
    let example = example_source(release.ok().flatten().unwrap_or_else(releases::latest));
    // the example's specification is not for another contract of the same name
    let has_example =
        args.example && read_optional(&root.join(&source))?.is_none_or(|text| text == example);
    if has_example {
        check_example(&project, &source, &spec)?;
    }

    target.set_up_foundry(foundry_toml.as_deref(), new_src)?;
    if foundry_toml.is_none() && !args.example && !root.join(src).exists() {
        std::fs::create_dir_all(root.join(src))
            .map_err(|e| format!("cannot create {}: {e}", src.display()))?;
        println!("created  {}", target.dir_name(src));
    }
    if let Some(around) = around {
        eprintln!(
            "warning: this directory is in the project in {}; commands in it now use the new project",
            around.display()
        );
    }
    target.write(config, &new_config(src, &project.spec))?;
    if !has_example {
        target.set_up_dir(&project.spec)?;
    }
    if args.example {
        target.write(&source, &example)?;
    }
    if has_example {
        target.write(&spec, EXAMPLE_SPEC)?;
    }
    target.print_next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_for_a_shell() {
        for (text, word) in [
            ("a/b-1.2", "a/b-1.2"),
            ("my project", "'my project'"),
            ("it's", r"'it'\''s'"),
            ("a$b", "'a$b'"),
        ] {
            assert_eq!(quoted(text), word);
        }
    }

    #[test]
    fn the_example_is_for_the_solc_it_sets() {
        assert_eq!(example_source(releases::latest()), EXAMPLE_SOURCE);
        for release in releases::all() {
            let pragma = format!("pragma solidity {};", release.version);
            assert!(example_source(release).contains(&pragma), "{pragma}");
        }
    }
}
