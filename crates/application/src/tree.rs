//! Reading a project's files through the [`Tree`] port: a path read name by name, the code files of a directory, and
//! the text of a file as the checks read it, with how it was written.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use domain::declaration::Declared;
use domain::layers::{Language, Layout, Place};
use domain::outside::{Why, hidden_below};
use domain::paths::{file_name, join, parent, within};
use domain::tree::{Written, as_windows_reads, with_lf};
use domain::written::Outside;
use protocol::outbound::Tree;

/// The text of the file at `path`, as Rotproof reads it ([`with_lf`]).
pub fn read_text(tree: &dyn Tree, path: &str) -> io::Result<String> {
    Ok(with_lf(&tree.read(path)?))
}

/// The text of the file at `path` as [`read_text`] gives it, and how the file was written ([`Written`]), for a file
/// a person wrote that Rotproof changes and writes back: the text written goes through [`Written::restore`].
pub fn read_written(tree: &dyn Tree, path: &str) -> io::Result<(String, Written)> {
    let raw = tree.read(path)?;
    Ok((with_lf(&raw), Written::of(&raw)))
}

/// Read a code file for a check: `None`, with a finding that its `what` cannot be read, when it is not UTF-8. An
/// error is a file that could not be read at all.
pub fn read_code(
    tree: &dyn Tree,
    path: &str,
    what: &str,
    found: &mut Vec<String>,
) -> io::Result<Option<String>> {
    match read_text(tree, path) {
        Ok(source) => Ok(Some(source)),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            found.push(format!(
                "{path}: cannot be read as UTF-8, so its {what} cannot be read: save it as UTF-8"
            ));
            Ok(None)
        }
        Err(e) => Err(io::Error::new(e.kind(), format!("{path}: {e}"))),
    }
}

/// What a path names in a tree, read name by name.
#[derive(Debug, PartialEq, Eq)]
pub enum Lookup {
    /// Every part is the exact name of an entry: the path from the root, and whether it is a directory
    Found {
        path: String,
        is_dir: bool,
    },
    /// A part names an entry only as Windows reads names: in another case, or with dots or spaces at its end. The
    /// path up to that part as the tree spells it
    Spelled(String),
    Missing,
}

/// The entry `rel` (parts separated by `/`, `.` and `..` allowed) names from the directory `start`, compared with the
/// names the directories hold, exactly. A path that climbs above the root is missing.
///
/// Asking the operating system would answer as the machine reads names: Windows finds `README.md` for `readme.md`,
/// `README.md.` and `README.md ` too, a stream such as `README.md:secret`, and a short name such as `README~1.MD`.
/// Linux and GitHub find none of them, so a link or a file that passes here would be missing there. Reading the
/// directories gives the same answer on every machine.
pub fn lookup(tree: &dyn Tree, start: &str, rel: &str) -> Lookup {
    let mut at: Vec<String> = start
        .split('/')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let mut spelled: Vec<String> = Vec::new();
    let mut is_dir = true;
    for part in rel.split('/') {
        match part {
            "" | "." => continue,
            ".." => {
                if at.pop().is_none() {
                    return Lookup::Missing;
                }
                spelled.push(part.to_string());
                is_dir = true;
                continue;
            }
            _ => {}
        }
        let Ok(entries) = tree.entries(&at.join("/")) else {
            return Lookup::Missing;
        };
        if let Some((name, dir)) = entries.iter().find(|(name, _)| name == part) {
            at.push(name.clone());
            spelled.push(name.clone());
            is_dir = *dir;
            continue;
        }
        return match entries
            .iter()
            .find(|(name, _)| as_windows_reads(name) == as_windows_reads(part))
        {
            Some((name, _)) => {
                spelled.push(name.clone());
                Lookup::Spelled(spelled.join("/"))
            }
            None => Lookup::Missing,
        };
    }
    Lookup::Found {
        path: at.join("/"),
        is_dir,
    }
}

