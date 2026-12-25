//! The command line: `rotproof init`, `rotproof create`, `rotproof check`, `rotproof approve` (which keeps a
//! forbidden import for a reason it is given), `rotproof baseline` (which freezes the violations there are, once),
//! `rotproof guide`, `rotproof index`, `rotproof follows`, `rotproof new` (which starts a knowledge document),
//! `rotproof log` (which adds an entry to the log) and `rotproof sizes` (the lines of code each layer holds), and the
//! help that leads from one to the next. Each command is a call of an input port of `protocol.inbound`; what it
//! prints and how it exits are decided here. A command line that names `stop-hook` or `time-hook`, the hooks Rotproof
//! wrote into a project's Claude Code settings before 1.0, says they are gone and exits 1; no command of that name
//! is left.
//!
//! `rotproof check` prints, in this order: the approvals, one line for the baseline, the comments tied to an issue
//! (a list of its own), what it says of the code on every run (`said_of_code`: the code that is moving, what the inner
//! layers read outside the layers, how the templates were read, how many files were read as tests, the shares of the
//! layers, the method net), the warnings, then the findings. The lines of the lists and the warnings are made in
//! `lines.rs`, those of the shares in `sizes.rs`. In a project that declares parts, `said_of_code` runs for the
//! project and once for each part of `Report::parts`, and each line that starts a block of a part is led by
//! `part <root>: `. `rotproof create` and `rotproof init` ask whether the agent reads the guide, and exit 2 on it. The
//! text after the commands and the long help of `check`, whose `{markers}` are filled in here, are in `help.rs`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use protocol::inbound::{
    BaselinePruned, Baselined, Commands, FromWorkspace, Initialized, KeptCopy, LogEntry, Made,
    Names, NewDocument, PartLines, Upgraded,
};

use super::help::{ALARM_QUESTIONS, CHECK_HELP, QUESTIONS, START};
use super::lines::{
    linked_lines, moving_lines, outside_lines, template_lines, test_line, warnings,
};
use super::out::{self, say, tell};
use super::{counted, sizes};

