//! `foundry.toml`: the settings a project shares with Foundry.
//!
//! The Yul that is proved must be the Yul the project's build produces, so the contract is compiled
//! with the settings `forge build` uses. A setting that ratsol cannot follow is an error that names
//! it, never ignored.

use std::path::{Path, PathBuf};
use std::process::Command;

use toml::{Table, Value};
use toml_edit::{DocumentMut, Item, TableLike};

use crate::releases::{self, Release};
use crate::solc::Settings;

/// The file's name.
pub const FILE: &str = "foundry.toml";

/// Settings that change the Yul solc produces, and that ratsol does not pass to it.
const NOT_FOLLOWED: [&str; 5] = [
    "extends",
    "optimizer_details",
    "revert_strings",
    "via_ssa_cfg",
    "compilation_restrictions",
];

/// The name of the profile to use, if the environment gives one.
pub fn chosen_profile() -> Option<String> {
    std::env::var("FOUNDRY_PROFILE")
        .ok()
        .filter(|name| !name.is_empty())
}

/// The directories that Foundry takes the libraries of the project in `root` from if the file does not
/// say: those of `lib` and `node_modules` that are there, or `lib` if neither is.
pub fn default_libs(root: &Path) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = vec!["lib".into(), "node_modules".into()];
    libs.retain(|lib| root.join(lib).exists());
    if libs.is_empty() {
        libs.push("lib".into());
    }
    libs
}

/// Why ratsol cannot follow a setting.
struct Refused {
    /// The error that `ratsol verify` gives.
    error: String,
    /// The warning before there is one.
    warning: String,
}

impl Refused {
    /// The file does what `found` says with a setting, and ratsol needs `needs` because of `reason`.
    fn pinned(found: &str, needs: &str, reason: &str) -> Refused {
        let why = format!("{FILE} {found}; ratsol verify needs {needs}");
        Refused {
            error: format!("{why}{reason}"),
            warning: format!("{why} and gives ERROR until it is changed"),
        }
    }
}

impl From<String> for Refused {
    fn from(error: String) -> Refused {
        Refused {
            warning: format!("{error}; ratsol verify gives ERROR until it is changed"),
            error,
        }
    }
}

/// The refusal of an EVM version, or of none, that is not the one of `release`.
fn wrong_evm_version(version: Option<&str>, release: &Release) -> Refused {
    Refused::pinned(
        &version.map_or("does not set evm_version".to_string(), |v| {
            format!("sets evm_version = \"{v}\"")
        }),
        &format!(
            "evm_version = \"{}\" with solc {}",
            release.evm_version, release.version
        ),
        "",
    )
}

/// Checks that a project with `settings` can be compiled with `release`: that its EVM version, if it
/// sets one, is the one of `release`.
pub fn check_release(settings: &Settings, release: &Release) -> Result<(), String> {
    match settings.evm_version.as_deref() {
        Some(version) if version != release.evm_version => {
            Err(wrong_evm_version(Some(version), release).error)
        }
        _ => Ok(()),
    }
}

/// A profile of a `foundry.toml`.
#[derive(Debug)]
pub struct Profile(Table);

impl Profile {
    /// The profile Foundry uses: `[profile.default]`, with what `[profile.<name>]` sets in place of
    /// the default's. As for Foundry, a name that has no profile is the default one, and a key may
    /// be written with hyphens.
    pub fn read(text: &str, name: Option<&str>) -> Result<Profile, String> {
        let file: Table = text.parse().map_err(|e| format!("{FILE}: {e}"))?;
        let mut merged = Table::new();
        for name in ["default", name.unwrap_or("default")] {
            let profile = file.get("profile").and_then(|profiles| profiles.get(name));
            for (key, value) in profile.and_then(Value::as_table).into_iter().flatten() {
                merged.insert(key.replace('-', "_"), value.clone());
            }
        }
        Ok(Profile(merged))
    }

    /// The value of `key`, if it is set, as `read` reads it; `what` says what it must be.
    fn get<'a, T>(
        &'a self,
        key: &str,
        what: &str,
        read: impl Fn(&'a Value) -> Option<T>,
    ) -> Result<Option<T>, String> {
        self.0
            .get(key)
            .map(|v| read(v).ok_or_else(|| format!("{FILE}: {key} is not {what}")))
            .transpose()
    }

