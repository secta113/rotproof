//! What `rotproof init` says to a project when an upgrade crosses a version that changed what the layers are, or how
//! a record is written: which versions those are, what each moved, and whether an upgrade crosses one.
//!
//! Rotproof moves none of it. A layer that was split or renamed has code in it that no machine can place, so an
//! upgrade says where each part goes and leaves it to the project, and `rotproof check` fails until it is done. The
//! updates that change a file are in `upgrade.rs`.
//!
//! The rule: "Upgrading Rotproof" in SPECIFICATION.md.

use crate::layers::Layout;
use crate::version::version;

/// The version whose table is built on the onion architecture. Crossing it, `rotproof init` says how to move a
/// project's layers, and moves nothing: an entry point and its wiring may sit in one file of `handler`, and each part
/// of `utils` goes where its concept is, which no machine can tell.
pub const ONION: &str = "0.4.0";

/// The layers of the table before [`ONION`], each with where its code goes now.
pub const RETIRED: [(&str, &str); 2] = [
    (
        "handler",
        "its entry points go in infrastructure.inbound, each calling an input port of protocol.inbound; the wiring \
         in composition; and the start of the program in the entry file, which calls composition alone",
    ),
    (
        "utils",
        "each part goes in the layer whose concept it speaks, and a general procedure comes from the standard library \
         or an external one",
    ),
];

/// What moved at [`ONION`] inside layers that are still there, which no directory shows.
pub const PORTS_MOVED: &str = "the ports (the interfaces to the outside) move from domain to protocol.outbound, and \
                               the use cases the entry points call get interfaces in protocol.inbound, with plain data";

/// The first version that reads no record of work. A project's `docs/work/` is told of and left as it is: whether its
/// open items become issues or stay as history is the project's.
pub const WORK_STOPPED: &str = "1.0.0-rc.1";

/// What crossing [`WORK_STOPPED`] means for a project whose `docs/work/` is there.
pub const WORK_LEFT: &str = "Rotproof kept open work in docs/work/ before 1.0 and reads none of it now: it checks \
                             nothing there and writes no index.md, closed.md or rules.md, so those stay as they \
                             were, and docs/index.md no longer links to it. Open work is kept in issues: its open \
                             items need a home you choose (the project's issues, or kept as frozen history where \
                             they are). Nothing there is moved or deleted";

/// The version whose table splits the UI into the view (`ui`) and the Presentation Model (`presentation`), and whose
/// declaration says which UI a project has (`ui`). Crossing it, `rotproof init` says what moves, and moves nothing:
/// which part of a page is the state of the screen and which is its view, no machine can tell.
pub const PRESENTATION: &str = "1.0.0-rc.3";

/// What crossing [`PRESENTATION`] asks of a project whose `ui` is there, which the upgrade declares `ui_design =
/// "atomic"`: the new layer is missing until it is made, and `rotproof check` fails until then.
pub const PRESENTATION_ADDED: &str = "the layer presentation is new, and comes with ui_design = \"atomic\": what a screen \
                                      holds and decides goes in presentation.models, and the plain data it hands the \
                                      view in presentation.display. Run `rotproof create --yes` to make it";

/// What crossing [`PRESENTATION`] asks of a project that declared `ui` absent, which the upgrade declares
/// `ui_design = "none"`: the entry in absent names a layer the declaration no longer has.
pub const UI_NONE: &str = "ui_design = \"none\" now says that this project has no screens, so neither ui nor presentation \
                           is made or checked: take ui out of absent in .config/rotproof.toml";

/// What moved at [`PRESENTATION`] inside `ui`, said to a project that has it.
pub const UI_SPLIT: &str = "ui imports neither application nor domain any more: the state of a page and its calls \
                            of the use cases move to a model in presentation.models, which the page uses, and the \
                            domain values that organisms and templates show become plain values in \
                            presentation.display";

/// The version from which a Python project is locked (`locked.rs`). Crossing it, `rotproof init` says what the project
/// is to do, and edits none of its files: which tool locks the project is the project's to choose.
pub const LOCKED: &str = "2.0.0-rc.2";

