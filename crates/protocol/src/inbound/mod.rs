//! Input ports: what an entry point asks of Rotproof, one method per command, with the data each takes and returns.
//! That data is plain (text, numbers and lists), with no `domain` type, so an entry point knows nothing of `domain`.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

/// What an entry point names in its help and its messages, as the rules give them.
#[derive(Debug, Clone)]
pub struct Names {
    /// The running version of Rotproof
    pub version: &'static str,
    /// Where a project declares its structure, from the root
    pub declaration: &'static str,
    /// Where the approvals of forbidden imports are, from the root
    pub approvals: &'static str,
    /// Where the baseline of violations is, from the root
    pub baseline: &'static str,
    /// The stack of a repository that keeps records only
    pub records_only: &'static str,
    /// The words the marker check fails on, joined as a sentence ("A, B or C")
    pub markers: String,
}

/// What `rotproof create` did.
#[derive(Debug, Default)]
pub struct Made {
    /// The files written, from the root, with `/`: made new or rewritten with a change
    pub written: Vec<String>,
    /// The files taken away, from the root: the list of who reads the shared units, once no unit is shared, and the
    /// page on the layers, once the project has no layers
    pub removed: Vec<String>,
    /// Documents left out of the index files: name -> why
    pub left_out: Vec<(String, String)>,
    /// The fields added to the declaration, as `name = value`
    pub added: Vec<String>,
    /// What was changed in a file that was there, from the root: the one change
    /// `rotproof create` makes to a file it wrote once (the members of a Rust workspace), as a line to tell
    pub changed: Vec<(String, String)>,
    /// What the stack does not have Rotproof write yet, and why
    pub not_written: Option<String>,
    /// The question the project has not answered, whether its agent reads Rotproof's guide, as lines to print: empty
    /// once it is answered
    pub question: Vec<String>,
}

/// What `rotproof init` did.
#[derive(Debug)]
pub enum Initialized {
    /// The declaration was written, at this path, with what came of the workspace of a monorepo: `None` when the
    /// project has none that Rotproof reads
    Declared(&'static str, Option<FromWorkspace>),
    /// Boxed: it holds what `rotproof create` made too, and is far the larger of the two
    Upgraded(Box<Upgraded>),
}

/// What a new declaration has of the packages of a workspace, from which its units are drafted.
#[derive(Debug, PartialEq, Eq)]
pub struct FromWorkspace {
    /// The file that lists the packages, at the root
    pub file: &'static str,
    /// The names of the units drafted, in the order of their tables. Empty when there is none, and the declaration then
    /// has the example it has in a project with no workspace
    pub units: Vec<String>,
    /// Each directory no unit was drafted for, from the root, and why
    pub left: Vec<(String, String)>,
    /// Why the file could not be read, when it could not
    pub unread: Option<String>,
}

/// What an upgrade of the project's files did.
#[derive(Debug, Default)]
pub struct Upgraded {
    /// The version the project's files were up to
    pub from: String,
    /// Each update applied, with the file it changed
    pub applied: Vec<(&'static str, &'static str)>,
    /// Each field of the declaration renamed, as `old to new`: a declaration written before a field had its name keeps
    /// its value under the new one
    pub renamed: Vec<String>,
    /// What each update that could not be applied leaves to a person
    pub by_hand: Vec<String>,
    /// How to move the project's code where the new version's layers want it, which no machine can do: said once,
    /// and it keeps nothing behind (`rotproof check` names what is not moved)
    pub moves: Vec<String>,
    /// What `rotproof create` would have done after the upgrade, without a layer; its `added` also holds the fields
    /// added with `files` (`files` itself when the declaration lacked it, and `declined`)
    pub made: Made,
    /// The rules Rotproof keeps in the project that it did not keep before, each by the sentence that names it in the
    /// guide: what the project's own documents say of a rule may not hold any more, and no check reads that
    pub rules_added: Vec<String>,
    /// The rules that say something else than before, or say it in other words, in the same way
    pub rules_changed: Vec<String>,
    /// The rules of the records that this upgrade only says in fewer words, in the same way; `rules_changed` holds none
    /// of them
    pub rules_shortened: Vec<String>,
    /// The rules Rotproof keeps in the project no more, in the same way
    pub rules_removed: Vec<String>,
    /// Whether `files` was set to the running version
    pub files_set: bool,
    /// The knowledge document of the units, from the root, written as a draft: the project declares units, and no
    /// document follows them
    pub drafted: Option<String>,
    /// Why that document was not drafted, when it would have been: it cannot be written without an area to tag it
    /// with
    pub not_drafted: Option<String>,
    /// Each knowledge document, from the root, with the key of the units of the declaration it was pinned at again: it
    /// pinned them as Rotproof hashed them before, on how their tables were written, and the declaration says of them
    /// what it said then
    pub repinned: Vec<(String, String)>,
    /// What is out of date in the map of the project's own `AGENTS.md` against the layers the declaration has: a layer
    /// with no row, a row for a layer declared absent. Said on every run until it is fixed, and it fails nothing: the
    /// file is the project's
    pub stale_map: Vec<String>,
}

/// One broken rule: which check found it, and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The heading the finding is printed under. Fixed for most checks; built for those that name what they found
    pub check: Cow<'static, str>,
    pub detail: String,
}