/// Keeps a project's structure from drifting while LLMs and people change it: the layers (which part of the code may
/// import which) and the records that keep the code's reasons (knowledge pinned to the code, and the log, in docs/).
#[derive(Parser)]
#[command(name = "rotproof", version, about, after_help = START)]
struct Cli {
    /// The repository root; the records are in `<root>/docs`
    #[arg(long, default_value = ".")]
    root: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write .config/rotproof.toml for a stack; run again after upgrading Rotproof, to update the project's files
    ///
    /// Without a declaration, writes only the declaration, with every field and what it means, so the layers the
    /// project does not want are listed in absent before anything is made; then edit it and run `rotproof create`.
    /// In a monorepo, it drafts a [[unit]] in it for each package that holds code, in force, and says which it left
    /// out and why: with typescript the packages in packages of pnpm-workspace.yaml, or else in workspaces of
    /// package.json, and with python those in [tool.uv.workspace] of pyproject.toml. With rust it drafts none: a unit
    /// is a directory of crates, one for each layer, and a crate of a workspace is no unit until it is split so.
    /// With one, it is the whole upgrade of Rotproof: it applies every update a newer Rotproof brings to the files
    /// `rotproof create` wrote once (such as a hook or a rule taken out of .claude/settings.json), except the ones the
    /// declaration lists in declined, does what `rotproof create` does after an upgrade without making a layer, and
    /// sets files in the declaration to this version, adding declined = [] when the declaration lacks it. It names
    /// every field it adds to the declaration, as `rotproof create` does, and never changes its other values but what
    /// `rotproof create` adds to allowed for a kind of validated_types. What an
    /// update cannot do without a person, it says, leaves files as it was, and exits 2. It never moves a record, and
    /// rewrites none but a pin of the units (below). Crossing 0.4.0, which builds the layer table on the onion
    /// architecture, it says where the code of the
    /// layers that are gone (handler, utils) and the ports go, and moves no code: `rotproof check` names what is left
    /// until it is moved. Crossing 1.0.0-rc.3, which splits the UI into the view (ui) and the state of the screens
    /// (presentation) and declares the UI, the refresh adds ui_design to the declaration ("atomic" when ui/ is there,
    /// "none" otherwise), and it says to make presentation, what moves out of ui, and to take ui out of absent once
    /// ui_design is "none", and moves no code either. A declaration that names the field ui, as one written before
    /// 2.0.0-rc.2 does, has it renamed ui_design, its value and comments kept. Crossing 2.0.0-rc.2, from which a
    /// Python project is locked, it says what to list in pyproject.toml, to lock and to change in CI, and edits none of
    /// those files. In a project that declares units and has no knowledge document that follows them, it drafts
    /// docs/knowledge/units.md once, or says why it cannot (no area to tag it with), whether or not files is up to
    /// this version already: when it is, it says so first, and what it writes is what the project lacked. In a new
    /// project, that is the first run after `rotproof create`, which drafts none. A knowledge document that pinned the
    /// units of the declaration as a Rotproof before 2.0.0-rc.5 hashed them, on how their tables were written, is
    /// pinned at them again as they are hashed now, on every run, while the declaration says of them what it said
    /// then; one over units that changed since is left as it is, for `rotproof check` to fail until it is read again.
    /// Where it writes .rotproof/AGENTS.md or .rotproof/layers.md again, it names each rule that was added, changed or
    /// removed, for what the project's own documents say of it to be corrected, which no check reads.
    /// In a project that declares parts
    /// it upgrades each part as a project of its stack, says what an update asks of a stack for each part of it, and
    /// drafts the document of the units of every part, which follows their [[part.unit]] tables; it never changes a
    /// stack or a UI, and leaves the workflow and the README.md of a project of several stacks to `rotproof create
    /// --install` when they are not there. When the map under `## Map` in the
    /// project's own AGENTS.md lacks a layer that is there or names one declared absent, it says so in a note and
    /// leaves the file as it is. Exits 2 too for an unknown stack or UI, a stack or UI other than the declared one, or
    /// a file that cannot be read or written.
    Init {
        /// python, typescript, rust, or none (records only). Needed when there is no declaration yet; refused for a
        /// project that declares parts, whose stacks are each part's
        #[arg(long)]
        stack: Option<String>,
        /// The UI, which picks the layers of the screens: atomic (the view in ui, by atomic design, and the state of
        /// the screens in presentation; in python a view may also be a template file in ui, which a route renders) or
        /// none (no screens). Needed with python and typescript when
        /// there is no declaration yet; rust offers only none; refused for a project that declares parts. The field is
        /// ui_design; --ui is the same flag
        #[arg(long = "ui-design", alias = "ui", value_name = "UI")]
        ui: Option<String>,
    },
    /// Make the layers that .config/rotproof.toml declares and the tree lacks, and the records skeleton in docs/
    ///
    /// Makes only what is missing: each layer neither present nor declared absent, docs/knowledge/, docs/log.md, and
    /// the project's files
    /// (README.md, .gitignore, .gitattributes,
    /// a CI workflow that installs the pinned Rotproof (from the lock file of the project, with the tool that made it,
    /// uv's when there is none, for python, whose pyproject.toml pins Rotproof in dev of [dependency-groups]; from npm
    /// with the pin package.json holds for typescript, which the project adds, and from the GitHub Release for rust and
    /// none), and for rust the workspace's Cargo.toml and, only with it, the entry file src/main.rs), each when it
    /// does not exist.
    /// A Python project's lock file is the one thing it does not write: a tool makes it, and `rotproof check` fails
    /// until one is committed.
    /// Makes, too, each entry file that a [[unit]] declares and the tree lacks, and in python and typescript the
    /// manifest at each unit's root that is not there (a pyproject.toml or a package.json named for the unit, for the
    /// directory of a root units share, or for the project at its root, with no dependencies), never over one that is.
    /// Rewrites the files Rotproof generates: .rotproof/AGENTS.md (the rules it keeps), .rotproof/layers.md (each rule
    /// of the layers in full, when the project has layers), .rotproof/running.md (how to
    /// upgrade Rotproof and when to run each command), .rotproof/readers.md (who reads
    /// each shared unit, when a unit is shared), and docs/index.md and the
    /// index and the rules of docs/knowledge/. Takes away .rotproof/layers.md once the project has no layers, and
    /// .rotproof/readers.md once no unit is shared. Adds the fields the declaration lacks, keeping its comments and
    /// values, and, in Python, the package of each kind validated_types names to allowed for protocol.inbound when it
    /// is not allowed there, saying each. Never overwrites another file, and never moves or deletes one, except that in
    /// a rust project it adds the crates it makes to the members of the workspace in Cargo.toml when none names them,
    /// and replaces the member `crates/*` with the crates it matched when it would match a directory that has no
    /// Cargo.toml, as a unit's does, and says each change. Run it when a project starts, and after editing the
    /// declaration; after upgrading Rotproof, `rotproof init` does what it does, without making a layer.
    /// Makes layers only with --yes: without it, a run that would make one lists them, writes nothing and exits 2, so
    /// the layers the project does not have are declared absent first. Exits 2 too when the declaration cannot be read
    /// or a file cannot be written.
    /// In a project that declares parts ([[part]], one for each stack of a repository whose code is in more than one),
    /// it makes each part's layers, entry files, manifests and the files its stack's layout writes at its root under
    /// the part's root, as for a project of that stack, writes one .rotproof/AGENTS.md with a section of the layers
    /// for each stack, and gives .gitignore the lines of each stack once. Rotproof is installed as the project chooses:
    /// where the parts are all of one stack, from the channel of that stack; where they are of several, --install
    /// names it when .github/workflows/ci.yml or README.md is not there yet, and without it the run says so, writes
    /// nothing and exits 2. The pin goes in the manifest of the part at the root of the stack the channel pins in, or
    /// the first part of it.
    Create {
        /// Make the layers that are neither present nor declared absent
        #[arg(long)]
        yes: bool,
        /// Where a project that declares parts of more than one stack installs Rotproof from: uv, poetry, pdm or pip (a
        /// Python part's pyproject.toml pins it, and that tool installs from its lock file), npm (a TypeScript part's
        /// package.json pins it) or release (the GitHub Release, pinned in the workflow). Refused for a channel no
        /// part can pin in, and for a project that declares no part or parts of one stack; a workflow that is there
        /// is the project's, and is left as it is
        #[arg(long, value_name = "CHANNEL")]
        install: Option<String>,
    },
    /// Check the layers and the records, and exit non-zero when one breaks the rules
    // Its long help is CHECK_HELP, which `command` puts in
    Check,
    /// Print how many lines of code each layer holds, in each unit, and the longest files of each layer
    ///
    /// Counts the lines of code of the code files in the layers and levels of each unit, the entry files, and the code
    /// in the paths of moving and of unchecked, each of the last two as a row of its own, without blank lines, comment
    /// lines (a Python docstring is one) and tests: in Python what is in tests/, in TypeScript the files `rotproof
    /// check` reads as tests, in Rust the items under #[cfg(test)] and the files of a #[cfg(test)] mod x;. A line that
    /// holds code and a comment is a line of code. For each unit it prints the files read, the lines and the share of
    /// the unit's lines of code (in whole percent, `<1%` for some that rounds to none), a row for each level under its
    /// layer, the layers with the most lines first; then, for each layer, its three longest files. Says, too, when a
    /// domain defines types and no function (a method is a function). It prints, too, for each layer, how many of its
    /// files import each other layer its table lets it import, or code in unchecked or moving (the share of its files
    /// that hold a line of code, whole percent, and the count; in Rust a file imports a crate of its manifest's
    /// [dependencies] its code names outside its tests), which `rotproof check` does not. It prints facts and judges
    /// none: which share is too little or too much is for the reader to say, and `rotproof check` prints the shares of
    /// the layers on every run, in one line. Writes nothing and fails nothing. Exits 2 when the declaration cannot be
    /// read or a file cannot be read at all, one the direction check reads too included (pyproject.toml and the
    /// templates, tsconfig*.json and package.json, Cargo.toml), and says there is nothing to measure for a repository
    /// of records only. In a project that declares parts, the units of each part come under a line `part <root>:`.
    Sizes,
    /// Print the rules Rotproof keeps for a stack, the text of .rotproof/AGENTS.md, writing nothing
    ///
    /// Prints the guide of the stack and the UI the project declares (of all its parts, when it declares some), or of
    /// the stack named with --stack, which needs no project: the layers of the stack with where each lives and what it
    /// may import, each rule of the layers in one sentence, the rules of the records and where the pages on the layers
    /// and on running Rotproof are. The same text `rotproof create` writes to .rotproof/AGENTS.md (with --stack, for a
    /// project that declares no unit). With --stack, --ui-design picks the UI, as for `rotproof init` (with python and
    /// typescript, atomic or none; the layers of the fullest UI the stack offers without it). With --layers, prints
    /// the page on the layers instead, each rule in full, the text of .rotproof/layers.md. Exits 2 for an unknown stack
    /// or UI, when no stack is named and the declaration cannot be read, or with --layers for a stack of no layers.
    Guide {
        /// python, typescript, rust, or none (records only). Without it, the stack in .config/rotproof.toml
        #[arg(long)]
        stack: Option<String>,
        /// The UI of the layers to show, as for `rotproof init`: atomic or none with python and typescript. Needs
        /// --stack; --ui is the same
        #[arg(
            long = "ui-design",
            alias = "ui",
            value_name = "UI",
            requires = "stack"
        )]
        ui: Option<String>,
        /// Print the page on the layers instead, the text of .rotproof/layers.md: each rule of the layers in full,
        /// of which the guide says the first sentence
        #[arg(long)]
        layers: bool,
    },
    /// Keep a forbidden import, or a copy of a function, for a reason (--reason), or remove the approvals that match
    /// nothing (--prune)
    ///
    /// `rotproof approve <file> <import>... --reason "<why>"` keeps an import the layer table forbids, as
    /// `rotproof check` names it: the file from the root, and the import as the check writes it (a Python dotted name,
    /// `m.n` for each name of `from m import n`; a TypeScript specifier; a crate's dependency; the name of a template
    /// as written in a reference; for the I/O of the inner layers, the entry of Rotproof's table that the finding
    /// names: `shutil`, `urllib.request`, `fs`, `bun:`, `std::fs`, `std::os::fs`, `std::io`, one approval for a file
    /// and an entry, whatever names it uses; for a package no list allows in an inner layer, the package the finding
    /// names; for a raw type in the protocol layer, what the finding names: `typing.Any`, `any`, `std::any::Any`,
    /// `parameter x of f has no annotation`, one approval for a file and a name, on every line it is on). Several
    /// imports of the one file, kept for one reason, may be named together: each gets an entry of its own, and when
    /// any of them cannot be approved, none is written and every reason is said. It shows the forbidden
    /// import, signs with git's user.name, and adds the entry, with the reason, to .config/rotproof-approved.toml,
    /// which keeps a byte order mark and its line endings (CRLF on every line when one line had it), as does --prune.
    /// It asks nothing and needs no terminal, but it takes no approval without a reason, and `rotproof check` prints
    /// every approval on every run. Run it only when the user asked for the exception, and say that you ran it.
    ///
    /// A copy of a function is no import, and is kept by its key as `rotproof check` names it (copy:ed67102f), in one
    /// of two ways. `rotproof approve --apart <copy> --reason "<why>"` says that each of its functions may change
    /// alone: two rules that are written alike. It names the units the copy stands in, so in one more unit it fails,
    /// and so it does when every one of them is changed alike. A copy that stands twice in one of two units is made one
    /// there first. Run it only when the user says so of the copy, and say that you ran it. `rotproof approve
    /// --together <copy> --reason "<why>"` says that the functions change as one and cannot be one, as they are in two
    /// parts of one stack, one in each: it names the functions, and `rotproof check` fails when the body of one is not
    /// as the others are, to the last name and string. An agent may run it itself; it is not signed.
    ///
    /// `rotproof approve --prune` removes every entry of .config/rotproof-approved.toml that matches no forbidden
    /// import, and from a copy kept apart the units that hold it no more (none while a file of the code cannot be
    /// read), and never lets anything pass that failed before; it removes no entry of functions that change together.
    /// Exits 2 when --reason is empty, git's user.name is not set, an import is not forbidden, is approved already or
    /// is named twice, a copy is not there, is kept already or cannot be kept so, or a file cannot be read or written.
    Approve {
        /// The file that imports, from the root, as `rotproof check` names it
        #[arg(
            required_unless_present_any = ["prune", "apart", "together"],
            conflicts_with_all = ["prune", "apart", "together"]
        )]
        file: Option<String>,
        /// What it imports, as `rotproof check` names it: one or more, each approved by an entry of its own
        #[arg(
            value_name = "IMPORT",
            required_unless_present_any = ["prune", "apart", "together"],
            conflicts_with_all = ["prune", "apart", "together"]
        )]
        imports: Vec<String>,
        /// Keep a copy of a function, by its key (copy:ed67102f): each of its functions may change alone
        #[arg(long, value_name = "COPY", conflicts_with_all = ["prune", "together"])]
        apart: Option<String>,
        /// Say of a copy in two parts of one stack, by its key, that its functions change together: `rotproof check`
        /// fails when they are not the same
        #[arg(long, value_name = "COPY", conflicts_with = "prune")]
        together: Option<String>,
        /// Why the import or the copy is kept: it is written in the entry and printed on every run
        #[arg(
            long,
            value_name = "WHY",
            required_unless_present = "prune",
            conflicts_with = "prune"
        )]
        reason: Option<String>,
        /// Remove the entries that match no forbidden import and no copy
        #[arg(long)]
        prune: bool,
    },
    /// Freeze the violations there are, once, in .config/rotproof-baseline.toml, or remove the entries that match
    /// nothing (--prune)
    ///
    /// `rotproof baseline` writes every violation `rotproof approve` could keep, that is, every forbidden import of
    /// the layer table, every use of the I/O the inner layers do none of and every raw type of the protocol layer, that
    /// .config/rotproof-approved.toml does not approve, each by its file and what it imports (or, for a raw type, what
    /// it is) as `rotproof check` names it, and every copy of a function, by each file it stands in and its key
    /// (copy:ed67102f), and the count of them. It
    /// writes it once: it exits 2, writing nothing, when the file is there already, when `moving` in
    /// .config/rotproof.toml still lists a path (move the code into the layers first, then freeze what is left), when
    /// the approvals file cannot be read, or when there is nothing to freeze. An entry has no reason and no name. After
    /// that `rotproof check` passes a violation in the file and fails on any other, fails on an entry that matches
    /// nothing, fails on more entries than the count it was written with, and prints on every run how many entries
    /// remain. The file only shrinks: `rotproof baseline --prune` removes the entries that match nothing, lowers the
    /// count to the entries left, and never lets anything pass that failed before. Environment reads, comments that
    /// switch the type checker off, strings written as HTML, markers, an `unsafe` that does not say why it is sound,
    /// code nested deeper than a person writes and missing dependencies are not frozen: they are fixed. Run it only
    /// when the user asked for it, never write the baseline again and never raise its count, and say that you ran it.
    /// Exits 2 too when a file cannot be read or written. `--prune` with no baseline file says there is nothing to
    /// prune, and exits 0.
    Baseline {
        /// Remove the entries that match no forbidden import and no copy, and lower the count
        #[arg(long)]
        prune: bool,
    },
    /// Write docs/index.md and docs/knowledge/index.md from the frontmatter, and the rules.md Rotproof keeps
    ///
    /// Rewrites docs/index.md and docs/knowledge/index.md from the frontmatter of the knowledge documents, and
    /// docs/knowledge/rules.md, each only when it differs from what it would write, and names each it wrote (when none
    /// differs, it says so). Run it after a knowledge document changes; never edit these by hand. Writes nothing
    /// in docs/work/, which Rotproof no longer reads. Lists the documents it left out and why, also under `# Left out`
    /// in the index. In a project that declares a shared unit it writes, too, .rotproof/readers.md, the names the other
    /// units read of each shared unit with the units that read them (run it after the imports between units change),
    /// and takes it away once no unit is shared. Exits 2 when the declaration or a document cannot be read.
    Index,
    /// Pin keys in a knowledge document's follows, at the hash of the code as it is now
    ///
    /// Run it once the document is reviewed against the code: when it starts to follow something, or after what it
    /// follows changed. The document is named as rotproof check names it (knowledge/api.md) or from the root
    /// (docs/knowledge/api.md, or docs\knowledge\api.md). Each key is what follows names: a file from the root
    /// (src/api/routes.py), a definition of a Python, TypeScript, JavaScript or Rust file
    /// (src/api/routes.py::create_user, src/api.ts::Router.add, src/cli.rs::Command.Before: Name, or Name.Name; a Rust
    /// type covers its impl blocks), a table of a .toml file (.config/rotproof.toml::unit: the units it declares, in
    /// whatever order they and their lists are written, and not the fields above them; a table in another is
    /// Name.Name, and a name holds the tables below it), a section of a .md file (.rotproof/layers.md::the-layers: the
    /// anchor a link to its heading writes after #, the sections below it held, to the next heading of its level or
    /// above), or every file
    /// read as code under a directory (src/api/: .py, .rs and the TypeScript and JavaScript extensions; a directory
    /// with none is no key, as its hash would never change). A name defined
    /// more than once in a file is hashed on all its pieces. A key in follows gets its new hash, and a key not in it is
    /// added at its end, with the hash quoted (follows is made at the end of the frontmatter when the document has
    /// none); nothing else in the document changes, and it keeps a byte order mark and its line endings (CRLF on every
    /// line when one line had it). Prints each key with what was done, then whether the document was written. Writes
    /// all the keys or none, and only the keys named. Needs no terminal: pinning one document is an edit of it, which
    /// git records. A key gone from the code is left to edit by hand. Exits 2, writing nothing, when the first
    /// argument is not a knowledge document (as before 0.4.0, when follows took the keys alone), the document is not
    /// there, cannot be read, is a guide or is deprecated, or a key is not a form follows takes, names what is not
    /// there or a directory with no code, or cannot be read.
    Follows {
        /// The knowledge document: knowledge/<slug>.md, or docs/knowledge/<slug>.md
        document: String,
        /// The keys, as follows writes them
        #[arg(required = true)]
        keys: Vec<String>,
    },
    /// Start a knowledge document: write docs/knowledge/<slug>.md with its frontmatter, and print what to ask
    ///
    /// Writes the frontmatter of a new document, which is the part that is easy to write wrongly (`type`, a `title`
    /// made from the slug, the one area it is tagged with, `status: stable`), and nothing under it: the body is yours
    /// to write from what a person or the task says. The `description` is left empty, so `rotproof check` fails until
    /// it is written, and the document cannot be committed half done; change the title too when the slug says less
    /// than a title would. The slug is the file's name without .md (lower-case words and digits joined by hyphens,
    /// never index, log or rules), and it never changes once the file exists, as commit messages and other documents
    /// refer to it. --area names the area the document is tagged with, one of the areas of .config/rotproof.toml, and
    /// may be left out when it lists only one. It pins nothing in follows, as a pin says the document was reviewed
    /// against the code and there is no body yet to review: once the body says what the code does, `rotproof follows`
    /// pins the keys. --alarm writes what an alarm needs: `# When` and `# Do`, empty so that the check fails until each
    /// is written, and --match STRING, repeated for more, the strings of `match` (each as it appears in what is seen;
    /// with none, the field is left out). Prints the file written and the questions to ask to write the body. It never
    /// writes over a document, and does not write the index: run `rotproof index` once the description is written.
    /// Exits 2, writing nothing, when the slug is not one, a document of that name is there already (by Windows'
    /// reading of names too), the area is not one the declaration lists or is left out when it lists more than one,
    /// docs/knowledge/ is not there, or --match is given without --alarm or holds a string that cannot be written.
    New {
        /// The file's name in docs/knowledge/ without .md: lower-case words joined by hyphens
        slug: String,
        /// The area the document is tagged with. Needed when the declaration lists more than one
        #[arg(long)]
        area: Option<String>,
        /// The document is an alarm: it gets `# When` and `# Do`
        #[arg(long)]
        alarm: bool,
        /// A string of an alarm's `match`, as it appears in what is seen; repeat it for more
        #[arg(long = "match", value_name = "STRING", requires = "alarm")]
        matches: Vec<String>,
    },
    /// Add an entry to docs/log.md: the task, its issue, what went wrong and what was learned
    ///
    /// Run it when a task is done, in place of writing the entry by hand: it reads today from the clock of the machine
    /// (the day there, in its own zone), puts the entry at the top under the heading `## YYYY-MM-DD` of that day, makes
    /// the heading in its place when the log has none (the days stay newest first), so that the log need not be read
    /// first to place the entry. The entry has the form the guide gives:
    /// `* **<task>**`, and under it `**Issue**`, `**Problems**` and `**Lessons**`. --title is the task; --issue, which
    /// may be left out when the task has none, is its issue as `owner/repo#n`. --problem and --lesson are each needed
    /// at least once, so that a field forgotten is told from one with nothing to say: write `--problem None` when
    /// nothing went wrong. Repeat either to give a list. A line break in a value becomes a space, so a value never
    /// opens a line of its own; a value that is empty or opens an HTML comment is refused. The log keeps its line
    /// endings and its byte order mark, and the rest of it is as it was. Exits 2, writing nothing, when a value is not
    /// as above or --problem or --lesson is not given, docs/log.md is not there, or the entry would break a rule the
    /// log kept (`rotproof check` finds the same).
    Log {
        /// The task
        #[arg(long)]
        title: String,
        /// The task's issue, as `owner/repo#n`; leave it out when there is none
        #[arg(long, value_name = "OWNER/REPO#N")]
        issue: Option<String>,
        /// What went wrong, the cause and the workaround; `None` when nothing did. Repeat it for a list
        #[arg(long = "problem", value_name = "TEXT", required = true)]
        problems: Vec<String>,
        /// What to do differently next time, and where it was recorded if it became a rule. Repeat it for a list
        #[arg(long = "lesson", value_name = "TEXT", required = true)]
        lessons: Vec<String>,
    },
}

