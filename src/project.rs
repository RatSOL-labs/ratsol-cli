//! A project: where its contracts and specifications are, and the settings it is compiled with.
//!
//! The root is the first directory, from the current one upwards, with a `ratsol.toml` or a
//! `foundry.toml`. Paths in both files are relative to it, and solc names the sources by their paths
//! from it, as `forge build` does.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::foundry::{self, Profile};
use crate::releases::Release;
use crate::solc::Settings;
use crate::sources::{self, Declared, plain};
use crate::specs::{self, Found};

/// The name of ratsol's own file.
pub const FILE: &str = "ratsol.toml";

/// Where the specifications are if `ratsol.toml` does not say.
const SPEC: &str = "spec";

/// `ratsol.toml`. An unknown key is an error.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default)]
    project: ProjectTable,
    #[serde(default)]
    verify: VerifyTable,
    #[serde(default)]
    contract: Vec<Entry>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectTable {
    src: Option<PathBuf>,
    spec: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct VerifyTable {
    max_heartbeats: Option<u64>,
}

/// A contract to verify, under `[[contract]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    source: Option<PathBuf>,
    spec: Option<PathBuf>,
}

/// A contract that is not verified, though one of the same name is.
#[derive(Debug, PartialEq)]
pub struct Namesake {
    pub contract: String,
    /// The file of the one that is verified, from the root.
    pub verified: PathBuf,
    /// The file of the one that is not, from the root.
    pub other: PathBuf,
}

/// A contract to verify, or a specification whose contract cannot be found.
#[derive(Debug, PartialEq)]
pub struct Target {
    pub contract: String,
    /// The file that declares the contract, from the root, or why there is none.
    pub source: Result<PathBuf, String>,
    /// The specification, from the root.
    pub spec: PathBuf,
}

#[derive(Debug)]
pub struct Project {
    pub root: PathBuf,
    /// The directory of the contracts.
    pub src: PathBuf,
    /// The directory that Foundry takes the contracts from, if `ratsol.toml` sets `src`.
    foundry_src: Option<PathBuf>,
    /// The directory of the specifications.
    pub spec: PathBuf,
    libs: Vec<PathBuf>,
    entries: Vec<Entry>,
    /// The settings to compile with, or the one that ratsol cannot follow.
    pub settings: Result<Settings, String>,
    /// Whether the remappings Foundry infers may be missing, because there is no `forge` to ask.
    pub without_forge: bool,
    pub max_heartbeats: Option<u64>,
}

/// The text of the file `path`, or `None` if there is no such file.
pub fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// The absolute path `path` without `.` and `..`, which are resolved by name only.
pub fn resolved(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// The root of the project that the directory `dir` is in, if it is in one.
pub fn find_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(FILE).is_file() || d.join(foundry::FILE).is_file())
        .map(Path::to_path_buf)
}

/// The directory that Foundry takes the contracts of the project in `root` from if `foundry.toml` does
/// not say: `contracts` if that is there and `src` is not.
pub fn default_src(root: &Path) -> PathBuf {
    if !root.join("src").exists() && root.join("contracts").exists() {
        "contracts".into()
    } else {
        "src".into()
    }
}

/// The solc release that the `foundry.toml` of the project around the directory `dir` sets, if there is
/// one and it does.
pub fn solc_release(dir: &Path) -> Result<Option<&'static Release>, String> {
    let file = find_root(dir).map(|root| root.join(foundry::FILE));
    match file.as_deref().map(read_optional).transpose()?.flatten() {
        Some(text) => Profile::read(&text, foundry::chosen_profile().as_deref())?.release(),
        None => Ok(None),
    }
}

impl Project {
    /// What stands in for a project where there is none: the default settings, in `dir`.
    pub fn none(dir: &Path) -> Project {
        Project {
            root: dir.to_path_buf(),
            src: "src".into(),
            foundry_src: None,
            spec: SPEC.into(),
            libs: vec!["lib".into()],
            entries: Vec::new(),
            settings: Ok(Settings::default()),
            without_forge: false,
            max_heartbeats: None,
        }
    }