/// One warning: which check raised it, and what it says. A warning is printed on every run and fails nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// The heading the warning is printed under, without the count and the words that say it fails nothing, which
    /// the entry point adds
    pub check: Cow<'static, str>,
    pub detail: String,
}

/// A comment that keeps the first marker of the marker check with the reference of the issue that tracks the work, in a
/// project that declares `todo_link`. It is no finding: it is listed on every run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedTodo {
    /// The file, from the root
    pub path: String,
    /// Counted from 1
    pub line: usize,
    /// The reference as written: `#123` for a number, `ABC-123` for a key
    pub reference: String,
}

/// A file to move next, and the layers it could go in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovingFile {
    /// From the root, with `/`
    pub path: String,
    /// The layers and levels in which the direction check would pass it and, in Python and TypeScript, the check of
    /// the I/O of the inner layers would too, innermost first, as a finding names a place; none when empty. `None`:
    /// every one there is, as nothing it imports, does, or is imported by says against any
    pub candidates: Option<Vec<String>>,
    /// Why none passes, when one of its imports fails wherever it goes
    pub barred: Option<String>,
}

/// What `rotproof check` says of the code in the paths the declaration lists in `moving`, which no check judges: how
/// much there is, and which files to move first. It is no finding, and fails nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moving {
    /// How many files are moving
    pub total: usize,
    /// Whether the files were put in an order. False for a language whose files' imports are not read: they are
    /// counted, and none is named
    pub ordered: bool,
    /// The files to move next, in groups: a file that imports no other file still moving alone, or the files that
    /// import each other, which are moved together
    pub next: Vec<Vec<MovingFile>>,
    /// How many files wait for no other file still moving and are not named in `next`
    pub more: usize,
}

/// How `rotproof check` read the references between templates, in a project whose `ui` holds one. It is no
/// finding: it is said on every run, so that a reader knows what the check assumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Templates {
    /// The template languages and the versions the references are read as: "Jinja2 3 and Django 5/6"
    pub read_as: String,
    /// One line for each unit whose references are not judged, or not read as a language, and why
    pub not_judged: Vec<String>,
}

/// How many files `rotproof check` read as tests, in a stack that tells a test by its name. It is no finding: it is
/// said on every run, so that a reader sees what the names matched, and notices when they matched nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestFiles {
    /// How many source files are read as tests, outside `unchecked` and `moving`
    pub count: usize,
    /// What makes a file a test, as the layout writes it: `*.test.*`, `__tests__/`
    pub patterns: Vec<String>,
}

/// What kind of part of the code a [`Size`] row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A layer, whole: its levels are in it
    Layer,
    /// A level of a layer, counted again inside its layer's row
    Level,
    /// The entry files, which are no layer
    Entry,
    /// The code in the paths `moving` lists
    Moving,
    /// The code in the paths `unchecked` lists
    Unchecked,
}

/// A file and how many lines of code it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Longest {
    pub path: String,
    pub lines: usize,
}

/// How much code one part of a project holds: its files that are code and no test, and their lines of code (without
/// blank lines, comments, docstrings and tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Size {
    /// A layer or level as the declaration names it (`domain`, `ui.pages`), or `entry`, `moving` or `unchecked`
    pub name: String,
    pub part: Part,
    pub files: usize,
    pub lines: usize,
    /// The files of a layer with the most lines, longest first. Empty for any other part
    pub longest: Vec<Longest>,
}