/// The command line as clap reads it, with the long help of `rotproof check` naming the markers of the check.
fn command(names: &Names) -> clap::Command {
    Cli::command().mut_subcommand("check", |check| {
        check.long_about(CHECK_HELP.replace("{markers}", &names.markers))
    })
}

/// Run the command the command line names, with `commands` doing the work, and say how it went.
pub fn run(commands: &dyn Commands) -> ExitCode {
    let names = commands.names();
    let parsed = command(&names)
        .try_get_matches()
        .and_then(|matches| Cli::from_arg_matches(&matches));
    let cli = match parsed {
        Ok(cli) => cli,
        Err(e) => return wrong_command_line(&e, &names),
    };
    // A root that does not exist fails here. Read as an empty tree, it would pass every check with nothing checked
    if !cli.root.is_dir() {
        tell!("the root is not a directory: {}", cli.root.display());
        return ExitCode::from(2);
    }
    let root = cli.root.as_path();
    // Only `check` answers whether the rules are kept: every other command that returns has done its work
    let mut kept = true;
    let result = match cli.command {
        Command::Init { stack, ui } => {
            init(commands, &names, root, stack.as_deref(), ui.as_deref())
        }
        Command::Create { yes, install } => create(commands, &names, root, yes, install.as_deref()),
        Command::Check => check(commands, &names, root).map(|all| kept = all),
        Command::Sizes => measured(commands, &names, root),
        Command::Guide { stack, ui, layers } => commands
            .guide(root, stack.as_deref(), ui.as_deref(), layers)
            .map(|text| out::text(format_args!("{text}"))),
        Command::Index => index(commands, root),
        Command::Approve {
            file,
            imports,
            apart,
            together,
            reason,
            prune,
        } => match (prune, file, apart, together, reason) {
            (true, ..) => approve_prune(commands, &names, root),
            (false, Some(file), None, None, Some(reason)) if !imports.is_empty() => {
                approve(commands, root, &file, &imports, &reason)
            }
            (false, None, Some(copy), None, Some(reason)) => {
                keep_apart(commands, root, &copy, &reason)
            }
            (false, None, None, Some(copy), Some(reason)) => {
                keep_together(commands, root, &copy, &reason)
            }
            _ => {
                unreachable!(
                    "clap requires a file and an import, a copy, or --prune, and only one of them"
                )
            }
        },
        Command::Baseline { prune: true } => baseline_prune(commands, &names, root),
        Command::Baseline { prune: false } => baseline(commands, root),
        Command::Follows { document, keys } => follows(commands, root, &document, &keys),
        Command::New {
            slug,
            area,
            alarm,
            matches,
        } => {
            let document = NewDocument {
                slug,
                area,
                alarm,
                matches,
            };
            new_document(commands, root, &document)
        }
        Command::Log {
            title,
            issue,
            problems,
            lessons,
        } => {
            let entry = LogEntry {
                title,
                issue,
                problems,
                lessons,
            };
            log(commands, root, &entry)
        }
    };
    let code = match result {
        Ok(()) if kept => ExitCode::SUCCESS,
        // A broken rule: 1. A file that could not be read or written: 2
        Ok(()) => ExitCode::FAILURE,
        Err(why) => {
            tell!("{why}");
            ExitCode::from(2)
        }
    };
    // Output that could not be written is a file that could not be written, but for a reader that stopped reading
    match out::failed() {
        Some(lost) => {
            tell!("{lost}");
            ExitCode::from(2)
        }
        None => code,
    }
}

