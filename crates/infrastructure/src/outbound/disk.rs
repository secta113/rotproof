//! The tree on the file system: [`Tree`], [`Writer`] and [`Files`] for a project's root directory. What each method
//! gives is said on the port (`protocol::outbound`).
//!
//! The rules: "Usage", "Links in the tree" and "Links out of the root" in SPECIFICATION.md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use domain::paths::{miswritten, relative_path, within};
use domain::written::{Outside, refused};
use ignore::gitignore::GitignoreBuilder;
use protocol::outbound::{Files, Tree, Writer};

/// A project's files, from its root directory.
///
/// It remembers each directory it listed, each walk it made and where each path it judged for a write lands, and gives
/// them again when asked again, until it writes, makes or removes anything, when it forgets them all. The checks of
/// one run ask for the same directories over and over: the links of the records look up each part of each path, and
/// several checks walk the whole tree, so without this a run lists a directory once for every link that passes through
/// it; and `rotproof check` judges every knowledge document, each below the same directories. A command opens one
/// `Disk` for its project and writes only through it.
#[derive(Debug, Clone)]
pub struct Disk {
    root: PathBuf,
    listed: RefCell<HashMap<String, Vec<(String, bool)>>>,
    walked: RefCell<HashMap<String, Walked>>,
    /// Where each path `outside` judged lands, from the root, and the root as the system resolves it
    judged: RefCell<HashMap<String, Lands>>,
    real_root: RefCell<Option<Option<PathBuf>>>,
}

/// Where a path lands, as `Tree::outside` judges it.
#[derive(Debug, Clone)]
enum Lands {
    /// Inside the root: no link on the way to it leads out
    Inside,
    /// Not there, or past what can be told: a write makes it, or fails, where the directory above it is
    Unknown,
    /// Out of the root, through a link on the way or the path itself
    Outside(Outside),
}

impl Disk {
    pub fn new(root: &Path) -> Self {
        Disk {
            root: root.to_path_buf(),
            listed: RefCell::default(),
            walked: RefCell::default(),
            judged: RefCell::default(),
            real_root: RefCell::default(),
        }
    }

    /// Forget every directory listed and every walk made, as what is on the disk is about to change.
    fn forget(&self) {
        self.listed.borrow_mut().clear();
        self.walked.borrow_mut().clear();
        self.judged.borrow_mut().clear();
        *self.real_root.borrow_mut() = None;
    }

    /// The root as the system resolves it, once until the next write.
    fn real_root(&self) -> Option<PathBuf> {
        if let Some(real) = &*self.real_root.borrow() {
            return real.clone();
        }
        let real = fs::canonicalize(&self.root).ok();
        *self.real_root.borrow_mut() = Some(real.clone());
        real
    }

    /// Where the path `rel` (from the root, its names joined with `/`) lands, judged once until the next write: from
    /// where the directory above it lands, so each path costs one look at its last name.
    fn lands(&self, rel: &str) -> Lands {
        if let Some(lands) = self.judged.borrow().get(rel) {
            return lands.clone();
        }
        let lands = match rel.rsplit_once('/') {
            _ if rel.is_empty() => match self.real_root() {
                Some(_) => Lands::Inside,
                None => Lands::Unknown,
            },
            Some((above, _)) => self.below(self.lands(above), rel),
            None => self.below(self.lands(""), rel),
        };
        self.judged
            .borrow_mut()
            .insert(rel.to_string(), lands.clone());
        lands
    }

    /// Where `rel` lands, whose directory lands at `above`.
    fn below(&self, above: Lands, rel: &str) -> Lands {
        if !matches!(above, Lands::Inside) {
            return above;
        }
        let at = self.root.join(rel);
        // Nothing there: what a write makes from here on is made in the directory above, which is inside
        let Ok(meta) = fs::symlink_metadata(&at) else {
            return Lands::Unknown;
        };
        if !meta.file_type().is_symlink() {
            return Lands::Inside;
        }
        match (leads_to(&at), self.real_root()) {
            (Some(to), Some(root)) if !to.starts_with(&root) => Lands::Outside(Outside {
                link: rel.to_string(),
                to: shown(&to),
            }),
            (Some(_), Some(_)) => Lands::Inside,
            _ => Lands::Unknown,
        }
    }

    /// The walk of `dir`, made once until the next write.
    fn walked(&self, dir: &str) -> io::Result<Walked> {
        if let Some(walked) = self.walked.borrow().get(dir) {
            return Ok(walked.clone());
        }
        let walked = self.walk(dir)?;
        self.walked
            .borrow_mut()
            .insert(dir.to_string(), walked.clone());
        Ok(walked)
    }