/// What crossing [`LOCKED`] asks of a Python project, in the order to do it.
pub const LOCKED_MOVES: &str = "a Python project lists its dependencies in pyproject.toml and commits a lock file \
                                (uv.lock, poetry.lock, pdm.lock or pylock.toml), which `rotproof check` fails \
                                without: list them in pyproject.toml, lock them with the tool of the project, and keep \
                                the virtual environment in .venv, the one the tools make, which the .gitignore \
                                excludes (delete venv/ and any other)";

/// What crossing [`LOCKED`] asks of a project whose `requirements-dev.txt` pins Rotproof, and whose CI installs it.
pub const LOCKED_REQUIREMENTS: &str = "Rotproof is pinned in dev of [dependency-groups] in pyproject.toml now, and \
                                       requirements-dev.txt, like any requirements file, is no declaration: move \
                                       the pin there, take the file out, and change the install step of \
                                       .github/workflows/ci.yml to the lock (a new project's README says it for each \
                                       tool, as `rotproof create` writes it)";

/// The version from which `rotproof check` fails what it passed before. Crossing it, `rotproof init` says each of them
/// to the project it applies to.
pub const STRICTER: &str = "2.0.0-rc.3";

/// What crossing [`STRICTER`] asks of a project that keeps knowledge documents, of a day in their frontmatter.
pub const DAYS_WRITTEN: &str = "a day in the frontmatter of a knowledge document (the at of verified, and \
                                stale_after) is written YYYY-MM-DD with every digit now, as a heading of the log \
                                is: `rotproof check` fails on 2026-9-5, and names the document, so write it \
                                2026-09-05";

/// What crossing [`STRICTER`] asks of a project that keeps knowledge documents, of the texts of the frontmatter: what
/// the index lists on one line, and the strings of `match`.
pub const TEXTS_ON_ONE_LINE: &str = "the title, the description and the tag of a knowledge document hold no control \
                                     character (a tab too) and no line or paragraph separator of Unicode now, and \
                                     a string of match holds none but a tab and is read without the spaces around \
                                     it: `rotproof check` names each document that fails, and asks for `rotproof \
                                     index` once where a string of match had spaces around it";

/// What crossing [`STRICTER`] asks of a project that keeps knowledge documents, of the files `rotproof index` and
/// `rotproof create` write there.
pub const INDEX_SPELLED: &str = "`rotproof index` and `rotproof create` write no index file now when one is there \
                                 only under another spelling (Index.md, Rules.md), on Linux too, where they wrote \
                                 the file beside it: they name it and exit 2, so rename it as they say";

/// What crossing [`STRICTER`] asks of a project that keeps knowledge documents, of a deprecated one.
pub const RESOLUTION_FIRST: &str = "a deprecated knowledge document opens with # Resolution before every heading \
                                    of any level now, where a ## heading above it passed: `rotproof check` names \
                                    each document that fails, so move # Resolution above it";

/// What crossing [`STRICTER`] asks of a Python project, of `ignore-errors` among several options of one comment.
pub const IGNORE_AFTER_OPTION: &str = "a comment of a type checker that holds ignore-errors after another option (# \
                                       mypy: warn-unreachable, ignore-errors) switches the checker off for the \
                                       file, as mypy splits its options at the commas, and fails now where it \
                                       was a warning: `rotproof check` names each one, so fix the types and take \
                                       the option out";

/// What crossing [`STRICTER`] asks of a Rust project, of the root package's `src/`, where the entry file of a project
/// that declares no unit is.
pub const ENTRY_COMMENTS_READ: &str = "the comments of src/ at the root, where the entry file of a project that \
                                       declares no unit is, are read now as those of the crates are: `rotproof \
                                       check` fails a marker (TODO, FIXME and the rest) there and names it";

/// What crossing [`STRICTER`] says to a project whose tree holds a link.
pub const LINKS_FOLLOWED: &str = "a link in the tree is read as what it leads to now: the code a link brings into a \
                                  layer is checked and counted as the layer's, where it was read by no check, \
                                  and `rotproof check` fails a link that leads to nothing, to itself or to a \
                                  directory it is in, and names it";

/// What crossing [`STRICTER`] asks of a Python project that declares units: the package file of a unit is read as
/// its entry files are.
pub const PACKAGE_FILE_JUDGED: &str = "the __init__.py directly in the path of a unit is read as the unit's entry \
                                       files are now: `rotproof check` fails a read of the environment in it \
                                       (only infrastructure reads the environment: read it there into a \
                                       settings type, and let composition pass that on), and `rotproof sizes` \
                                       counts its lines in the row entry";