    /// The project in `root`, with the Foundry profile `profile`. `forge` gives the remappings; if
    /// there is none, only those the project writes itself are known.
    pub fn read(
        root: &Path,
        profile: Option<&str>,
        forge: Option<&Path>,
    ) -> Result<Project, String> {
        let mut project = Project::none(root);
        let mut foundry_src = default_src(root);
        project.src = foundry_src.clone();
        project.libs = foundry::default_libs(root);
        if let Some(text) = read_optional(&root.join(foundry::FILE))? {
            let profile = Profile::read(&text, profile)?;
            if let Some(src) = profile.src()? {
                project.src = src.clone();
                foundry_src = src;
            }
            project.libs = profile.libs(root)?;
            let remappings = match forge {
                Some(forge) => foundry::forge_remappings(forge, root),
                None => read_optional(&root.join("remappings.txt"))
                    .and_then(|file| profile.written_remappings(&file.unwrap_or_default())),
            };
            project.settings = remappings.and_then(|r| profile.settings(root, r));
            project.without_forge = forge.is_none();
        }
        if let Some(text) = read_optional(&root.join(FILE))? {
            let config: Config = toml::from_str(&text).map_err(|e| format!("{FILE}: {e}"))?;
            if let Some(src) = config.project.src {
                project.src = src;
                project.foundry_src = Some(foundry_src);
            }
            if let Some(spec) = config.project.spec {
                project.spec = spec;
            }
            project.max_heartbeats = config.verify.max_heartbeats;
            project.entries = config.contract;
        }
        Ok(project)
    }

    /// The name of the source file `path`, given from the directory `dir`: its path from the root,
    /// or `None` if it is not in the project.
    pub fn source_name(&self, dir: &Path, path: &Path) -> Option<PathBuf> {
        let path = dir.join(path);
        if let Ok(name) = resolved(&path).strip_prefix(&self.root) {
            return Some(name.to_path_buf());
        }
        // the same directory may be written in two ways, through a link
        let root = std::fs::canonicalize(&self.root).ok()?;
        let path = std::fs::canonicalize(path).ok()?;
        path.strip_prefix(root).ok().map(Path::to_path_buf)
    }

    /// Where the specification of `contract` is by convention, from the root.
    fn conventional_spec(&self, contract: &str) -> PathBuf {
        plain(&self.spec).join(format!("{contract}.spec"))
    }

    /// The specification of `contract`, declared in `source` if that is known, from the root.
    pub fn spec_of(&self, contract: &str, source: Option<&Path>) -> PathBuf {
        self.entries
            .iter()
            .filter(|e| e.name == contract)
            .filter(|e| match (&e.source, source) {
                (Some(a), Some(b)) => self.source_name(&self.root, a).as_deref() == Some(b),
                _ => true,
            })
            .find_map(|e| e.spec.as_deref().map(plain))
            .unwrap_or_else(|| self.conventional_spec(contract))
    }

    /// Whether `contract` is verified if it has a specification: `ratsol.toml` lists it, or lists none.
    pub fn includes(&self, contract: &str) -> bool {
        self.entries.is_empty() || self.entries.iter().any(|e| e.name == contract)
    }

    /// The contracts the project declares.
    pub fn declared(&self) -> Result<Vec<Declared>, String> {
        sources::declared(&self.root, &self.src, &self.libs)
    }

    /// The source that `ratsol.toml` gives for `contract`, from the root, if it gives exactly one.
    pub fn listed_source(&self, contract: &str) -> Option<PathBuf> {
        let mut sources: Vec<_> = self
            .entries
            .iter()
            .filter(|e| e.name == contract)
            .filter_map(|e| self.source_name(&self.root, e.source.as_deref()?))
            .collect();
        sources.dedup();
        (sources.len() == 1).then(|| sources.remove(0))
    }

    /// The file that declares `contract`, one of `declared`; `how` says how to choose one of
    /// several.
    pub fn source_of(
        &self,
        contract: &str,
        declared: &[Declared],
        how: &str,
    ) -> Result<PathBuf, String> {
        let files: Vec<_> = declared.iter().filter(|d| d.name == contract).collect();
        match files.as_slice() {
            [one] => Ok(one.source.clone()),
            [] => Err(format!("no contract {contract} in {}", self.src.display())),
            several => {
                let paths: Vec<_> = several
                    .iter()
                    .map(|d| d.source.display().to_string())
                    .collect();
                Err(format!(
                    "several files declare a contract {contract} ({}): {how}",
                    paths.join(", ")
                ))
            }
        }
    }