/// The hooks Rotproof wrote into a project's Claude Code settings, which a settings file may still run: the commands
/// that were removed, and are named here only to be told apart from a mistyped command.
const REMOVED_HOOKS: [&str; 2] = ["stop-hook", "time-hook"];

/// What to do about a removed hook, as the one line a command line that names it says.
const TAKE_IT_OUT: &str = "in a project, run `rotproof init`, which takes the hook out of .claude/settings.json; \
    elsewhere, remove the hook that runs it from your Claude Code settings";

/// What a command line that names a removed hook says, on stderr, once.
fn hook_removed(hook: &str) -> String {
    format!("rotproof {hook} was removed in Rotproof 1.0 and does nothing: {TAKE_IT_OUT}")
}

/// Say what is wrong with the command line, and exit. Exit 2 for a wrong command line, as clap does, and 0 for the
/// help and the version, which clap reports as errors too; but 1 when the command line names a removed hook
/// (`stop-hook` or `time-hook`, whatever else is wrong with it), with one line that says so in place of clap's: a
/// settings file that runs the binary by path keeps the hook through any upgrade, and Claude Code takes exit code 2
/// from a `Stop` hook as "send Claude back to work" (up to 8 times in a row) and from a `UserPromptSubmit` hook as
/// "block the prompt", where 1 is an error that is only shown. Stdin is not read: the hook input is not looked at, and
/// a hook that exits before its input is written is ordinary to Claude Code.
fn wrong_command_line(e: &clap::Error, names: &Names) -> ExitCode {
    if e.use_stderr()
        && let Some(hook) = names_a_hook(names)
    {
        tell!("{}", hook_removed(hook));
        return ExitCode::FAILURE;
    }
    e.exit()
}