/// What crossing [`STRICTER`] asks of a project with code: the `protocol` layer and its levels write no raw type.
pub const RAW_TYPES_FAIL: &str = "the protocol layer and its levels write no raw type now: `rotproof check` fails \
                                  a type that holds any value there (Python's Any, object, a container with no type \
                                  arguments, a parameter or a return with no annotation; TypeScript's any and a \
                                  parameter with no type annotation; Rust's std::any::Any), and names each. Give \
                                  the value a type; where that cannot be done now, `rotproof approve` keeps it \
                                  with a reason the user gave, or `rotproof baseline` freezes what is there once \
                                  (the code must be out of moving first); raw_types in .config/rotproof.toml \
                                  names a library's own raw type (serde_json::Value, pydantic.JsonValue, \
                                  type-fest.JsonValue)";

/// What crossing [`STRICTER`] asks of a project with code: an import by a layer of code no check reads that neither
/// `unchecked` nor `moving` lists fails.
pub const UNREAD_FAILS: &str = "an import by a layer or an entry file of code that no check reads and neither \
                                unchecked nor moving lists fails now (a TypeScript file outside src/, a Rust crate \
                                outside crates/, a directory beside the parts), where it passed with no trace: \
                                `rotproof check` names each directory it lands in, so move what the layers need into \
                                a layer, or list the directory in moving for code of the project on its way \
                                there; code that stays out of the layers goes in unchecked, which the person \
                                decides unless git ignores it (code a build generates, which may be listed before \
                                the build makes it)";

/// What crossing [`STRICTER`] asks of a project with code, of what a layer imports of a file no check reads.
pub const UNSEEN_FAILS: &str = "an import by a layer or an entry file of a file inside a layer that no check reads \
                                fails now, where it passed with no trace: a file that a .gitignore of the project \
                                excludes, or whose path below the layer holds a name that starts with a dot, is left \
                                out of every check, and no declaration switches a layer off. `rotproof check` names \
                                each such file with the imports of it: let git track it (take it out of .gitignore), \
                                or move it out of the layers and list it in unchecked, which the person decides \
                                unless git ignores it (code a build generates)";

/// What crossing [`STRICTER`] does to a TypeScript project: the aliases of a unit are read, and an alias no `paths`
/// maps fails.
pub const ALIASES_READ: &str = "the paths and baseUrl of the tsconfig*.json files at the root of each unit are read \
                                now, before those at the project's root, so an import through them is judged in the \
                                unit; and an import written @/... or ~/... that no paths maps fails, as its layer \
                                cannot be judged: map it in compilerOptions.paths, where an alias that only the \
                                bundler reads (resolve.alias of vite.config.ts) is not seen";

/// What crossing [`STRICTER`] does to a Python or TypeScript project: an import by the name of its own package is
/// judged where it lands, and one that lands in no layer fails.
pub const OWN_NAME_JUDGED: &str = "an import by the name of the project's own package (the name of pyproject.toml or \
                                   package.json: api.infrastructure.outbound.db, app/src/infrastructure/outbound/db) \
                                   is judged now in the layer it lands in, as an import by the path of the file is; \
                                   in Python one that lands in no layer fails, as its layer cannot be judged";

/// What crossing [`STRICTER`] says to a Rust project, of a crate inside a layer.
pub const NESTED_CRATES_READ: &str = "a crate of its own inside the directory of a layer (crates/domain/helper with its \
                                      Cargo.toml, in tests/ or examples/ too) is read now as that layer's code: the \
                                      environment check, the check of the I/O of the inner layers and of raw types \
                                      judge the files of its src/ as they judge the layer's own";

/// What crossing [`STRICTER`] tells a project that pins Rotproof: no binary is released for macOS from it, so a person
/// or a CI on a Mac that installs the pin finds none. Said with [`PIN_MATCHES`], as it is the pin raised past the
/// version that leaves a Mac without Rotproof.
pub const MACOS_DROPPED: &str = "no binary of Rotproof is released for macOS from this version: pip, uv and npm find \
                                 none on a Mac (the npm package says so and exits 1), so a person or a CI on a Mac \
                                 that installs the pin stops there. Rotproof is released for Windows x86_64 and \
                                 Linux x86_64; building it from source on a Mac is not stopped, and not supported \
                                 either (Install in the README)";