    /// The files in `dir` and below, and the links met there, each with why it cannot be followed when it cannot:
    /// the one walk `files` and `links` both give a half of, so that what one leaves out the other names.
    fn walk(&self, dir: &str) -> io::Result<Walked> {
        let root = &self.root;
        let walk = walker(root)
            // A link is what it leads to, as `entries` and the imports that land through one read it
            .follow_links(true)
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
        let mut links = Vec::new();
        for entry in walk {
            match entry {
                Ok(entry) => {
                    if entry.path_is_symlink() {
                        links.push((relative_path(entry.path(), root), None));
                    }
                    if entry.file_type().is_some_and(|t| t.is_file()) {
                        found.push(relative_path(entry.path(), root));
                    }
                }
                Err(error) => match unfollowed_link(&error, root) {
                    Some((path, why)) => links.push((path, Some(why))),
                    None => return Err(io::Error::other(error.to_string())),
                },
            }
        }
        // In the order the walk gives them, which differs between file systems: sorted, every check lists the same
        // findings in the same order on every machine
        found.sort();
        links.sort();
        Ok(Walked {
            files: found,
            links,
        })
    }
}

/// What a walk of a directory found.
#[derive(Debug, Clone)]
struct Walked {
    /// The files, from the root, in the byte order of their paths
    files: Vec<String>,
    /// The links met, each from the root, with why it cannot be followed when it cannot, in the same order
    links: Vec<(String, Option<String>)>,
}

/// The link a walk stopped at, from the root, with why it cannot be followed: `None` for any other error. A link to
/// a directory it is in would be walked without end, and one whose target is gone, or that leads round to a link
/// again, has nothing to read; neither is a fault of the disk, so the walk goes on past it.
fn unfollowed_link(error: &ignore::Error, root: &Path) -> Option<(String, String)> {
    match error {
        ignore::Error::WithDepth { err, .. } => unfollowed_link(err, root),
        ignore::Error::Loop { ancestor, child } => {
            let above = relative_path(ancestor, root);
            let above = if above.is_empty() { "." } else { &above };
            Some((
                relative_path(child, root),
                format!("leads to {above}, a directory it is in"),
            ))
        }
        // The entry is there and what it leads to cannot be read
        ignore::Error::WithPath { path, err }
            if err.is_io() && fs::symlink_metadata(path).is_ok() && fs::metadata(path).is_err() =>
        {
            Some((relative_path(path, root), why_unfollowed(path, root)))
        }
        ignore::Error::WithPath { err, .. } => unfollowed_link(err, root),
        _ => None,
    }
}

/// How many links [`why_unfollowed`] reads after a link before it gives up: more than any system follows (Linux
/// stops at 40), so a chain the system would follow is never cut short here.
const MOST_LINKS: usize = 64;

/// Why a link whose entry is there leads to nothing that can be read, found by reading the links one by one as the
/// system follows them: that it leads to nothing, to itself (through other links, named, or none), or into a circle
/// of other links. The system says a circle by an error whose number differs on each system, and Windows by another
/// error, so the links are read here, and the answer is the same on every system. Each link is named by its directory
/// as the system resolves it, so two spellings of one link are one, and its target is joined to the directory as the
/// system names it there ([`opened`]).
fn why_unfollowed(link: &Path, root: &Path) -> String {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let unreadable = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => "leads to nothing".to_string(),
        kind => format!("leads to what cannot be read ({kind})"),
    };
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut next = link.to_path_buf();
    while seen.len() <= MOST_LINKS {
        // A path that ends in `..` or `.` names a directory, never a link
        let (Some(dir), Some(name)) = (next.parent(), next.file_name()) else {
            break;
        };
        let here = match fs::canonicalize(dir) {
            Ok(dir) => dir.join(name),
            Err(error) => return unreadable(error),
        };
        if let Some(at) = seen.iter().position(|link| *link == here) {
            if at > 0 {
                return "leads into a circle of links".to_string();
            }
            let through: Vec<String> = seen[1..]
                .iter()
                .map(|link| relative_path(link, &root))
                .collect();
            return if through.is_empty() {
                "leads to itself".to_string()
            } else {
                format!("leads to itself through {}", through.join(", "))
            };
        }
        match fs::symlink_metadata(&here) {
            Ok(meta) if meta.file_type().is_symlink() => match fs::read_link(&here) {
                Ok(target) => {
                    // A target from the root of the disk is taken as it is by the join
                    next = opened(dir).unwrap_or_else(|| dir.into()).join(target);
                    seen.push(here);
                }
                Err(error) => return unreadable(error),
            },
            Ok(_) => break,
            Err(error) => return unreadable(error),
        }
    }
    if seen.len() > MOST_LINKS {
        return format!("leads through more than {MOST_LINKS} links");
    }
    // The links end at a file or a directory after all, which the system could not read
    match fs::metadata(link) {
        Err(error) => unreadable(error),
        Ok(_) => "leads to what cannot be read".to_string(),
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

impl Disk {
    /// Whether every name of `path` (from the root, with `/`) is in the listing of the directory above it, exactly:
    /// what Linux and git read as there, where Windows also finds a name in another case.
    fn named_exactly(&self, path: &str) -> bool {
        let mut dir = String::new();
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let Ok(entries) = self.entries(&dir) else {
                return false;
            };
            if !entries.iter().any(|(entry, _)| entry == name) {
                return false;
            }
            dir = domain::paths::join(&dir, name);
        }
        true
    }
}