/// The removed hook the command line names as its subcommand, though it did not parse: none of them is a command
/// now, so clap rejects it. clap is asked again with its errors ignored, so that it finds the subcommand as it always
/// does, past the global `--root` and its value, rather than a guess here at which word is the subcommand. When clap
/// finds none (a hook's name is not a command, and a flag it does not know before the subcommand stops it there), a
/// word that is a hook's name is enough: a hook set up with a mistyped flag must not exit 2 either, and any other
/// command line that holds the word fails with 1 instead of 2, which no hook is run by.
fn names_a_hook(names: &Names) -> Option<&'static str> {
    let found = command(names).ignore_errors(true).try_get_matches();
    match found
        .as_ref()
        .ok()
        .and_then(|matches| matches.subcommand_name())
    {
        Some(name) => REMOVED_HOOKS.into_iter().find(|hook| *hook == name),
        None => REMOVED_HOOKS
            .into_iter()
            .find(|hook| std::env::args_os().any(|arg| arg == *hook)),
    }
}

/// Write the declaration, or upgrade the project's files, and say what to do next.
fn init(
    commands: &dyn Commands,
    names: &Names,
    root: &Path,
    stack: Option<&str>,
    ui: Option<&str>,
) -> Result<(), String> {
    let Names {
        declaration,
        version,
        ..
    } = names;
    let upgraded = match commands.init(root, stack, ui)? {
        Initialized::Declared(path, workspace) => {
            say!("wrote {path}");
            if let Some(from) = &workspace {
                report_workspace(path, from);
            }
            if stack == Some(names.records_only) {
                say!("next: run `rotproof create` to make docs/");
            } else if workspace.is_some_and(|from| !from.units.is_empty()) {
                say!(
                    "next: read each [[unit]]: take out one that is to hold no layers, give shared = true to one any \
                     other may import, and declare in its absent the layers it does not have; then run \
                     `rotproof create`, which lists the layers it would make, and `rotproof create --yes` to make them"
                );
            } else {
                say!(
                    "next: declare in absent the layers this project does not have, then run `rotproof create`, \
                     which lists the layers it would make, and `rotproof create --yes` to make them"
                );
            }
            return Ok(());
        }
        Initialized::Upgraded(upgraded) => upgraded,
    };
    // With nothing to upgrade it is said first, so that what is written below reads as what the project lacked and
    // not as an upgrade: a run on files that are up to the version still writes what Rotproof keeps that is not
    // there or has changed, and drafts the document of the units
    if !upgraded.files_set && upgraded.by_hand.is_empty() {
        let made = &upgraded.made;
        let writes = !upgraded.renamed.is_empty()
            || !upgraded.applied.is_empty()
            || !made.written.is_empty()
            || !made.removed.is_empty()
            || !made.added.is_empty()
            || !made.changed.is_empty()
            || upgraded.drafted.is_some()
            || !upgraded.repinned.is_empty();
        if writes {
            say!(
                "the project's files are up to {version} already, so nothing is upgraded; what follows is what the \
                 project lacked of what Rotproof keeps, or what had changed in it"
            );
        } else {
            say!("the project's files are up to {version} already");
        }
    }
    for renamed in &upgraded.renamed {
        say!("renamed in {declaration}: {renamed}");
    }
    for (path, key) in &upgraded.repinned {
        say!(
            "pinned {key} again in {path}: the units are as it pinned them, and Rotproof now hashes them on what \
             {declaration} says of them, not on how their tables are written"
        );
    }
    for (name, path) in &upgraded.applied {
        say!("updated {path}: {name}");
    }
    for how in &upgraded.moves {
        say!("move by hand: {how}");
    }
    report_made(names, &upgraded.made);
    report_rules(&upgraded);
    if let Some(path) = &upgraded.drafted {
        say!(
            "drafted {path}: the units as the code has them, to write over with the picture you intend; it follows \
             the units of {declaration} and the rules of the units Rotproof keeps, so `rotproof check` fails when a \
             unit or what a unit may import changes until it is read again"
        );
    }
    if let Some(why) = &upgraded.not_drafted {
        say!("{why}");
    }
    // The map is the project's file, so it is told of and never written over
    for stale in &upgraded.stale_map {
        say!("note: {stale}");
    }
    ask(&upgraded.made);
    if !upgraded.by_hand.is_empty() {
        for why in &upgraded.by_hand {
            say!("needs a person: {why}");
        }
        return Err(format!(
            "the project's files stay up to {} in {declaration} until these are done, or declined where the line \
             says how: then run `rotproof init` again",
            upgraded.from
        ));
    }
    if upgraded.files_set {
        say!(
            "the project's files are up to {version} (from {}): files = \"{version}\" in {declaration}",
            upgraded.from
        );
    }
    if !upgraded.made.question.is_empty() {
        return Err(UNANSWERED.to_string());
    }
    say!("next: run `rotproof check`");
    Ok(())
}