/// What crossing [`STRICTER`] asks of a project that pins Rotproof, by any of the forms `rotproof check` reads. Said
/// by the version of the pin and the running one apart, as `rotproof check` names each pin that differs, and edits no
/// file, as for the lock: a manifest is the project's.
pub const PIN_MATCHES: &str = "`rotproof check` fails a pin of another version than the Rotproof that runs now, \
                               and a pin that is no one exact version (a range, a tag, a URL, a path): raise each to \
                               this version, rotproof==<version> in dev of [dependency-groups] (or the table of uv, \
                               PDM or Poetry that lists it) in pyproject.toml, rotproof in package.json \
                               (`npm install -D -E rotproof@<version>`), and ROTPROOF_VERSION in the env of \
                               .github/workflows/ci.yml, and install it; `rotproof init` edits none of them. An \
                               older Rotproof on the PATH than the one a project pins fails the same way: run the \
                               one the project pins (`uv run rotproof`, `npx rotproof`, the one its CI installs)";

/// The second version from which `rotproof check` fails what it passed before, as [`STRICTER`] is the first: what
/// crossing it asks is said the same way, to the project it applies to, and rewrites nothing.
pub const STRICTER_RC4: &str = "2.0.0-rc.4";

/// What crossing [`STRICTER_RC4`] asks of a project that keeps knowledge documents, of a link whose target encodes a
/// `#`: it was decoded before it was cut, so `%23` began a fragment, where a URL keeps it in the name.
pub const ENCODED_HASH: &str = "a link is cut into its file and its fragment before it is decoded now, as a URL is \
                                read: %23 is part of the file's name (a%23b.md is the file a#b.md), where it began a \
                                heading, so `rotproof check` fails a link written x.md%23heading and names it: write \
                                x.md#heading";

/// What crossing [`STRICTER_RC4`] asks of a project with code: no file of it nests deeper than a person writes.
pub const NESTING_FAILS: &str = "a file of code that nests more than 50 levels deep (brackets, and indented blocks in \
                                 Python) fails now, at the line it goes past them: no person writes code so, so it is \
                                 generated or minified code, or code to split. Split it, let git ignore what a build \
                                 generates, or ask the person whether to move it out of the layers and list it in \
                                 unchecked";

/// What crossing [`STRICTER_RC4`] asks of a TypeScript project: a subpath import (`#name`) is resolved through the
/// `imports` of the nearest `package.json`, where it passed every check unjudged.
pub const SUBPATH_IMPORTS: &str = "an import that starts with # is resolved through the imports of the nearest \
                                   package.json now, and judged where it lands as a relative import is, or as the \
                                   package it names (\"#dep\": \"lodash\"), where it passed every check unjudged: \
                                   `rotproof check` fails one a layer may not import, and one the imports do not map, \
                                   which Node and tsc fail too. Map it there, or import the file by its relative path";

/// What crossing [`STRICTER_RC4`] asks of a TypeScript project, of its calls of Vite's `import.meta.glob`.
pub const GLOB_IMPORTS: &str = "each file a call of Vite's import.meta.glob matches is an import of the file that \
                                calls it now, judged as an import of that file by its relative path is, where it \
                                passed every check unread: `rotproof check` fails one a layer may not import, a \
                                pattern that matches no file, one whose alias no compilerOptions.paths maps, and a \
                                call whose patterns or options are not literals, which Rotproof cannot read. Fix the \
                                pattern, map the alias in paths, or write the call in literals";

/// What crossing [`STRICTER_RC4`] asks of a TypeScript project that declares a part below the root, of a pattern of
/// such a call that starts with `/`.
pub const GLOB_PART_ROOT: &str = "a pattern or a base of Vite's import.meta.glob that starts with / is read from the \
                                  root of the part now, as Vite reads it from its root (in the part ui, \
                                  /src/domain/*.ts is ui/src/domain/*.ts), where it was read from the root of the \
                                  repository: `rotproof check` fails one written from the root of the repository \
                                  (/ui/src/domain/*.ts), which matches no file in the part. Write it from the root of \
                                  the part, or from the file (./ or ../)";