impl Tree for Disk {
    fn read(&self, path: &str) -> io::Result<String> {
        fs::read_to_string(self.root.join(path))
    }

    fn entries(&self, dir: &str) -> io::Result<Vec<(String, bool)>> {
        if let Some(listed) = self.listed.borrow().get(dir) {
            return Ok(listed.clone());
        }
        let listed: Vec<(String, bool)> = fs::read_dir(self.root.join(dir))?
            .map(|entry| {
                let entry = entry?;
                // The listing gives the type of an entry without asking the file system again, which costs a call
                // for each entry of each directory listed. A link counts as what it points to, as the checks that
                // follow it read it, so only a link is asked where it leads, and so is an entry whose type the
                // listing does not hold and cannot be read
                let is_dir = match entry.file_type() {
                    Ok(kind) if !kind.is_symlink() => kind.is_dir(),
                    _ => entry.path().is_dir(),
                };
                Ok((entry.file_name().to_string_lossy().into_owned(), is_dir))
            })
            .collect::<io::Result<_>>()?;
        self.listed
            .borrow_mut()
            .insert(dir.to_string(), listed.clone());
        Ok(listed)
    }

    fn files(&self, dir: &str) -> io::Result<Vec<String>> {
        self.walked(dir).map(|walked| walked.files)
    }

    fn links(&self, dir: &str) -> io::Result<Vec<(String, Option<String>)>> {
        self.walked(dir).map(|walked| walked.links)
    }

    fn ignored(&self, path: &str) -> bool {
        // Only a path there under its exact name: Windows finds `LIBS` for `libs/`, which the walk below never yields,
        // and that would read as a path the `.gitignore` files leave out
        if !self.named_exactly(path) {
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

    fn ignores(&self, path: &str) -> bool {
        // Only a path from the root is asked of: joined to the root, an absolute one (`/tmp/x`, `C:/x`) or one that
        // climbs above it names a place outside the project, which the matcher of a `.gitignore` refuses with a panic
        if miswritten(path).is_some() {
            return false;
        }
        if self.named_exactly(path) {
            return self.ignored(path);
        }
        // The `.gitignore` of each directory above it that is there, from the root down: a deeper one that matches
        // decides, as git reads them. The path is matched as a directory and as a file, as nothing says which it is
        let full = self.root.join(path);
        let mut ignored = false;
        let mut dir = String::new();
        let names: Vec<&str> = path.split('/').collect();
        for name in std::iter::once("").chain(names[..names.len() - 1].iter().copied()) {
            dir = domain::paths::join(&dir, name);
            if !dir.is_empty() && !(self.named_exactly(&dir) && self.found(&dir) == Some(true)) {
                break;
            }
            let file = self.root.join(&dir).join(".gitignore");
            if !file.is_file() {
                continue;
            }
            // A line that is no pattern is left out and the rest kept, as the walk of `files` reads the file
            let mut builder = GitignoreBuilder::new(self.root.join(&dir));
            let _partly = builder.add(&file);
            let Ok(matcher) = builder.build() else {
                continue;
            };
            let matched =
                [true, false].map(|is_dir| matcher.matched_path_or_any_parents(&full, is_dir));
            if matched.iter().any(|m| m.is_ignore()) {
                ignored = true;
            } else if matched.iter().any(|m| m.is_whitelist()) {
                ignored = false;
            }
        }
        ignored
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

    fn outside(&self, path: &str) -> Option<Outside> {
        let names: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
        match self.lands(&names.join("/")) {
            Lands::Outside(outside) => Some(outside),
            Lands::Inside | Lands::Unknown => None,
        }
    }
}

/// Where the link at `link` leads, from the root of the disk: where the system resolves it, or, when what it leads to
/// is not there, where a write through it would make it: the links read one by one as the system follows them, and the
/// last target, which is not there, placed below the nearest directory above it that is. `None` when that cannot be
/// told (more links than the system follows, or a target that ends in `..`): a write fails there anyway.
fn leads_to(link: &Path) -> Option<PathBuf> {
    if let Ok(real) = fs::canonicalize(link) {
        return Some(real);
    }
    let mut next = link.to_path_buf();
    for _ in 0..=MOST_LINKS {
        let target = match fs::read_link(&next) {
            Ok(target) => target,
            // Not a link: the end of the chain, which is not there
            Err(_) => return made_at(&next),
        };
        // A target from the root of the disk is taken as it is by the join
        next = opened(next.parent()?)?.join(target);
        if let Ok(real) = fs::canonicalize(&next) {
            return Some(real);
        }
    }
    None
}

/// The directory `dir` as the system names it when it joins the target of a link in `dir` to it: on Unix with every
/// link on the way resolved.
#[cfg(not(windows))]
fn opened(dir: &Path) -> Option<PathBuf> {
    fs::canonicalize(dir).ok()
}

/// The directory `dir` as the system names it when it joins the target of a link in `dir` to it. Windows puts what a
/// symbolic link leads to in its place, and keeps a junction as a directory of its name, so a `..` leaves the first
/// from where it leads and the second from where it is; and it takes each `..` out of a path before it follows a link.
/// A relative target is a symbolic link's, as a junction's is always from the root of the disk. A symbolic link whose
/// target is from there too is kept as a junction is: the standard library does not tell the two apart.
#[cfg(windows)]
fn opened(dir: &Path) -> Option<PathBuf> {
    let mut dir = std::path::absolute(dir).ok()?;
    for _ in 0..=MOST_LINKS {
        let above: Vec<&Path> = dir.ancestors().collect();
        let link = above.into_iter().rev().find_map(|above| {
            let target = fs::read_link(above).ok()?;
            target.is_relative().then_some((above, target))
        });
        let Some((link, target)) = link else {
            return Some(dir);
        };
        let below = dir.strip_prefix(link).ok()?;
        dir = std::path::absolute(link.parent()?.join(target).join(below)).ok()?;
    }
    None
}

/// Where the path `missing`, which is not there, would be made: below the nearest directory above it that is there,
/// as the system resolves that one.
fn made_at(missing: &Path) -> Option<PathBuf> {
    let mut names = Vec::new();
    let mut above = missing;
    loop {
        names.push(above.file_name()?);
        above = above.parent()?;
        if let Ok(real) = fs::canonicalize(above) {
            return Some(names.iter().rev().fold(real, |path, name| path.join(name)));
        }
    }
}

/// A path of the disk as a person reads it: on Windows without the prefix of a verbatim path, which resolving a path
/// puts before it.
fn shown(path: &Path) -> String {
    let shown = path.display().to_string();
    match shown.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => rest.to_string(),
        _ => shown,
    }
}

impl Disk {
    /// `Err` when `path` is one a link takes out of the root: nothing is written there.
    fn inside(&self, path: &str) -> io::Result<()> {
        match self.outside(path) {
            Some(outside) => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                refused(path, &outside),
            )),
            None => Ok(()),
        }
    }
}