/// Say what came of the workspace of a monorepo in the declaration written at `path`: the units drafted, each package
/// that is none, and why, or that there is none to draft and what is left to do by hand.
fn report_workspace(path: &str, from: &FromWorkspace) {
    let file = from.file;
    if !from.units.is_empty() {
        say!(
            "drafted [[unit]] in {path} for the packages of the workspace in {file}: {}",
            from.units.join(", ")
        );
    }
    for (dir, why) in &from.left {
        say!("no [[unit]] for {dir}: {why}");
    }
    if from.units.is_empty() {
        let why = match &from.unread {
            Some(why) => format!("cannot be read ({why})"),
            None => "has no package to draft one for".to_string(),
        };
        say!(
            "no [[unit]] was drafted, as the workspace in {file} {why}: declare each package that is to hold the \
             layers by hand, after the example at the end of {path}"
        );
    }
}

/// Say each rule of the guide that an upgrade changed, and what to do about them, as no check asks for it.
fn report_rules(upgraded: &Upgraded) {
    let kinds = [
        ("added", &upgraded.rules_added),
        ("changed", &upgraded.rules_changed),
        ("removed", &upgraded.rules_removed),
    ];
    for (kind, rules) in kinds {
        for rule in rules {
            say!("rule {kind}: {rule}");
        }
    }
    if kinds.iter().any(|(_, rules)| !rules.is_empty()) {
        say!(
            "no check reads what the project's own documents say of these rules: read what changed in the diff of \
             .rotproof/, search the documents for it, and correct what no longer holds"
        );
    }
}

/// What `rotproof create` and `rotproof init` say, on stderr, as they exit 2 on the question they asked.
const UNANSWERED: &str = "the question above is the person's to answer: `rotproof check` fails until it is answered, either way";

/// Ask the question the project has not answered, if any, on standard output, where an agent reads what to do next.
fn ask(made: &Made) {
    for line in &made.question {
        say!("{line}");
    }
}

/// Say what `rotproof create`, or an upgrade (its refresh, and `files` set), wrote and added.
fn report_made(names: &Names, made: &Made) {
    report_written(&made.written, &made.removed);
    for field in &made.added {
        say!("added to {}: {field}", names.declaration);
    }
    for (path, what) in &made.changed {
        say!("changed {path}: {what}");
    }
    if let Some(why) = &made.not_written {
        say!("not written: {why}");
    }
    report_left_out(&made.left_out);
}

/// One line for each file written, then one for each file removed.
fn report_written(written: &[String], removed: &[String]) {
    for path in written {
        say!("wrote {path}");
    }
    for path in removed {
        say!("removed {path}");
    }
}

/// One line for each record left out of the index, with why.
fn report_left_out(left_out: &[(String, String)]) {
    for (name, why) in left_out {
        say!("left out of the index, fix it: {name}: {why}");
    }
}