/// What the files of a layer define: how many functions (a free function or a method with a body) and how many types
/// (a class, struct, enum, union, interface, type alias or trait).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Defined {
    pub functions: usize,
    pub types: usize,
}

/// How many of one layer's files import another, or code in `unchecked` or `moving`, of those its row of `Size` counts
/// that hold a line of code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportShare {
    /// The layer whose files are counted, as a layer is named in `Size`
    pub from: String,
    /// The layer they import, or `unchecked` or `moving`
    pub to: String,
    /// How many of the files of `from` import `to`
    pub importing: usize,
    /// How many files of `from` hold a line of code
    pub of: usize,
}

/// The size of the code of one unit of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitSizes {
    /// The root of the part the unit is in, as the declaration writes it (`ui`, `.`): empty for a project that declares
    /// no part
    pub part: String,
    /// The unit's name: empty for a project that declares no unit
    pub name: String,
    /// The layers (each followed by its levels), then the entry files, `moving` and `unchecked`
    pub parts: Vec<Size>,
    /// What the files of `domain` define, when the unit has a `domain` there
    pub domain_defines: Option<Defined>,
    /// The shares of the files of each layer that import another layer or code that no check reads. `None` when they
    /// were not collected (the imports of a Rust project's files are not read, and `rotproof check` does not read
    /// them), told from an empty list, which is collected and has nothing to say
    pub imports: Option<Vec<ImportShare>>,
}

/// The size of the code of a project, per unit, as `rotproof sizes` prints it and `rotproof check` sums it up. Empty
/// for a repository of records only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sizes {
    pub units: Vec<UnitSizes>,
}

/// What `rotproof check` found.
#[derive(Debug, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// Where the page on the layers says in full the rules a finding breaks, one line for each rule, by the heading the
    /// finding is printed under: said once, after the findings of the heading. Only the checks of the layers have
    /// them, and only while the page is the one the running version writes, whose lines they count
    pub in_full: BTreeMap<String, Vec<String>>,
    /// The check that did not run, and why: the structure check says it of the layers of a repository of records only
    pub skipped: Option<String>,
    /// Whether the tree was checked against a stack's layers (not for `stack = "none"`)
    pub layers_checked: bool,
    /// Every forbidden import that was approved, as printed on every run: one line per entry that approves something
    pub approved: Vec<String>,
    /// How many baseline entries remain, as one line said on every run apart from the findings and the warnings,
    /// failing nothing. `None` when the project has no baseline
    pub baseline: Option<String>,
    /// Every comment that keeps the first marker with the reference of an issue, sorted by path and then by
    /// line: printed on every run apart from the findings and the warnings, and failing nothing. Empty unless the
    /// declaration has `todo_link`
    pub linked: Vec<LinkedTodo>,
    /// The code that is not in a layer yet, printed on every run apart from the findings and the warnings. `None`
    /// unless the declaration lists a path in `moving`
    pub moving: Option<Moving>,
    /// Every import from the code of an inner layer (domain, protocol, application, presentation) into a path of
    /// `unchecked` or `moving`, which no check judges, one line each as `file:line imports <import>, in a path of
    /// <field>`, in the order of the file and the line: said on every run apart from the findings and the warnings,
    /// failing nothing. Empty when there are none
    pub outside: Vec<String>,
    /// How the references between templates were read, said on every run apart from the findings and the warnings.
    /// `None` unless the project's `ui` holds a template, in a layout that reads them
    pub templates: Option<Templates>,
    /// How many files were read as tests, said on every run apart from the findings and the warnings. `None` unless
    /// the stack tells a test by its name (TypeScript)
    pub tests: Option<TestFiles>,
    /// The share of the lines of code each layer holds, said on every run apart from the findings and the warnings,
    /// failing nothing. `None` for a repository of records only
    pub sizes: Option<Sizes>,
    /// The methods the net of method names leaves out because the project defines one of the same name and number of
    /// parameters, as one line said on every run apart from the findings and the warnings, failing nothing. `None` when
    /// the project defines none that the net judges
    pub io_net: Option<String>,
    /// Every warning, in the order it is printed, each kind under its own heading: a knowledge document whose
    /// `stale_after` has come, with what to do, and a comment that may make the type checker check less
    /// (`# pyright: basic`), as `path:line` and the line under it
    pub warnings: Vec<Warning>,
    /// What is said on every run of each part of a project that declares parts, in place of the lines above that hold
    /// one part's (`moving`, `outside`, `templates`, `tests`, `sizes` and `io_net`), which such a project leaves empty.
    /// Empty for a project that declares none
    pub parts: Vec<PartLines>,
}