/// The path `rel` names from the root when it names an entry exactly, with whether it is a directory; or what to say
/// when it does not.
pub fn exactly(tree: &dyn Tree, rel: &str) -> Result<(String, bool), String> {
    match lookup(tree, "", rel) {
        Lookup::Found { path, is_dir } => Ok((path, is_dir)),
        Lookup::Spelled(on_disk) => Err(format!("missing: {rel} ({})", spelled(&on_disk))),
        Lookup::Missing => Err(format!("missing: {rel}")),
    }
}

/// What is said of a path that is there only as `on_disk`, under another spelling.
pub fn spelled(on_disk: &str) -> String {
    format!("{on_disk} is there: names are compared exactly, as Linux and GitHub compare them")
}

/// Whether `path` names a file exactly, as [`exactly`] reads it: not a directory, and not there only as Windows reads
/// names.
pub fn is_file(tree: &dyn Tree, path: &str) -> bool {
    exactly(tree, path).is_ok_and(|(_, is_dir)| !is_dir)
}

/// Whether `path` names a directory exactly, as [`exactly`] reads it.
pub fn is_dir(tree: &dyn Tree, path: &str) -> bool {
    exactly(tree, path).is_ok_and(|(_, is_dir)| is_dir)
}

/// The text of the file `path` names exactly, as [`read_text`] reads it: `None` when it does not, or it cannot be read.
pub fn read_exact(tree: &dyn Tree, path: &str) -> Option<String> {
    let (found, _) = exactly(tree, path).ok()?;
    read_text(tree, &found).ok()
}

/// What a file that is read by its exact name holds.
pub enum Named {
    /// Its text, as [`read_written`] gives it, with how it was written
    Text { text: String, was: Written },
    /// Why it is not read: a directory, or there only under another spelling
    Problem(String),
    /// There is no such file
    Missing,
}

/// The file `path` (from the root), which `noun` names in what is said of it (`approvals`): read by its exact name, as
/// a file Linux would not find approves or freezes nothing there, so it does so nowhere. An error is a file that is
/// there and could not be read.
pub fn named_file(tree: &dyn Tree, path: &str, noun: &str) -> io::Result<Named> {
    let found = match lookup(tree, "", path) {
        Lookup::Found {
            path,
            is_dir: false,
        } => path,
        Lookup::Found { is_dir: true, .. } => {
            return Ok(Named::Problem(format!("{path} is a directory")));
        }
        Lookup::Spelled(on_disk) => {
            return Ok(Named::Problem(format!(
                "{on_disk} is not read: the {noun} file is {path}, by its exact name"
            )));
        }
        Lookup::Missing => return Ok(Named::Missing),
    };
    // Said with its path: a link there that leads to nothing is named, and would say only that nothing was found
    let (text, was) = read_written(tree, &found)
        .map_err(|e| io::Error::new(e.kind(), format!("{found}: {e}")))?;
    Ok(Named::Text { text, was })
}

/// What is said of each link in the tree that the walk of the files leaves out ([`Tree::links`]): no check reads
/// what is behind it, so it fails until it is taken out or leads to what it should.
pub fn unfollowed(tree: &dyn Tree) -> io::Result<Vec<String>> {
    Ok(tree
        .links("")?
        .into_iter()
        .filter_map(|(path, why)| Some(format!("{path}: {}", why?)))
        .collect())
}

/// What a layer's walk finds, kept for one reading of the tree, to tell which files of a layer no check reads
/// ([`Seen::unseen`]): every import that lands in a layer asks, and the walk of a directory is made once.
pub struct Seen<'a> {
    tree: &'a dyn Tree,
    walked: RefCell<BTreeMap<String, BTreeSet<String>>>,
}

impl<'a> Seen<'a> {
    pub fn new(tree: &'a dyn Tree) -> Self {
        Seen {
            tree,
            walked: RefCell::new(BTreeMap::new()),
        }
    }