    fn strings(&self, key: &str) -> Result<Option<Vec<String>>, String> {
        self.get(key, "a list of strings", |v| {
            v.as_array()?
                .iter()
                .map(|s| s.as_str().map(str::to_string))
                .collect()
        })
    }

    /// Where the contracts are, from the project's root.
    pub fn src(&self) -> Result<Option<PathBuf>, String> {
        Ok(self
            .get("src", "a string", Value::as_str)?
            .map(PathBuf::from))
    }

    /// The directories of the libraries of the project in `root`, from there.
    pub fn libs(&self, root: &Path) -> Result<Vec<PathBuf>, String> {
        let libs = self.strings("libs")?;
        Ok(libs.map_or_else(
            || default_libs(root),
            |libs| libs.into_iter().map(PathBuf::from).collect(),
        ))
    }

    /// The solc release that is set, if one is. It must be one that ratsol supports.
    fn solc(&self) -> Result<Option<&'static Release>, Refused> {
        // Foundry takes `solc` over `solc_version`
        for key in ["solc", "solc_version"] {
            if let Some(version) = self.get(key, "a string", Value::as_str)? {
                let exact = version.strip_prefix('=').unwrap_or(version);
                return match releases::find(exact) {
                    Some(release) => Ok(Some(release)),
                    None => Err(Refused::pinned(
                        &format!("sets {key} = \"{version}\""),
                        &format!("one version from {}", releases::range()),
                        "",
                    )),
                };
            }
        }
        Ok(None)
    }

    /// The solc release that is set, if one is, or why ratsol does not support it.
    pub fn release(&self) -> Result<Option<&'static Release>, String> {
        self.solc().map_err(|refused| refused.error)
    }

    fn check_via_ir(&self) -> Result<(), Refused> {
        let found = match self.get("via_ir", "a boolean", Value::as_bool)? {
            Some(true) => return Ok(()),
            Some(false) => "sets via_ir = false",
            None => "does not set via_ir",
        };
        Err(Refused::pinned(
            found,
            "via_ir = true",
            ", since it proves properties of the Yul solc produces",
        ))
    }

    /// The EVM version that is set, in lowercase.
    fn evm_version(&self) -> Result<Option<String>, String> {
        let version = self.get("evm_version", "a string", Value::as_str)?;
        Ok(version.map(str::to_lowercase))
    }

    /// Checks that the EVM version is set to the one of `release`.
    fn check_evm_version(&self, release: &Release) -> Result<(), Refused> {
        match self.evm_version()? {
            Some(version) if version == release.evm_version => Ok(()),
            version => Err(wrong_evm_version(version.as_deref(), release)),
        }
    }

    /// Checks the settings ratsol needs, which `forge build` must use too, and returns the solc release
    /// that is set. If none is, a binary given to ratsol decides, so the EVM version may be the one of
    /// any release here, and `check_release` compares them.
    fn check_needed(&self) -> Result<Option<&'static Release>, Refused> {
        let solc = self.solc()?;
        self.check_via_ir()?;
        let is_known = |v: &String| releases::all().iter().any(|r| r.evm_version == *v);
        if solc.is_some() || !self.evm_version()?.as_ref().is_some_and(is_known) {
            self.check_evm_version(solc.unwrap_or_else(releases::latest))?;
        }
        Ok(solc)
    }

    /// A warning for each setting that makes every result of `ratsol verify` an ERROR.
    pub fn warnings(&self) -> Vec<String> {
        // what the other file sets is not known
        let inherits = self.0.contains_key("extends");
        [
            self.check_followed().map_err(Refused::from),
            self.solc().map(|_| ()),
            self.check_via_ir(),
            // what it must be is not known for a release that ratsol does not support
            self.solc().map_or(Ok(()), |solc| {
                self.check_evm_version(solc.unwrap_or_else(releases::latest))
            }),
            self.optimizer().map(|_| ()).map_err(Refused::from),
        ]
        .into_iter()
        .take(if inherits { 1 } else { usize::MAX })
        .filter_map(|check| Some(check.err()?.warning))
        .collect()
    }

    /// Fails if a setting in `NOT_FOLLOWED` is set to something other than what it is without it.
    fn check_followed(&self) -> Result<(), String> {
        let has_effect = |value: &Value| match value {
            Value::Boolean(on) => *on,
            Value::Array(a) => !a.is_empty(),
            Value::Table(t) => !t.is_empty(),
            Value::String(s) => s != "default",
            _ => true,
        };
        match NOT_FOLLOWED
            .iter()
            .find(|key| self.0.get(**key).is_some_and(has_effect))
        {
            None => Ok(()),
            Some(key) => Err(format!(
                "{FILE} sets {key}, which ratsol verify does not support"
            )),
        }
    }

    /// The optimizer and its runs. Foundry turns it on if only the runs are set, unless they are 0,
    /// and leaves it off if neither is.
    fn optimizer(&self) -> Result<(bool, u64), String> {
        let on = self.get("optimizer", "a boolean", Value::as_bool)?;
        let runs = self.get("optimizer_runs", "a number of runs", |v| {
            u64::try_from(v.as_integer()?).ok()
        })?;
        Ok((
            on.unwrap_or(runs.is_some_and(|n| n > 0)),
            runs.unwrap_or(200),
        ))
    }

    /// The settings to compile the project in `root` with, or the one ratsol cannot follow.
    pub fn settings(&self, root: &Path, remappings: Vec<String>) -> Result<Settings, String> {
        self.check_followed()?;
        let solc = self.check_needed().map_err(|refused| refused.error)?;
        let (optimizer, optimizer_runs) = self.optimizer()?;
        let mut allowed = Vec::new();
        for lib in self.libs(root)? {
            let lib = root.join(lib);
            allowed.extend(links_in(&lib));
            // solc compares paths with their links resolved
            allowed.push(std::fs::canonicalize(&lib).unwrap_or(lib));
        }
        Ok(Settings {
            solc,
            evm_version: self.evm_version()?,
            optimizer,
            optimizer_runs,
            remappings,
            allowed,
        })
    }

    /// The remappings the project writes itself: those of `remappings.txt`, given as `file`, then
    /// those of the profile. As for Foundry, the first one for a prefix counts.
    pub fn written_remappings(&self, file: &str) -> Result<Vec<String>, String> {
        let mut all: Vec<String> = Vec::new();
        let prefix = |r: &str| {
            r.split('=')
                .next()
                .map(|p| p.trim_end_matches('/').to_string())
        };
        let lines = file.lines().map(str::trim).filter(|l| l.contains('='));
        for r in lines
            .map(str::to_string)
            .chain(self.strings("remappings")?.unwrap_or_default())
        {
            if all.iter().all(|a| prefix(a) != prefix(&r)) {
                all.push(r);
            }
        }
        Ok(all)
    }
}

