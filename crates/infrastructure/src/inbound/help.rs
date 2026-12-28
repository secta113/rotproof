//! The help text of the command line: what every help says after the commands, and what `rotproof new` and `check` say.
//! The long help of `check` holds `{markers}`, which `cli.rs` fills in with the words the marker check fails on, and
//! says that a project that declares parts is checked part by part, each finding naming its part.

/// What every help says after the commands: how to start, where the rules are, and the exit codes. An agent with only
/// the binary reads its way from here to a checked project.
pub(super) const START: &str = "\
Start a project:
  1. rotproof init --stack <stack>   write .config/rotproof.toml (python, typescript, rust, or none for records only),
     --ui-design <ui>                with python and typescript: atomic for screens, none for no screens (in python,
                                     a view may be a template the server renders)
  2. edit it: list in absent the layers the project does not have (in a monorepo, in each [[unit]] it drafted)
  3. rotproof create                 list the layers it would make, writing nothing (with none, it makes docs/ and
                                     the project's files: go on to 5)
  4. rotproof create --yes           once absent lists every layer the project lacks: make the layers, docs/ and the
                                     project's files
  5. answer what create asks         the person decides whether the agent reads .rotproof/AGENTS.md: a line in the
                                     file the agent reads first, or a name in declined
  6. rotproof check                  check them; this is the project's CI

A repository whose code is in more than one stack (a Tauri app, a server beside a front end): after step 1, replace
stack, ui_design and absent at the top of the declaration with one [[part]] table for each stack (its root, stack and
ui_design), and choose where Rotproof is installed from with `rotproof create --install <channel>` (uv, poetry, pdm,
pip, npm or release). Each part is then checked as a project of its stack that starts at its root.

Adopt Rotproof in code that already breaks the layers: list it in moving and move it into the layers; once all of it is
in one, the user may ask for `rotproof baseline`, which freezes the violations left, once.

Upgrade Rotproof: change the pinned version, install it, run `rotproof init` (it updates the project's files), then
`rotproof check`.

The rules Rotproof keeps are in .rotproof/AGENTS.md once `rotproof create` has run; `rotproof guide --stack <stack>`
prints them before. `rotproof <command> --help` says what a command reads, writes and never does. No command writes
outside the root: one that would write through a link that leads out of it stops before it writes anything.

Exit codes: 0 when the rules are kept and the command did its work; 1 when `rotproof check` finds a rule broken; 2 when there is no
.config/rotproof.toml to work from, a file cannot be read or written (or lies behind a link out of the root), the command line of another command is wrong or
its --root is not a directory, `rotproof create` would make layers
without --yes, `rotproof create` needs --install (the parts are of several stacks and the workflow or the README is not
there yet) or refuses the one it is given, `rotproof init` is given --stack or --ui-design for a project that declares
parts, `rotproof create` or `rotproof init` asks a question the project has not answered (whether its agent
reads .rotproof/AGENTS.md), `rotproof init` leaves an update of the project's files to a person,
or `rotproof approve` is given no reason, or an import that is not forbidden, or `rotproof baseline` has nothing to freeze,
or is refused (a baseline is there already, or `moving` lists a path), or the output cannot be written. A reader that
stops reading early (`rotproof check | head`) changes no exit code.";

/// What `rotproof new` asks, for a document of knowledge: what the code cannot tell, which only a person or the task
/// can. The text is here and not in a file Rotproof writes, so that what an agent is told to ask is what the command it
/// ran printed.
pub(super) const QUESTIONS: &str = "\
Write the body from what the person or the task has said, not from what the code does (the code says that). Answer
each of these from it, in your own words; ask the person where you are unsure, and leave out a question nobody can
answer rather than a heading with nothing under it:
  1. Why is it so, and not another way?
  2. What was considered and dropped, and why?
  3. How should it behave, where the code says only how it does?
  4. What outside the code does one need to know (what a service promises, the data in production, how to run or
     operate it)?";

/// What `rotproof new` says before what it asks: the page that says how a document is written, read before one is.
pub(super) const RULES_FIRST: &str = "Before you write, read docs/knowledge/rules.md, which says what a document holds and how it is written.";

/// What `rotproof new --alarm` asks: the two headings an alarm has, in the words they are searched by.
pub(super) const ALARM_QUESTIONS: &str = "\
Write the two headings from what was seen, as it was seen, not in other words (whoever meets the message searches
docs/ for it):
  # When  What is seen, and where: the message, the exit code or the status as they were observed, and the job or the
          command whose output shows them. Say each wording when a version of a tool changes it.
  # Do    What to do then. Usually: open an issue for the work, and say what to look at first.";

/// The long help of `rotproof check`. `{markers}` becomes the words the marker check fails on, taken from the check:
/// written here, they would be a comment that holds them, and a list that could drift from the check.
pub(super) const CHECK_HELP: &str = "\
Check the layers and the records, and exit non-zero when one breaks the rules

Checks that the tree matches .config/rotproof.toml (every layer present or declared absent, no code outside the \
layers, in Python with screens no template (.html, .htm, .jinja, .jinja2, .j2) outside the levels of ui, and in TypeScript no .tsx or .jsx file in presentation, which holds no view; in each unit, when the \
declaration has [[unit]], with no manifest outside the root of every unit), that each layer imports only \
what the layer table allows, without what is declared absent, and that no code imports an entry file (in TypeScript, composition, infrastructure and ui may start one by ?worker or ?sharedworker, or take its ?url), or the import was approved in .config/rotproof-approved.toml (each approval printed on every run, one that matches nothing failing, and so more approvals than approved_max in the declaration allows, when it has one; and, where a baseline froze what failed, .config/rotproof-baseline.toml: a violation in it passes, any other fails, an entry that matches nothing fails, and so do more entries than its count, and one line says on every run how many remain), that the manifest of each package \
(the pyproject.toml of a Python unit, the package.json of a TypeScript one, the Cargo.toml of a crate, whose [dependencies] no path of its code names) lists the dependencies its code imports (a package imported and not \
listed fails, and so does a runtime dependency no code imports (the code in moving counts) or only tests import; development dependencies are never judged unused, and \
the code of a layer uses runtime dependencies only, a test both (in Python a file in tests/, in TypeScript a file named \
*.test.* or *.spec.* or in __tests__/); the distribution an import is of and a dependency used without an \
import are said in [dependencies] of the declaration; nothing is installed, and what a .venv provides only words a \
message), that a Python project is locked (a pyproject.toml at the root of each unit, a lock file in that directory or \
above it: uv.lock, poetry.lock, pdm.lock or pylock.toml, committed; and no virtual environment but a .venv beside a lock \
file that the .gitignore excludes: a directory that holds a pyvenv.cfg is found even where the .gitignore hides it), \
that the project pins the Rotproof that runs (a dependency named rotproof in the pyproject.toml of a Python project or \
the package.json of a TypeScript one, at the root and at the root of each unit, in any table of dependencies, and \
ROTPROOF_VERSION in .github/workflows/ci.yml, in every project that has it: each one exact version, the one that runs, \
compared as a version, not a range, a tag, a URL or a path; no pin passes; a lock file is not read; neither approved \
nor frozen), that only \
infrastructure reads or writes the environment variables (os.environ and os.getenv in Python, process.env and \
import.meta.env in TypeScript, std::env::var in Rust; not in another layer or the entry file), that no code of a \
TypeScript project writes a string into the page as HTML (dangerouslySetInnerHTML and srcDoc, an assignment to \
innerHTML or outerHTML, insertAdjacentHTML, document.write and the like, by the name alone; but in the one file \
raw_html in the declaration names, once `rotproof approve` approved it as it is), that the inner layers \
(domain, protocol, application, presentation) do no I/O (an import of what Rotproof lists as doing I/O wholly: shutil, \
subprocess and socket in Python, fs and child_process in Node, std::fs and std::process and the print macros in Rust; \
not in infrastructure, composition, ui, the entry file or a test; in Python also the names of what is I/O in part: os, \
os.path, sys, time and logging by an allowlist of what is pure, the clock, randomness, the terminal and the arguments, \
pathlib.Path (free in a type position alone), and a method of a path judged by its name, which a method of the project of the same name and number of \
parameters leaves out, said on every run; one finding for each entry of a file, with every line it is on; approved as an import is, by its file and the entry), that in Python and \
TypeScript they import only the packages allowed for the layer or level (allowed under [dependencies] of the \
declaration, the person's decision, to which a unit adds in its own table; the layout allows react in \
presentation.models in TypeScript; a name no manifest lists or no file of its place imports fails; in Rust the \
[dependencies] of the layer's crate are that list, and allowed fails; a package no list allows is approved by its \
file and the package), that the protocol layer and its levels write no raw type (a type that holds any value: Any, \
object, a container with no type arguments and a parameter or a return with no annotation in Python; any and a parameter with \
no type annotation in TypeScript; std::any::Any and core::any::Any in Rust; and the names raw_types in the declaration lists, as the code \
resolves them; not in another layer, the entry file, a test or moving code; approved or frozen as an import is, by its \
file and the name the finding prints, one finding for each name of a file), that in Python a port of \
protocol.inbound takes only types that check their fields when they are made (a class of a kind validated_types in \
the declaration names, the person's decision, by a decorator or a base; not a plain value, an Enum or a dataclass; \
approved or frozen as an import is, by its file and the parameter), that no function is a copy of another (the bodies \
of 30 tokens or more, in every layer and the entry files, not in a test or moving code: between two units, or two \
parts of one stack, but for strings and numbers or but for names, or one whole in the other; within a unit, the same to \
the last string; frozen by each file it stands in and its key, copy: and a hash: keep one and call it; \
kept by `rotproof approve --apart` in the units it is in, when the user says that each may change alone), that the \
functions `rotproof approve --together` named, one in each of two parts, are the same to the last name and string, that no \
comment holds {markers}, that no comment switches the type checker off (# type: ignore, # pyright: ignore and the \
like in Python, @ts-ignore, @ts-expect-error and @ts-nocheck in TypeScript), that every unsafe of Rust says why it is \
sound (a // SAFETY: comment with the reason just above an unsafe block, impl, extern block or attribute, a # Safety \
section in the doc of an unsafe fn or trait; tests included, and no approval or baseline), that no file of code nests more than 50 \
levels deep (brackets, and indented blocks in Python), which no person writes: generated or minified code, or code to \
split, named at the line it goes past them, that the project's files are up to this version (files in the declaration, neither older, which `rotproof init` \
updates, nor newer, which says an older Rotproof than the project's files is running), that .rotproof/AGENTS.md, .rotproof/layers.md (there with layers, not there without) and .rotproof/running.md are up to date, that the project answered whether its agent reads .rotproof/AGENTS.md \
(the root's AGENTS.md or CLAUDE.md names its path, or guide-pointer is in declined), that .rotproof/readers.md lists who reads each shared unit as `rotproof index` \
would write it (there with a shared unit, not there without), that no file a Rotproof command writes lies behind a \
link that leads out of the root (the commands stop on one), that every knowledge document in docs/knowledge/ keeps its \
rules (docs/knowledge/rules.md), has one of the areas the declaration lists as its tag, was verified on no day later \
than today and matches the code it follows (a directory it follows holds code), that every link in them and in the \
log resolves, and that the log keeps its structure, with no day later \
than today. The rest of docs/ is the project's, and is not read. \
Prints every broken rule under the check that found it, and what was not checked and why. Warns of every knowledge \
document whose stale_after has come, on every run from that day, and fails nothing for it: time alone never turns \
the check red. Warns, too, of every comment that may make a Python type checker check less (# pyright: basic, \
# mypy: allow-untyped-defs), and fails nothing for it. Warns, too, of a layer the map in AGENTS.md has no row for, and \
of a row for a layer declared absent, and fails nothing for it: the file is the project's. With todo_link in the declaration (\"number\" or \"key\"), a \
comment that holds TODO(#123): what is left (\"number\") or TODO(ABC-123): what is left (\"key\"), on one line, with the \
number or key of the issue that tracks the work, is not a finding: every one is printed on every run under `linked \
TODO`, as `path:line` and the reference, and fails nothing. Whether the issue exists or is open is not checked. \
Whether the project has todo_link is a person's decision: never add, change or take it out to pass the check. With \
paths in moving in the declaration (the project's code that is not in a layer yet, which no check reads), prints on \
every run how many files are left and which to move next, those that import no other file still moving first, each \
with the layers it could go in (where the direction check would pass it, and, in Python and TypeScript, where the \
check of the I/O of the inner layers would too: a file that does I/O it fails, or imports a package no list allows \
there, is not offered domain, protocol, application or presentation; a file that imports a test or an entry file is \
offered none, and told why, but for a worker or a URL of an entry file, which leaves composition, infrastructure and ui), and fails nothing for it. With paths in \
unchecked or moving, prints on every run, too, each import from the code of an inner layer into them, which no check \
reads, so that the I/O hidden in a helper there is seen (inner layers read code outside the layers (not judged)), and \
fails nothing for it. An import by a layer or an entry file of code that no check reads and neither field lists (outside \
every unit: a TypeScript libs/ beside src/, a Rust crate outside crates/, a directory beside the parts) fails, one \
finding for each directory it lands in, until moving or unchecked lists it; unchecked may list a path that the \
project's .gitignore files leave out before it is there (code a build generates). An import by a layer or an entry \
file of a file inside a layer that no check reads (one the project's .gitignore files exclude, or one under a name \
that starts with a dot) fails too, one finding for each such file, judged by the path the import writes, so that a \
fresh checkout tells what a machine that has built tells: let git track the file, or move it out of the layers and \
list it in unchecked; a path inside a layer cannot be listed. In Python \
with screens, judges the references between templates ({% extends %}, {% include %}, {% import %} and {% from %} \
with a literal name, a path from the directory ui of the unit) by the level each file is in, as imports are, and prints \
on every run that reads a template the template languages and versions it reads them as (templates:); where a unit's pyproject.toml asks for \
another version of the package of a language, the references are not read as it, or not judged at all, and it says so. \
A test is no code of a layer: its imports and its reads of the environment are not judged, and no code that is not a \
test imports one (in Python a module of tests/, in TypeScript a file named *.test.* or *.spec.* or in __tests__/); in \
TypeScript it prints on every run how many files it read as tests (tests:). Prints on every run, too, the share of the lines of code that each layer holds (sizes:; \
lines of code without blank lines, comments and tests; the entry files, moving and unchecked count in the whole), \
one line for each unit, and says apart which layer holds no code, and a domain that defines types and no function, \
when it is so; `rotproof sizes` gives the numbers behind it. It fails nothing for them. \
In a repository whose code is in more than one stack, which the declaration says with a [[part]] table for each, \
every check of the code runs on each part, as on a project of its stack that starts at the part's root, and every \
finding but a copy of a function, which is looked for across the parts, and every line said on every run, names the \
part (part ui:); what the repository has once (the records, the \
approvals and the baseline, the guide, the version of the files) is checked once. A part imports nothing of another \
part of its stack: an import that lands in one fails, and is approved as any forbidden import is. \
Writes nothing. Exits 1 when a rule is broken, 2 when there is no .config/rotproof.toml or a file \
cannot be read.";