/// What crossing [`STRICTER_RC4`] asks of a Rust project: every `unsafe` says beside it why it is sound.
pub const UNSAFE_SAID: &str = "an unsafe block, an unsafe impl, an unsafe extern block or an unsafe attribute \
                               (#[unsafe(no_mangle)]) fails now without a `// SAFETY:` comment and the reason on the \
                               lines just above it, and an unsafe fn or an unsafe trait without a `# Safety` section \
                               in its doc, tests included: write the reason, which no approval or baseline stands in \
                               for";

/// What crossing [`STRICTER_RC4`] says to a project whose tree holds a link: Rotproof writes nothing through one that
/// leads out of the root, where it wrote what the link leads to.
pub const LINKS_OUT: &str = "a command that writes a file through a link that leads out of the root (a directory on \
                             the way, such as docs or .rotproof, the file itself, or a link whose target is not there \
                             yet) stops now before it writes anything, where it wrote what the link leads to, and \
                             `rotproof check` fails such a link on every file a Rotproof command writes and names it \
                             (a file `rotproof create` writes only where it is not there, such as README.md, is \
                             judged only while it is not, so a link to a file that is there passes): take the link \
                             out, or make it lead inside the root";

/// What crossing [`STRICTER_RC4`] asks of a project that keeps knowledge documents: a day of `verified` that has not
/// come, in a document or a guide, and a key of `follows` that names a directory with no code, fail.
pub const KNOWLEDGE_RC4: &str = "two things in docs/knowledge/ fail now that passed: a day in the at of verified that \
                                 has not come anywhere, in a knowledge document or a guide, deprecated or not, as a \
                                 date heading of the log does (write the day it was verified on, read from the \
                                 clock; stale_after, the day to look again, is a day to come as before), and a key \
                                 of follows that names a directory holding no code (.py, \
                                 .rs, TypeScript or JavaScript), whose hash was that of nothing and passed whatever \
                                 changed there (follow its files one by one instead): `rotproof check` names each";

/// What crossing [`STRICTER_RC4`] asks of a Rust project: `core::any::Any` is a raw type, and a name
/// `extern crate self` binds is the crate.
pub const RUST_RC4: &str = "two readings of Rust are closer to the compiler now: core::any::Any is a raw type of the \
                            protocol layer, as std::any::Any is, and a name extern crate self as me; binds is the \
                            crate, as use crate as me; makes it, so a path through it (me::outbound::Port) is judged \
                            by the level it lands in, where it was read as the module it was written in: `rotproof \
                            check` names each that fails";

/// What crossing [`STRICTER_RC4`] asks of a Python project, of how a module is looked up.
pub const PYTHON_LOOKUP: &str = "the direction check and the dependencies check look a module up the same way now: \
                                 one found from a directory above the file or a unit's root (src.billing.domain from \
                                 packages/billing, a bare domain inside a unit) is judged in the layer it lands in, \
                                 where it passed unjudged; a directory with no .py file in it or below (docker/ \
                                 with a Dockerfile) is no module of the project, so import docker is the package, \
                                 which the manifest must list and an inner layer must be allowed; and a relative \
                                 import that climbs above the top package to the root (from ..infrastructure import \
                                 db in domain/x.py), or starts at the root in a file there (from .infrastructure \
                                 import db in __main__.py), is judged where it lands, as the absolute form is";

/// What crossing [`STRICTER_RC4`] asks of a Python project that declares units: a bare module name is no longer looked
/// up in the directory of another unit, which a program of this unit does not start in.
pub const PYTHON_OTHER_UNITS: &str = "a bare module name is no longer looked up in the directories of the other units: \
                                      one that only another unit's directory holds (celery for a shop/celery.py) is \
                                      the package of that name to this unit, \
                                      so a package of that name must be listed in the manifest; `rotproof check` \
                                      names each import that fails";

/// What crossing [`STRICTER_RC4`] says to a repository of records only (stack none) that still has the page on the
/// layers, `.rotproof/layers.md`.
pub const LAYERS_PAGE_LEFT: &str = "a project with no layers has no page on the layers: `rotproof check` fails \
                                    .rotproof/layers.md while it is there, left from when the project had layers, \
                                    and `rotproof create` removes it. This upgrade has removed it";

/// The third version from which `rotproof check` fails what it passed before, as [`STRICTER_RC4`] is the second:
/// what crossing it asks is said the same way, to the project it applies to, and rewrites nothing.
pub const STRICTER_RC5: &str = "2.0.0-rc.5";