/// Make what is missing, and say what was written. A second run with nothing changed writes nothing.
fn create(
    commands: &dyn Commands,
    names: &Names,
    root: &Path,
    yes: bool,
    install: Option<&str>,
) -> Result<(), String> {
    let made = commands.create(root, yes, install)?;
    report_made(names, &made);
    // A changed file is written too, and told of above
    let wrote = !made.written.is_empty() || !made.removed.is_empty() || !made.changed.is_empty();
    if !wrote {
        say!(
            "nothing to make: the tree has what {} declares",
            names.declaration
        );
    }
    if !made.question.is_empty() {
        ask(&made);
        return Err(UNANSWERED.to_string());
    }
    if wrote {
        say!("next: run `rotproof check`; the rules it keeps are in .rotproof/AGENTS.md");
    }
    Ok(())
}

/// Print every broken rule under the check that found it. `true` when there are none.
fn check(commands: &dyn Commands, names: &Names, root: &Path) -> Result<bool, String> {
    let report = commands.check(root)?;
    if let Some(why) = &report.skipped {
        say!("{why}");
    }
    // An approval never hides: every one is printed, on every run, before what fails
    if !report.approved.is_empty() {
        say!(
            "approved in {} ({}):",
            names.approvals,
            report.approved.len()
        );
        for line in &report.approved {
            say!("  {line}");
        }
    }
    // The baseline is one line, on every run: how many violations are still frozen, which each fails nothing
    if let Some(line) = &report.baseline {
        say!("{line}");
    }
    // A comment tied to an issue is listed apart, on every run, before the warnings and what fails, and fails nothing
    for line in linked_lines(&report.linked) {
        say!("{line}");
    }
    // What is said of the code on every run: of the project, or, when it declares parts, of each part in turn
    said_of_code(
        names,
        "",
        &PartLines {
            part: String::new(),
            moving: report.moving.clone(),
            outside: report.outside.clone(),
            templates: report.templates.clone(),
            tests: report.tests.clone(),
            sizes: report.sizes.clone(),
            io_net: report.io_net.clone(),
        },
    );
    for part in &report.parts {
        said_of_code(names, &format!("part {}: ", part.part), part);
    }
    // A warning: printed on every run, under the heading of its kind, and failing nothing
    for (heading, details) in warnings(&report.warnings) {
        say!(
            "{heading} (a warning, which fails nothing) ({}):",
            details.len()
        );
        for detail in details {
            say!("  {}", detail.replace('\n', "\n    "));
        }
    }
    let found = report.findings;
    let mut last = "";
    for finding in &found {
        if finding.check != last {
            say!("{}:", finding.check);
            last = &finding.check;
        }
        // A detail of several lines (an example to write, the line a marker sits on) stays under its finding
        say!("  {}", finding.detail.replace('\n', "\n    "));
    }
    if found.is_empty() {
        if report.layers_checked {
            say!("the layers and every record keep the rules");
        } else {
            say!("every record keeps the rules");
        }
    }
    Ok(found.is_empty())
}

/// Print what `rotproof check` says of the code on every run, as one part (or the project of one stack, with no `lead`)
/// has it, apart from the findings: each line that starts a block, which `lead` names the part of.
fn said_of_code(names: &Names, lead: &str, lines: &PartLines) {
    let say = |line: String| {
        // A line that continues the one above is indented, and says whose it is by it
        if line.starts_with(' ') || line.is_empty() {
            say!("{line}");
        } else {
            say!("{lead}{line}");
        }
    };
    // The code that is moving is counted on every run, and nothing fails for it
    if let Some(moving) = &lines.moving {
        moving_lines(moving, names.declaration)
            .into_iter()
            .for_each(&say);
    }
    // What the inner layers read of the code no check reads, on every run: the I/O hidden in a helper there is seen by
    // none, so the import of it is listed
    outside_lines(&lines.outside).into_iter().for_each(&say);
    // How the references between templates were read, on every run: what the check assumed is not for a reader to guess
    if let Some(templates) = &lines.templates {
        template_lines(templates).into_iter().for_each(&say);
    }
    // How many files were read as tests, on every run: a name that matches nothing is seen as a zero, and not as tests
    // that were read as code
    if let Some(tests) = &lines.tests {
        say(test_line(tests));
    }
    // The share of the lines of code each layer holds, on every run: a number is said and no verdict. The units of a
    // part name it themselves
    if let Some(found) = &lines.sizes {
        sizes::summary(&found.units).into_iter().for_each(&say);
    }
    // The methods the net of method names leaves out, on every run: the project's own method of the same name is not
    // the standard library's, and what is left out is not left out silently
    if let Some(line) = &lines.io_net {
        say(line.clone());
    }
}

/// Print the lines of code each layer holds, unit by unit, as `rotproof sizes`.
fn measured(commands: &dyn Commands, names: &Names, root: &Path) -> Result<(), String> {
    let found = commands.sizes(root)?;
    let none = format!(
        "nothing to measure: {} declares stack = \"none\" (records only), so the repository has no layers",
        names.declaration
    );
    for line in sizes::detail(&found.units, &none) {
        say!("{line}");
    }
    Ok(())
}

/// Keep the forbidden import of `import` by `file` for `reason`, signed with git's `user.name`, and say what was
/// written. Nothing is asked: the reason is what the entry holds, and it is printed on every run of `rotproof check`.
fn approve(
    commands: &dyn Commands,
    root: &Path,
    file: &str,
    imports: &[String],
    reason: &str,
) -> Result<(), String> {
    let named = imports.join(", ");
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(format!(
            "--reason is empty: say why {named} in {file} is kept"
        ));
    }
    let mut seen = BTreeSet::new();
    if let Some(twice) = imports.iter().find(|import| !seen.insert(import.as_str())) {
        return Err(format!("{twice} is named twice: name each import once"));
    }
    // All or none: every import is found forbidden and unapproved before anything is written
    let mut pending = Vec::new();
    let mut refused = Vec::new();
    for import in imports {
        match commands.pending(root, file, import) {
            Ok(found) => pending.extend(found),
            Err(why) => refused.push(why),
        }
    }
    match refused.as_slice() {
        [] => {}
        [why] if imports.len() == 1 => return Err(why.clone()),
        _ => {
            return Err(format!(
                "nothing is approved, as {} of the {} imports cannot be:\n  {}",
                refused.len(),
                imports.len(),
                refused.join("\n  ")
            ));
        }
    }
    let by = signer(commands, root)?;
    say!("forbidden, and not approved yet:");
    for detail in &pending {
        say!("  {detail}");
    }
    let path = commands.approve(root, file, imports, reason, &by)?;
    say!("wrote {path}: {named} in {file} kept by {by}; `rotproof check` prints it on every run");
    Ok(())
}