impl Writer for Disk {
    fn write(&self, path: &str, text: &str) -> io::Result<()> {
        self.inside(path)?;
        self.forget();
        let full = self.root.join(path);
        if let Some(dir) = full.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(full, text)
    }

    fn make_dir(&self, dir: &str) -> io::Result<()> {
        self.inside(dir)?;
        self.forget();
        fs::create_dir_all(self.root.join(dir))
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        // The link itself is removed, not what it leads to: only the directory it is in can take the removal elsewhere
        self.inside(domain::paths::parent(path))?;
        self.forget();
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

    /// A link at `link` (from the root of `disk`) to `target`, as the link's directory names it.
    #[cfg(unix)]
    fn link(disk: &Disk, target: &str, link: &str) {
        std::os::unix::fs::symlink(target, disk.root.join(link)).unwrap();
    }

    // A junction is the link Windows makes without a privilege: it leads to a directory, and is read as a link is
    #[cfg(windows)]
    #[test]
    fn a_junction_is_read_as_the_directory_it_leads_to_and_named_as_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(outside.path().join("lib")).unwrap();
        fs::write(outside.path().join("lib/inner.py"), "x\n").unwrap();
        let disk = Disk::new(dir.path());
        disk.write("domain/a.py", "x\n").unwrap();
        let junction = |target: &Path, link: &str| {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(dir.path().join("domain").join(link))
                .arg(target)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        };
        junction(&outside.path().join("lib"), "lib");
        junction(&dir.path().join("domain"), "loop");
        // A listing names a junction as the directory it leads to
        let mut listed = disk.entries("domain").unwrap();
        listed.sort();
        assert_eq!(
            listed,
            [
                ("a.py".to_string(), false),
                ("lib".to_string(), true),
                ("loop".to_string(), true)
            ]
        );
        assert_eq!(
            disk.files("").unwrap(),
            ["domain/a.py", "domain/lib/inner.py"]
        );
        assert_eq!(
            disk.links("").unwrap(),
            [
                ("domain/lib".to_string(), None),
                (
                    "domain/loop".to_string(),
                    Some("leads to domain, a directory it is in".to_string())
                ),
            ]
        );
    }