/// The rules of the records that the guide says in fewer words from [`STRICTER_RC5`], by the sentence that names each,
/// and that ask for nothing they did not ask before: `rotproof init` says them apart from the rules that changed. The
/// rule on what a knowledge document holds is none of them, as it asks to read the rules before one is changed too.
pub const SHORTENED: [&str; 5] = [
    "Before starting work or deploying, read `docs/knowledge/index.md`, and open only the documents that concern the \
     work",
    "Read a day from the clock, never from memory",
    "Keep a piece of work that can stop in the middle in an issue of its own",
    "A finding is never left in a comment",
    "When a task is done, add one entry to `docs/log.md` with `rotproof log`, which reads the day from the clock and \
     writes the entry under that day's `## YYYY-MM-DD` heading, newest first",
];

/// What crossing [`STRICTER_RC5`] asks of a Rust project: what `cfg(test)` marks, a name bound like a crate, a path
/// through the modules of its own file, a raw identifier, and what hid the methods of an enum.
pub const RUST_RC5: &str = "Rust is read closer to the compiler now, and code that passed unread is judged: a \
                            #[cfg(test)] on a field, a variant, a parameter, an arm of a match or a statement makes a \
                            test of that alone, where what came after it was left out too, and a #![cfg(test)] in a \
                            module with a body makes one of that module, where it made one of the whole file; a name \
                            bound like a crate of another layer (extern crate self as domain;) stands for what it is \
                            bound to and for that crate, where it stood for the crate alone; a path that goes through \
                            the modules of its own file is judged from the name it reaches (after use protocol as p;, \
                            self::p::outbound::Port, or m::p::outbound::Port where a mod m of the file binds the p), \
                            and the r# of a name such as r#env is no part of it; and an enum that has methods is no \
                            vocabulary protocol.inbound may import, also where a name of the same spelling hid them: \
                            an associated type (type Output = Gain;), or a name bound in a function, which stands for \
                            all it can be there, so a type with an impl that a function gives the name of an enum \
                            takes that enum out too, and needs a name of its own: `rotproof check` names each that \
                            fails";

/// What crossing [`STRICTER_RC5`] says to a project whose tree holds a link, of where Windows would make the target of
/// one.
pub const LINKS_ON_WINDOWS: &str = "on Windows, a link whose target is not there yet, given by a relative path with a \
                                    .. in it, is judged now where Windows would make the file, when a symbolic link \
                                    to a directory is on the way to it: from where that one leads, where it was \
                                    judged from where that one is. One that leads out of the root so, on a file a \
                                    Rotproof command writes, passed and was written through; the command stops now \
                                    before it writes anything, and `rotproof check` fails the link and names it: \
                                    take the link out, or make it lead inside the root";

/// What crossing [`STRICTER_RC5`] asks of a TypeScript project: two calls that put a string into the page as HTML,
/// which passed, fail as the other forms do.
pub const RAW_HTML_CALLS: &str = "setAttribute(\"srcdoc\", x) and execCommand(\"insertHTML\", false, x) put a string \
                                  into the page as HTML, as el.srcdoc = x and insertAdjacentHTML do, and fail now \
                                  where they passed, the name of the attribute or command in any case: `rotproof \
                                  check` names each. Build the elements instead, or, where the string must be written \
                                  so, ask the person whether the one file raw_html names writes it, cleaned first";

/// What crossing [`STRICTER_RC5`] asks of a TypeScript project that declares a part below the root, of an import that
/// starts with `/`, as [`GLOB_PART_ROOT`] asked of a glob.
pub const IMPORT_PART_ROOT: &str = "an import that starts with / is read from the root of the part now, as Vite reads \
                                    it from its root and as a pattern of import.meta.glob is read (in the part ui, \
                                    /src/domain/song is ui/src/domain/song), where it was read from the root of the \
                                    repository: `rotproof check` fails one written from the root of the repository \
                                    (/ui/src/domain/song), which lands on no code of the part, and judges one \
                                    written from the root of the part by the layer it lands in. Write it from the \
                                    root of the part, or from the file (./ or ../)";