/// The `foundry.toml` `text` with the settings ratsol needs added to `[profile.default]`, and what was
/// added, as `key = value`. A setting that is there is left as it is, whatever its value, and so are
/// the comments and the order.
pub fn completed(text: &str) -> Result<(String, Vec<String>), String> {
    let profile = Profile::read(text, None)?;
    let is_set = |key: &str| profile.0.contains_key(key);
    if is_set("extends") {
        // what is missing here may be set in the other file, and must not be changed
        return Ok((text.to_string(), Vec::new()));
    }
    let mut missing: Vec<(&str, toml_edit::Value)> = Vec::new();
    if !is_set("solc") && !is_set("solc_version") {
        missing.push(("solc_version", releases::latest().version.as_str().into()));
    }
    if !is_set("via_ir") {
        missing.push(("via_ir", true.into()));
    }
    if !is_set("evm_version") {
        let release = profile
            .release()
            .ok()
            .flatten()
            .unwrap_or_else(releases::latest);
        missing.push(("evm_version", release.evm_version.as_str().into()));
    }
    // one of the two alone already says what the optimizer does
    if !is_set("optimizer") && !is_set("optimizer_runs") {
        missing.push(("optimizer", true.into()));
        missing.push(("optimizer_runs", 200.into()));
    }
    if missing.is_empty() {
        return Ok((text.to_string(), Vec::new()));
    }
    let mut file: DocumentMut = text.parse().map_err(|e| format!("{FILE}: {e}"))?;
    let mut table: &mut dyn TableLike = file.as_table_mut();
    for name in ["profile", "default"] {
        let mut new = toml_edit::Table::new();
        // without a header of its own, unless it gets keys
        new.set_implicit(true);
        table = table
            .entry(name)
            .or_insert(Item::Table(new))
            .as_table_like_mut()
            .ok_or_else(|| format!("{FILE}: {name} is not a table"))?;
    }
    let mut added = Vec::new();
    for (key, value) in missing {
        added.push(format!("{key} = {value}"));
        table.insert(key, Item::Value(value));
    }
    let mut new = file.to_string();
    // the lines are written with `\n`, whatever they ended with
    if text.contains("\r\n") {
        new = new.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    Ok((new, added))
}

/// Where the links in the library directory `dir` lead, those in a scope of npm's (`@name`)
/// included.
fn links_in(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_symlink() {
            found.extend(std::fs::canonicalize(&path));
        } else if entry.file_name().to_string_lossy().starts_with('@') {
            found.extend(links_in(&path));
        }
    }
    found.sort();
    found
}