    // Windows makes a file link only with a privilege a test cannot count on: the other links are made on Unix
    #[cfg(unix)]
    #[test]
    fn a_link_is_read_as_what_it_leads_to_and_a_file_two_paths_lead_to_is_listed_at_both() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(outside.path().join("lib")).unwrap();
        fs::write(outside.path().join("one.py"), "x\n").unwrap();
        fs::write(outside.path().join("lib/inner.py"), "x\n").unwrap();
        let disk = Disk::new(dir.path());
        disk.write("domain/a.py", "x\n").unwrap();
        disk.write("infrastructure/db.py", "x\n").unwrap();
        // A file and a directory outside the root, and a file of another directory of the root
        link(
            &disk,
            outside.path().join("one.py").to_str().unwrap(),
            "domain/one.py",
        );
        link(
            &disk,
            outside.path().join("lib").to_str().unwrap(),
            "domain/lib",
        );
        link(&disk, "../infrastructure/db.py", "domain/db.py");
        // Not "gone" itself: a link named as what it leads to leads to itself
        link(&disk, "nowhere", "domain/gone");
        // A listing names a link as what it leads to, and one that leads to nothing as no directory
        let mut listed = disk.entries("domain").unwrap();
        listed.sort();
        assert_eq!(
            listed,
            [
                ("a.py".to_string(), false),
                ("db.py".to_string(), false),
                ("gone".to_string(), false),
                ("lib".to_string(), true),
                ("one.py".to_string(), false)
            ]
        );
        assert_eq!(
            disk.files("domain").unwrap(),
            [
                "domain/a.py",
                "domain/db.py",
                "domain/lib/inner.py",
                "domain/one.py"
            ]
        );
        assert_eq!(
            disk.files("infrastructure").unwrap(),
            ["infrastructure/db.py"]
        );
        // Each link is named, and none is left out
        assert_eq!(
            disk.links("").unwrap(),
            [
                ("domain/db.py".to_string(), None),
                (
                    "domain/gone".to_string(),
                    Some("leads to nothing".to_string())
                ),
                ("domain/lib".to_string(), None),
                ("domain/one.py".to_string(), None)
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_to_nothing_to_itself_or_to_a_directory_it_is_in_is_left_out_and_named() {
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        disk.write("domain/a.py", "x\n").unwrap();
        disk.write("domain/sub/b.py", "x\n").unwrap();
        link(&disk, ".", "domain/loop");
        link(&disk, "../..", "domain/sub/up");
        // Not "gone.py" itself: a link named as what it leads to leads to itself
        link(&disk, "nowhere.py", "domain/gone.py");
        // A link to a link that leads to nothing, and one through a directory that is not there
        link(&disk, "gone.py", "domain/to_gone.py");
        link(&disk, "missing/x.py", "domain/in_missing.py");
        // A link to itself, two that lead to each other, and one that leads into their circle
        link(&disk, "self.py", "domain/self.py");
        link(&disk, "sub/two.py", "domain/one.py");
        link(&disk, "../one.py", "domain/sub/two.py");
        link(&disk, "one.py", "domain/into.py");
        // The walk goes on past each, and the files beside them are read
        assert_eq!(disk.files("").unwrap(), ["domain/a.py", "domain/sub/b.py"]);
        let nothing = || Some("leads to nothing".to_string());
        assert_eq!(
            disk.links("").unwrap(),
            [
                ("domain/gone.py".to_string(), nothing()),
                ("domain/in_missing.py".to_string(), nothing()),
                (
                    "domain/into.py".to_string(),
                    Some("leads into a circle of links".to_string())
                ),
                (
                    "domain/loop".to_string(),
                    Some("leads to domain, a directory it is in".to_string())
                ),
                (
                    "domain/one.py".to_string(),
                    Some("leads to itself through domain/sub/two.py".to_string())
                ),
                (
                    "domain/self.py".to_string(),
                    Some("leads to itself".to_string())
                ),
                (
                    "domain/sub/two.py".to_string(),
                    Some("leads to itself through domain/one.py".to_string())
                ),
                (
                    "domain/sub/up".to_string(),
                    Some("leads to ., a directory it is in".to_string())
                ),
                ("domain/to_gone.py".to_string(), nothing()),
            ]
        );
    }

    /// What the disk says of writing `path` once it is refused: the link it names and where that leads.
    fn refused_at(disk: &Disk, path: &str) -> (String, String) {
        let outside = disk.outside(path).unwrap_or_else(|| panic!("{path}"));
        let error = disk.write(path, "written\n").unwrap_err();
        assert_eq!(error.to_string(), refused(path, &outside), "{path}");
        (outside.link, outside.to)
    }

    // Windows makes a file link only with a privilege a test cannot count on: the other links are made on Unix
    #[cfg(unix)]
    #[test]
    fn nothing_is_written_through_a_link_that_leads_out_of_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let away = fs::canonicalize(outside.path()).unwrap();
        fs::create_dir_all(away.join("docs")).unwrap();
        fs::write(away.join("docs/log.md"), "theirs\n").unwrap();
        fs::write(away.join("victim"), "theirs\n").unwrap();
        let disk = Disk::new(dir.path());
        disk.write("records/docs/log.md", "ours\n").unwrap();
        disk.make_dir(".rotproof").unwrap();
        link(&disk, away.join("docs").to_str().unwrap(), "docs");
        link(
            &disk,
            away.join("victim").to_str().unwrap(),
            ".rotproof/AGENTS.md",
        );
        // A link whose target is not there yet, to a file and through a directory that is not there either
        link(&disk, away.join("new.md").to_str().unwrap(), "README.md");
        link(
            &disk,
            away.join("gone/knowledge").to_str().unwrap(),
            "knowledge",
        );
        let shown = |path: &str| away.join(path).display().to_string();
        // A directory on the way, the file itself, and a link that leads to nothing yet, judged by where it points
        assert_eq!(
            refused_at(&disk, "docs/log.md"),
            ("docs".to_string(), shown("docs"))
        );
        assert_eq!(
            refused_at(&disk, "docs/knowledge/new.md"),
            ("docs".to_string(), shown("docs"))
        );
        assert_eq!(
            refused_at(&disk, ".rotproof/AGENTS.md"),
            (".rotproof/AGENTS.md".to_string(), shown("victim"))
        );
        assert_eq!(
            refused_at(&disk, "README.md"),
            ("README.md".to_string(), shown("new.md"))
        );
        assert_eq!(
            refused_at(&disk, "knowledge/x.md"),
            ("knowledge".to_string(), shown("gone/knowledge"))
        );
        assert!(disk.make_dir("docs/knowledge").is_err());
        assert!(disk.remove("docs/log.md").is_err());
        // Nothing outside was written, made or removed
        assert_eq!(
            fs::read_to_string(away.join("docs/log.md")).unwrap(),
            "theirs\n"
        );
        assert_eq!(fs::read_to_string(away.join("victim")).unwrap(), "theirs\n");
        assert!(!away.join("new.md").exists() && !away.join("docs/knowledge").exists());
        assert!(!away.join("gone").exists());
        // A link removed is the link, not what it leads to
        disk.remove(".rotproof/AGENTS.md").unwrap();
        assert_eq!(fs::read_to_string(away.join("victim")).unwrap(), "theirs\n");
        // A link that lands inside the root is written through, and so is a path no link is on
        fs::remove_file(dir.path().join("docs")).unwrap();
        link(&disk, "records/docs", "docs");
        assert_eq!(disk.outside("docs/log.md"), None);
        disk.write("docs/log.md", "written\n").unwrap();
        assert_eq!(disk.read("records/docs/log.md").unwrap(), "written\n");
        link(&disk, "records/missing.md", "inside.md");
        disk.write("inside.md", "made\n").unwrap();
        assert_eq!(disk.read("records/missing.md").unwrap(), "made\n");
        assert_eq!(disk.outside(".config/rotproof.toml"), None);
    }

    // A junction is the link Windows makes without a privilege, to a directory: it is judged as a link is
    #[cfg(windows)]
    #[test]
    fn nothing_is_written_through_a_junction_that_leads_out_of_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let away = fs::canonicalize(outside.path()).unwrap();
        fs::create_dir_all(away.join("docs")).unwrap();
        fs::write(away.join("docs/log.md"), "theirs\n").unwrap();
        fs::create_dir_all(away.join("gone")).unwrap();
        let disk = Disk::new(dir.path());
        disk.write("records/docs/log.md", "ours\n").unwrap();
        let junction = |target: &Path, link: &str| {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(dir.path().join(link))
                .arg(target)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        };
        junction(&away.join("docs"), "docs");
        junction(&away.join("gone"), "knowledge");
        junction(&dir.path().join("records"), "inside");
        // What it leads to is taken away: a junction that leads to nothing is judged by where it points
        fs::remove_dir(away.join("gone")).unwrap();
        let shown = |path: &str| shown(&away.join(path));
        assert_eq!(
            refused_at(&disk, "docs/log.md"),
            ("docs".to_string(), shown("docs"))
        );
        assert_eq!(
            refused_at(&disk, "knowledge/x.md"),
            ("knowledge".to_string(), shown("gone"))
        );
        assert!(disk.make_dir("docs/knowledge").is_err());
        assert!(disk.remove("docs/log.md").is_err());
        assert_eq!(
            fs::read_to_string(away.join("docs/log.md")).unwrap(),
            "theirs\n"
        );
        assert!(!away.join("docs/knowledge").exists() && !away.join("gone").exists());
        assert!(!shown("docs").starts_with(r"\\"), "{}", shown("docs"));
        // A junction that lands inside the root is written through
        assert_eq!(disk.outside("inside/docs/log.md"), None);
        disk.write("inside/docs/log.md", "written\n").unwrap();
        assert_eq!(disk.read("records/docs/log.md").unwrap(), "written\n");
    }

