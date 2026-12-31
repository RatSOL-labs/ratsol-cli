//! Finding the contracts a project declares.
//!
//! This only finds the file to compile: solc and the Lean core decide what the file holds, and a
//! contract that is not in it is an error there.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// A contract that a source file declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    /// The file, from the project's root.
    pub source: PathBuf,
    pub is_abstract: bool,
}

/// Whether `text` starts with a character that ends a `//` comment for solc. Those that are neither
/// a line feed nor a carriage return are errors after the comment, but they do end it.
fn ends_line(text: &[u8]) -> bool {
    matches!(
        text,
        [b'\n'..=b'\r', ..] | [0xC2, 0x85, ..] | [0xE2, 0x80, 0xA8 | 0xA9, ..]
    )
}

/// The end of the string or comment that starts at `i` in `text`, or `None` if none does. A `//`
/// comment ends before the first place where `ends_line` holds of the rest of the text.
pub fn skip(text: &[u8], i: usize, ends_line: fn(&[u8]) -> bool) -> Option<usize> {
    let rest = &text[i..];
    match rest {
        [b'/', b'/', ..] => Some(
            (i + 2..text.len())
                .find(|j| ends_line(&text[*j..]))
                .unwrap_or(text.len()),
        ),
        [b'/', b'*', body @ ..] => Some(
            body.windows(2)
                .position(|w| w == b"*/")
                .map_or(text.len(), |n| i + 2 + n + 2),
        ),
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
        if let Some(end) = skip(text, i, ends_line) {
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

/// Whether the directory `dir`, from the root, is where Git or the usual package managers keep their
/// files. These names are fixed: what `foundry.toml` calls a library could be anything.
pub fn is_foreign(dir: &Path) -> bool {
    dir == Path::new("lib") || dir.ends_with("node_modules") || dir.ends_with(".git")
}

/// Whether a file is a Solidity source that is neither a test nor a script of Foundry's.
fn is_source(name: &str) -> bool {
    name.ends_with(".sol") && !name.ends_with(".t.sol") && !name.ends_with(".s.sol")
}

/// Whether the file `path` is named as a Solidity source, in any case: solc imports any file.
fn has_solidity_name(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sol"))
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

/// The contracts that [`declared`] leaves out.
#[derive(Debug, Default, PartialEq)]
pub struct LeftOut {
    /// The contracts, by name.
    pub contracts: Vec<Declared>,
    /// The directories and files that were not searched, from the project's root: they are outside
    /// the project, or cannot be read.
    pub unsearched: Vec<PathBuf>,
}

/// The contracts of the project in `root` that are named in `names` and that [`declared`] leaves out.
/// `known` are the ones it finds.
///
/// In the directories `srcs`, of which the first is the one that [`declared`] looks in, those are
/// the contracts in hidden directories, libraries, tests and scripts, and behind links to
/// directories. In the rest of the project, the directories of Git and of package managers are left
/// out. A link that leads out of the project and of the first of `srcs` is not followed.
pub fn left_out(root: &Path, srcs: &[&Path], names: &HashSet<&str>, known: &[Declared]) -> LeftOut {
    let mut found = LeftOut::default();
    let real = |dir: &Path| std::fs::canonicalize(root.join(dir)).ok();
    let inside: Vec<_> = [Some(Path::new("")), srcs.first().copied()]
        .into_iter()
        .filter_map(|dir| real(dir?))
        .collect();
    let known: HashSet<_> = known.iter().map(|d| (&*d.name, &*d.source)).collect();
    let mut searched = HashSet::new();
    for src in srcs {
        let src = plain(src);
        if let Some(start) = real(&src) {
            search(
                (src, start),
                true,
                &inside,
                names,
                &mut searched,
                &mut found,
            );
        }
    }
    if let Some(start) = real(Path::new("")) {
        let start = (PathBuf::new(), start);
        // what cannot be searched here is not named: no setting says that contracts are there
        let mut rest = LeftOut::default();
        search(start, false, &inside, names, &mut searched, &mut rest);
        found.contracts.append(&mut rest.contracts);
    }
    found
        .contracts
        .retain(|d| !known.contains(&(&*d.name, &*d.source)));
    found
        .contracts
        .sort_by(|a, b| (&a.name, &a.source).cmp(&(&b.name, &b.source)));
    found.unsearched.sort();
    found.unsearched.dedup();
    found
}

/// Adds the contracts named in `names` in the directory `start` and those in it to `found`, unless
/// they are in one of `searched`, to which the directories are added. A directory is given as named
/// from the root, and where it really is. The directories of Git and of package managers are left
/// out unless `foreign`, and so are those that are not in one of `inside`.
fn search(
    start: (PathBuf, PathBuf),
    foreign: bool,
    inside: &[PathBuf],
    names: &HashSet<&str>,
    searched: &mut HashSet<PathBuf>,
    found: &mut LeftOut,
) {
    // links come last, so that a file is named by its own path if it has one
    let (mut dirs, mut links) = (vec![start], Vec::new());
    while let Some((dir, real)) = dirs.pop().or_else(|| links.pop()) {
        if searched.contains(&real) || !foreign && is_foreign(&dir) {
            continue;
        }
        let entries = std::fs::read_dir(&real).and_then(Iterator::collect::<Result<Vec<_>, _>>);
        let Some(entries) = entries
            .ok()
            .filter(|_| inside.iter().any(|d| real.starts_with(d)))
        else {
            found.unsearched.push(dir);
            continue;
        };
        for entry in entries {
            let (path, at) = (dir.join(entry.file_name()), entry.path());
            let Ok(mut kind) = entry.file_type() else {
                found.unsearched.push(path);
                continue;
            };
            let is_link = kind.is_symlink();
            if is_link {
                // what a broken link leads to is not there to be compiled either
                let Ok(target) = at.metadata() else {
                    continue;
                };
                kind = target.file_type();
            }
            if kind.is_dir() && is_link {
                match std::fs::canonicalize(&at) {
                    Ok(real) => links.push((path, real)),
                    Err(_) => found.unsearched.push(path),
                }
            } else if kind.is_dir() {
                dirs.push((path, at));
            } else if kind.is_file() && has_solidity_name(&path) {
                let Ok(text) = std::fs::read(&at) else {
                    found.unsearched.push(path);
                    continue;
                };
                for (name, is_abstract) in contracts_in(&String::from_utf8_lossy(&text)) {
                    if names.contains(&*name) {
                        found.contracts.push(Declared {
                            name,
                            source: path.clone(),
                            is_abstract,
                        });
                    }
                }
            }
        }
        searched.insert(real);
    }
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
    fn a_comment_ends_where_solc_ends_it() {
        for end in [
            "\n", "\r", "\r\n", "\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}",
        ] {
            for start in ["//", "// it's {", "///"] {
                let text = format!("{start}{end}contract C {{}}");
                assert_eq!(names(&text), [("C".into(), false)], "{text:?}");
            }
        }
        for other in ["\0", "\u{a0}", "\u{2027}", "\u{202a}", "\\n"] {
            let text = format!("// {other} contract C {{}}");
            assert_eq!(names(&text), [], "{text:?}");
        }
        // nothing but `*/` ends the other kind
        assert_eq!(names("/*/ \r\n contract C {}"), []);
    }

    /// The contracts named `C` that are left out of the project in `root`, and what was not searched.
    fn left_out_of(root: &Path, src: &str, libs: &[&str]) -> (Vec<String>, Vec<String>) {
        let libs: Vec<_> = libs.iter().map(PathBuf::from).collect();
        let known = declared(root, Path::new(src), &libs).unwrap();
        let found = left_out(root, &[Path::new(src)], &HashSet::from(["C"]), &known);
        let text = |p: &PathBuf| p.display().to_string();
        (
            found.contracts.iter().map(|d| text(&d.source)).collect(),
            found.unsearched.iter().map(text).collect(),
        )
    }

    fn write(root: &Path, files: &[&str]) {
        for path in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "contract C {} contract Other {}").unwrap();
        }
    }

    #[test]
    fn finds_what_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            &[
                "src/C.sol",
                "src/.old/a/C.sol",
                "src/C.SOL.txt",
                "src/C.s.sol",
                "src/C.t.sol",
                "src/core/C.sol",
                "src/core/D.SOL",
                "lib/dep/C.sol",
                "node_modules/dep/C.sol",
                "test/C.t.sol",
                "test/lib/C.sol",
            ],
        );
        let all = [
            "src/.old/a/C.sol",
            "src/C.s.sol",
            "src/C.t.sol",
            "src/core/C.sol",
            "src/core/D.SOL",
            "test/C.t.sol",
            "test/lib/C.sol",
        ];
        for src in ["src", "./src/"] {
            let (found, unsearched) = left_out_of(root, src, &["src/core", "lib"]);
            assert_eq!(found, all);
            assert!(unsearched.is_empty());
        }
        // node_modules is not in `libs` here, so `declared` finds what is in it
        let (found, _) = left_out_of(root, ".", &["lib"]);
        assert_eq!(
            found,
            [
                "lib/dep/C.sol",
                "src/.old/a/C.sol",
                "src/C.s.sol",
                "src/C.t.sol",
                "src/core/D.SOL",
                "test/C.t.sol"
            ]
        );
        // a directory that is not there does not hide the rest
        let (found, _) = left_out_of(root, "gone", &[]);
        assert_eq!(found.len(), 8, "{found:?}");
    }

    #[cfg(unix)]
    #[test]
    fn follows_links_only_inside_the_project() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        write(&root, &["src/a/C.sol", "more/C.sol"]);
        write(dir.path(), &["out/C.sol", "out/in/C.sol"]);
        let link = |to: &str, from: &str| symlink(to, root.join(from)).unwrap();
        link(".", "src/loop");
        link("a", "src/0");
        link("../more", "src/more");
        link("../../out", "src/out");
        link("gone", "src/gone");
        link("self", "src/self");
        link("../../out", "more/out");
        let (found, unsearched) = left_out_of(&root, "src", &[]);
        // what is in `src` under its own name is not found again through a link
        assert_eq!(found, ["src/more/C.sol"]);
        assert_eq!(unsearched, ["src/more/out", "src/out"]);
        // elsewhere, a link out of the project is not named, unless it is a source directory
        link("../out", "away");
        let search = |srcs: &[&str]| {
            let srcs: Vec<_> = srcs.iter().map(Path::new).collect();
            left_out(&root, &srcs, &HashSet::from(["C"]), &[])
        };
        assert_eq!(search(&["src/a"]).unsearched, Vec::<PathBuf>::new());
        assert_eq!(
            search(&["src/a", "away"]).unsearched,
            [PathBuf::from("away")]
        );
        // a `src` outside the project is what the project asks for
        let (found, unsearched) = left_out_of(&root, "../out", &["../out/in"]);
        assert_eq!(found, ["../out/in/C.sol", "more/C.sol", "src/a/C.sol"]);
        assert!(unsearched.is_empty());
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
