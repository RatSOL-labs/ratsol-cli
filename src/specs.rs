//! Finding the specification files of a project, whether or not they are verified.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::sources::{plain, skip};

/// The specification files in some directories, by path.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// The files, from the project's root.
    pub specs: Vec<PathBuf>,
    /// The directories that were not searched: they are outside the project, or cannot be read.
    pub unsearched: Vec<PathBuf>,
}

/// Where the file or directory `path` really is, without links, or `path` if it leads nowhere.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether the paths `a` and `b` lead to the same file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    real(a) == real(b)
}

/// Whether the paths `a` and `b` name the same file in the same directory. Two names of one file,
/// such as a link and what it leads to, are not the same, but the case of a name does not matter:
/// some file systems ignore it.
pub fn same_place(a: &Path, b: &Path) -> bool {
    let dir = |p: &Path| p.parent().map(real);
    let name = |p: &Path| p.file_name().map(|n| n.to_ascii_lowercase());
    same_file(a, b) && dir(a) == dir(b) && name(a) == name(b)
}

/// Whether a file is a specification. The case does not matter, so that no name that only looks like
/// one is passed over.
fn is_spec(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".spec")
}

/// Whether `text` starts as a specification of ours does, with `spec` and a name after any comments.
/// Other tools use the extension too, such as the Certora Prover and RPM.
fn starts_as_spec(text: &[u8]) -> bool {
    // the first byte from `i` that is in neither a space nor a comment; the core ends a `//` comment
    // at a line feed only, unlike solc
    let next = |mut i: usize| {
        while let Some(b) = text.get(i) {
            match skip(text, i, |t| t[0] == b'\n') {
                Some(end) if *b == b'/' => i = end,
                _ if b.is_ascii_whitespace() => i += 1,
                _ => break,
            }
        }
        i
    };
    let start = next(0);
    let end = start + b"spec".len();
    let name = next(end);
    text[start..].starts_with(b"spec")
        && name > end
        && text
            .get(name)
            .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'_' | b'$'))
}

/// Whether the file `path` holds a specification of ours, as far as its first megabyte tells. One
/// that cannot be read may; what is not a file, such as a pipe, does not.
fn holds_spec(path: &Path) -> bool {
    if path.metadata().is_ok_and(|m| !m.is_file()) {
        return false;
    }
    let mut text = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(1 << 20).read_to_end(&mut text));
    read.is_err() || starts_as_spec(&text)
}

/// Whether the directory `dir`, from the root, is where Git or the usual package managers keep their
/// files. These names are fixed: what `foundry.toml` calls a library could be anything.
fn is_foreign(dir: &Path) -> bool {
    dir == Path::new("lib") || dir.ends_with("node_modules") || dir.ends_with(".git")
}