    /// The names of a path, joined as the system joins them: Windows reads no `/` in the target of a link.
    #[cfg(windows)]
    fn joined(path: &str) -> PathBuf {
        path.split('/').collect()
    }

    /// Whether symbolic links can be made here: on Windows only in developer mode or by an administrator, as the CI
    /// is, which never goes without the tests that need them.
    #[cfg(windows)]
    fn symlinks_can_be_made() -> bool {
        let dir = tempfile::tempdir().unwrap();
        let made = std::os::windows::fs::symlink_file("nowhere", dir.path().join("link"));
        assert!(
            made.is_ok() || std::env::var_os("CI").is_none(),
            "the CI makes no symbolic link: {made:?}"
        );
        if let Err(error) = &made {
            eprintln!("not run, as no symbolic link can be made here: {error}");
        }
        made.is_ok()
    }

    /// A link to a directory of the root, both from the root: a junction, or a symbolic link with a relative target.
    #[cfg(windows)]
    fn link_dir(root: &Path, junction: bool, target: &str, link: &str) {
        fs::create_dir_all(root.join(joined(target))).unwrap();
        let at = root.join(joined(link));
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        if junction {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .args([at, root.join(joined(target))])
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        } else {
            let up = "../".repeat(link.matches('/').count());
            std::os::windows::fs::symlink_dir(joined(&format!("{up}{target}")), at).unwrap();
        }
    }

