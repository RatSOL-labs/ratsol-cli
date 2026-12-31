//! Finding the contracts a project declares.
//!
//! This only finds the file to compile: solc and the Lean core decide what the file holds, and a
//! contract that is not in it is an error there.

use std::path::{Component, Path, PathBuf};

/// A contract that a source file declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    /// The file, from the project's root.
    pub source: PathBuf,
    pub is_abstract: bool,
}

/// The end of the string or comment that starts at `i` in `text`, or `None` if none does.
pub fn skip(text: &[u8], i: usize) -> Option<usize> {
    let rest = &text[i..];
    let find = |end: &[u8], from: usize| {
        rest[from..]
            .windows(end.len())
            .position(|w| w == end)
            .map_or(text.len(), |n| i + from + n + end.len())
    };
    match rest {
        [b'/', b'/', ..] => Some(find(b"\n", 2)),
        [b'/', b'*', ..] => Some(find(b"*/", 2)),
        [quote @ (b'"' | b'\''), ..] => {
            let mut j = 1;
            while j < rest.len() && rest[j] != *quote {
                j += if rest[j] == b'\\' { 2 } else { 1 };
            }
            Some((i + j + 1).min(text.len()))
        }
        _ => None,
    }
}

/// The contracts in the source `text`, each with whether it is abstract. Interfaces and libraries
/// are not contracts.
fn contracts_in(text: &str) -> Vec<(String, bool)> {
    let text = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let mut found = Vec::new();
    // the last two words outside every brace
    let (mut before, mut last) = ("", "");
    let (mut i, mut depth) = (0, 0usize);
    while i < text.len() {
        if let Some(end) = skip(text, i) {
            i = end;
            continue;
        }
        let start = i;
        while i < text.len() && is_word(text[i]) {
            i += 1;
        }
        if i > start {
            if depth == 0 {
                let word = std::str::from_utf8(&text[start..i]).expect("ASCII");
                if last == "contract" {
                    found.push((word.to_string(), before == "abstract"));
                }
                (before, last) = (last, word);
            }
            continue;
        }
        match text[i] {
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    found
}

/// `path` without its `.` components.
pub fn plain(path: &Path) -> PathBuf {
    path.components()
        .filter(|c| *c != Component::CurDir)
        .collect()
}

/// Whether a file is a Solidity source that is neither a test nor a script of Foundry's.
fn is_source(name: &str) -> bool {
    name.ends_with(".sol") && !name.ends_with(".t.sol") && !name.ends_with(".s.sol")
}

/// Adds the source files in `dir` and the directories in it, from `root`, to `files`. Hidden
/// directories, links to directories and the directories in `libs` are left out.
fn files_in(
    root: &Path,
    dir: &Path,
    libs: &[PathBuf],
    files: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = dir.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if !name.starts_with('.') && !libs.contains(&path) {
                files_in(root, &path, libs, files)?;
            }
        } else if is_source(&name) {
            files.push(path);
        }
    }
    Ok(())
}

/// The contracts declared in the directory `src` of the project in `root`, by name. The libraries,
/// in `libs`, are left out if they are inside it. A directory that is not there declares none.
pub fn declared(root: &Path, src: &Path, libs: &[PathBuf]) -> Result<Vec<Declared>, String> {
    let mut files = Vec::new();
    let libs: Vec<_> = libs.iter().map(|l| plain(l)).collect();
    if root.join(src).exists() {
        files_in(root, &plain(src), &libs, &mut files)
            .map_err(|e| format!("cannot look for contracts in {}: {e}", src.display()))?;
    }
    let mut all = Vec::new();
    for source in files {
        let text = std::fs::read(root.join(&source))
            .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
        for (name, is_abstract) in contracts_in(&String::from_utf8_lossy(&text)) {
            all.push(Declared {
                name,
                source: source.clone(),
                is_abstract,
            });
        }
    }
    all.sort_by(|a, b| (&a.name, &a.source).cmp(&(&b.name, &b.source)));
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<(String, bool)> {
        contracts_in(text)
    }

    #[test]
    fn finds_the_declarations() {
        let text = r#"
            // contract Comment {}
            /* contract Block {} */
            import {contractLike} from "contract Quoted {";
            string constant S = 'it\'s contract Escaped {';
            interface I { }
            library L { }
            abstract contract Base { }
            contract C is Base { string s = "}"; /* } */ function contract_() external { } }
            contract /* a name */ D$1{}
        "#;
        assert_eq!(
            names(text),
            [
                ("Base".into(), true),
                ("C".into(), false),
                ("D$1".into(), false)
            ]
        );
    }

    #[test]
    fn reads_text_that_does_not_end() {
        for text in [
            "/* contract C {}",
            "\"contract C {}",
            "\"\\",
            "contract",
            "// é",
            "/",
            "}}",
        ] {
            assert_eq!(names(text), [], "{text}");
        }
    }

    #[test]
    fn looks_in_every_directory_but_the_libraries() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("src/B.sol", "contract B {} contract A {}");
        write("src/a/A.sol", "contract A {}");
        write("src/A.t.sol", "contract ATest {}");
        write("src/A.s.sol", "contract AScript {}");
        write("src/.git/G.sol", "contract G {}");
        write("lib/L.sol", "contract L {}");
        let declared = |src: &str| {
            declared(dir.path(), Path::new(src), &["./lib".into()]).map(|all| {
                all.iter()
                    .map(|d| format!("{} {}", d.name, d.source.display()))
                    .collect::<Vec<_>>()
            })
        };
        let all = ["A src/B.sol", "A src/a/A.sol", "B src/B.sol"];
        assert_eq!(declared("src").unwrap(), all);
        assert_eq!(declared("./src/").unwrap(), all);
        assert_eq!(declared(".").unwrap(), all);
        assert_eq!(declared("none").unwrap(), Vec::<String>::new());
        let err = declared("src/B.sol").unwrap_err();
        assert!(err.starts_with("cannot look for contracts in "), "{err}");
    }
}
