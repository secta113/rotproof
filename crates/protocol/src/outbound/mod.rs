//! Output ports: the interfaces to the outside that `application` calls and `infrastructure.outbound` implements.
//! Each has only the methods `application` calls.
//!
//! Paths are from the root, with `/`, and "" is the root. A check never asks the operating system itself: it takes a
//! [`Tree`], which the disk implements on the file system and the tests implement in memory.

use std::io;
use std::path::Path;

use domain::bodies::Body;
use domain::code::{Import, Manifest, Source};
use domain::definitions::Definition;
use domain::dependencies::Listing;
use domain::landing::Aliases;
use domain::layers::Language;
use domain::schema::Time;
use domain::written::Outside;

/// The files of a project, as a check reads them.
pub trait Tree {
    /// The text of the file at `path`, as it is stored. `InvalidData` when it is not UTF-8.
    fn read(&self, path: &str) -> io::Result<String>;
    /// The entries of the directory `dir`: each name, and whether it is a directory. An error when `dir` cannot be
    /// read as a directory.
    fn entries(&self, dir: &str) -> io::Result<Vec<(String, bool)>>;
    /// Every file in `dir` and below, except the ones the project's own `.gitignore` files exclude and hidden ones.
    ///
    /// Only the `.gitignore` files inside the project count. A global excludes file, `.git/info/exclude` and a
    /// `.gitignore` above the root differ from one machine to another, and would hide code on one machine that fails on
    /// another.
    ///
    /// The paths, from the root with `/`, come in the byte order of the whole path (as `String` compares), whatever
    /// order the file system lists them in, so what a check finds file by file is printed in the same order on every
    /// machine. A check relies on this and does not sort again.
    ///
    /// A link is followed: a file it leads to is a file where the link is, and the files of a directory it leads to
    /// are files below the link, so the code a link brings into a layer is read as the layer's. A file that two
    /// paths lead to is listed at both. A link that cannot be followed is left out, and `links` names it.
    fn files(&self, dir: &str) -> io::Result<Vec<String>>;
    /// Every link the walk of `files` meets in `dir` and below, in the byte order of their paths, each with why it
    /// is left out of the walk, or `None` when it is followed: one that leads to a directory it is in would be
    /// walked without end, and one that leads to nothing, to itself or into a circle of links has nothing to read. A
    /// link the walk does not come to (in what `.gitignore` excludes, or hidden) is not named, as nothing reads it. A
    /// tree that holds no link has none.
    fn links(&self, _dir: &str) -> io::Result<Vec<(String, Option<String>)>> {
        Ok(Vec::new())
    }
    /// Whether the project's own `.gitignore` files exclude the file or directory at `path`, hidden or not: whether
    /// `files` would leave it out if it left out no hidden file. `false` for a path that is not there under its exact
    /// name, as `files` names it (Windows finds `LIBS` where `libs` is; it is not there here). The same `.gitignore`
    /// files as `files` reads, so the answer is the same on every machine that has the path.
    fn ignored(&self, path: &str) -> bool;
    /// Whether the project's own `.gitignore` files leave out `path`, whether it is there or not: for a path that is
    /// there, what `ignored` says; for one that is not, the `.gitignore` files of the directories above it that are
    /// there, matched against it as a directory and as a file, the deepest that matches deciding. So code a build
    /// generates and git ignores is told the same before the build, as on a fresh checkout, and after it.
    fn ignores(&self, path: &str) -> bool;
    /// Where the path `rel`, named from the directory `dir`, lands as the operating system resolves it: from the root,
    /// or `None` when it lands nowhere or outside the root. On Windows, another case, dots and spaces at the end and
    /// short names land too; links are followed everywhere.
    fn landed(&self, dir: &str, rel: &str) -> Option<String>;
    /// What the operating system finds at `path`, as it reads names (on Windows, in any case): `Some(true)` for a
    /// directory, `Some(false)` for a file, `None` for nothing.
    fn found(&self, path: &str) -> Option<bool>;
    /// Where writing the file or directory `path` (from the root) would land, when a link takes it out of the root: a
    /// directory on the way, or `path` itself. A link that is there is judged by where the operating system resolves
    /// it, and one whose target is not there yet by where it points, as a write would make what it names; a path not
    /// there yet lands where the directory it would be made in is. `None` when it lands inside the root. A tree that
    /// holds no link has none.
    fn outside(&self, _path: &str) -> Option<Outside> {
        None
    }
}