    /// Whether the walk of the directory `layer` (a layer, or a level of one) finds `path`, from the root: not what is
    /// under a name that starts with a dot, which the walk leaves out.
    pub fn walks(&self, layer: &str, path: &str) -> io::Result<bool> {
        if hidden_below(layer, path) {
            return Ok(false);
        }
        if !self.walked.borrow().contains_key(layer) {
            let files = self.tree.files(layer)?.into_iter().collect();
            self.walked.borrow_mut().insert(layer.to_string(), files);
        }
        Ok(self.walked.borrow()[layer].contains(path))
    }

    /// Why no check reads the file at `path`, from the root, which sits in the directory `layer`: a name below `layer`
    /// that starts with a dot, or the project's `.gitignore` files, which [`Tree::ignores`] reads whether the file is
    /// there or not, so that code a build generates is told the same before the build and after it, on a fresh
    /// checkout and where it is. `None` when the walk of the layer finds it, or nothing leaves it out. Where the
    /// operating system reads a name as another case, the file is the one it lands on.
    pub fn unseen(&self, layer: &str, path: &str) -> io::Result<Option<Why>> {
        if hidden_below(layer, path) {
            return Ok(Some(Why::Hidden));
        }
        if self.walks(layer, path)? {
            return Ok(None);
        }
        let real = self.tree.landed("", path);
        let at = real.as_deref().unwrap_or(path);
        if at != path && self.walks(layer, at)? {
            return Ok(None);
        }
        Ok(self.tree.ignores(at).then_some(Why::Ignored))
    }
}

/// The tree as one part of a repository reads it: the files under the roots of the parts inside it are left out of what
/// the walks give (`files`, `links`), so that a part reads nothing of the code of a part inside it, as a unit does not
/// read inside a unit nested in it. A path asked for by its name (`entries`, `read`, `found`, `landed`) is the tree's:
/// `unchecked` may name a path inside such a part, and that path is there.
pub struct Masked<'a> {
    tree: &'a dyn Tree,
    hidden: &'a [String],
}

impl<'a> Masked<'a> {
    /// The tree as the part of `declared` reads it.
    pub fn of(tree: &'a dyn Tree, declared: &'a Declared) -> Self {
        Masked {
            tree,
            hidden: &declared.inner,
        }
    }

    fn visible(&self, path: &str) -> bool {
        !self.hidden.iter().any(|root| within(path, root))
    }
}

impl Tree for Masked<'_> {
    fn read(&self, path: &str) -> io::Result<String> {
        self.tree.read(path)
    }

    fn entries(&self, dir: &str) -> io::Result<Vec<(String, bool)>> {
        self.tree.entries(dir)
    }

    fn files(&self, dir: &str) -> io::Result<Vec<String>> {
        let mut files = self.tree.files(dir)?;
        if !self.hidden.is_empty() {
            files.retain(|path| self.visible(path));
        }
        Ok(files)
    }

    fn links(&self, dir: &str) -> io::Result<Vec<(String, Option<String>)>> {
        let mut links = self.tree.links(dir)?;
        if !self.hidden.is_empty() {
            links.retain(|(path, _)| self.visible(path));
        }
        Ok(links)
    }

    fn ignored(&self, path: &str) -> bool {
        self.tree.ignored(path)
    }

    fn ignores(&self, path: &str) -> bool {
        self.tree.ignores(path)
    }

    fn landed(&self, dir: &str, rel: &str) -> Option<String> {
        self.tree.landed(dir, rel)
    }

    fn found(&self, path: &str) -> Option<bool> {
        self.tree.found(path)
    }

    fn outside(&self, path: &str) -> Option<Outside> {
        self.tree.outside(path)
    }
}

/// What `read` makes of each view of the project `declared` (the project itself when it declares no part), each read
/// through the tree as its part reads it ([`Masked`]), with the view it is of.
pub fn per_view<'a, T>(
    tree: &dyn Tree,
    declared: &'a Declared,
    mut read: impl FnMut(&dyn Tree, &'a Declared) -> io::Result<T>,
) -> io::Result<Vec<(&'a Declared, T)>> {
    declared
        .views()
        .into_iter()
        .map(|view| Ok((view, read(&Masked::of(tree, view), view)?)))
        .collect()
}