/// What crossing [`STRICTER_RC5`] asks of a TypeScript project: the imports that passed unread and are judged now.
pub const TYPESCRIPT_IMPORTS_RC5: &str = "imports that passed are judged now: behind a cast or parentheses, or by \
                                          globalThis.require; matched by two entries of compilerOptions.paths, by the \
                                          one tsc takes; of a #name of a package, in the raw types and the environment \
                                          too; and of an entry file (src/main.tsx, or an entry of a unit), which no \
                                          code imports, but composition, infrastructure and ui by ?worker, \
                                          ?sharedworker or ?url: `rotproof check` names each that fails";

/// What crossing [`STRICTER_RC5`] asks of a TypeScript project with a part that has another beside it with units, of
/// what that one's packages do not export.
pub const UNEXPORTED_OF_A_PART: &str = "an import of a subpath that the package of another part does not export passed, \
                                        and fails now as the import of that part that it is: `rotproof check` names \
                                        each";

/// What crossing [`STRICTER_RC5`] asks of a Python project, of its entry files.
pub const PYTHON_ENTRY_IMPORTED: &str = "no code imports an entry file (__main__.py, or an entry of a unit) now, by \
                                         `import __main__` either: `rotproof check` names each import and says what \
                                         to do";

/// What crossing [`STRICTER_RC5`] asks of a Python project, of the types its ports take.
pub const VALIDATED_TYPES_FAIL: &str = "a port of protocol.inbound (a class with Protocol among its bases and a \
                                        method) takes only types that check their fields when they are made now: \
                                        each type of data a method of a port takes (str, int, an Enum and a \
                                        dataclass among them, inside a list or a union too; not a Callable, another \
                                        port or a class of a shared unit's domain) is a class of a kind \
                                        validated_types in the declaration names, by a base or a decorator \
                                        (pydantic.BaseModel), or `rotproof check` names its parameter. Ask the \
                                        person which kind checks, and never add one to validated_types to pass the \
                                        check; once one is named, `rotproof create` allows its package for \
                                        protocol.inbound in allowed. What cannot be fixed now is approved with a \
                                        reason or frozen by `rotproof baseline`";

/// What crossing [`STRICTER_RC5`] asks of a Python project, of the processes it starts.
pub const PROCESSES_FAIL: &str = "the processes of multiprocessing and concurrent.futures (Pool, Process, \
                                  ProcessPoolExecutor) are I/O now, and fail in the inner layers: `rotproof check` \
                                  names each import. An approval or a baseline entry of multiprocessing.connection \
                                  or multiprocessing.shared_memory is under multiprocessing now";

/// What crossing [`STRICTER_RC5`] asks of a Python project with screens, of the references between its templates.
pub const TEMPLATE_NAMES: &str = "a reference between templates is judged as Django reads it too: a name that starts \
                                  ./ or ../ from the directory of the template that writes it, `..` in a name \
                                  resolved, and `include \"a.html#part\"` as a.html: `rotproof check` names each \
                                  that fails";

/// What crossing [`STRICTER_RC5`] asks of a project of any stack that declares something absent.
pub const ABSENT_IMPORTED: &str = "where a layer or an entry file imports a layer or level that absent names, it fails \
                                   now however it is written (a relative path, an alias, the name of a unit, the path \
                                   of a crate), though no file of it is there: `rotproof check` names each import";

/// What crossing [`STRICTER_RC5`] asks of a project that declares units: a unit whose `path` is inside the `root` of
/// another unit, deeper than its own, cannot be read, where it was read with the manifest it declares.
pub const ROOT_INNERMOST: &str = "a unit whose path is inside the root of another unit, deeper than its own root, \
                                  cannot be read now: the files of its path are under the manifest at that root \
                                  while it declares its own, and every check stops until the declaration is fixed. \
                                  `rotproof check` names the unit: give it that root, or move its path out of it";

/// What crossing [`STRICTER_RC5`] asks of a project with code, of any stack: no function is a copy of another, where
/// nothing was said of one.
pub const COPIES_FAIL: &str = "a function that is a copy of another fails now, in the layers, composition included, and \
                               in the entry files: in two units, or in two parts of one stack, when the two bodies \
                               differ only in strings and numbers or only in names, or one stands whole in the other; \
                               in one unit, when they are the same to the last string. Bodies of fewer than 30 tokens, \
                               tests and the code in unchecked or moving are not compared. `rotproof check` names \
                               each copy: keep one function and call it, in a shared unit when units share it, with \
                               what differs as an argument, and never write a copy in other words to pass the check. \
                               What cannot be joined now is frozen by `rotproof baseline`, when the project has no \
                               baseline yet; two that are two rules and may each change alone are kept by `rotproof \
                               approve --apart`, when the person says so of that copy; and functions of two parts \
                               that stay two are said to change together by `rotproof approve --together`";