/// The remappings `forge build` uses in `root`, those it infers from the libraries included.
pub fn forge_remappings(forge: &Path, root: &Path) -> Result<Vec<String>, String> {
    let out = Command::new(forge)
        .arg("remappings")
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", forge.display()))?;
    if !out.status.success() {
        return Err(format!(
            "forge remappings failed ({}):\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| l.contains('='))
        .map(str::to_string)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINNED: &str = "[profile.default]\nvia_ir = true\nevm_version = \"cancun\"\n";

    fn settings(text: &str) -> Result<Settings, String> {
        Profile::read(text, None)?.settings(Path::new("/p"), vec![])
    }

    #[test]
    fn merges_the_chosen_profile() {
        let text = "[profile.default]\nsrc = \"a\"\noptimizer_runs = 1\n\
                    [profile.ci]\noptimizer-runs = 2\n";
        let read = |name| {
            let p = Profile::read(text, name).unwrap();
            (p.src().unwrap(), p.optimizer().unwrap())
        };
        assert_eq!(read(None), (Some("a".into()), (true, 1)));
        assert_eq!(read(Some("ci")), (Some("a".into()), (true, 2)));
        assert_eq!(read(Some("other")), read(None));
    }

    #[test]
    fn follows_foundry_on_the_optimizer() {
        let optimizer = |lines: &str| {
            let s = settings(&format!("{PINNED}{lines}")).unwrap();
            (s.optimizer, s.optimizer_runs)
        };
        assert_eq!(optimizer(""), (false, 200));
        assert_eq!(optimizer("optimizer = true"), (true, 200));
        assert_eq!(optimizer("optimizer_runs = 5"), (true, 5));
        assert_eq!(optimizer("optimizer_runs = 0"), (false, 0));
        assert_eq!(
            optimizer("optimizer = false\noptimizer_runs = 5"),
            (false, 5)
        );
    }

    #[test]
    fn names_the_setting_it_rejects() {
        for (text, says) in [
            ("", "does not set via_ir"),
            ("via_ir = false", "sets via_ir = false"),
            ("via_ir = \"yes\"", "via_ir is not a boolean"),
            ("via_ir = true", "does not set evm_version"),
            (
                "via_ir = true\nevm_version = \"osaka\"",
                "sets evm_version = \"osaka\"",
            ),
            (
                "solc_version = \"0.8.19\"",
                "sets solc_version = \"0.8.19\"; ratsol verify needs one version from 0.8.20 to 0.8.39",
            ),
            ("solc = \"0.9.0\"", "sets solc = \"0.9.0\""),
            ("solc = \"^0.8.20\"", "sets solc = \"^0.8.20\""),
            ("solc = \"/bin/solc\"", "sets solc = \"/bin/solc\""),
            (
                "via_ir = true\nsolc = \"0.8.20\"\nevm_version = \"cancun\"",
                "sets evm_version = \"cancun\"; ratsol verify needs evm_version = \"shanghai\" with \
                 solc 0.8.20",
            ),
            (
                "via_ir = true\nsolc = \"0.8.24\"\nevm_version = \"shanghai\"",
                "sets evm_version = \"shanghai\"; ratsol verify needs evm_version = \"cancun\" with \
                 solc 0.8.24",
            ),
            (
                "via_ir = true\nsolc = \"0.8.23\"",
                "does not set evm_version; ratsol verify needs evm_version = \"shanghai\"",
            ),
            (
                "optimizer_details = { yul = false }",
                "sets optimizer_details",
            ),
            ("revert_strings = \"strip\"", "sets revert_strings"),
            ("extends = \"base.toml\"", "sets extends"),
        ] {
            let err = settings(&format!("[profile.default]\n{text}")).unwrap_err();
            assert!(err.contains(says), "{text}: {err}");
        }
        assert!(
            Profile::read("[profile", None)
                .unwrap_err()
                .starts_with("foundry.toml: ")
        );
    }

    #[test]
    fn warns_of_every_setting_it_rejects() {
        let warnings = |text: &str| {
            let text = format!("[profile.default]\n{text}");
            Profile::read(&text, None).unwrap().warnings()
        };
        assert_eq!(
            warnings("via_ir = false\nevm_version = \"osaka\"\nsolc = \"0.8.26\"\noptimizer = 1"),
            [
                "foundry.toml sets via_ir = false; ratsol verify needs via_ir = true and gives \
                 ERROR until it is changed",
                "foundry.toml sets evm_version = \"osaka\"; ratsol verify needs evm_version = \
                 \"cancun\" with solc 0.8.26 and gives ERROR until it is changed",
                "foundry.toml: optimizer is not a boolean; ratsol verify gives ERROR until it is \
                 changed",
            ]
        );
        // the EVM version goes with the release, which is not known here
        assert_eq!(
            warnings("via_ir = true\nevm_version = \"osaka\"\nsolc = \"0.8.19\""),
            [
                "foundry.toml sets solc = \"0.8.19\"; ratsol verify needs one version from 0.8.20 \
                 to 0.8.39 and gives ERROR until it is changed"
            ]
        );
        assert_eq!(
            warnings("extends = \"a.toml\""),
            [
                "foundry.toml sets extends, which ratsol verify does not support; ratsol verify \
              gives ERROR until it is changed"
            ]
        );
    }

    #[test]
    fn accepts_what_changes_nothing() {
        for line in [
            "solc_version = \"0.8.39\"",
            "solc = \"=0.8.39\"",
            // Foundry takes `solc`
            "solc = \"0.8.39\"\nsolc_version = \"0.8.26\"",
            "revert_strings = \"default\"",
            "compilation_restrictions = []",
        ] {
            assert!(settings(&format!("{PINNED}{line}")).is_ok(), "{line}");
        }
    }

    #[test]
    fn follows_the_release_the_project_sets() {
        for release in releases::all() {
            let (version, evm) = (&release.version, &release.evm_version);
            let text = format!(
                "[profile.default]\nvia_ir = true\nsolc_version = \"{version}\"\n\
                 evm_version = \"{evm}\"\n"
            );
            let settings = settings(&text).unwrap();
            assert_eq!(settings.solc, Some(release));
            assert_eq!(check_release(&settings, release), Ok(()));
        }
    }

    #[test]
    fn compares_the_evm_version_with_the_release_that_is_used() {
        let old = releases::find("0.8.20").unwrap();
        for (evm, fits, other) in [
            ("cancun", releases::latest(), old),
            ("Shanghai", old, releases::latest()),
        ] {
            let text = format!("[profile.default]\nvia_ir = true\nevm_version = \"{evm}\"\n");
            let settings = settings(&text).unwrap();
            assert_eq!(settings.solc, None);
            assert_eq!(check_release(&settings, fits), Ok(()));
            let err = check_release(&settings, other).unwrap_err();
            let needs = format!("evm_version = \"{}\" with solc", other.evm_version);
            assert!(err.contains(&needs), "{err}");
        }
        // without a project, the release decides
        assert_eq!(check_release(&Settings::default(), old), Ok(()));
    }

    #[test]
    fn allows_the_libraries() {
        assert_eq!(settings(PINNED).unwrap().allowed, [Path::new("/p/lib")]);
        let s = settings(&format!("{PINNED}libs = [\"a\", \"../b\"]")).unwrap();
        assert_eq!(s.allowed, [Path::new("/p/a"), Path::new("/p/../b")]);
    }

    #[cfg(unix)]
    #[test]
    fn allows_the_libraries_that_are_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for d in ["a", "b", "p/lib/@scope", "p/lib/plain"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let link = |to: &str, at: &str| {
            std::os::unix::fs::symlink(root.join(to), root.join(at)).unwrap();
        };
        link("a", "p/lib/a");
        link("b", "p/lib/@scope/b");
        link("none", "p/lib/broken");
        let profile = Profile::read(PINNED, None).unwrap();
        let mut allowed = profile.settings(&root.join("p"), vec![]).unwrap().allowed;
        allowed.sort();
        assert_eq!(allowed, ["a", "b", "p/lib"].map(|d| root.join(d)));
    }

    #[test]
    fn prefers_remappings_txt() {
        let p = Profile::read(
            "[profile.default]\nremappings = [\"a/=u/\", \"b/=v/\"]",
            None,
        );
        assert_eq!(
            p.unwrap().written_remappings("a/=t/\n\n  c=w \n").unwrap(),
            ["a/=t/", "c=w", "b/=v/"]
        );
    }

    const ADDED: &str = "solc_version = \"0.8.39\"\nvia_ir = true\nevm_version = \"cancun\"\n\
                         optimizer = true\noptimizer_runs = 200\n";

    #[test]
    fn adds_the_settings_after_the_ones_that_are_there() {
        // what `forge init` writes
        let before = "[profile.default]\nsrc = \"src\"\nout = \"out\"\nlibs = [\"lib\"]\n";
        let after =
            "\n# See more config options https://example.org\n\n[fmt]\nline_length = 9 # short\n";
        let (text, added) = completed(&format!("{before}{after}")).unwrap();
        assert_eq!(text, format!("{before}{ADDED}{after}"));
        assert_eq!(added.join("\n") + "\n", ADDED);
        assert_eq!(completed(&text), Ok((text, vec![])));
    }

    #[test]
    fn keeps_the_line_endings() {
        let before = "[profile.default]\r\nsrc = \"a\"\r\n\r\n[fmt]\r\nx = 1\r\n";
        let (text, _) = completed(before).unwrap();
        let added = ADDED.replace('\n', "\r\n");
        assert_eq!(
            text,
            before.replace("\"a\"\r\n", &format!("\"a\"\r\n{added}"))
        );
    }

    #[test]
    fn adds_nothing_to_settings_from_another_file() {
        let text = "[profile.default]\nextends = \"base.toml\"\n";
        assert_eq!(completed(text), Ok((text.into(), vec![])));
    }

    #[test]
    fn adds_only_what_is_missing() {
        for (lines, adds) in [
            (
                "solc = \"0.8.26\"\nvia-ir = false\noptimizer = false",
                vec!["evm_version"],
            ),
            (
                "solc = \"0.8.20\"\nvia-ir = true\noptimizer = false",
                vec!["evm_version"],
            ),
            (
                "evm_version = \"osaka\"\noptimizer-runs = 7",
                vec!["solc_version", "via_ir"],
            ),
        ] {
            let before = format!("[profile.default]\n{lines}\n");
            let (text, added) = completed(&before).unwrap();
            assert!(text.starts_with(&before), "{text}");
            let keys: Vec<_> = added.iter().filter_map(|a| a.split(' ').next()).collect();
            assert_eq!(keys, adds);
        }
    }

    #[test]
    fn adds_the_evm_version_of_the_release_that_is_set() {
        for release in releases::all() {
            let before = format!("[profile.default]\nsolc = \"{}\"\n", release.version);
            let (text, _) = completed(&before).unwrap();
            let warnings = Profile::read(&text, None).unwrap().warnings();
            assert_eq!(warnings, [""; 0], "{text}");
        }
    }

    #[test]
    fn adds_to_a_profile_written_in_any_way() {
        for before in [
            "",
            "# nothing here",
            "[fmt]\nline_length = 9",
            "[profile.ci]\nvia_ir = false\n",
            "[profile.default.fuzz]\nruns = 5\n[profile.ci]\nvia_ir = false\n",
            "[profile]\ndefault = { src = \"a\" }\n",
            "profile.default.src = \"a\"\n[fmt]\nline_length = 9\n",
        ] {
            let (text, added) = completed(before).unwrap();
            assert_eq!(added.len(), 5, "{before}");
            // nothing but the new keys differs
            let mut file: Table = text.parse().unwrap();
            let warnings = Profile::read(&text, None).unwrap().warnings();
            assert_eq!(warnings, [""; 0], "{text}");
            let old: Table = before.parse().unwrap();
            for (key, value) in &old {
                if key != "profile" {
                    assert_eq!(file.remove(key).as_ref(), Some(value), "{text}");
                }
            }
            for (name, profile) in old
                .get("profile")
                .and_then(Value::as_table)
                .into_iter()
                .flatten()
            {
                for (key, value) in profile.as_table().unwrap() {
                    assert_eq!(&file["profile"][name][key], value, "{text}");
                }
            }
        }
        for broken in ["[profile", "profile = 1", "profile.default = 1"] {
            assert!(completed(broken).unwrap_err().starts_with("foundry.toml: "));
        }
    }
}