/// The specification files of the project in `root`: every one in the directories `dirs`, where they
/// belong, and those elsewhere that hold a specification of ours. Hidden directories and links are
/// followed. A directory of `dirs` that is not there has none.
///
/// Directories inside those of `dirs`, and elsewhere, are searched only if they are in the project,
/// since a link may lead anywhere. Elsewhere, those of Git and of package managers are left out.
pub fn find(root: &Path, dirs: &[&Path]) -> Found {
    let mut found = Found::default();
    let inside = real(root);
    let mut searched = HashSet::new();
    let mut left: Vec<_> = dirs
        .iter()
        .map(|d| (plain(d), true))
        .filter(|(d, _)| root.join(d).is_dir())
        .collect();
    while let Some((dir, given)) = left.pop() {
        let path = real(&root.join(&dir));
        if searched.contains(&path) {
            continue;
        }
        let entries = std::fs::read_dir(&path).and_then(Iterator::collect::<Result<Vec<_>, _>>);
        let Some(entries) = entries.ok().filter(|_| given || path.starts_with(&inside)) else {
            found.unsearched.push(dir);
            continue;
        };
        searched.insert(path);
        for entry in entries {
            let path = dir.join(entry.file_name());
            if entry.path().is_dir() {
                left.push((path, false));
            } else if is_spec(&entry.file_name().to_string_lossy()) {
                found.specs.push(path);
            }
        }
    }
    let mut left = vec![PathBuf::new()];
    while let Some(dir) = left.pop() {
        let path = real(&root.join(&dir));
        if is_foreign(&dir) || searched.contains(&path) || !path.starts_with(&inside) {
            continue;
        }
        let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
        searched.insert(path);
        for entry in entries {
            let path = dir.join(entry.file_name());
            if entry.path().is_dir() {
                left.push(path);
            } else if is_spec(&entry.file_name().to_string_lossy()) && holds_spec(&entry.path()) {
                found.specs.push(path);
            }
        }
    }
    found.specs.sort();
    found.unsearched.sort();
    found.unsearched.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for path in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        dir
    }

    fn find_in(dir: &Path, dirs: &[&str]) -> (Vec<String>, Vec<String>) {
        let dirs: Vec<_> = dirs.iter().map(Path::new).collect();
        let found = find(dir, &dirs);
        let text = |paths: Vec<PathBuf>| paths.iter().map(|p| p.display().to_string()).collect();
        (text(found.specs), text(found.unsearched))
    }

    #[test]
    fn looks_in_every_directory() {
        let dir = project(&[
            "spec/A.spec",
            "spec/a/b/B.spec",
            "spec/.old/C.spec",
            "spec/D.SPEC",
            "spec/E.spec/notes.md",
            "other/F.spec",
            "G.spec",
        ]);
        let specs = [
            "spec/.old/C.spec",
            "spec/A.spec",
            "spec/D.SPEC",
            "spec/a/b/B.spec",
        ];
        let none: Vec<String> = Vec::new();
        // a directory that is given twice, or is in another one, is searched once
        for dirs in [
            &["spec"][..],
            &["./spec/", "spec"],
            &["spec", "gone", "G.spec"],
        ] {
            let (mut found, unsearched) = find_in(dir.path(), dirs);
            found.sort();
            assert_eq!(found, specs, "{dirs:?}");
            assert_eq!(unsearched, none, "{dirs:?}");
        }
        assert_eq!(find_in(dir.path(), &["other"]).0, ["other/F.spec"]);
        assert_eq!(find_in(dir.path(), &["gone"]), (vec![], vec![]));
    }

    #[test]
    fn knows_a_specification_from_other_files() {
        for text in [
            "spec A {\n}",
            "\n// SPDX\n/* spec */ spec\n  _A{",
            "spec/* a */$A {",
            "// a\rmethods\nspec A {",
        ] {
            assert!(starts_as_spec(text.as_bytes()), "{text}");
        }
        for text in [
            "",
            "spec",
            "specA {",
            "spec {",
            "// spec A {",
            "// a\rspec A {",
            "/* spec A {",
            "methods { }\nspec A {",
            "Name: spec\n",
            "%global spec A",
        ] {
            assert!(!starts_as_spec(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn finds_ours_in_the_rest_of_the_project() {
        let dir = project(&["spec/A.spec", "certora/A.spec", "lib/spec.txt"]);
        let write = |path: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "spec A {\n}\n").unwrap();
        };
        for path in [
            "A.spec",
            "audit/a/A.spec",
            ".audit/A.spec",
            "src/lib/A.spec",
            "lib/dep/spec/A.spec",
            "a/node_modules/dep/A.spec",
            ".git/A.spec",
        ] {
            write(path);
        }
        let (found, unsearched) = find_in(dir.path(), &["spec"]);
        let ours = [
            ".audit/A.spec",
            "A.spec",
            "audit/a/A.spec",
            "spec/A.spec",
            "src/lib/A.spec",
        ];
        assert_eq!(found, ours);
        assert!(unsearched.is_empty());
        // a directory that is given is searched, whatever its name
        let (found, _) = find_in(dir.path(), &["spec", "lib/dep/spec"]);
        assert!(found.contains(&"lib/dep/spec/A.spec".into()), "{found:?}");
    }

    #[cfg(unix)]
    #[test]
    fn follows_links_only_inside_the_project() {
        use std::os::unix::fs::symlink;
        let dir = project(&[
            "p/spec/A.spec",
            "p/more/B.spec",
            "out/C.spec",
            "out/in/D.spec",
        ]);
        let root = dir.path().join("p");
        symlink("../more", root.join("spec/more")).unwrap();
        symlink(".", root.join("spec/loop")).unwrap();
        symlink("../../out", root.join("spec/out")).unwrap();
        symlink("gone", root.join("spec/Gone.spec")).unwrap();
        let (specs, unsearched) = find_in(&root, &["spec"]);
        assert_eq!(specs, ["spec/A.spec", "spec/Gone.spec", "spec/more/B.spec"]);
        assert_eq!(unsearched, ["spec/out"]);
        // a directory that is given is searched wherever it is
        let (specs, unsearched) = find_in(&root, &["../out"]);
        // the broken link cannot be read, so it may be one of ours
        assert_eq!(specs, ["../out/C.spec", "spec/Gone.spec"]);
        assert_eq!(unsearched, ["../out/in"]);
    }

    #[cfg(unix)]
    #[test]
    fn tells_a_link_from_its_file() {
        let dir = project(&["spec/A.spec"]);
        let path = |p: &str| dir.path().join(p);
        std::os::unix::fs::symlink("A.spec", path("spec/B.spec")).unwrap();
        std::os::unix::fs::symlink("spec", path("link")).unwrap();
        assert!(same_file(&path("spec/A.spec"), &path("spec/B.spec")));
        assert!(!same_place(&path("spec/A.spec"), &path("spec/B.spec")));
        assert!(same_place(
            &path("spec/A.spec"),
            &path("link/../link/A.spec")
        ));
    }
}