/// What `rotproof check` says on every run of one part of a project that declares parts, apart from the findings: the
/// lines [`Report`] has for a project of one stack, each about this part alone.
#[derive(Debug, Default)]
pub struct PartLines {
    /// The root of the part, as the declaration writes it: `ui`, `.`
    pub part: String,
    pub moving: Option<Moving>,
    pub outside: Vec<String>,
    pub templates: Option<Templates>,
    pub tests: Option<TestFiles>,
    pub sizes: Option<Sizes>,
    pub io_net: Option<String>,
}

/// What `rotproof index` did.
#[derive(Debug, Default)]
pub struct Indexed {
    /// The files written, from the root
    pub written: Vec<String>,
    /// The files taken away, from the root: the list of who reads the shared units, once no unit is shared
    pub removed: Vec<String>,
    /// Documents left out of the index files: name -> why
    pub left_out: Vec<(String, String)>,
}

/// One key of a document's `follows` whose code is not as pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    /// The document's file name in `docs/knowledge/`
    pub doc: String,
    pub key: String,
    pub pinned: String,
    /// Its hash now: `None` when it is gone. `Err` when it cannot be read
    pub now: Result<Option<String>, String>,
}

/// What `rotproof follows` pinned in a knowledge document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    /// The document's file name in `docs/knowledge/`
    pub doc: String,
    /// Each key: its hash as pinned before (`None` when it was added), and as the code is now
    pub keys: Vec<(String, Option<String>, String)>,
    /// Whether the document was written: not when every key was pinned as it is now
    pub written: bool,
}

/// A new knowledge document, as `rotproof new` is asked for it.
#[derive(Debug, Clone, Default)]
pub struct NewDocument {
    /// The file's name in `docs/knowledge/` without `.md`
    pub slug: String,
    /// The area it is tagged with. `None`: the only area the declaration lists
    pub area: Option<String>,
    /// Whether it is an alarm, which gets `# When` and `# Do`
    pub alarm: bool,
    /// The strings of an alarm's `match`
    pub matches: Vec<String>,
}

/// What `rotproof new` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// The document, from the root, with `/`
    pub path: String,
    /// The area it is tagged with
    pub area: String,
}

/// One entry of the log, as `rotproof log` is given it.
#[derive(Debug, Clone, Default)]
pub struct LogEntry {
    /// The task
    pub title: String,
    /// The task's issue, `owner/repo#n`, when it has one
    pub issue: Option<String>,
    /// What went wrong, the cause and the workaround; `None` when nothing did. At least one
    pub problems: Vec<String>,
    /// What to do differently next time, and where it was recorded if it became a rule. At least one
    pub lessons: Vec<String>,
}

/// What `rotproof log` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logged {
    /// The log, from the root, with `/`
    pub path: String,
    /// The day the entry is under, as the clock gives it: `YYYY-MM-DD`
    pub day: String,
}

/// An approval `rotproof approve --prune` removed: what it kept, and in which file, or in which units for a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrunedEntry {
    pub import: String,
    pub from: String,
}

/// A copy of a function `rotproof approve` kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCopy {
    /// The approvals file, from the root
    pub path: String,
    /// What the entry names: the units the copy is kept apart in, or the functions that change together
    pub named: Vec<String>,
    /// The copy as `rotproof check` said it before
    pub was: Vec<String>,
}

/// What `rotproof baseline` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baselined {
    /// The baseline file, from the root
    pub path: String,
    /// How many entries it holds: each a file and an import, whatever lines it is on
    pub entries: usize,
}

/// What `rotproof baseline --prune` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselinePruned {
    /// The entries removed
    pub removed: Vec<PrunedEntry>,
    /// `count` before and after, which is the number of entries left
    pub count: (usize, usize),
}