    // Windows leaves a junction from where it is and a symbolic link from where it leads, so one target of a link that
    // is not there is made in two places
    #[cfg(windows)]
    #[test]
    fn a_link_behind_a_link_to_a_directory_is_judged_where_windows_would_make_its_target() {
        if !symlinks_can_be_made() {
            return;
        }
        // The links to directories (whether each is a junction, what it leads to, where it is), the link to a file
        // where it is kept and where it is written, its target, and where a write through it makes the file, from the
        // directory the root is in
        type Case<'a> = (&'a [(bool, &'a str, &'a str)], &'a str, &'a str, &'a str);
        let cases: [Case; 7] = [
            (&[(true, "k", "docs/k")], "k", "../../new.md", "root/new.md"),
            (&[(false, "k", "docs/k")], "k", "../../new.md", "new.md"),
            (
                &[(true, "a/b/k", "docs/k")],
                "a/b/k",
                "../../../new.md",
                "new.md",
            ),
            (
                &[(false, "a/b/k", "docs/k")],
                "a/b/k",
                "../../../new.md",
                "root/new.md",
            ),
            // A symbolic link that leads to another
            (
                &[(false, "a/b/k", "c/k"), (false, "c/k", "docs/k")],
                "a/b/k",
                "../../../new.md",
                "root/new.md",
            ),
            // A junction behind a symbolic link: the one is kept and the other is not
            (
                &[(false, "x/y", "docs"), (true, "k", "x/y/k")],
                "k",
                "../../new.md",
                "root/x/new.md",
            ),
            // The `..` of a target is taken out before a link in it is followed
            (
                &[(false, "k", "docs/k"), (false, "a/b", "k/in")],
                "k",
                "in/../new.md",
                "root/k/new.md",
            ),
        ];
        for (links, kept, target, lands) in cases {
            let top = tempfile::tempdir().unwrap();
            let root = top.path().join("root");
            for (junction, target, link) in links {
                link_dir(&root, *junction, target, link);
            }
            std::os::windows::fs::symlink_file(
                joined(target),
                root.join(joined(kept)).join("index.md"),
            )
            .unwrap();
            let disk = Disk::new(&root);
            let made = top.path().join(joined(lands));
            assert!(!made.exists(), "{links:?}");
            if lands.starts_with("root/") {
                assert_eq!(disk.outside("docs/k/index.md"), None, "{links:?}");
                disk.write("docs/k/index.md", "written\n").unwrap();
            } else {
                let to = fs::canonicalize(top.path()).unwrap().join(joined(lands));
                assert_eq!(
                    refused_at(&disk, "docs/k/index.md"),
                    ("docs/k/index.md".to_string(), shown(&to)),
                    "{links:?}"
                );
                assert!(!made.exists(), "{links:?}");
                // The system itself, asked by a write the disk does not judge
                fs::write(root.join("docs/k/index.md"), "written\n").unwrap();
            }
            assert_eq!(fs::read_to_string(made).unwrap(), "written\n", "{links:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_circle_of_links_through_a_junction_is_named_as_windows_follows_it() {
        if !symlinks_can_be_made() {
            return;
        }
        // `k/a.md` leads above the root, so the folder above it is one of the test's own, where nothing is
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("root");
        link_dir(&root, true, "k", "docs/k");
        let link = |target: &str, link: &str| {
            std::os::windows::fs::symlink_file(joined(target), root.join(joined(link))).unwrap();
        };
        link("../../b.md", "k/a.md");
        link("docs/k/a.md", "b.md");
        let why = |why: &str| Some(why.to_string());
        assert_eq!(
            Disk::new(&root).links("").unwrap(),
            [
                ("b.md".to_string(), why("leads to itself through k/a.md")),
                ("docs/k".to_string(), None),
                (
                    "docs/k/a.md".to_string(),
                    why("leads to itself through b.md")
                ),
                // Read at the directory itself, the same link leads out of the root, to nothing
                ("k/a.md".to_string(), why("leads to nothing")),
            ]
        );
    }

    #[test]
    fn a_listing_and_a_walk_are_remembered_until_the_disk_writes() {
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        disk.write("domain/a.py", "x\n").unwrap();
        disk.write("domain/b.py", "x\n").unwrap();
        assert_eq!(disk.entries("domain").unwrap().len(), 2);
        assert_eq!(disk.files("").unwrap(), ["domain/a.py", "domain/b.py"]);
        // Removed behind its back, a file is still listed: what was read is given again
        fs::remove_file(dir.path().join("domain/b.py")).unwrap();
        assert_eq!(disk.entries("domain").unwrap().len(), 2);
        assert_eq!(disk.files("").unwrap(), ["domain/a.py", "domain/b.py"]);
        // A write forgets it all, and the next listing and walk read the disk as it is
        disk.write("domain/c.py", "x\n").unwrap();
        let mut listed = disk.entries("domain").unwrap();
        listed.sort();
        assert_eq!(
            listed,
            [("a.py".to_string(), false), ("c.py".to_string(), false)]
        );
        assert_eq!(disk.files("").unwrap(), ["domain/a.py", "domain/c.py"]);
        // So does a directory made, and a file removed
        assert_eq!(disk.entries("").unwrap(), [("domain".to_string(), true)]);
        disk.make_dir("ui").unwrap();
        assert!(
            disk.entries("")
                .unwrap()
                .contains(&("ui".to_string(), true))
        );
        assert_eq!(disk.files("").unwrap(), ["domain/a.py", "domain/c.py"]);
        assert_eq!(disk.entries("domain").unwrap().len(), 2);
        disk.remove("domain/c.py").unwrap();
        assert_eq!(disk.files("").unwrap(), ["domain/a.py"]);
        assert_eq!(disk.entries("domain").unwrap().len(), 1);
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

    #[test]
    fn a_path_that_is_not_there_is_ignored_as_the_gitignore_files_above_it_would_leave_it_out() {
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        disk.write(".gitignore", "generated/\n*.gen.ts\nsub/kept\n")
            .unwrap();
        disk.write("sub/.gitignore", "out/\n!kept\n").unwrap();
        disk.write("there/a.ts", "x\n").unwrap();
        for (path, ignored) in [
            // A pattern for a directory, and one for a file, match a path that is not there either way
            ("generated", true),
            ("generated/api.ts", true),
            ("src/api.gen.ts", true),
            ("generated2", false),
            // The `.gitignore` of a directory below the root counts, and the deeper one decides
            ("sub/out", true),
            ("sub/out/deep/x.ts", true),
            ("sub/kept", false),
            ("sub/other", false),
            // A path that is there is answered as `ignored` answers it
            ("there/a.ts", false),
            // A path not from the root names nothing of the project, and is no panic of the matcher
            ("/tmp/generated", false),
            ("C:/Users/generated", false),
            ("../generated", false),
            ("./generated", false),
        ] {
            assert_eq!(disk.ignores(path), ignored, "{path}");
        }
        assert!(!disk.ignored("generated"));
    }

    /// Windows finds `LIBS` where `libs/` is: a path there only under another spelling is not there for the walk, so
    /// it is not one the `.gitignore` files leave out, on every system
    #[test]
    fn a_path_there_only_under_another_spelling_is_not_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let disk = Disk::new(dir.path());
        disk.write("libs/helper.ts", "x\n").unwrap();
        disk.write(".gitignore", "out/\n").unwrap();
        for path in ["LIBS", "Libs/helper.ts", "libs/HELPER.ts"] {
            assert!(!disk.ignored(path), "{path}");
            assert!(!disk.ignores(path), "{path}");
        }
        // Under its exact name, what the `.gitignore` files leave out is ignored; under another it is not there, and a
        // pattern matches it as it matches a path that is not there
        disk.write("libs/out/x.ts", "x\n").unwrap();
        assert!(disk.ignored("libs/out/x.ts") && disk.ignores("libs/out/x.ts"));
        assert!(!disk.ignored("LIBS/out/x.ts") && disk.ignores("LIBS/out/x.ts"));
    }
}