/// Keep a copy whose functions each may change alone, signed, and say where it was.
fn keep_apart(
    commands: &dyn Commands,
    root: &Path,
    copy: &str,
    reason: &str,
) -> Result<(), String> {
    let reason = given(reason, copy)?;
    let by = signer(commands, root)?;
    let kept = commands.keep_apart(root, copy, reason, &by)?;
    was_a_copy(&kept);
    let one_more = if kept.named.len() == 1 {
        "so may one more in that unit, and another unit with it fails"
    } else {
        "one more unit with it fails"
    };
    say!(
        "wrote {}: {copy} kept apart in {} by {by}: each may change alone, and {one_more}; `rotproof check` prints it \
         on every run",
        kept.path,
        kept.named.join(", ")
    );
    Ok(())
}

/// Say of a copy that its functions change together, and name them.
fn keep_together(
    commands: &dyn Commands,
    root: &Path,
    copy: &str,
    reason: &str,
) -> Result<(), String> {
    let kept = commands.keep_together(root, copy, given(reason, copy)?)?;
    was_a_copy(&kept);
    say!(
        "wrote {}: these change together, and `rotproof check` fails when the body of one is not as the others are:",
        kept.path
    );
    for place in &kept.named {
        say!("  {place}");
    }
    Ok(())
}

/// `reason` without the spaces around it, or that there is none for `copy`.
fn given<'a>(reason: &'a str, copy: &str) -> Result<&'a str, String> {
    match reason.trim() {
        "" => Err(format!("--reason is empty: say why {copy} is kept")),
        reason => Ok(reason),
    }
}

/// Say the copy as `rotproof check` found it.
fn was_a_copy(kept: &KeptCopy) {
    say!("found by `rotproof check`:");
    for line in &kept.was {
        say!("  {line}");
    }
}

/// Freeze the violations there are, once, and say what was written and what stays to fix.
fn baseline(commands: &dyn Commands, root: &Path) -> Result<(), String> {
    let Baselined { path, entries } = commands.baseline(root)?;
    let count = counted(entries, "entry", "entries");
    say!(
        "wrote {path}: {count}, one for each forbidden import, entry of the table of I/O of the inner layers or copy \
         of a function that `rotproof check` found in a file and no approval covers"
    );
    say!(
        "the baseline only shrinks: a violation not in it fails, so does an entry that matches nothing (`rotproof \
         baseline --prune` removes it) and more entries than {entries}, and `rotproof check` prints how many remain \
         on every run. Never write it again or raise its count"
    );
    say!(
        "not frozen, so still to fix: reads of the environment, strings written as HTML, comments that switch the type \
         checker off, markers, an unsafe that does not say why it is sound, code nested deeper than a person writes and \
         missing dependencies"
    );
    Ok(())
}

/// Remove the baseline entries that match no forbidden import and no copy, and say which.
fn baseline_prune(commands: &dyn Commands, names: &Names, root: &Path) -> Result<(), String> {
    let BaselinePruned { removed, count } = commands.prune_baseline(root)?;
    for entry in &removed {
        say!(
            "removed from {}: {} in {}",
            names.baseline,
            entry.import,
            entry.from
        );
    }
    if count.0 != count.1 {
        say!(
            "count in {} is {} now, from {}",
            names.baseline,
            count.1,
            count.0
        );
    } else if removed.is_empty() {
        say!(
            "nothing to prune: no entry of {} matches nothing",
            names.baseline
        );
    }
    Ok(())
}

/// The name an approval is signed with: git's `user.name`.
fn signer(commands: &dyn Commands, root: &Path) -> Result<String, String> {
    commands.user_name(root).ok_or_else(|| {
        "git's user.name is not set, so the approval would carry no name: set it (git config user.name <name>) and \
         run the command again"
            .to_string()
    })
}

/// Remove the approvals that match no forbidden import and no copy, and say which.
fn approve_prune(commands: &dyn Commands, names: &Names, root: &Path) -> Result<(), String> {
    let removed = commands.prune(root)?;
    if removed.is_empty() {
        say!("nothing to prune in {}", names.approvals);
    }
    for entry in &removed {
        say!(
            "removed from {}: {} in {}",
            names.approvals,
            entry.import,
            entry.from
        );
    }
    Ok(())
}

/// Pin the keys in the document, then say what was done to each.
fn follows(
    commands: &dyn Commands,
    root: &Path,
    document: &str,
    keys: &[String],
) -> Result<(), String> {
    let pinned = commands.pin(root, document, keys)?;
    for (key, before, now) in &pinned.keys {
        match before {
            None => say!("  {key}: added {now}"),
            Some(before) if before == now => say!("  {key}: unchanged"),
            Some(before) => say!("  {key}: {before} -> {now}"),
        }
    }
    if pinned.written {
        say!("wrote docs/knowledge/{}", pinned.doc);
    } else {
        say!(
            "nothing written: docs/knowledge/{} pins these keys as the code is now",
            pinned.doc
        );
    }
    Ok(())
}

/// Write the new document, say what was written, and print what to ask to write it.
fn new_document(
    commands: &dyn Commands,
    root: &Path,
    document: &NewDocument,
) -> Result<(), String> {
    let started = commands.start(root, document)?;
    say!("wrote {} (area: {})", started.path, started.area);
    say!();
    say!(
        "{}",
        if document.alarm {
            ALARM_QUESTIONS
        } else {
            QUESTIONS
        }
    );
    say!();
    say!(
        "next: write the description (one sentence: what the document tells), and the title if the slug says less, then \
         run `rotproof index`; `rotproof check` fails until the description is written{}",
        if document.alarm {
            ", and both headings"
        } else {
            ""
        }
    );
    Ok(())
}

/// Add the entry to the log, and say under which day it went.
fn log(commands: &dyn Commands, root: &Path, entry: &LogEntry) -> Result<(), String> {
    let logged = commands.log(root, entry)?;
    say!(
        "wrote {}: the entry is under ## {}",
        logged.path,
        logged.day
    );
    say!("next: run `rotproof check`");
    Ok(())
}

/// Write each index file that is out of date, or say that none is, then list what was left out of them.
fn index(commands: &dyn Commands, root: &Path) -> Result<(), String> {
    let indexed = commands.index(root)?;
    if indexed.written.is_empty() && indexed.removed.is_empty() {
        say!("nothing written: every index file is up to date");
    }
    report_written(&indexed.written, &indexed.removed);
    report_left_out(&indexed.left_out);
    Ok(())
}