/// What crossing [`STRICTER_RC5`] says to a project that keeps records, of what a comment is in them.
pub const COMMENTS_AS_GITHUB: &str = "comments are read as GitHub reads them now: a <!-- in inline code, or in a \
                                      paragraph that does not close it, hides nothing any more, and one left open in \
                                      a list item, a quote or a <div> hides all that follows, so close it where it \
                                      opens. Put right what `rotproof check` names";

/// Whether an upgrade from `files` to `running` crosses the version `at`.
pub fn crosses(at: &str, files: &str, running: &str) -> bool {
    let at = version(at);
    version(files) < at && at <= version(running)
}

/// What a project does after it has moved the code of the layers that are gone, said with the directories `paths` of
/// those it still had.
pub fn old_paths(paths: &[String]) -> String {
    let named = match paths {
        [] => String::new(),
        [only] => format!("{only}/"),
        [rest @ .., last] => format!(
            "{} and {last}/",
            rest.iter()
                .map(|path| format!("{path}/"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    format!(
        "once the code has moved, search the files Rotproof does not read (documents, scripts, configuration, \
         comments) for the paths of the layers that are gone ({named}): no check reads them, and they keep naming \
         directories that are not there"
    )
}

/// Where the layout would hold each retired layer, with where its code goes now.
pub fn retired(layout: &Layout) -> Vec<(&'static str, String, &'static str)> {
    RETIRED
        .iter()
        .map(|(name, goes)| (*name, layout.layer_path(name), *goes))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::guide;
    use crate::layers::layout;
    use crate::rule_changes::{Pages, rule_changes};

    #[test]
    fn every_rule_said_to_be_shortened_is_a_rule_of_the_guide_and_the_one_that_changed_is_none() {
        let pages = |guide| Pages {
            guide,
            layers: None,
        };
        let text = guide("none", None, false);
        let rules = rule_changes(pages(""), pages(&text)).added;
        for name in SHORTENED {
            assert!(rules.iter().any(|rule| rule == name), "{name}: {rules:?}");
        }
        assert!(
            !SHORTENED
                .iter()
                .any(|name| name.starts_with("A knowledge document"))
        );
    }

    #[test]
    fn an_upgrade_crosses_a_version_it_starts_before_and_ends_at_or_after() {
        assert!(crosses(ONION, "0.3.0", "0.4.0"));
        assert!(crosses(ONION, "0.1.0", "1.0.0"));
        // Already at it, or short of it
        assert!(!crosses(ONION, "0.4.0", "1.0.0"));
        assert!(!crosses(ONION, "0.2.0", "0.3.9"));
        // A pre-release is ordered as SemVer orders it
        assert!(crosses(PRESENTATION, "1.0.0-rc.2", "1.0.0-rc.3"));
        assert!(!crosses(PRESENTATION, "1.0.0-rc.3", "1.0.0"));
    }

    #[test]
    fn the_old_paths_are_named_as_the_directories_that_were_found() {
        let said =
            |paths: &[&str]| old_paths(&paths.iter().map(|p| p.to_string()).collect::<Vec<_>>());
        assert!(said(&["crates/handler"]).contains("(crates/handler/)"));
        assert!(said(&["handler", "utils"]).contains("(handler/ and utils/)"));
        assert!(said(&["a", "b", "c"]).contains("(a/, b/ and c/)"));
        assert!(said(&["handler"]).contains("search the files Rotproof does not read"));
    }

    #[test]
    fn a_retired_layer_is_where_the_layout_would_hold_it() {
        let rust = layout("rust", "none").unwrap();
        let found = retired(&rust);
        let names: Vec<&str> = found.iter().map(|(name, _, _)| *name).collect();
        assert_eq!(names, ["handler", "utils"]);
        assert_eq!(found[0].1, "crates/handler");
        assert_eq!(found[1].2, RETIRED[1].1);
    }
}