    /// The contracts that have a specification at the conventional place, by name.
    fn specified(&self) -> Result<Vec<String>, String> {
        let dir = self.root.join(&self.spec);
        let cannot = |e| format!("cannot read {}: {e}", dir.display());
        let entries = match std::fs::read_dir(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(cannot)?,
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(cannot)?;
            if entry.path().is_dir() {
                continue;
            }
            if let Some(contract) = entry.file_name().to_string_lossy().strip_suffix(".spec") {
                names.push(contract.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    /// What to verify: the contracts `ratsol.toml` lists, in that order, or, if it lists none, every
    /// contract with a specification at the conventional place, by name.
    pub fn targets(&self, declared: &[Declared]) -> Result<Vec<Target>, String> {
        let find = |name: &str| {
            let how = format!("give its source in a [[contract]] entry of {FILE}");
            self.source_of(name, declared, &how)
        };
        if self.entries.is_empty() {
            let targets = self.specified()?.into_iter().map(|contract| Target {
                source: find(&contract),
                spec: self.conventional_spec(&contract),
                contract,
            });
            return Ok(targets.collect());
        }
        let targets = self.entries.iter().map(|e| Target {
            contract: e.name.clone(),
            source: match &e.source {
                None => find(&e.name),
                Some(source) => self
                    .source_name(&self.root, source)
                    .ok_or_else(|| format!("{} is not in the project", source.display())),
            },
            spec: match &e.spec {
                Some(spec) => plain(spec),
                None => self.conventional_spec(&e.name),
            },
        });
        Ok(targets.collect())
    }

    /// The contracts of `declared` that can be deployed, are not in `targets` and have no
    /// specification at the conventional place. A target whose source is not known may be any
    /// contract of its name.
    pub fn unspecified<'a>(
        &self,
        declared: &'a [Declared],
        targets: &[Target],
    ) -> Vec<&'a Declared> {
        declared
            .iter()
            .filter(|d| !d.is_abstract)
            .filter(|d| {
                !targets.iter().any(|t| {
                    t.contract == d.name && t.source.as_ref().map_or(true, |s| *s == d.source)
                })
            })
            .filter(|d| !self.root.join(self.conventional_spec(&d.name)).is_file())
            .collect()
    }

    /// The directory that Foundry takes the contracts from, if it is there and is another one than
    /// `src`, which then comes first.
    pub fn other_src(&self) -> Option<(&Path, &Path)> {
        let foundry = self.foundry_src.as_deref()?;
        let path = |dir: &Path| self.root.join(dir);
        let is_other =
            path(foundry).is_dir() && !specs::same_file(&path(&self.src), &path(foundry));
        is_other.then_some((&self.src, foundry))
    }

    /// The contracts of the project that are not in `targets` but have the name of one that is,
    /// whether or not they are among `declared`, and the directories where there may be more.
    pub fn namesakes(
        &self,
        declared: &[Declared],
        targets: &[Target],
    ) -> (Vec<Namesake>, Vec<PathBuf>) {
        let verified: Vec<_> = targets
            .iter()
            .filter_map(|t| Some((&*t.contract, t.source.as_deref().ok()?)))
            .collect();
        if verified.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let names: HashSet<_> = verified.iter().map(|(name, _)| *name).collect();
        let srcs: Vec<_> = [Some(&*self.src), self.foundry_src.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let left_out = sources::left_out(&self.root, &srcs, &names, declared);
        // The same file behind a link is another source: its imports may lead elsewhere. But the
        // case of a path does not matter if both ways to write it lead to the same file.
        let same = |a: &Path, b: &Path| {
            let path = |p: &Path| resolved(&self.root.join(p));
            path(a) == path(b)
                || path(a)
                    .as_os_str()
                    .eq_ignore_ascii_case(path(b).as_os_str())
                    && specs::same_file(&path(a), &path(b))
        };
        let mut found = Vec::new();
        for other in declared.iter().chain(&left_out.contracts) {
            let mut of_name = verified.iter().filter(|(name, _)| *name == other.name);
            let Some((_, first)) = of_name.clone().next() else {
                continue;
            };
            if !of_name.any(|(_, source)| same(source, &other.source)) {
                found.push(Namesake {
                    contract: other.name.clone(),
                    verified: first.to_path_buf(),
                    other: other.source.clone(),
                });
            }
        }
        found.sort_by(|a, b| (&a.contract, &a.other).cmp(&(&b.contract, &b.other)));
        (found, left_out.unsearched)
    }

    /// The specifications that none of `targets` is verified against, and the directories where
    /// there may be more. They are looked for in the whole project, since `ratsol.toml` may name
    /// another directory than the one that has them.
    ///
    /// A link to a specification that is verified for another contract is one of them.
    pub fn skipped(&self, targets: &[Target]) -> Found {
        let mut found = specs::find(&self.root, &[&self.spec, Path::new(SPEC)]);
        found.specs.retain(|spec| {
            let path = self.root.join(spec);
            !targets.iter().any(|t| {
                let used = self.root.join(&t.spec);
                specs::same_place(&path, &used)
                    || specs::same_file(&path, &used)
                        && path.file_stem() == Some(t.contract.as_ref())
            })
        });
        found
    }

    /// Where the specification of `contract` is by convention, from the root, if that is not the
    /// file `spec`.
    pub fn usual_spec(&self, contract: &str, spec: &Path) -> Option<PathBuf> {
        let usual = self.conventional_spec(contract);
        let path = |p: &Path| resolved(&self.root.join(p));
        let same = path(&usual) == path(spec)
            || specs::same_file(&self.root.join(&usual), &self.root.join(spec));
        (!same).then_some(usual)
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    const FOUNDRY: &str = "[profile.default]\nvia_ir = true\nevm_version = \"cancun\"\n";

    /// A directory with `files`, each a path and a text.
    fn dir(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn read(dir: &TempDir) -> Result<Project, String> {
        Project::read(dir.path(), None, None)
    }

    /// The targets of the project in `dir`, and the contracts without a specification.
    fn plan(dir: &TempDir) -> (Vec<Target>, Vec<String>) {
        let project = read(dir).unwrap();
        let declared = project.declared().unwrap();
        let targets = project.targets(&declared).unwrap();
        let unspecified = project.unspecified(&declared, &targets);
        let names = unspecified.iter().map(|d| d.name.clone()).collect();
        (targets, names)
    }

    fn target(contract: &str, source: &str, spec: &str) -> Target {
        Target {
            contract: contract.into(),
            source: Ok(source.into()),
            spec: spec.into(),
        }
    }

    #[test]
    fn finds_the_nearest_root() {
        let dir = dir(&[
            ("foundry.toml", ""),
            ("a/ratsol.toml", ""),
            ("a/b/c", ""),
            ("d/e", ""),
        ]);
        let root = |p: &str| find_root(&dir.path().join(p));
        assert_eq!(root("a/b"), Some(dir.path().join("a")));
        assert_eq!(root("d"), Some(dir.path().to_path_buf()));
        assert_eq!(root(""), Some(dir.path().to_path_buf()));
    }

    #[test]
    fn has_defaults_without_foundry_toml() {
        let project = read(&dir(&[("ratsol.toml", "")])).unwrap();
        assert_eq!(project.settings, Ok(Settings::default()));
        assert_eq!(project.max_heartbeats, None);
    }

    #[test]
    fn reads_both_files() {
        let foundry = format!("{FOUNDRY}src = \"contracts\"\noptimizer = true\n");
        let dir = dir(&[
            ("foundry.toml", &foundry),
            ("remappings.txt", "a/=lib/a/"),
            (
                "ratsol.toml",
                "[project]\nspec = \"s\"\n[verify]\nmax_heartbeats = 7\n",
            ),
        ]);
        let project = read(&dir).unwrap();
        assert_eq!(project.src, Path::new("contracts"));
        assert_eq!(project.spec_of("C", None), Path::new("s/C.spec"));
        assert_eq!(project.max_heartbeats, Some(7));
        let settings = project.settings.unwrap();
        assert!(settings.optimizer);
        assert_eq!(settings.remappings, ["a/=lib/a/"]);
    }

    #[test]
    fn finds_the_source_directory_as_foundry_does() {
        let src = |files: &[(&str, &str)]| read(&dir(files)).unwrap().src;
        let contracts = ("contracts/C.sol", "");
        for file in ["foundry.toml", "ratsol.toml"] {
            assert_eq!(src(&[(file, ""), contracts]), Path::new("contracts"));
            let both = [(file, ""), contracts, ("src/C.sol", "")];
            assert_eq!(src(&both), Path::new("src"));
        }
    }

    #[test]
    fn finds_the_libraries_as_foundry_does() {
        let libs = |files: &[(&str, &str)]| read(&dir(files)).unwrap().libs;
        let (lib, node) = (("lib/a/A.sol", ""), ("node_modules/a/A.sol", ""));
        for file in [("foundry.toml", ""), ("ratsol.toml", "")] {
            assert_eq!(libs(&[file]), [Path::new("lib")]);
            assert_eq!(libs(&[file, lib]), [Path::new("lib")]);
            assert_eq!(libs(&[file, node]), [Path::new("node_modules")]);
            let both = ["lib", "node_modules"].map(Path::new);
            assert_eq!(libs(&[file, lib, node]), both);
        }
        let set = ("foundry.toml", "[profile.default]\nlibs = [\"a\"]");
        assert_eq!(libs(&[set, node]), [Path::new("a")]);
    }

    #[test]
    fn finds_the_solc_release_of_the_project() {
        let release = |files: &[(&str, &str)], at: &str| {
            let dir = dir(files);
            solc_release(&dir.path().join(at)).map(|r| r.map(|r| r.version.as_str()))
        };
        let sets = |version: &str| format!("[profile.default]\nsolc = \"{version}\"\n");
        let source = ("src/C.sol", "");
        assert_eq!(
            release(&[("foundry.toml", &sets("0.8.24")), source], "src"),
            Ok(Some("0.8.24"))
        );
        for file in [("foundry.toml", FOUNDRY), ("ratsol.toml", "")] {
            assert_eq!(release(&[file, source], "src"), Ok(None));
        }
        assert!(release(&[("foundry.toml", &sets("0.8.19"))], "").is_err());
    }

    #[test]
    fn rejects_an_unknown_key() {
        for text in [
            "[verify]\nmax_heartbeat = 1",
            "[prove]",
            "[[contract]]\nspec = \"a\"",
        ] {
            let err = read(&dir(&[("ratsol.toml", text)])).unwrap_err();
            assert!(err.starts_with("ratsol.toml: "), "{err}");
        }
    }

    #[test]
    fn keeps_a_rejected_setting_for_the_results() {
        let project = read(&dir(&[("foundry.toml", "")])).unwrap();
        assert!(project.settings.unwrap_err().contains("via_ir"));
    }

    #[test]
    fn names_a_source_from_the_root() {
        let project = Project::none(Path::new("/p"));
        let name = |dir: &str, path: &str| project.source_name(Path::new(dir), Path::new(path));
        assert_eq!(name("/p", "./src/C.sol"), Some("src/C.sol".into()));
        assert_eq!(name("/p/src/a", "../C.sol"), Some("src/C.sol".into()));
        assert_eq!(name("/p/src", "/p/src/C.sol"), Some("src/C.sol".into()));
        assert_eq!(name("/p", "../q/C.sol"), None);
    }

    #[test]
    fn verifies_what_has_a_specification() {
        let dir = dir(&[
            ("src/A.sol", "contract A {} abstract contract Base {}"),
            ("src/more/B.sol", "contract B {} contract Free {}"),
            ("src/D1.sol", "contract D {}"),
            ("src/D2.sol", "contract D {}"),
            ("spec/B.spec", ""),
            ("spec/A.spec", ""),
            ("spec/D.spec", ""),
            ("spec/Gone.spec", ""),
            ("spec/notes.md", ""),
            ("spec/Free.spec/notes.md", ""),
        ]);
        let (targets, unspecified) = plan(&dir);
        assert_eq!(targets[0], target("A", "src/A.sol", "spec/A.spec"));
        assert_eq!(targets[1], target("B", "src/more/B.sol", "spec/B.spec"));
        let err = targets[2].source.as_ref().unwrap_err();
        assert!(
            err.contains("(src/D1.sol, src/D2.sol): give its source"),
            "{err}"
        );
        assert_eq!(targets[3].source, Err("no contract Gone in src".into()));
        assert_eq!(targets.len(), 4);
        assert_eq!(unspecified, ["Free"]);
    }

    #[test]
    fn verifies_only_what_is_listed() {
        let list = "[[contract]]\nname = \"D\"\nsource = \"./src/D2.sol\"\n\
                    [[contract]]\nname = \"A\"\nspec = \"spec/a/A.spec\"\n";
        let dir = dir(&[
            ("ratsol.toml", list),
            ("src/A.sol", "contract A {} contract Specified {}"),
            ("src/D1.sol", "contract D {}"),
            ("src/D2.sol", "contract D {}"),
            ("spec/Specified.spec", ""),
        ]);
        let (targets, unspecified) = plan(&dir);
        assert_eq!(
            targets,
            [
                target("D", "src/D2.sol", "spec/D.spec"),
                target("A", "src/A.sol", "spec/a/A.spec")
            ]
        );
        let project = read(&dir).unwrap();
        assert_eq!(project.listed_source("D"), Some("src/D2.sol".into()));
        assert_eq!(project.listed_source("A"), None);
        // the other D
        assert_eq!(unspecified, ["D"]);
        assert_eq!(project.spec_of("A", None), Path::new("spec/a/A.spec"));
    }

    /// The specifications of the project in `dir` that are not verified, and the contracts that are
    /// verified against one at another place than usual.
    fn notes(dir: &TempDir) -> (Vec<String>, Vec<String>) {
        let (targets, _) = plan(dir);
        let project = read(dir).unwrap();
        let skipped = project.skipped(&targets).specs;
        let moved = targets
            .iter()
            .filter(|t| project.usual_spec(&t.contract, &t.spec).is_some());
        (
            skipped.iter().map(|p| p.display().to_string()).collect(),
            moved.map(|t| t.contract.clone()).collect(),
        )
    }

    #[test]
    fn finds_the_specifications_that_are_not_verified() {
        let entry = |rest: &str| format!("[[contract]]\nname = \"A\"\n{rest}\n");
        let moved = "[project]\nspec = \"weak\"\n";
        // ratsol.toml, what is not verified, and what is verified against another file than usual
        let cases: &[(String, &[&str], &[&str])] = &[
            (String::new(), &["spec/a/A.spec"], &[]),
            (entry(""), &["spec/B.spec", "spec/a/A.spec"], &[]),
            (entry("[[contract]]\nname = \"B\""), &["spec/a/A.spec"], &[]),
            (
                entry("spec = \"./spec/../spec/A.spec\""),
                &["spec/B.spec", "spec/a/A.spec"],
                &[],
            ),
            (
                entry("spec = \"spec/a/A.spec\""),
                &["spec/A.spec", "spec/B.spec"],
                &["A"],
            ),
            (
                entry("source = \"src/more/A.sol\"\nspec = \"weak/A.spec\""),
                &["spec/A.spec", "spec/B.spec", "spec/a/A.spec"],
                &["A"],
            ),
            (
                moved.into(),
                &["spec/A.spec", "spec/B.spec", "spec/a/A.spec"],
                &[],
            ),
            (
                format!("{moved}{}", entry("spec = \"spec/A.spec\"")),
                &["spec/B.spec", "spec/a/A.spec", "weak/A.spec"],
                &["A"],
            ),
            (
                entry("spec = \"gone/A.spec\""),
                &["spec/A.spec", "spec/B.spec", "spec/a/A.spec"],
                &["A"],
            ),
        ];
        for (config, skipped, moved) in cases {
            let dir = dir(&[
                ("ratsol.toml", config),
                ("src/A.sol", "contract A {} contract B {}"),
                ("src/more/A.sol", "contract A {}"),
                ("spec/A.spec", ""),
                ("spec/B.spec", ""),
                ("spec/a/A.spec", ""),
                ("weak/A.spec", ""),
            ]);
            let found = notes(&dir);
            assert_eq!(found.0, *skipped, "{config}");
            assert_eq!(found.1, *moved, "{config}");
        }
    }

    /// The contracts of the project in `dir` that are not verified but have the name of one that is.
    fn namesakes(dir: &TempDir) -> Vec<String> {
        let project = read(dir).unwrap();
        let declared = project.declared().unwrap();
        let targets = project.targets(&declared).unwrap();
        let (found, unsearched) = project.namesakes(&declared, &targets);
        assert!(unsearched.is_empty());
        found
            .iter()
            .map(|n| {
                assert_eq!(n.contract, "A");
                format!("{}, not {}", n.verified.display(), n.other.display())
            })
            .collect()
    }

    #[test]
    fn finds_the_contracts_that_share_a_name() {
        let libs = "[profile.default]\nlibs = [\"src/core\"]\n";
        let entry = |source: &str| format!("[[contract]]\nname = \"A\"\nsource = \"{source}\"\n");
        let src = |dir: &str| format!("[project]\nsrc = \"{dir}\"\n");
        let both = entry("src/A.sol") + &entry("./src/core/A.sol");
        // foundry.toml, ratsol.toml, and what is found
        let cases: &[(&str, String, &[&str])] = &[
            // both are declared, which is an error for A
            ("", String::new(), &[]),
            (
                "",
                entry("src/A.sol"),
                &["src/A.sol, not d/A.sol", "src/A.sol, not src/core/A.sol"],
            ),
            (
                "",
                entry("src/x/../core/A.sol"),
                &[
                    "src/core/A.sol, not d/A.sol",
                    "src/core/A.sol, not src/A.sol",
                ],
            ),
            ("", both.clone(), &["src/A.sol, not d/A.sol"]),
            (
                libs,
                String::new(),
                &["src/A.sol, not d/A.sol", "src/A.sol, not src/core/A.sol"],
            ),
            (
                libs,
                entry("src/core/A.sol"),
                &[
                    "src/core/A.sol, not d/A.sol",
                    "src/core/A.sol, not src/A.sol",
                ],
            ),
            (libs, both, &["src/A.sol, not d/A.sol"]),
            // another contract is listed, so A is not verified at all
            (libs, "[[contract]]\nname = \"B\"\n".into(), &[]),
            // the one that is verified is outside src
            (
                "",
                entry("d/A.sol"),
                &["d/A.sol, not src/A.sol", "d/A.sol, not src/core/A.sol"],
            ),
            // src leaves the other ones out
            (
                "",
                src("d"),
                &["d/A.sol, not src/A.sol", "d/A.sol, not src/core/A.sol"],
            ),
            (
                "",
                src("src/core"),
                &[
                    "src/core/A.sol, not d/A.sol",
                    "src/core/A.sol, not src/A.sol",
                ],
            ),
            (
                "[profile.default]\nsrc = \"d\"\n",
                String::new(),
                &["d/A.sol, not src/A.sol", "d/A.sol, not src/core/A.sol"],
            ),
        ];
        for (foundry, config, found) in cases {
            let dir = dir(&[
                ("foundry.toml", foundry),
                ("ratsol.toml", config),
                ("src/A.sol", "contract A {} contract B {}"),
                ("src/core/A.sol", "contract A {} contract C {}"),
                ("src/core/C.sol", "contract C {} interface B {}"),
                ("d/A.sol", "contract A {}"),
                ("spec/A.spec", ""),
                ("spec/B.spec", ""),
            ]);
            assert_eq!(namesakes(&dir), *found, "{foundry}{config}");
        }
    }

    #[test]
    fn finds_another_source_directory_than_foundrys() {
        let other = |foundry: Option<&str>, src: &str, profile: Option<&str>| {
            let config = format!("[project]\nsrc = \"{src}\"\n");
            let mut files = vec![
                ("ratsol.toml", &*config),
                ("src/d/A.sol", ""),
                ("contracts/A.sol", ""),
            ];
            files.extend(foundry.map(|text| ("foundry.toml", text)));
            let dir = dir(&files);
            let project = Project::read(dir.path(), profile, None).unwrap();
            let text = |p: &Path| p.display().to_string();
            project.other_src().map(|(a, b)| (text(a), text(b)))
        };
        let found = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        for src in ["src", "./src/", "src/d/..", "src/../src"] {
            assert_eq!(other(None, src, None), None, "{src}");
            assert_eq!(other(Some(""), src, None), None, "{src}");
        }
        for src in ["src/d", ".", "contracts", "gone", ".."] {
            assert_eq!(other(None, src, None), found(src, "src"), "{src}");
            assert_eq!(other(Some(""), src, None), found(src, "src"), "{src}");
        }
        let foundry = "[profile.default]\nsrc = \"contracts\"\n[profile.ci]\nsrc = \"src\"\n\
                       [profile.gone]\nsrc = \"gone\"\n";
        let other = |src: &str, profile| other(Some(foundry), src, profile);
        assert_eq!(other("contracts", None), None);
        assert_eq!(other("src", None), found("src", "contracts"));
        assert_eq!(other("src", Some("ci")), None);
        assert_eq!(other("contracts", Some("ci")), found("contracts", "src"));
        // there is nothing in a directory that is not there
        assert_eq!(other("src", Some("gone")), None);
        // without `src`, Foundry takes `contracts`
        let other = |foundry: &str, config: &str| {
            let dir = dir(&[
                ("ratsol.toml", config),
                ("foundry.toml", foundry),
                ("contracts/d/A.sol", ""),
            ]);
            let project = read(&dir).unwrap();
            project.other_src().map(|(_, b)| b.display().to_string())
        };
        let decoy = "[project]\nsrc = \"contracts/d\"\n";
        assert_eq!(other("", decoy), Some("contracts".into()));
        assert_eq!(other("[profile.default]\nsrc = \"src\"\n", decoy), None);
        assert_eq!(other("", "[project]\nsrc = \"contracts\"\n"), None);
        // ratsol.toml sets no directory
        assert_eq!(other("", ""), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_source_behind_a_link_is_another_one() {
        // from src/x, the imports of src/a/A.sol lead elsewhere
        let config = "[[contract]]\nname = \"A\"\nsource = \"src/x/y/A.sol\"\n";
        let dir = dir(&[
            ("ratsol.toml", config),
            ("src/a/A.sol", "import \"../B.sol\"; contract A {}"),
            ("src/x/B.sol", ""),
        ]);
        std::os::unix::fs::symlink("../a", dir.path().join("src/x/y")).unwrap();
        assert_eq!(namesakes(&dir), ["src/x/y/A.sol, not src/a/A.sol"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_hide_a_specification() {
        use std::os::unix::fs::symlink;
        let listed = "[[contract]]\nname = \"A\"\n";
        let dir = dir(&[
            ("ratsol.toml", listed),
            ("src/A.sol", "contract A {} contract B {}"),
            ("audit/A.spec", ""),
            ("spec/notes.md", ""),
        ]);
        symlink("../audit/A.spec", dir.path().join("spec/A.spec")).unwrap();
        assert_eq!(notes(&dir), (vec![], vec![]));
        // the same file as the one that is listed
        let config = format!("{listed}spec = \"audit/A.spec\"\n");
        std::fs::write(dir.path().join(FILE), config).unwrap();
        assert_eq!(notes(&dir), (vec![], vec![]));
        // B is not verified, though the file its specification leads to is
        symlink("A.spec", dir.path().join("spec/B.spec")).unwrap();
        assert_eq!(notes(&dir), (vec!["spec/B.spec".into()], vec![]));
    }

    #[test]
    fn a_listed_contract_is_not_reported_as_unspecified() {
        let (targets, unspecified) = plan(&dir(&[
            (
                "ratsol.toml",
                "[[contract]]\nname = \"D\"\nspec = \"d.spec\"\n",
            ),
            ("src/D1.sol", "contract D {}"),
            ("src/D2.sol", "contract D {}"),
        ]));
        assert!(targets[0].source.is_err());
        assert_eq!(unspecified, Vec::<String>::new());
    }

    #[test]
    fn names_a_listed_source_from_the_root() {
        let dir = dir(&[("src/A.sol", "contract A {}")]);
        let sources = |source: &str| {
            let list = format!("[[contract]]\nname = \"A\"\nsource = \"{source}\"\n");
            std::fs::write(dir.path().join(FILE), list).unwrap();
            plan(&dir).0.remove(0).source
        };
        let absolute = dir.path().join("src/A.sol");
        for source in [
            "src/A.sol",
            "./src/../src/A.sol",
            absolute.to_str().unwrap(),
        ] {
            assert_eq!(sources(source), Ok("src/A.sol".into()), "{source}");
        }
        assert_eq!(
            sources("../A.sol"),
            Err("../A.sol is not in the project".into())
        );
    }

    #[test]
    fn a_project_without_specifications_has_no_targets() {
        let (targets, unspecified) =
            plan(&dir(&[("ratsol.toml", ""), ("src/A.sol", "contract A {}")]));
        assert_eq!(targets, []);
        assert_eq!(unspecified, ["A"]);
    }
}
