//! The tree on the file system: [`Tree`] for a project's root directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use domain::paths::{relative_path, within};
use protocol::outbound::{Files, Tree, Writer};

/// A project's files, from its root directory.
#[derive(Debug, Clone)]
pub struct Disk {
    root: PathBuf,
}

impl Disk {
    pub fn new(root: &Path) -> Self {
        Disk {
            root: root.to_path_buf(),
        }
    }
}

/// A walk of `root` by the project's own `.gitignore` files only: it needs no git repository, and reads no ignore file
/// of a parent directory, no other ignore file and none of git's own.
fn walker(root: &Path) -> ignore::WalkBuilder {
    let mut walker = ignore::WalkBuilder::new(root);
    walker
        .require_git(false)
        .parents(false)
        .ignore(false)
        .git_global(false)
        .git_exclude(false);
    walker
}

impl Tree for Disk {
    fn read(&self, path: &str) -> io::Result<String> {
        fs::read_to_string(self.root.join(path))
    }

    fn entries(&self, dir: &str) -> io::Result<Vec<(String, bool)>> {
        fs::read_dir(self.root.join(dir))?
            .map(|entry| {
                let entry = entry?;
                // A link counts as what it points to, as the checks that follow it read it
                Ok((
                    entry.file_name().to_string_lossy().into_owned(),
                    entry.path().is_dir(),
                ))
            })
            .collect()
    }

    fn files(&self, dir: &str) -> io::Result<Vec<String>> {
        let root = &self.root;
        let walk = walker(root)
            // From the root, so its `.gitignore` applies to `dir` too; into `dir` only
            .filter_entry({
                let root = root.clone();
                let dir = dir.to_string();
                move |entry| {
                    let path = relative_path(entry.path(), &root);
                    dir.is_empty() || path.is_empty() || within(&path, &dir) || within(&dir, &path)
                }
            })
            .build();
        let mut found = Vec::new();
        for entry in walk {
            let entry = entry.map_err(|e| io::Error::other(e.to_string()))?;
            if entry.file_type().is_some_and(|t| t.is_file()) {
                found.push(relative_path(entry.path(), root));
            }
        }
        // In the order the walk gives them, which differs between file systems: sorted, every check lists the same
        // findings in the same order on every machine
        found.sort();
        Ok(found)
    }

    fn ignored(&self, path: &str) -> bool {
        if self.found(path).is_none() {
            return false;
        }
        // The walk of `files` with the hidden ones kept, down the path alone: the entry is yielded unless an ignore
        // file leaves it out, or one of the directories above it
        let root = &self.root;
        let walk = walker(root)
            .hidden(false)
            .filter_entry({
                let root = root.clone();
                let target = path.to_string();
                move |entry| {
                    let at = relative_path(entry.path(), &root);
                    at.is_empty() || within(&target, &at)
                }
            })
            .build();
        !walk
            .filter_map(Result::ok)
            .any(|entry| relative_path(entry.path(), root) == path)
    }

    fn landed(&self, dir: &str, rel: &str) -> Option<String> {
        let real = fs::canonicalize(&self.root).ok()?;
        let full = fs::canonicalize(self.root.join(dir).join(rel)).ok()?;
        Some(relative_path(full.strip_prefix(real).ok()?, Path::new("")))
    }

    fn found(&self, path: &str) -> Option<bool> {
        let full = self.root.join(path);
        if full.is_dir() {
            Some(true)
        } else {
            full.exists().then_some(false)
        }
    }
}

impl Writer for Disk {
    fn write(&self, path: &str, text: &str) -> io::Result<()> {
        let full = self.root.join(path);
        if let Some(dir) = full.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(full, text)
    }

    fn make_dir(&self, dir: &str) -> io::Result<()> {
        fs::create_dir_all(self.root.join(dir))
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        fs::remove_file(self.root.join(path))
    }
}

