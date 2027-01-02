//! The solc releases that ratsol supports.
//!
//! `solc-versions.json` lists them, each with the EVM version it is used with and the SHA-256 of its
//! official binaries, from binaries.soliditylang.org. It is a copy of the file of that name in
//! ratsol-lean, whose core accepts the same releases.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

/// A supported release of solc.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Release {
    /// Such as `0.8.39`.
    pub version: String,
    /// The version as `solc --version` prints it, such as `0.8.39+commit.ce47f2c8`.
    pub long_version: String,
    /// The EVM version to compile for: cancun, which the semantics of the Lean core models, or
    /// shanghai for the releases that do not know cancun.
    pub evm_version: String,
    /// The SHA-256 of the official binary, by platform.
    sha256: BTreeMap<String, String>,
}

static RELEASES: LazyLock<Vec<Release>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../solc-versions.json")).expect("the list is valid")
});

/// The supported releases, oldest first.
pub fn all() -> &'static [Release] {
    &RELEASES
}

/// The latest supported release, which ratsol uses if nothing names another one.
pub fn latest() -> &'static Release {
    all().last().expect("the list is not empty")
}

/// The supported release with this version, such as `0.8.39`.
pub fn find(version: &str) -> Option<&'static Release> {
    all().iter().find(|r| r.version == version)
}

/// The supported versions, such as `0.8.20 to 0.8.39`.
pub fn range() -> String {
    format!("{} to {}", all()[0].version, latest().version)
}

/// The platform whose binaries run on an operating system and an architecture
/// (`std::env::consts::OS` and `ARCH`), as binaries.soliditylang.org names it.
fn platform(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        // universal binaries, except those before 0.8.24, which need Rosetta on Apple silicon
        ("macos", "x86_64" | "aarch64") => Some("macosx-amd64"),
        ("linux", "x86_64") => Some("linux-amd64"),
        _ => None,
    }
}

impl Release {
    /// The SHA-256 of the official binary for an operating system and an architecture.
    pub fn sha256(&self, os: &str, arch: &str) -> Option<&str> {
        self.sha256.get(platform(os, arch)?).map(String::as_str)
    }

    /// Where binaries.soliditylang.org has that binary.
    pub fn url(&self, os: &str, arch: &str) -> Option<String> {
        let platform = platform(os, arch)?;
        Some(format!(
            "https://binaries.soliditylang.org/{platform}/solc-{platform}-v{}",
            self.long_version
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_release_once_in_order() {
        let versions: Vec<_> = all().iter().map(|r| r.version.clone()).collect();
        let expected: Vec<_> = (20..=39).map(|patch| format!("0.8.{patch}")).collect();
        assert_eq!(versions, expected);
        assert_eq!(range(), "0.8.20 to 0.8.39");
        for r in all() {
            assert_eq!(find(&r.version), Some(r));
            assert!(
                r.long_version
                    .starts_with(&format!("{}+commit.", r.version))
            );
        }
        assert_eq!(find("0.8.19"), None);
        assert_eq!(find("0.9.0"), None);
    }

    #[test]
    fn compiles_for_cancun_from_the_release_that_knows_it() {
        for r in all() {
            let knows_cancun = r.version.as_str() >= "0.8.24";
            let expected = if knows_cancun { "cancun" } else { "shanghai" };
            assert_eq!(r.evm_version, expected, "{}", r.version);
        }
    }

    #[test]
    fn has_a_binary_for_every_platform() {
        let mut hashes = std::collections::HashSet::new();
        for r in all() {
            let mac = r.sha256("macos", "aarch64").unwrap();
            assert_eq!(r.sha256("macos", "x86_64"), Some(mac));
            let linux = r.sha256("linux", "x86_64").unwrap();
            for hash in [mac, linux] {
                let is_hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
                assert!(hash.len() == 64 && hash.chars().all(is_hex), "{hash}");
                assert!(hashes.insert(hash), "{hash} is there twice");
            }
            for (os, arch) in [("linux", "aarch64"), ("windows", "x86_64")] {
                assert_eq!(r.sha256(os, arch), None);
                assert_eq!(r.url(os, arch), None);
            }
        }
        let latest = latest();
        assert_eq!(
            latest.sha256("macos", "aarch64"),
            Some("6134d77c433e3b714b64b4101a6147cacff93d50137c0b66ab80825fb274ef51")
        );
        assert_eq!(
            latest.url("linux", "x86_64").as_deref(),
            Some(
                "https://binaries.soliditylang.org/linux-amd64/\
                 solc-linux-amd64-v0.8.39+commit.ce47f2c8"
            )
        );
    }
}