/// The entry files that are there as files, each with itself as its place. They are code outside the layers, so the
/// walk of the layers does not find them.
pub(crate) fn entry_files<'a>(tree: &dyn Tree, entries: &'a [Place]) -> Vec<(String, &'a Place)> {
    entries
        .iter()
        .filter(|entry| is_file(tree, &entry.path))
        .map(|entry| (entry.path.clone(), entry))
        .collect()
}

/// Where `path` (from the root) lands as the operating system resolves it ([`Tree::landed`]): the longest beginning of
/// it that lands inside the root, with the rest as written, so an import that names a module without its extension, or
/// a name inside a file, lands by the directory it is in. On Windows, a directory in another case, with dots or spaces
/// at its end or with a short name lands where it is; links are followed everywhere. The path as written when no
/// beginning of it lands.
pub fn resolved(tree: &dyn Tree, path: &str) -> String {
    let mut at = path;
    let mut rest: Vec<&str> = Vec::new();
    loop {
        if let Some(real) = tree.landed("", at) {
            return rest.iter().rev().fold(real, |dir, name| join(&dir, name));
        }
        if at.is_empty() {
            return path.to_string();
        }
        rest.push(file_name(at));
        at = parent(at);
    }
}

/// [`resolved`], each path asked once: a check that places every import of a project asks about the same module as
/// many times as files import it, and each asking is a call to the operating system. Kept for one reading of the tree,
/// which nothing writes meanwhile.
pub struct Resolver<'a> {
    tree: &'a dyn Tree,
    known: RefCell<BTreeMap<String, String>>,
}

impl<'a> Resolver<'a> {
    pub fn new(tree: &'a dyn Tree) -> Self {
        Resolver {
            tree,
            known: RefCell::new(BTreeMap::new()),
        }
    }

    /// What [`resolved`] says of `path`.
    pub fn of(&self, path: &str) -> String {
        if let Some(known) = self.known.borrow().get(path) {
            return known.clone();
        }
        let at = resolved(self.tree, path);
        self.known.borrow_mut().insert(path.to_string(), at.clone());
        at
    }
}

/// Every file in the directory `dir` and below, as [`Tree::files`] gives them: none when `dir` is not a directory by
/// its exact name, as for a part whose root is not made yet. The root of the repository ("") is always one.
pub fn files_in(tree: &dyn Tree, dir: &str) -> io::Result<Vec<String>> {
    if dir.is_empty() || is_dir(tree, dir) {
        tree.files(dir)
    } else {
        Ok(Vec::new())
    }
}

/// Every file in the directory `dir` whose name `is_code` accepts, as [`Tree::files`] finds them. None when `dir` is
/// not a directory by its exact name.
pub fn code_files(
    tree: &dyn Tree,
    dir: &str,
    is_code: impl Fn(&str) -> bool,
) -> io::Result<Vec<String>> {
    if !is_dir(tree, dir) {
        return Ok(Vec::new());
    }
    Ok(tree
        .files(dir)?
        .into_iter()
        .filter(|path| is_code(file_name(path)))
        .collect())
}