impl Files for Disk {
    /// The project's name: the name of its root directory, which `--root .` gives only once resolved.
    fn name(&self) -> Result<String, String> {
        let full = self
            .root
            .canonicalize()
            .map_err(|e| format!("{}: {e}", self.root.display()))?;
        Ok(full.file_name().map_or_else(
            // The root of a drive has no name of its own
            || "project".to_string(),
            |name| name.to_string_lossy().into_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_lists_names_as_they_are_spelled() {
        // On Windows the operating system would open README.md as readme.md too; the listing has only its own name
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("docs/backlog")).unwrap();
        fs::write(dir.path().join("README.md"), "# Readme\n").unwrap();
        let disk = Disk::new(dir.path());
        let mut root = disk.entries("").unwrap();
        root.sort();
        assert_eq!(
            root,
            [("README.md".to_string(), false), ("docs".to_string(), true)]
        );
        assert_eq!(
            disk.entries("docs").unwrap(),
            [("backlog".to_string(), true)]
        );
        assert!(disk.entries("README.md").is_err());
    }

    #[test]
    fn the_files_come_in_the_byte_order_of_their_paths() {
        // Neither the order they were made in nor the one a file system lists them in (NTFS: `alpha`, `b10`, `b2`,
        // `Beta`, ..., `_under`), and a path is compared whole: `mid2.py` comes before `mid2/x.py`, as `.` comes
        // before `/`
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        for name in [
            "zeta.py",
            "alpha.py",
            "mid.py",
            "Beta.py",
            "b10.py",
            "b2.py",
            "_under.py",
            "song.py",
            "mid2/x.py",
            "mid2.py",
            "price.py",
            "sub/c.py",
        ] {
            disk.write(&format!("domain/{name}"), "x\n").unwrap();
        }
        let expected = [
            "domain/Beta.py",
            "domain/_under.py",
            "domain/alpha.py",
            "domain/b10.py",
            "domain/b2.py",
            "domain/mid.py",
            "domain/mid2.py",
            "domain/mid2/x.py",
            "domain/price.py",
            "domain/song.py",
            "domain/sub/c.py",
            "domain/zeta.py",
        ];
        assert_eq!(disk.files("domain").unwrap(), expected);
        // Under the root too, where the directory is one of several
        disk.write("a.py", "x\n").unwrap();
        disk.write("tests/t.py", "x\n").unwrap();
        let all = disk.files("").unwrap();
        assert!(all.is_sorted(), "{all:?}");
        assert_eq!(all.len(), expected.len() + 2);
    }

    #[test]
    fn what_is_written_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        disk.write("a/b/c.md", "text\n").unwrap();
        assert_eq!(disk.read("a/b/c.md").unwrap(), "text\n");
        assert_eq!(disk.found("a/b"), Some(true));
        assert_eq!(disk.found("a/b/c.md"), Some(false));
        assert_eq!(disk.found("a/x"), None);
    }

    #[test]
    fn a_path_is_ignored_by_the_gitignore_files_of_the_project_hidden_or_not() {
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        disk.write(".gitignore", "venv/\n.cache/\n*.log\n").unwrap();
        for path in [
            "venv/pyvenv.cfg",
            ".cache/x",
            ".hidden/x",
            "kept/pyvenv.cfg",
            "kept/run.log",
            "sub/.gitignore",
            "sub/out/a",
            "sub/seen/a",
        ] {
            disk.write(path, "x\n").unwrap();
        }
        // The `.gitignore` of a directory below the root counts for what is below it, and a pattern for a directory
        // reaches what is in it
        disk.write("sub/.gitignore", "out/\n").unwrap();
        for (path, ignored) in [
            ("venv", true),
            ("venv/pyvenv.cfg", true),
            (".cache", true),
            // Hidden is not ignored: `files` leaves it out for another reason, which this does not say
            (".hidden/x", false),
            ("kept/pyvenv.cfg", false),
            ("kept/run.log", true),
            ("sub/out", true),
            ("sub/out/a", true),
            ("sub/seen/a", false),
            // What is not there is not ignored
            ("venv/other", false),
            ("nothing", false),
        ] {
            assert_eq!(disk.ignored(path), ignored, "{path}");
        }
        // A `.gitignore` inside the directory itself excludes what it holds, as uv writes one into its `.venv`
        disk.write(".venv/pyvenv.cfg", "x\n").unwrap();
        assert!(!disk.ignored(".venv/pyvenv.cfg"));
        disk.write(".venv/.gitignore", "*\n").unwrap();
        assert!(disk.ignored(".venv/pyvenv.cfg"));
    }
}