/// The files a command writes into a project. Each refuses, writing nothing, a path that [`Tree::outside`] says a
/// link takes out of the root: the last guard for a path no command checked before it wrote.
pub trait Writer {
    /// Write `text` to the file at `path`, making the directories it sits in.
    fn write(&self, path: &str, text: &str) -> io::Result<()>;
    /// Make the directory `dir`, and the ones it sits in.
    fn make_dir(&self, dir: &str) -> io::Result<()>;
    /// Remove the file at `path`: a link there is removed, not what it leads to, so only the directory it is in is
    /// judged. Only `rotproof index` and `rotproof create` remove, the list of who reads the shared units once no unit
    /// is shared.
    fn remove(&self, path: &str) -> io::Result<()>;
}

/// The readers of code: the port the checks read code through.
pub trait Parsers {
    /// A Python file, whose path from the root of its project (a part's root, for a part: `Declared::in_project`) names
    /// the package its relative imports start from: every module it imports, as parts, and in `forms` how each was
    /// written (the module and the name it takes). The path is also what a reader that remembers keys the file by, so
    /// every check passes the same one.
    fn python(&self, source: &str, path: &str) -> Source<Vec<String>>;
    /// The outline of a file of `language`, whose path from the root is `path`: every definition in it, each with its
    /// names from the outermost and the range of its source, from its first decorator or attribute to its end.
    /// Which key names a definition, and how the pieces of a name are joined, is the rule of
    /// `domain::definitions::selected`, the same for every language. `Err` with the line of the first error and
    /// what the parser says when the file cannot be parsed far enough to read any definition in it.
    fn outline(
        &self,
        language: Language,
        source: &str,
        path: &str,
    ) -> Result<Vec<Definition>, (usize, String)>;
    /// The body of every function of a file of `language`, wherever it is written, as tokens that say the same of every
    /// language (`domain::bodies`): what the check of copies compares. `path` is the file's from the root. A test in
    /// Rust gives none. `Err` with the line of the first error and what the parser says when there is one, though it
    /// reads on: a function it lost would be a copy that is gone.
    fn bodies(
        &self,
        language: Language,
        source: &str,
        path: &str,
    ) -> Result<Vec<Body>, (usize, String)>;
    /// A TypeScript or JavaScript file, whose path from the root says how to read it: every specifier it imports, with
    /// the names it takes from each.
    fn typescript(&self, source: &str, path: &str) -> Source<Import>;
    /// The aliases of the TypeScript project in `tree` that starts at the directory `home` ("" for the root of the
    /// repository, a part's root otherwise), from its `tsconfig*.json` files, and the packages of its units, from the
    /// `package.json` in each of `roots` (directories from the root). An error is a file that cannot be read at all.
    fn typescript_aliases(
        &self,
        tree: &dyn Tree,
        home: &str,
        roots: &[String],
    ) -> io::Result<Aliases>;
    /// A crate's `Cargo.toml`, or `Err` with the line of the first error and what the parser says.
    fn manifest(&self, source: &str) -> Result<Manifest, (usize, String)>;
    /// What the manifest of a package of `language` lists as dependencies, and its package's name: a `pyproject.toml`,
    /// a `package.json` or a `Cargo.toml`. `Err` with the line of the first error and what the parser says.
    fn listing(&self, language: Language, source: &str) -> Result<Listing, (usize, String)>;
}

/// A project's files, read and written: what a command that writes takes.
pub trait Files: Tree + Writer {
    /// The name of the project's root directory, which the files Rotproof writes once are named after.
    fn name(&self) -> Result<String, String>;
}

/// The machine a command runs on: the project at a root, the readers of code, git's `user.name` and the clock.
pub trait Machine {
    /// The files of the project at `root`.
    fn files(&self, root: &Path) -> Box<dyn Files>;
    /// The readers of code.
    fn parsers(&self) -> &dyn Parsers;
    /// git's `user.name` in the repository at `root`, when it is set.
    fn user_name(&self, root: &Path) -> Option<String>;
    /// The time now, with the machine's offset from UTC.
    fn now(&self) -> Time;
}