/// Every command of Rotproof, on the project at `root`. `Err` is what to say when a file cannot be read or written,
/// or a command cannot do its work.
pub trait Commands {
    /// What the entry point names in its help and its messages.
    fn names(&self) -> Names;
    /// Write the declaration for `stack` and `ui`, or upgrade the project's files to the running version.
    fn init(
        &self,
        root: &Path,
        stack: Option<&str>,
        ui: Option<&str>,
    ) -> Result<Initialized, String>;
    /// Make what the declaration names and the tree lacks; layers only when `yes`. `install` names where a project that
    /// declares parts of more than one stack installs Rotproof from.
    fn create(&self, root: &Path, yes: bool, install: Option<&str>) -> Result<Made, String>;
    /// Every broken rule.
    fn check(&self, root: &Path) -> Result<Report, String>;
    /// How many lines of code each layer, level and unit holds, and the files with the most. Empty for a repository of
    /// records only.
    fn sizes(&self, root: &Path) -> Result<Sizes, String>;
    /// The guide of `stack`, with the layers of `ui` when it is named too, or of the stack the project declares; the
    /// page on the layers in its place when `layers`.
    fn guide(
        &self,
        root: &Path,
        stack: Option<&str>,
        ui: Option<&str>,
        layers: bool,
    ) -> Result<String, String>;
    /// Write every index file, and find the items to measure again now.
    fn index(&self, root: &Path) -> Result<Indexed, String>;
    /// The findings an approval of `import` by `file` would keep, as `rotproof check` says them. `Err` when the import
    /// is not forbidden, or is approved already.
    fn pending(&self, root: &Path, file: &str, import: &str) -> Result<Vec<String>, String>;
    /// The name to sign an approval with: git's `user.name`, when it is set.
    fn user_name(&self, root: &Path) -> Option<String>;
    /// Keep each import of `imports` by `file`, approved now by `by` for `reason`, one entry for each, written at once.
    /// The path of the file written.
    fn approve(
        &self,
        root: &Path,
        file: &str,
        imports: &[String],
        reason: &str,
        by: &str,
    ) -> Result<String, String>;
    /// Keep the copy of a function whose key is `copy` apart, approved now by `by` for `reason`: each of its functions
    /// may change alone. `Err`, writing nothing, when there is no such copy, it is kept already, or it stands twice
    /// in one of two units.
    fn keep_apart(
        &self,
        root: &Path,
        copy: &str,
        reason: &str,
        by: &str,
    ) -> Result<KeptCopy, String>;
    /// Say of the copy whose key is `copy`, a function in each of two parts or more, that its functions change
    /// together, for `reason`. `Err`, writing nothing, when there is no such copy, it is kept already, two of the
    /// functions are in one part or are not the same, or an entry that names one of them names another that is there
    /// still.
    fn keep_together(&self, root: &Path, copy: &str, reason: &str) -> Result<KeptCopy, String>;
    /// Remove every approval that matches no forbidden import, and the units that hold a copy kept apart no more.
    fn prune(&self, root: &Path) -> Result<Vec<PrunedEntry>, String>;
    /// Freeze every violation there is that no approval covers, once, in the baseline file. `Err`, writing nothing,
    /// when the file is there, `moving` lists a path, or there is none to freeze.
    fn baseline(&self, root: &Path) -> Result<Baselined, String>;
    /// Remove every baseline entry that matches no forbidden import and no copy, and lower `count` to the entries left.
    fn prune_baseline(&self, root: &Path) -> Result<BaselinePruned, String>;
    /// Pin each of `keys` in the knowledge document `document` names, at its hash now: all of them, or none.
    fn pin(&self, root: &Path, document: &str, keys: &[String]) -> Result<Pinned, String>;
    /// Write a new knowledge document with its frontmatter and nothing else but an alarm's two headings, the
    /// `description` empty so that the check fails until it is written, and no `follows`. `Err`, writing nothing, when
    /// the slug is not one, the file is there already, or the area is not one.
    fn start(&self, root: &Path, document: &NewDocument) -> Result<Started, String>;
    /// Add `entry` to `docs/log.md`, at the top under the heading of today, the day the clock gives, made when it is
    /// not there. `Err`, writing nothing, when a field is empty or not in the form the log has it, there is no log, or
    /// a rule the log kept would be broken by the entry.
    fn log(&self, root: &Path, entry: &LogEntry) -> Result<Logged, String>;
}