/// The code of `layer` that a rule on what the program does judges, each file with its text: a test is not one, and
/// this is the one place that says which files those are, for the check of the I/O of the inner layers and the check
/// of the environment. A file that cannot be read as UTF-8 is a finding of `what` it cannot read, and is left out.
///
/// - **Python and TypeScript:** every code file of the layer's directory but one the layout tells is a test by its name
///   ([`Layout::is_test_file`]). Python's `tests/` is outside the layers, and so is no file of it.
/// - **Rust:** the files of the crate's `src/` alone, since Cargo keeps a crate's tests, benches, examples and build
///   script beside it, and a module's file that a `#[cfg(test)] mod x;` declares (`x.rs` or `x/mod.rs`, in the
///   directory of the file for `lib.rs`, `main.rs` and `mod.rs`, and in the directory named as the file for any other)
///   is a test with the files under it. The items under `#[cfg(test)]` inside a file are the rule's to leave out
///   ([`domain::rust::without_tests`]). A crate of its own inside the layer's directory (`crates/domain/helper`, with
///   its `Cargo.toml`), wherever it sits there, `tests/` and `examples/` too, is the layer's code as a subdirectory is
///   in Python and TypeScript: the files of its `src/` are read the same way, in the byte order of the whole path.
pub fn program_files(
    tree: &dyn Tree,
    layout: &Layout,
    layer: &Place,
    what: &str,
    found: &mut Vec<String>,
) -> io::Result<Vec<(String, String)>> {
    match layout.language {
        Language::Rust => {
            let mut files = Vec::new();
            for src in crate_sources(tree, layout, &layer.path)? {
                files.extend(program_files_in(tree, layout, &src, what, found)?);
            }
            files.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(files)
        }
        Language::Python | Language::TypeScript => {
            program_files_in(tree, layout, &layer.path, what, found)
        }
    }
}

/// The `src/` of the Rust crate at `dir`, and of every crate inside `dir` that no `src/` taken before holds: a crate
/// is the directory of a manifest. Each source directory once, the crate's own first.
fn crate_sources(tree: &dyn Tree, layout: &Layout, dir: &str) -> io::Result<Vec<String>> {
    let mut sources = vec![join(dir, "src")];
    let mut nested: Vec<String> = code_files(tree, dir, |name| name == layout.manifest)?
        .iter()
        .map(|manifest| parent(manifest).to_string())
        .filter(|crate_dir| crate_dir != dir)
        .collect();
    // The outer crate before the ones inside it, so that a crate in another's `src/` is read with it, once
    nested.sort_by_key(String::len);
    for crate_dir in nested {
        if !sources.iter().any(|src| within(&crate_dir, src)) {
            sources.push(join(&crate_dir, "src"));
        }
    }
    Ok(sources)
}

/// What a check of what the program does judges, with the text of each file and the place it was read for: the files
/// of each of `layers` that are no test ([`program_files`]), and the entry files of `entries` that are there, each its
/// own place, all in the byte order of the whole path.
///
/// The tree gives the files of one directory in that order, but the layers are walked one by one, in the order they
/// are given in, and the entry files come after them: this is the one place that puts them in the order every check
/// lists its findings in, so a check that goes through what it gives does not sort again.
pub(crate) fn judged_files<'a>(
    tree: &dyn Tree,
    layout: &Layout,
    layers: impl IntoIterator<Item = &'a Place>,
    entries: &'a [Place],
    what: &str,
    found: &mut Vec<String>,
) -> io::Result<Vec<(String, String, &'a Place)>> {
    let mut files = Vec::new();
    for layer in layers {
        files.extend(
            program_files(tree, layout, layer, what, found)?
                .into_iter()
                .map(|(path, source)| (path, source, layer)),
        );
    }
    for (path, entry) in entry_files(tree, entries) {
        if let Some(source) = read_code(tree, &path, what, found)? {
            files.push((path, source, entry));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// The code of the directory `dir` that is no test, as [`program_files`] says it for a layer: the same rules, for a
/// directory that is no layer (code that is `unchecked` or `moving`), and, in Rust, the files of the directory
/// whatever it is (no `src/` is looked for).
pub fn program_files_in(
    tree: &dyn Tree,
    layout: &Layout,
    dir: &str,
    what: &str,
    found: &mut Vec<String>,
) -> io::Result<Vec<(String, String)>> {
    let mut files = Vec::new();
    for path in code_files(tree, dir, |name| layout.has_comments(name))? {
        if layout.is_test_file(&path) {
            continue;
        }
        if let Some(source) = read_code(tree, &path, what, found)? {
            files.push((path, source));
        }
    }
    let tests = test_paths(layout, &files);
    files.retain(|(path, _)| !tests.iter().any(|test| is_under(path, test)));
    Ok(files)
}

/// The paths of the test modules of a Rust crate, from the files of `files` (path, text): a module declared
/// `#[cfg(test)] mod x;` in a file is `x.rs` or `x/mod.rs`, in the directory of the file for `lib.rs`, `main.rs` and
/// `mod.rs` and in the directory named as the file for any other. A file under such a path is a test. Each is a path
/// of the file, or of the directory, that is a test as a whole. None in a stack that tells no module apart.
fn test_paths(layout: &Layout, files: &[(String, String)]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if layout.language != Language::Rust {
        return found;
    }
    for (path, source) in files {
        let names = domain::rust::test_modules(&domain::rust::code(source));
        if names.is_empty() {
            continue;
        }
        let stem = file_name(path).trim_end_matches(".rs");
        let dir = match stem {
            "lib" | "main" | "mod" => parent(path).to_string(),
            _ => join(parent(path), stem),
        };
        for name in names {
            found.insert(join(&dir, &name));
        }
    }
    found
}

/// Whether `path` is the file `base.rs` or sits in the directory `base/`.
fn is_under(path: &str, base: &str) -> bool {
    path == format!("{base}.rs") || path.starts_with(&format!("{base}/"))
}

/// A tree in memory, for the tests: files by their path, and the directories their paths make or
/// [`Writer`](protocol::outbound::Writer) made.
#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::io;

    use domain::written::{Outside, refused};
    use protocol::outbound::{Tree, Writer};

    #[derive(Debug, Default)]
    pub struct Fake {
        files: RefCell<BTreeMap<String, String>>,
        dirs: RefCell<BTreeSet<String>>,
        /// Each path read through the port, in order
        reads: RefCell<Vec<String>>,
        /// The paths a `.gitignore` of the project excludes, with what is below them
        ignored: RefCell<BTreeSet<String>>,
        /// The paths whose bytes are not UTF-8: reading one fails as a real file's would
        not_text: RefCell<BTreeSet<String>>,
        /// The links the walk meets, each with why it is not followed when it is not
        links: RefCell<Vec<(String, Option<String>)>>,
        /// The links that lead out of the root, each with where it leads
        out: RefCell<BTreeMap<String, String>>,
    }

    impl Fake {
        /// Make the file at `path` one whose bytes are not UTF-8, as `read` then says
        pub fn not_text(&self, path: &str) {
            self.not_text.borrow_mut().insert(path.to_string());
        }

        /// Exclude `path`, and what is below it, as a `.gitignore` of the project does: `files` leaves it out
        pub fn ignore(&self, path: &str) {
            self.ignored.borrow_mut().insert(path.to_string());
        }

        /// Make `path` a link that leads out of the root, to `to`: what is written at it or below it lands there, and
        /// the fake's writer refuses it as the disk's does
        pub fn link_out(&self, path: &str, to: &str) {
            self.out
                .borrow_mut()
                .insert(path.to_string(), to.to_string());
        }

        /// What the writer refuses at `path`, as the disk's says it
        fn refused(&self, path: &str) -> io::Result<()> {
            match self.outside(path) {
                Some(outside) => Err(io::Error::other(refused(path, &outside))),
                None => Ok(()),
            }
        }

        /// Make `path` a link the walk meets: one it follows, or with `why`, one it leaves out
        pub fn link(&self, path: &str, why: Option<&str>) {
            self.links
                .borrow_mut()
                .push((path.to_string(), why.map(str::to_string)));
        }

        pub fn new(files: &[(&str, &str)]) -> Self {
            let fake = Fake::default();
            for (path, text) in files {
                fake.write(path, text).unwrap();
            }
            fake
        }

        /// The text of a file, for a test to compare
        pub fn text(&self, path: &str) -> Option<String> {
            self.files.borrow().get(path).cloned()
        }

        /// How many times `path` was read through the port
        pub fn reads_of(&self, path: &str) -> usize {
            self.reads
                .borrow()
                .iter()
                .filter(|read| *read == path)
                .count()
        }
    }

    impl Tree for Fake {
        fn read(&self, path: &str) -> io::Result<String> {
            self.reads.borrow_mut().push(path.to_string());
            if self.not_text.borrow().contains(path) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, path.to_string()));
            }
            self.text(path)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_string()))
        }

        fn entries(&self, dir: &str) -> io::Result<Vec<(String, bool)>> {
            if !dir.is_empty() && !self.dirs.borrow().contains(dir) {
                return Err(io::Error::new(io::ErrorKind::NotFound, dir.to_string()));
            }
            let prefix = if dir.is_empty() {
                String::new()
            } else {
                format!("{dir}/")
            };
            let files = self.files.borrow();
            let dirs = self.dirs.borrow();
            let mut found = BTreeSet::new();
            for (path, is_dir) in files
                .keys()
                .map(|p| (p, false))
                .chain(dirs.iter().map(|d| (d, true)))
            {
                if let Some(rest) = path.strip_prefix(&prefix) {
                    match rest.split_once('/') {
                        Some((name, _)) => found.insert((name.to_string(), true)),
                        None => found.insert((rest.to_string(), is_dir)),
                    };
                }
            }
            Ok(found.into_iter().collect())
        }

        /// In the byte order of the paths, as the port says: the keys of the map
        fn files(&self, dir: &str) -> io::Result<Vec<String>> {
            Ok(self
                .files
                .borrow()
                .keys()
                .filter(|path| dir.is_empty() || path.starts_with(&format!("{dir}/")))
                .filter(|path| !self.ignored(path))
                .cloned()
                .collect())
        }

        fn links(&self, _dir: &str) -> io::Result<Vec<(String, Option<String>)>> {
            Ok(self.links.borrow().clone())
        }

        fn ignored(&self, path: &str) -> bool {
            self.ignored
                .borrow()
                .iter()
                .any(|ignored| domain::paths::within(path, ignored))
        }

        /// The paths the fake ignores leave out whether or not they are there, as `ignored` does
        fn ignores(&self, path: &str) -> bool {
            self.ignored(path)
        }

        /// By the exact names only: the fake has no operating system to read names otherwise
        fn landed(&self, dir: &str, rel: &str) -> Option<String> {
            match super::lookup(self, dir, rel) {
                super::Lookup::Found { path, .. } => Some(path),
                _ => None,
            }
        }

        fn found(&self, path: &str) -> Option<bool> {
            if self.files.borrow().contains_key(path) {
                Some(false)
            } else {
                self.dirs.borrow().contains(path).then_some(true)
            }
        }

        fn outside(&self, path: &str) -> Option<Outside> {
            self.out
                .borrow()
                .iter()
                .find(|(link, _)| domain::paths::within(path, link))
                .map(|(link, to)| Outside {
                    link: link.clone(),
                    to: to.clone(),
                })
        }
    }

    impl Writer for Fake {
        fn write(&self, path: &str, text: &str) -> io::Result<()> {
            self.refused(path)?;
            if let Some((dir, _)) = path.rsplit_once('/') {
                self.make_dir(dir)?;
            }
            self.files
                .borrow_mut()
                .insert(path.to_string(), text.to_string());
            Ok(())
        }

        fn make_dir(&self, dir: &str) -> io::Result<()> {
            self.refused(dir)?;
            let mut at = String::new();
            for part in dir.split('/') {
                if !at.is_empty() {
                    at.push('/');
                }
                at.push_str(part);
                self.dirs.borrow_mut().insert(at.clone());
            }
            Ok(())
        }

        fn remove(&self, path: &str) -> io::Result<()> {
            self.refused(domain::paths::parent(path))?;
            self.files
                .borrow_mut()
                .remove(path)
                .map(|_| ())
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Fake;
    use super::*;

    #[test]
    fn a_path_is_found_only_by_its_exact_names() {
        let tree = Fake::new(&[("README.md", "# Readme\n"), ("docs/backlog/a.md", "")]);
        let found = |path: &str, is_dir| Lookup::Found {
            path: path.into(),
            is_dir,
        };
        assert_eq!(
            lookup(&tree, "docs/backlog", "../../README.md"),
            found("README.md", false)
        );
        assert_eq!(
            lookup(&tree, "", "./docs//backlog/"),
            found("docs/backlog", true)
        );
        assert_eq!(lookup(&tree, "", ""), found("", true));
        // Each of these opens README.md on Windows, and nothing on Linux or GitHub
        for (rel, on_disk) in [
            ("../../readme.md", "../../README.md"),
            ("../../README.md.", "../../README.md"),
            ("../../README.md ", "../../README.md"),
            ("../../Docs/backlog", "../../docs"),
            ("../../docs./backlog", "../../docs"),
        ] {
            assert_eq!(
                lookup(&tree, "docs/backlog", rel),
                Lookup::Spelled(on_disk.into()),
                "{rel}"
            );
        }
        for rel in [
            "../../README.md:secret",
            "../../README~1.MD",
            "CON",
            "../../nothing.md",
            "../../../README.md",
        ] {
            assert_eq!(lookup(&tree, "docs/backlog", rel), Lookup::Missing, "{rel}");
        }
        assert!(
            exactly(&tree, "readme.md")
                .unwrap_err()
                .contains("README.md is there")
        );
    }

    #[test]
    fn a_link_the_walk_leaves_out_is_said_with_why_and_one_it_follows_is_not() {
        let tree = Fake::new(&[("domain/a.py", "")]);
        assert!(unfollowed(&tree).unwrap().is_empty());
        tree.link("domain/lib", None);
        tree.link("domain/loop", Some("leads to domain, a directory it is in"));
        assert_eq!(
            unfollowed(&tree).unwrap(),
            ["domain/loop: leads to domain, a directory it is in"]
        );
    }

    #[test]
    fn line_endings_become_lf() {
        let tree = Fake::new(&[("a.md", "# A\r\nb\rc\n")]);
        assert_eq!(read_text(&tree, "a.md").unwrap(), "# A\nb\nc\n");
    }

    #[test]
    fn code_files_are_the_files_of_a_directory_by_its_exact_name() {
        let tree = Fake::new(&[
            ("domain/a.py", ""),
            ("domain/b.txt", ""),
            ("domains/c.py", ""),
        ]);
        let py = |name: &str| name.ends_with(".py");
        assert_eq!(code_files(&tree, "domain", py).unwrap(), ["domain/a.py"]);
        assert!(code_files(&tree, "Domain", py).unwrap().is_empty());
        assert!(code_files(&tree, "domain/a.py", py).unwrap().is_empty());
        assert_eq!(
            code_files(&tree, "", py).unwrap(),
            ["domain/a.py", "domains/c.py"]
        );
    }

    #[test]
    fn a_path_on_the_disk_is_found_only_by_its_exact_names() {
        // On Windows the operating system would open README.md by each of these; the listing has only its own name
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs/backlog")).unwrap();
        std::fs::write(dir.path().join("README.md"), "# Readme\n").unwrap();
        let disk = infrastructure::outbound::disk::Disk::new(dir.path());
        assert_eq!(
            lookup(&disk, "docs/backlog", "../../README.md"),
            Lookup::Found {
                path: "README.md".into(),
                is_dir: false
            }
        );
        for (rel, on_disk) in [
            ("../../readme.md", "../../README.md"),
            ("../../README.md.", "../../README.md"),
            ("../../Docs/backlog", "../../docs"),
        ] {
            assert_eq!(
                lookup(&disk, "docs/backlog", rel),
                Lookup::Spelled(on_disk.into()),
                "{rel}"
            );
        }
        for rel in ["../../README.md:secret", "../../README~1.MD", "CON"] {
            assert_eq!(lookup(&disk, "docs/backlog", rel), Lookup::Missing, "{rel}");
        }
    }
}
