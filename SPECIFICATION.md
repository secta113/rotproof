# Rotproof specification

What Rotproof checks, keeps and writes, in full: the commands, the project's files, the layers, the records and every
rule of `rotproof check`. The [README](https://github.com/secta113/rotproof#readme) says what Rotproof gives, how to
install it and how to try it in five minutes, and what a version promises. A change to what Rotproof checks, keeps or
writes changes this file in the same commit.

## Overview

Rotproof makes the layer directories, checks that they are where the project declares them, and checks their
direction: from the imports in Python and TypeScript, and in Rust from the dependencies each crate declares and, for
the levels inside a crate, from the paths its code names. From the same reading of the code it checks that only
`infrastructure` reads the environment variables, that the inner layers do no I/O and import only the packages they are
allowed, that the protocol layer writes no raw type, that no function is a copy of another, that no comment switches the
type checker off, that every `unsafe` of Rust says why it is sound, that no file of code nests deeper than a person
writes, that no code of a TypeScript project writes a string into the page as HTML, and that the manifest
of each package lists the dependencies its code imports, no more and no fewer (see "What `rotproof check` checks"). A project made of several pieces that each hold the layers declares them as units, and all
of this holds in each unit, with the imports between units judged too (see "Units"). A repository with code in more than
one stack declares a part for each stack, and all of this holds in each part (see "Parts").

The records live in `docs/`, which is a bundle in [OKF 0.2](https://github.com/GoogleCloudPlatform/open-knowledge-format)
(its `SPEC.md` as of commit `ad30107`): every document has YAML frontmatter with a `type`, `index.md` and `log.md` are
reserved names, and the log's headings are dates. An OKF reader can read the records as a bundle. The rules on top of
that format (a knowledge document pinned to the code it follows, a deprecated one opening with its resolution, an
alarm's two headings, the shape of the log) are Rotproof's own, stricter than OKF, and not part of it.
Rotproof is not an OKF validator. In one place the records depart from a SHOULD of OKF, which asks that every
timestamp be a datetime with a UTC offset (section 5): the `at` of `verified` and `stale_after` are written as a day
(`YYYY-MM-DD`), and Rotproof reads only the day of either, of a datetime too. An agent has no clock, and no check can
tell a time of day it guessed a few minutes early from one it measured, so the records hold no time of day rather than
one that may be untrue; OKF's `verified` is written for a person or a process with a clock to confirm. A reader that
knows only OKF may not read a day there as a datetime.

## Usage

```sh
rotproof --root <repository> init --stack python --ui-design atomic  # write .config/rotproof.toml, when there is none
rotproof --root <repository> init    # after upgrading Rotproof: update the project's files (see "Upgrading Rotproof")
rotproof --root <repository> create  # list the layers it would make, writing nothing (makes docs/ when it makes no layer)
rotproof --root <repository> create --yes  # make the layers .config/rotproof.toml declares, the records and the guide
rotproof --root <repository> create --yes --install npm  # parts of several stacks: where Rotproof is installed from (see "Parts")
rotproof --root <repository> check   # check the layers and the records; exits 1 when a rule is broken
rotproof --root <repository> sizes   # print how many lines of code each layer holds, the longest files, and how many files of a layer import another (see "The size of the code")
rotproof --root <repository> index   # write the generated files that are out of date (docs/'s index files and the knowledge rules, and who reads the shared units)
rotproof --root <repository> approve <file> <import>... --reason "<why>"  # keep a forbidden import (see below)
rotproof --root <repository> approve --apart <copy> --reason "<why>"  # keep a copy of a function whose functions each may change alone (see "Keeping a copy of a function")
rotproof --root <repository> approve --together <copy> --reason "<why>"  # say that a function in each of two parts changes as the others do
rotproof --root <repository> approve --prune  # remove the approvals that match no forbidden import and no copy
rotproof --root <repository> baseline  # freeze the violations there are, once, with no code moving (see "Freezing the violations there are")
rotproof --root <repository> baseline --prune  # remove the baseline's entries that match nothing, and lower its count
rotproof --root <repository> follows <document> <key>...  # pin keys in a knowledge document's follows, as the code is now
rotproof --root <repository> new <slug> [--area <area>] [--alarm [--match <string>]...]
                                     # start a knowledge document: its frontmatter, the description left empty
rotproof --root <repository> log --title <task> [--issue <owner/repo#n>] --problem <text>... --lesson <text>...
                                     # add an entry to the log, under today's heading
rotproof guide                       # print the guide `rotproof create` writes for the stack and the UI the declaration has (for its parts, if it declares some)
rotproof guide --stack python        # print the rules Rotproof keeps for a stack, with or without a project
rotproof guide --stack typescript --ui-design none  # the same for the layers of that UI (the values of init's --ui-design), with no project
rotproof guide --layers              # print the page on the layers instead, `.rotproof/layers.md`, with or without --stack
```

`--root` defaults to the current directory. The declaration is read from `<repository>/.config/rotproof.toml`, and the
records from `<repository>/docs`.

**Rotproof writes nothing outside the root.** A command that would write, make or remove a file through a link that
leads out of the root stops, writes nothing, and exits 2, as when a file cannot be read or written: a link on the way
(`docs`, `docs/knowledge`, `.rotproof`, `.config`, `.claude`), the file itself (`.rotproof/AGENTS.md` leading to a file
of the person who runs the command), or a link whose target is not there yet, judged by where it points, as the write
would make what it names. On Windows, a `..` in the target of such a link leaves a junction on the way to the link from
where the junction is, and a symbolic link to a directory from where that one leads, as the system reads it; a symbolic
link to a directory whose own target is an absolute path is not told from a junction, so a link behind it that leads
to nothing may be judged at the wrong place. It says which link leads where, and which paths it would write through it
(`docs leads to /elsewhere/docs, outside the root, and Rotproof writes docs/index.md, docs/knowledge, docs/log.md
through it`; what a directory it names holds, such as each knowledge document, is not named again, and a link that is
all there is to name says `Rotproof writes there`). A command checks every place it writes, and `create` every file of
code it makes too, before it writes the first (`init`, `create`, `index`, `log`, `new`, `approve`, `baseline`), so one
that writes several files writes none of them; a path no place names and that is not known before (a new knowledge
document, the one `follows` pins, the declaration the first `init` writes) is refused when it comes to it. The list of who reads the shared units, `.rotproof/readers.md`, is a place `index`,
`create` and `init` write, so a link there out of the root stops them before they write or remove anything, even on a
run that would only remove it; removed by itself, a link is the link, not what it leads to. So is the page on the
layers, `.rotproof/layers.md`, which `create` and `init` write for a project that has layers and remove from one that
has none. A link that lands inside
the root is written through, and reading is not judged: a link is read as what it leads to. The places are the files Rotproof writes in
every project (the declaration, the approvals and the baseline, `.claude/settings.json`, the guide, the page on running
Rotproof, the list of who reads the shared units, the log, the index files, the knowledge rules, the document of the
units and the directory of the knowledge documents), each knowledge document there is, and the project's files
`rotproof create` writes once (`README.md`, `.gitignore`, `.gitattributes`, the workflow and the manifests at the root
of the project or of each part); `rotproof check` fails a link out of the root on any of them (see "What `rotproof
check` checks"). A file `create` writes once is a place only where it is not there, a link with no target counting as
not there: Rotproof writes nothing into a file that is there, so a link to one that is (`README.md` or `.gitignore`
leading to the file of the larger repository the root is a directory of) is no way out of the root, passes `rotproof
check`, and `create` and `init` go on without writing it. When the link's target goes away, the file is not there, and
it is judged again. The one file `create` edits when it is there, the manifest of a Rust project's or part's workspace,
whose `members` it extends, is judged whether or not it is there, as are the places that are the same in every project
(`.claude/settings.json` among them). The code of the layers is not one: a link that brings code into a layer is read as the layer's, and
only the files of a layer, an entry file or a manifest of a unit or a package that `rotproof create` would make
through one stop it, before it writes anything.

The binary leads the way without this file, for an agent that has only Rotproof: `rotproof --help` says what it is,
the order to start in and the exit codes, `rotproof <command> --help` what a command reads, writes and never does, and
each command's output names the next step. A test follows that path from an empty directory to a passing check.

A reader that stops reading early (`rotproof check | head -n 3`, `grep -q`) changes no exit code: the command does its
work to the end, writes no more where nobody reads, and exits as that work went, on standard output and on standard
error alike. Output lost any other way (a full disk, a device that refuses it) is a file that could not be written:
the command says so on standard error and exits 2.

Start a project with `rotproof init --stack <stack>` (`python`, `typescript`, `rust`, or `none` for a repository
that keeps records only), and `--ui-design` for the stacks that offer a UI: `--ui-design atomic` for a project with screens (in Python, whose views
may be templates the server renders too), `--ui-design none` for one without screens (a command-line tool, a library,
a server); `--ui`, the name of the field before 2.0.0-rc.2, is the same flag. Python
and TypeScript need it named, as a project with screens and one
without start from the same command; Rust offers `none` alone. It writes only the declaration,
so you declare in `absent` the layers you do not want before anything is made. In a monorepo it drafts the units in it,
one for each package of the workspace (see "The units `rotproof init` drafts"), and each has an `absent` of its own.
Then run `rotproof create`, which
lists the layers it would make and writes nothing, and `rotproof create --yes` once `absent` lists every layer the
project lacks. Run on a project that has a declaration, `rotproof init` upgrades the project's files instead (see
"Upgrading Rotproof"), and never changes the declaration's values but `files` and what `rotproof create` adds to
`allowed` for a kind of `validated_types`.

`rotproof create` makes layers only with `--yes`. Without it, a run that would make one lists the layers, writes
nothing and exits 2: run straight after `rotproof init`, it would otherwise make every layer the declaration names
before anyone read the list, and it never deletes them again. A run that makes no layer, as after an upgrade, needs no
`--yes`. A run that writes ends by asking whether the project's agent reads the guide, and exits 2, while the project
has not answered it (see the guide under "Upgrading Rotproof").

A TypeScript project with React starts from Vite: run `npm create vite@latest <name> -- --template react-ts` first,
pin Rotproof in it (`npm install -D -E rotproof@2.0.0-rc.4`), then run `rotproof init --stack typescript --ui-design atomic`
and `rotproof create --yes` there (`npx --no -- rotproof ...`), which keep what Vite wrote. Vite's entry point,
`src/main.tsx`, is the entry file where it is (`index.html` loads it), and may import `composition` alone: what Vite
has it import (`./App.tsx`, `./index.css`) moves into `src/composition/`, which `main.tsx` calls. `rotproof check`
names the rest of the starter (`App.tsx`, the styles, `assets/`) as code outside the layers, with where each goes.

Run `rotproof create` when a project starts, and again after you change `.config/rotproof.toml` on purpose. It makes
only what is missing: a layer that is neither present nor declared absent, the project's files when they do not exist
(below), `docs/knowledge/`, and the files Rotproof generates (`.rotproof/AGENTS.md`, `.rotproof/layers.md` when the
stack has layers, `.rotproof/running.md`, `.rotproof/readers.md` when a unit
is shared, and the index files and the knowledge rules in `docs/`), so a new project passes its first check once a
person has done what `create` prints as left: answered whether its agent reads the guide (below) and, in a Python
project, committed a lock file, which a tool makes. It never
overwrites a file it does not generate, apart from adding the fields the declaration lacks (below) and, in a Rust
project, adding the crates it makes to the workspace's `members` when none names them (see "Units"), and never moves
or deletes one, but for two it generated and the project has no more use for: `.rotproof/layers.md` in a project with no
layers (a stack changed to `none` leaves it), and `.rotproof/readers.md` when no unit is shared; each is removed, and
`create` says `removed` and the path. Nothing runs it on its own, so a layer removed by mistake fails `rotproof check` instead of coming back.
A project that declares units (see "Units") also gets each entry file its units declare that is missing, made from
one text for the stack (the entry file's docstring or doc comment, and in Rust `fn main() {}`), whatever the file is
named, and in Rust the package that holds it (`Cargo.toml` beside its `src/`), and, in Python and TypeScript, the
manifest at each unit's `root` that is missing (see "Units"); the entry file of a project of one unit
stays the project's to write, but in Rust, where it is the root package's `src/main.rs`.

The project's files are written once, as a starting point, and are the project's from then on:

| File | Content |
|---|---|
| `README.md` | The project's name (its root directory's) and how to run Rotproof |
| `.gitignore`, `.gitattributes` | For the stack (`python` ignores `.venv/`); line endings as LF |
| `docs/log.md` | The log, with its title |
| `pyproject.toml` | `python`: the project's name (its directory's, as a distribution is named), version `0.1.0`, `requires-python = ">=3.10"`, no dependency, and Rotproof pinned with `==` in `dev` of `[dependency-groups]` |
| `.github/workflows/ci.yml` | `python`: installs what the lock file at the root holds with the tool that made it (below) and runs `rotproof check`, with a time limit. `typescript`: installs what `package.json` and its lockfile pin (`npm ci`) and runs `npx --no -- rotproof check`, which never downloads another Rotproof, with a time limit. `rust` and `none`: pins Rotproof's version in `ROTPROOF_VERSION`, takes the Linux archive of that GitHub Release, checks it against the release's `SHA256SUMS`, and runs `rotproof check`, with a time limit |
| `Cargo.toml` | `rust`: the workspace, whose members are the crates of the layers present, each named on a line of its own (no glob: see "Units"), so `cargo build` builds every layer present, and its root package, which holds the entry file and lists no dependency until the entry file names one (`composition`, which it calls). A project that declares units has the workspace alone |
| `src/main.rs` | `rust`: the entry file, which calls `composition` and starts the program, written only with the `Cargo.toml` that holds its package: where a `Cargo.toml` is there, the root is the project's, and a workspace with no package (the form of a Tauri app) or a package of a library gets no entry file, which the check does not ask for. A project that declares units has none: an entry file is a unit's own |

A name that goes into a manifest is made one the package manager takes. In the name of a distribution (the
`pyproject.toml` above, and the manifest of a unit that is named for the project, the part or a directory) every
character but an ASCII letter, a digit, `-`, `_` and `.` becomes `-`, what is no letter or digit is trimmed from both
ends, and `app` stands where nothing is left (a directory `My App!` gives `My-App`, and `my-app` in a `package.json`).
In the name of the root package of the `Cargo.toml` above every character but an ASCII letter, a digit, `-` and `_`
becomes `_`, and `app_` is put before a name that does not start with a letter (`2048` gives `app_2048`).

A project that declares parts ("Parts") gets these files too: `README.md`, `.gitignore`, `.gitattributes` and the
workflow once for the repository, and the files of the layout of each part's stack at the part's root, with Rotproof
installed from the channel of the stack when the parts are all of one, and from the one `rotproof create --install`
names when they are of several.

A `python` project pins Rotproof in the `dev` group of its `pyproject.toml` (PEP 735), which its lock file locks, so
that Rotproof is installed into the virtual environment of the project and nowhere else. `rotproof create` writes the
`pyproject.toml` when there is none, and, as `package.json` below, never edits one that is there: it says that the pin
is the project's to add. It writes no lock file, which only a tool can make: it says so, and `rotproof check` fails
until one is committed (see "What `rotproof check` checks"). The workflow is written for the tool of the lock file the
root has (`uv.lock`, `poetry.lock`, `pdm.lock`, a `pylock.toml` or a `pylock.<name>.toml`; the first of these when
there are several), and for uv when it has none. Each installs from the lock, failing when the lock is not what
`pyproject.toml` says where the tool can tell, then runs `rotproof check` in the environment: uv `uv sync --locked`
and `uv run --no-sync rotproof check`; Poetry `poetry install --no-root` and `poetry run rotproof check`; PDM
`pdm install --check --no-self` and `pdm run rotproof check`; pip, which installs a `pylock.toml` (PEP 751, which pip
installs experimentally), `pip install -r <the lock file>` into a `.venv` it makes. uv, Poetry and PDM come from PyPI
in the workflow at the version they have on the day it runs, which the project may freeze there. Each README holds the
same commands for a person.

A project that does not write Python needs no Python for Rotproof: `rust` and `none` pin only the version, as
Rotproof's GitHub Releases are immutable, so a version names one binary, as on PyPI. A binary cannot know the hash of
the archive it is in, so `rotproof create` writes no hash, and an upgrade changes only the version. A `typescript`
project pins Rotproof in `package.json` with `npm install -D -E` at an exact version, as it pins its other tools, and the
lockfile then names the binary of each platform with its hash. `package.json` exists before Rotproof runs and is the
project's, so `rotproof create` writes the workflow and the README's instructions, says that the pin is the project's
to add, and never writes it.

When a newer Rotproof requires a field the declaration lacks, `rotproof check` fails and says so, and
`rotproof create` adds the field under a comment that says what it is and where its first value came from (`areas`
gets the tags the knowledge documents use, sorted by name), keeping every comment and value already there. A value that is present
is never changed, so an upgrade fails only on what the new rules find.

### Upgrading Rotproof

Upgrade in a commit of its own: change the pinned version, install it, run `rotproof init`, then `rotproof check`.
`rotproof check` fails a pin of another version than the Rotproof that runs, so an older one left on the `PATH` is
found before it checks the project by rules the project did not pin (see "What `rotproof check` checks").

The files `rotproof create` writes once are the project's from then on, so a later version cannot simply rewrite
them. What it adds to them comes as named updates instead, which `rotproof init` applies when it runs on a project
that has a declaration:

- **`files` in the declaration is the version the project's files are up to.** `rotproof init` writes it; a
  declaration without it is up to 0.1.0. `rotproof check` fails while it is older than the running Rotproof, whether
  or not an update applies, so every upgrade runs `rotproof init` once.
- **`rotproof init` applies every update between `files` and the running version,** except those `declined` lists,
  does what `rotproof create` does after an upgrade without making a layer (the fields the declaration lacks,
  `.rotproof/AGENTS.md`, `.rotproof/layers.md` (removed when the project has no layers), `.rotproof/running.md`,
  `.rotproof/readers.md` when a unit is shared, the generated files in `docs/`, and
  `docs/knowledge/`, the log and the project's files where they are missing), and sets `files` to the running version, adding `declined = []` when the declaration lacks it; it
  names every field it adds to the declaration, as `rotproof create` does. A project that declares parts is upgraded
  the same way, each part as a project of its stack that starts at the part's root (see "Parts"). Crossing 0.4.0, which builds the layer table
  on the onion architecture, it says where the code of each layer that is gone goes (`handler`, `utils`) and that the
  ports move from `domain` to `protocol.outbound`, as "move by hand" lines, and, when a directory of a layer that is
  gone is there, one line more that names the directories it found and says to search the files Rotproof does not read
  (documents, scripts, configuration, comments) for those paths once the code has moved, since no check reads them;
  it moves no code, and keeps nothing behind: `rotproof check` names what is not moved yet. Crossing 1.0.0-rc.1, the first version that reads no record of work, it says, for a
  project whose `docs/work/` is there, as one more "move by hand" line, that Rotproof reads none of that directory and
  writes no `index.md`, `closed.md` or `rules.md` in it, so those stay as they were, that `docs/index.md` no longer
  links to it, and that its open items need a home the person chooses (the project's issues, or kept as frozen
  history); it moves and deletes nothing there, and says nothing for a project without the directory. Crossing
  1.0.0-rc.3, which splits the UI into the view (`ui`) and the
  state of the screens (`presentation`) and declares the UI, the refresh adds the UI to the declaration (as `ui_design` now): `"atomic"` when
  `ui/` is there, `"none"` otherwise. With `"atomic"`, it says, as the same lines, that `presentation` is to be made
  (`rotproof create --yes`), and that the state of a page and its calls of the use cases move to
  `presentation.models` and the domain values the parts show to `presentation.display`; with `"none"`, that `ui` is
  to be taken out of `absent`, where `rotproof check` fails on it. Crossing 2.0.0-rc.2, which makes a Python project
  locked (see "What `rotproof check` checks"), it says, for a project of the `python` stack, to list its dependencies in
  `pyproject.toml` and commit a lock file, to move the pin of Rotproof from `requirements-dev.txt` to `dev` of
  `[dependency-groups]` when that file is there, to install the lock in the CI workflow it wrote before, and to keep
  one `.venv`, as "move by hand" lines; it edits none of those files. Crossing 2.0.0-rc.3, from which `rotproof check`
  fails what it passed before (see "What `rotproof check` checks"), it says each of these, as one such line, to the
  project it applies to, so that a tree that passed and now fails is told why, and reads and rewrites no file:
  `rotproof check` names each one that fails. To a project whose tree holds a link, where the files are read (not in
  what `.gitignore` excludes, nor hidden): that a link is read as what it leads to.
  To a project that has `docs/knowledge/`: that a day in the frontmatter
  of a knowledge document is written with every digit; and that its title, description and tag hold no control
  character and no line or paragraph separator of Unicode, and a string of `match` none but a tab, read without the
  spaces around it; and that `rotproof index` and `rotproof create` write no index file when one is there only under
  another spelling; and that a deprecated document opens with `# Resolution` before a heading of any level. To a
  Python project that declares units: that the `__init__.py` directly in the `path` of a unit is read as the unit's
  entry files are, by the environment check and in the sizes. To a Python project: that a comment of a type
  checker that holds `ignore-errors` after another option fails, whether or not one is there. To a project with
  code (any stack but `none`): that the `protocol` layer and its levels write no raw type, what counts, and how to resolve a finding
  (give the value a type, `rotproof approve` with a reason the user gave, or `rotproof baseline`, with `raw_types` in
  the declaration for a library's own raw type), whether or not a raw type is there; that an import by a layer or an
  entry file of code no check reads, which neither `unchecked` nor `moving` lists, fails (see "What the layers import of
  code no check reads"), whether or not one is there; and that an import by a layer of a file inside a layer that no
  check reads (one a `.gitignore` of the project excludes, or one under a name that starts with a dot) fails, and the
  two ways out, whether or not one is there. To a TypeScript project: that the `paths` and `baseUrl` of the
  `tsconfig*.json` files at the root of each unit are read, before those at the project's root, and that an import
  written `@/...` or `~/...` that no `paths` maps fails, whether or not one is written. To a Python or TypeScript
  project: that an import by the name of the project's own package is judged in the layer it lands in, and in Python
  fails where it lands in none, whether or not one is written. To a Rust project: that a crate inside the directory of a
  layer is read as that layer's code, whether or not one is there; and that the comments of the root package's `src/`
  are read for markers. To a project that pins Rotproof, in a manifest or in `ROTPROOF_VERSION` of its workflow (read as
  `rotproof check` reads them, so a manifest that cannot be read is told too): that `rotproof check` fails a pin of
  another version than the Rotproof that runs, and one that is no one exact version, so each pin is raised to the
  version that runs, in the forms it names, and installed; `rotproof init` edits none of those files, as it edits no
  lock file, and none of its updates rewrites `ROTPROOF_VERSION`; and that no binary is released for macOS from that
  version, so a Mac that installs the pin finds none. Crossing 2.0.0-rc.4, which fails more of what passed before, it
  says the same way, to a project that has `docs/`: that a link is cut into its file and its fragment before it is
  decoded, so `%23` is part of a file's name and a link written `x.md%23how` fails; and, to a project with code, that a
  file whose code nests more than 50 levels deep fails, with the ways out, whether or not one is there; and, to a
  TypeScript project, that an import that starts with `#` is resolved through the `imports` of the nearest
  `package.json` and judged where it lands, so one a layer may not import fails, and so does one the `imports` do not
  map; and, to a TypeScript project, that each file a call of Vite's `import.meta.glob` matches is an import of the file
  that calls it, so one a layer may not import fails, and so do a pattern that matches no file, one whose alias no
  `paths` maps and a call not written in literals, whether or not one is there; and, to a TypeScript project that
  declares a part below the root, that a pattern or a `base` of `import.meta.glob` that starts with `/` is read from the
  root of the part, as Vite reads it from its root, so one written from the root of the repository (`/ui/src/*.ts` in
  the part `ui`) matches no file and fails, whether or not one is there; and, to a Rust project, that an `unsafe` that
  does not say beside it why it is sound fails, whether or not one is there, and that `core::any::Any` is a raw type
  as `std::any::Any` is and a name `extern crate self as me;` binds is the crate, whether or not either is written; and,
  to a Python project, that the direction check and the dependencies check look a module up the same way, so one found
  from a directory above the file or a unit's root is judged in the layer it lands in, that a directory with no `.py`
  file is no module of the project, and that a relative import that climbs above the top package to the root, or
  starts at the root in a file there, is judged, whether or not one is written; and, to a Python project that declares
  units, that a bare module name is no longer looked up in the directories of the other units, so one that only
  another unit's directory holds is a package that the manifest must list, whether or not one is written; and, to a
  project that has `docs/knowledge/`, that a day of `verified` that has not come fails, as a date heading of the log
  does, and so does a key of `follows` that names a directory holding no code; and, to a repository of records only
  that still has `.rotproof/layers.md`, that `rotproof check` fails the page, which describes layers the project does
  not have, and that the upgrade removes it. Crossing 2.0.0-rc.5 it says, to a TypeScript project, that
  `setAttribute("srcdoc", x)` and `execCommand("insertHTML", false, x)` put a string into the page as HTML and fail,
  whether or not either is written; and, to a TypeScript project, in one line, the imports that passed and are judged
  now (behind a cast or by `globalThis.require`, the entry of `paths` tsc takes, a `#name` of a package in the raw
  types and the environment, and an import of an entry file), whether or not any is written; and, to a project where a
  TypeScript part has another beside it and one of them declares units, that a subpath the package of another part does
  not export fails; and, to a Python project, that an import of an entry file and `import __main__` fail, whether or not
  either is written; and, to a Python project, that the processes of `multiprocessing` and `concurrent.futures` are
  I/O and fail in the inner layers, whether or not one is started, and where an approval of an entry that is gone is
  now; and, to a Python project with screens, that a reference between templates is judged as Django reads its name
  too, whether or not a template writes such a name; and, to a project that declares something absent, its units too,
  that an import of it fails however it is written, whether or not one is; and, to a Python project, that a port of
  `protocol.inbound` takes only types of a
  kind `validated_types` names, so every other type of data a port takes fails, with the ways out, whether or not a
  port is there; and, to a project with code, that a function that is a copy of another fails, what is compared, and
  that one is kept and called, whether or not a copy is there; and, to a Rust project, that `#[cfg(test)]` and
  `#![cfg(test)]` free what they mark and nothing after it, that a name bound like a crate of another layer stands for
  what it is bound to too, that a path through the modules of its own file is judged from the name it reaches, that the
  `r#` of a raw identifier is no part of the name, and that neither an associated type nor a name bound in a function
  hides the methods of an enum of the same name, whether or not any is written; and, to a project that declares units,
  that a unit whose `path` is inside the `root` of another, deeper than its own, cannot be read, whether or not one sits
  so; and, to a TypeScript project that declares a part below the root, that an import that starts with `/` is read from
  the root of the part, whether or not one is written; and, to a project whose tree holds a link, where the files are
  read, that on Windows a link behind a symbolic link to a directory, whose target is not there, is judged where Windows
  would make it; and, to a project that keeps records, that a comment in them is read as GitHub reads it (see "Comments
  in the records"), so that what some hid is read and what others left shown is hidden, whether or not a record holds
  one. Crossing 2.0.0-rc.4, to a project whose tree holds a link, where the files are read, it says that a
  command that would write through a link out of the root
  stops before it writes anything, where it wrote what the link leads to, and that `rotproof check` fails such a link; a
  project that has one on a place the upgrade writes is stopped by it before anything is said. A declaration that names the field
  `ui`, as one written before 2.0.0-rc.2 does, has it renamed `ui_design` first, on its line, with its value and
  comments kept (`renamed in .config/rotproof.toml: ui to ui_design`); until then `rotproof check` fails on the field
  it does not know, and says that `rotproof init` renames it. For a project that declares units and has no
  document that follows them, it also drafts one, once ("The document of the units"). A knowledge document that holds
  and pinned the units of the declaration (`::unit`, `::part.unit`) as Rotproof hashed them before 2.0.0-rc.5, on how
  their tables were written, is pinned at them again as they are hashed now (see "The records"), while the declaration,
  as it is before the upgrade writes it, says of them what it said when they were pinned: its pin is the hash the
  generic hashing of tables gives the units of that declaration (`pinned .config/rotproof.toml::unit again in
  docs/knowledge/units.md: ...`). This comes before anything else is written, on every run, whatever `files` is, and
  the document keeps its byte order mark and its line endings, as `rotproof follows` keeps them. A pin over units that
  have changed since is left as it is, and `rotproof check` fails on it until the document is read again and pinned:
  only the way of hashing moves, over what the review read. No other command but `rotproof follows` rewrites a pin a
  document holds. It never changes the
  declaration's other values but what `rotproof create` adds to `allowed` for a kind of `validated_types` (see "The
  layers"), and once it has set `files`, running it again applies no update and sets nothing: it
  still writes what Rotproof keeps that is not there or has changed, as `rotproof create` does, drafts that
  document when none follows the units and pins again a document that pinned them as before, and then says first that
  the files are up to the version already
  (`the project's files are up to <version> already, so nothing is upgraded; what follows is ...`). Where it writes
  the guide or the page on the layers again, it names each rule that is not as it was before the run, one on a line
  (`rule added: <sentence>`, `rule changed: ...`, `rule removed: ...`), and then says to correct what the project's own
  documents say of them, which no check reads: a rule that was loosened fails nothing, and a document that says an
  import is forbidden stays wrong. The rules are those the guide holds the project to, each named by its sentence in
  bold, so a project that declares no units is told nothing of theirs; what a rule says is its text on the page, up to
  the next item, table or heading, and the table of the layers is a rule of its own. A rule that moved, lines wrapped
  otherwise, and a rule that came into the guide or left it because the project declares units now, or no more, are no
  change; a sentence worded otherwise is one rule removed and one added, but one that only ends in `:` for `.` names the
  same rule. `rotproof create`, which writes the two files again after an edit of the declaration, names none, and
  neither does the first run in a project with no guide yet; `rotproof init` run after such an edit in its place names
  what the edit brought (the rules of a UI, or of parts). A rule of the records that a version only said in fewer
  words, and that asks for nothing new, is `rule shortened: ...` in an upgrade from the version before it, with where
  the details it left out are, so that a rule that did change is not read past among them: 2.0.0-rc.5 shortened five,
  and says so to a project from 2.0.0-rc.4. From an older version, whose guide may have said something else, they are
  `rule changed`. It never writes the project's `AGENTS.md`, but says on every run, as `note: ...` lines, what its map
  has gone behind on (see "The map in `AGENTS.md`").
- **An update only adds, or takes out what Rotproof itself wrote and no longer keeps, matched exactly,** and does
  nothing when its file is as the update leaves it already. It writes the file back with the line endings and the
  byte order mark it had, and `.claude/settings.json` indented, with every other key and value in the order it had. What
  it cannot do without a person (its file is not in a form Rotproof can read), `rotproof init` says, exits 2 and leaves
  `files` as it was: do it by hand, or decline the update by its name in `declined`, and run `rotproof init` again. When
  its file is missing, the update has nothing to take out, and asks for nothing.

| Update | Version | File | What it does |
|---|---|---|---|
| `claude-remove-stop-hook` | 1.0.0-rc.1 | `.claude/settings.json` | Takes out each `Stop` hook whose command is exactly `rotproof stop-hook`, or the hook beside it that 0.4.0 added (it said when `rotproof` was not on the `PATH`), a group left with no hook, `Stop` when no group is left, and `hooks` when no event is left (see "The hooks Rotproof no longer writes"). Written again as above |
| `claude-remove-time-hook` | 1.0.0-rc.4 | `.claude/settings.json` | Takes out each hook on `SessionStart` and `UserPromptSubmit` whose command is exactly `rotproof time-hook`, a group left with no hook, an event left with no group, and `hooks` when no event is left (see "The hooks Rotproof no longer writes"). A hook with another command that runs it, such as a path to the binary, stays. Written again as above |
| `claude-remove-deny-approvals` | 2.0.0-rc.2 | `.claude/settings.json` | Takes out each `"Edit(/.config/rotproof-approved.toml)"` of `permissions.deny`, which `rotproof create` wrote until 2.0.0-rc.1 so that an agent could not write the approvals file, `deny` when no rule is left, and `permissions` when no key is left (see "Approving a forbidden import"). A rule with another text stays. Written again as above: a file with nothing else in it ends as `{}` and is not deleted |

The two updates 0.4.0 brought, `claude-stop-hook-on-path` and `claude-time-hook`, which added the hooks the first two
updates above take out again, are gone, as nothing adds those hooks now, and so is `claude-deny-approvals`, which added
the rule the last one takes out. A declaration that still names one of them in `declined` is reported by `rotproof
check` as naming no update: take the name out. `rotproof create` writes no `.claude/settings.json` any more.

Among the files Rotproof generates is `.rotproof/AGENTS.md`: the rules Rotproof keeps, written for the project's
stack (for a project that declares parts of several stacks, a section of the layers for each: see "Parts"). An agent
loads it into every session, so it holds what every session needs and no more. It lists the layers with where each
lives and what it may import (from `layers/table.toml`), says each rule of the layers in its first sentence alone,
the sentence in bold, and says that `.rotproof/layers.md` has it in full and which lines of it to read, never the whole
page: those `rotproof check` names when a rule fails, and the one rule that a change of the layers, the units or the
parts, an approval or a baseline concerns. It says the rules of units only to a project that declares `[[unit]]` (in a
project of parts, in the section of a stack one of whose parts declares `[[part.unit]]`), so declaring the first unit
rewrites it. It gives the rules of the records, starting with reading the knowledge index before work, and where open
work is kept (an issue), each in the few words an agent needs in every session: how a document is written is in
`docs/knowledge/rules.md`, which it says to read before one is written or changed, and the form of an entry of the log
in `rotproof log --help`. It says which words `rotproof check` fails on in a comment only to a project that has layers,
and the form of `todo_link` only to one that declares it, so declaring it, changing it or taking it out rewrites the
guide, as declaring the first unit does: run `rotproof create` after it. For how to run Rotproof it says one thing, to
read `.rotproof/running.md`. It names the Rotproof version that wrote it, so after an upgrade `rotproof check` fails
until `rotproof init` (or `rotproof create`) has rewritten it. Edited by hand, it fails too: a project's own rules go in
its own `AGENTS.md`. Its size is bounded by Rotproof's own tests: 9.5 KiB for a project of one stack, with every UI,
with units or none and with `todo_link` or none, 5 KiB for its section on the layers of one stack, 18.5 KiB for a
project of parts, in every combination of the three stacks with every UI and with units or none, and 3.75 KiB for a
repository of records only.

`.rotproof/layers.md` is generated beside it for a project that has layers: each rule of the layers in full, of which
the guide says the first sentence, cut from this text so that the two cannot differ: what each rule allows, how to fix
a finding, and what is the person's decision, with the rules of units whether the project declares any or not. The
rules of units are the last of the section on the layers, under their own heading, `### The units` (`### The units of
the python parts` in a project of parts), which the guide has too where it says them, so that a knowledge document
follows them alone (`.rotproof/layers.md::the-units`, see "The document of the units") and fails when an upgrade
changes what a unit may import, not when another rule changes. It is long, so an agent reads one rule of it at a time,
when it changes the layers or a check fails on one: `rotproof check` names the lines (see "The order of the findings,
and the warnings"). It names the version that wrote it and fails `rotproof check` when missing, out of date or edited,
as the guide does, and `rotproof guide --layers` prints it. A project with no layers (a repository of records only,
`stack = "none"`) has no such page: one left from when the project had layers describes layers it does not have, so
`rotproof check` fails it while it is there and `rotproof create` (and `rotproof init`, on an upgrade) removes it, as
`.rotproof/readers.md` is removed once no unit is shared. Rotproof's tests bound it at 40 KiB, `.rotproof/running.md` at
13 KiB and `docs/knowledge/rules.md` at 9.5 KiB, a little over their size when the bounds were set, to stop them
growing.

`.rotproof/running.md` is generated too, the same text whatever the stack. It holds what an agent needs only when it
upgrades Rotproof or runs a command: when to run each command, and how to upgrade (in a commit of its own,
`rotproof init`, and how to read each line it prints, with `declined`). It says how to judge, and never which command
comes next: `rotproof check` and `rotproof init` say that, so a second place that did could drift from them. It is
written beside the guide and nowhere an agent loads by itself, such as a directory of skills: an agent reads it because
the guide names it, and reads the guide only when the project points it there. It carries no version, so an upgrade
rewrites it only when its text changed; when `files` is behind, `rotproof check` names `rotproof init` for it, as for
the guide.

The guide only helps if your agent reads it. Rotproof writes no `AGENTS.md` or `CLAUDE.md`, nor anything else an agent
reads by itself: what an agent is told belongs to the person, and a line Rotproof wrote there would change what the
agent obeys whenever Rotproof is upgraded. So it asks instead. When neither the root's `AGENTS.md` nor its `CLAUDE.md`
names `.rotproof/AGENTS.md`, in any words, and `declined` does not name `guide-pointer`, `rotproof create` and
`rotproof init` end by asking whether the project's agent should read the guide, and exit 2 (after doing all they do
otherwise: `rotproof init` sets `files`):

```text
ask the person: should this project's agent read the rules Rotproof keeps, in .rotproof/AGENTS.md? The person decides; an agent asks before it adds the line or declines
  yes: add this line to the file the agent reads first (here: AGENTS.md):
    The rules Rotproof keeps: @.rotproof/AGENTS.md
  no: add "guide-pointer" to declined in .config/rotproof.toml
```

The question names the files of the two that are there, or, with neither, says to ask the person which file to make.
The line is a sentence with the path bare, not in backticks: an agent that brings files in by `@path` (Claude Code,
from `CLAUDE.md`) brings the guide in, and one that does not reads the path as where to look. Which file the agent reads
first, and whether one file brings in another, is not looked at: that is the agent's own, and changes with its version.
`rotproof check` fails on the same judgement until the question is answered (see "What `rotproof check` checks"), so it
cannot be skipped; answered either way, nothing asks it again. A project that declines it is checked as any other, but
its agent knows only the rules `rotproof check` enforces, not those it cannot (reading the knowledge index before work,
asking a person before writing knowledge, keeping open work in an issue). A project that kept the `CLAUDE.md`
`rotproof create` wrote before 2.0 imports the guide already, and is not asked.

## The hooks Rotproof no longer writes

Until 1.0.0-rc.3, Rotproof wrote two hooks into `.claude/settings.json`, for Claude Code. Neither is written now, and
`rotproof init` takes each out of a project's settings. Neither command exists any more, but a settings file that runs
the binary by path (the update matches only the commands Rotproof wrote, exactly) keeps its hook through any upgrade, so
a command line that names `stop-hook` or `time-hook` says in one line that the hook was removed and what to do about
it, and exits 1, whatever else is wrong with it. It never exits 2: Claude Code takes exit code 2 from a `Stop` hook as
"send Claude back to work" (up to 8 times in a row) and from a `UserPromptSubmit` hook as "block the prompt", where exit
code 1 is an error that is only shown. The hook input on stdin is not read.

- **The `Stop` hook, `rotproof stop-hook`,** sent the agent back when its last message left something open and nothing
  in `docs/` changed. It went with the records of work it asked for. `rotproof init` takes it out (the update
  `claude-remove-stop-hook`).
- **The `SessionStart` and `UserPromptSubmit` hook, `rotproof time-hook`,** told the agent the time now (0.4.0 to
  1.0.0-rc.3). It was written when `rotproof check` failed on a time that had not come, and an agent wrote a guess a
  few minutes ahead of the clock. The records hold a day now, and Claude Code gives the agent the day itself.
  `rotproof init` takes it out (the update `claude-remove-time-hook`), matched exactly: a hook whose command is another
  text (a path to the binary) stays, and fails with the line above at the start of every session and on every prompt
  until it is removed by hand. The rule it repeated, to read a day from the clock and never from memory, is in the
  `.rotproof/AGENTS.md` that `rotproof create` writes; `rotproof check` still fails on a day that has not come.

## Approving a forbidden import

Sometimes a project means to break the layer table: a framework forces an import, or a fix cannot wait for the
refactoring. A new such import passes only as an entry in `.config/rotproof-approved.toml`, which `rotproof approve`
adds, with the reason it is given (what already failed when the project froze it is the baseline's: see "Freezing the
violations there are"):

```sh
rotproof approve domain/model.py infrastructure.db --reason "the ORM's session factory must be built where the model is"
```

The file and the import are named as `rotproof check` names them: the file from the root, and the import as the check
writes it (a Python dotted name, a TypeScript specifier, a crate's dependency). In Python, each name of
`from m import n` is its own import, `m.n`, whether `n` is a module or not: approving `m` approves none of them. The
I/O of the inner layers (see "The inner layers do no I/O") is approved the same way, and the import is the entry of
Rotproof's table that the finding names (`rotproof approve domain/report.py shutil --reason "..."`), which covers every
use of that entry in the file, whatever names it uses under it; a name judged by an allowlist (`os.getcwd`), a group
(`clock`) and a method of the net (`read_text`) are entries of their own. A package no list allows in an inner layer
is approved by the package as the finding names it (a Python distribution as PEP 503 writes it: lowercase, each run of
`-`, `_` and `.` one `-`): `rotproof approve domain/report.py requests --reason "..."`. Several imports of one file that are kept for one reason
are named together (`rotproof approve domain/report.py shutil clock --reason "..."`): each gets an entry of its own,
the same as when it is approved alone, and when any of them is not forbidden, is approved already or is named twice,
none is written, and every reason is said. A raw type of the protocol layer (see "What `rotproof check` checks") is
approved the same way, and the import is what the finding names (`typing.Any`, `object`, `any`, `std::any::Any`,
`parameter x of f has no annotation`, a name of `raw_types`): `rotproof approve protocol/inbound/order.py typing.Any
--reason "..."` covers every line of the file that writes it. So is a parameter of a port that takes a type of no kind
`validated_types` names, and the import is the parameter: `rotproof approve protocol/inbound/ports.py "parameter limit
of Search.run" --reason "..."`.
`rotproof approve` shows the forbidden import, signs with git's `user.name`, and adds the entry (the file keeps a byte
order mark and its line endings, CRLF on every line when one line had it, and so it does when `--prune` removes
entries). It asks nothing, so an agent's shell can run it, but it takes no approval without `--reason` (an empty one
fails), and it fails when `user.name` is not set, as the entry would carry no name:

```toml
[[kept]]
from = "domain/model.py"
import = "infrastructure.db"
reason = "the ORM's session factory must be built where the model is"
approved = { by = "someone", at = "2026-10-06T09:00:00+09:00" }
```

- **Run it only when the user asked for the exception, and say that you ran it.** The guide in `.rotproof/AGENTS.md`
  says so. There is no comment that silences the check on the import's line: it would be the easiest thing for an
  agent to write.
- **Claude Code is not denied editing the file.** Until 2.0.0-rc.1 the `.claude/settings.json` that `rotproof create`
  wrote held `"permissions": { "deny": ["Edit(/.config/rotproof-approved.toml)"] }`, which refused Claude Code's edit
  tools and its shell's file commands and redirects on the file. It is not written now, and `rotproof init` takes it
  out of a project's settings (see "Upgrading Rotproof"): an approval is kept in view by the check, which prints it on
  every run and counts it, and not by keeping the agent from the file.
- **An approval never hides.** `rotproof check` passes the approved import on every line of its file, and prints every
  approval on every run.
- **An approval follows the code.** An entry that matches no forbidden import fails: the import moved away, was
  fixed, or became allowed. `rotproof approve --prune` removes those entries. It needs no terminal, since it only
  takes approvals away and never lets anything pass that failed before. Every other entry is kept, and every comment
  outside a removed one: those above it go above the next entry, or to the end of the file when none is left.
- **The one file that writes HTML as a string is approved as it is.** A TypeScript project that names such a file
  as `raw_html` in the declaration (see "What `rotproof check` checks") approves it with the same command, in the
  same file and with a reason: `rotproof approve src/ui/atoms/RawHtml.tsx raw-html:18156ac1 --reason "..."`. The
  key is the one the finding prints: `raw-html:` and the hash of the file's text, the first 8 hex digits of
  SHA-256 with every line ending as `\n`, as a key of `follows` is pinned. Any change to the file is another key:
  the file fails again and the entry matches nothing, until it is pruned and the file is approved as it is now.
  No other file is approved for this.
- **A copy of a function is no import.** `rotproof approve <file> <import>` refuses its key (`copy:ed67102f`), and an
  entry of `[[kept]]` written for one by hand matches nothing. What keeps one is below.
- **The number of approvals can have a limit.** `approved_max = 3` in `.config/rotproof.toml` is the most entries the
  approvals file may hold, an entry that matches nothing counted too, and an `[[apart]]` of a copy too, but no
  `[[together]]`, which passes in exchange for a comparison (see "Keeping a copy of a function"); `rotproof check` fails
  above it, naming both
  files. `0` allows none. Without the key there is no limit, and the check prints every approval all the same. With
  `stack = "none"`, which has no import to approve, the declaration fails, as with `todo_link`.
  The limit is not a barrier but a count that cannot grow in silence: raising it is a change of the declaration, which
  the diff shows, and the guide tells an agent that raising it to pass the check is not its decision.
- **This does not prevent an exception; it makes one visible.** Nothing stops a run of `rotproof approve` that nobody
  asked for, or a script that writes the file. What stays is that an approval is a named line with its reason, printed
  on every run, which fails once it matches nothing, and which a reviewer sees in the diff.

### Keeping a copy of a function

`rotproof check` fails on a function that is a copy of another (see "What `rotproof check` checks"). It reads how the
two are written, and two rules may be written alike and be two all the same: what tells is what happens when one of them
changes alone. If that is an accident, they are one rule, and one function is kept and called. If it is right, they are
two, and only a person can say so. The approvals file holds what was said, in one of two forms:

```toml
[[apart]]
copy = "copy:ed67102f"
units = ["mail", "orders"]
reason = "the fee of a mail is the carrier's, and that of an order the shop's: either changes with no word to the other"
approved = { by = "someone", at = "2026-12-25T09:00:00+09:00" }

[[together]]
places = [
    "ui/src/domain/price.ts::total",
    "admin/src/domain/price.ts::total",
]
reason = "ui and admin are built and shipped apart, and share no package"
```

- **`[[apart]]` says that each function may change alone.** `rotproof approve --apart copy:ed67102f --reason "..."`
  writes it for the copy the finding names, with the units it stands in, signed with git's `user.name` as an approval
  is. Run it only when the user said it of that copy, and say that you ran it. The unit of a project, or of a part, that
  declares none is its directory: `./`, `ui/`. The entry names no function and no file, so renaming or moving one keeps
  it, and so does changing a string or a number while the two are a copy still. It passes the pairs whose two units it
  names, and is printed on every run with where the functions are now:
  - The copy in one more unit fails, with every place it is in. Said again by the same command, the one entry names the
    units it has now.
  - When one of the functions is changed so that they are no copy, as the entry says it may be, the entry matches
    nothing: it fails until `rotproof approve --prune` takes it out, or takes out the unit that holds the copy no more.
  - When all are changed alike, the copy has another key: it fails, and the entry matches nothing. Two that changed
    together were one rule, or the user says once more that they are two.
  - While a second copy of the same form is there that has nothing to do with the first (see "What `rotproof check`
    checks"), the key names neither. Both fail, and the entry is said to name none now: it holds again once the one that
    came is joined, and `--prune` leaves it until then. When the user says that both may stay, each is kept by its own
    key. One copy is kept by one entry: the entry of the form holds no more for a copy that has one under its own key,
    and `--prune` takes it out once no other copy of the form fails.
  - A copy within one unit is kept by an entry that names that unit alone, and one more function of that unit with the
    same body passes by it too. Beside a copy in another unit it is not: two functions of one unit fail whatever the
    entry names, and the command refuses the copy until one function is left in each unit, which is called there.
- **`[[together]]` says that the functions change as one, and cannot be one.** A part imports nothing of another, so a
  function that two parts of one stack need stands in each, when they are not made one part. `rotproof approve
  --together copy:ed67102f --reason "..."` writes it, with each function as the file from the root, `::` and its names;
  a name that a file defines again is told from the first by its place among them (`::total#2`). The copy passes in
  exchange for a comparison: on every run the bodies are held against each other, whatever their length, and the check
  fails, under a heading of its own, when they are not the same, to the last name, string and number, when one is not
  there, or when two of them are in one part. Only the bodies are: neither a signature nor what a parameter is by
  default. That leaves a person nothing to weigh, so an agent may run it itself, and it is not signed.
  - The way out is to change the others as the one was. Where the functions hold one rule no longer, or one is gone for
    good, the entry is taken out by hand, which `--prune` never does.
  - Where a function moved, `--together` with the copy the check then finds writes the entry again over the one that
    names another of its functions. It refuses while that entry names a function that is there still and is not of the
    copy: it was changed alone, or was not changed when the others were, and it is changed as they are first. A function
    that comes above one of the same name takes the name it had: what is said of the entry then lists each function of
    that name with its line.
  - The command refuses a copy that stands twice in one part, where one function is kept, and functions whose bodies are
    not the same.
- **While a file of the code cannot be read,** as it has a syntax error, leaves a bracket open or is not UTF-8, a
  function that is not found may be in it: no entry of either form is said to match nothing, `--prune` takes out none,
  and `--apart` writes over none.
- **Both are refused for a copy that is not found, or that is kept already.** The key is the hash of the body as this
  version of Rotproof reads it. A version that reads the same code otherwise says so in "Upgrading Rotproof".

## Freezing the violations there are

A project that adopts Rotproof in code that already breaks the layer table has more violations than anyone fixes on
the first day. `moving` (see "The code that is moving") carries it while the code is moved into the layers. Once every
file is in a layer, what still fails can be frozen in one act, from 2.0.0-rc.2, instead of being approved one import at a
time with a reason each (see "Approving a forbidden import"):

```sh
rotproof baseline
```

It writes `.config/rotproof-baseline.toml` with every violation `rotproof approve` could keep: a forbidden import of
the layer table, a use of the I/O the inner layers do none of (see "The inner layers do no I/O") and a raw type of the
protocol layer (see "What `rotproof check` checks"), each keyed as an
approval is, by the file that imports and what it imports as `rotproof check` names it (the entry of Rotproof's table,
for the I/O; what the finding names, for a raw type), never by the line, and one entry for each such pair whatever lines
it is on. It writes every copy of a function too (below). An entry has no reason and
no name, as nobody decided to keep it: it was there. What an approval covers is left out, so each violation has one
home. The file records how many entries it was written with:

```toml
# (a comment at the top, which says what the file is)
count = 2

[[entry]]
from = "domain/model.py"
import = "infrastructure.db"

[[entry]]
from = "domain/report.py"
import = "shutil"
```

A raw type of the protocol layer is frozen, as an entry of the I/O table is, with the name the finding prints as its
import. A copy of a function is frozen with an entry for each file it stands in, whose import is the key of the copy
(`copy:ed67102f`), the hash of its form. So the same function copied into one more file fails, and a frozen copy whose
functions are all changed alike has another key: it fails, as the functions were to be made one when they were touched,
and the entries match nothing. Renaming a function, moving it within its file and changing a string or a number keep the
key. When a second copy of the same form comes that has nothing to do with the first (see "What `rotproof check`
checks"), the key names neither: both fail, the entries are said to freeze nothing now, and `--prune` leaves them, as
they hold again once the one that came is joined. Two copies of one form that were there when the file was written are
frozen each by a key of its own, which holds when the other is joined. A function pasted once more into a file that is
frozen for its copy passes, as a second import of one thing in a frozen file does. Environment reads, strings written
as HTML, comments that switch
the type checker off, markers, an `unsafe`
that does not say why it is sound, code nested deeper than a person writes and missing dependencies are not frozen: they stay failures to fix, and `rotproof baseline`
says so.

- **It is written once.** `rotproof baseline` exits 2, writing nothing, when the file is there already, when `moving`
  in `.config/rotproof.toml` is not empty (move the code into the layers first: the baseline freezes what is left once
  everything is in one, and a path still moving is not judged by any of these checks), when the approvals file cannot
  be read, when the project is a repository of records only, which has no layers, and when there is nothing to freeze.
  It needs no terminal and no `user.name`, as it signs nothing.
- **A violation that is not in the file fails,** as it did before the file: a new import, another file importing the
  same thing, and another entry of the table in a file that has one frozen are each a finding, printed as any is. A
  violation in the file passes and is not printed.
- **The baseline follows the code and only shrinks.** An entry that matches no violation fails: the import was fixed,
  moved, became allowed, or an approval covers it now, or one of the functions of a copy was taken out, moved or
  changed. While a file of the code cannot be read, which the check names, no entry of a copy is said to match
  nothing or removed: its other function may be in that file. `rotproof baseline --prune` removes those entries and lowers
  `count` to the number of entries left, so that the room a fixed violation left cannot be taken by another. It never
  lets anything pass that failed before. An approval and a baseline entry for one import are two homes, and the
  entry is the one that matches nothing. `rotproof approve --prune` prunes the approvals only.
- **The count detects growth; it is not a barrier.** `rotproof check` fails when the file holds more entries than its
  `count`, as one finding that names the file. Nothing stops a person or an agent from writing the file again, or from
  raising the count with a new entry: what stays is that the file is written once and `check` can read only the
  working tree, so a baseline written again larger shows in the diff of the file, which a reviewer sees. The guide in
  `.rotproof/AGENTS.md` says to run `rotproof baseline` only when the user asked, never to write it again and never to
  raise `count` or add an entry to pass the check, as it says of `approved_max`. That is the same spirit as
  `approved_max`: the file is kept in view, not made unwritable.
- **One line is printed on every run,** apart from the findings and the warnings, once the file is there, and no line
  for each entry: `baseline: 12 entries remain in .config/rotproof-baseline.toml` (`1 entry remains`, and
  `baseline: no entry remains in .config/rotproof-baseline.toml: remove the file` once every violation is fixed). It
  counts the entries of the file, an entry that matches nothing included, which fails on its own. A file that cannot
  be read fails, with a missing `count`, an unknown field, an entry with a field empty and two entries for one import
  among its reasons, and a file named otherwise (`Rotproof-Baseline.toml`) freezes nothing, and fails.
- **The file keeps its line endings and its byte order mark** when `--prune` writes it, as the approvals file does, and
  its comments as `rotproof approve --prune` keeps them. `rotproof init` and `rotproof create` write and mention nothing
  of it: it is a decision to freeze, and the user's.

## The layers

A project declares its structure in `.config/rotproof.toml`, the directory tools share for their configuration.
`rotproof init` writes it, and from then on it is the project's file: Rotproof only adds a field it lacks, sets
`files` on an upgrade, and adds to `allowed` the package of a kind `validated_types` names (below). pip installs only
the Rotproof binary: the layer
definitions are built into it, and the declaration is never shipped with it.

```toml
stack = "python"         # python | typescript | rust | none
areas = ["billing", "records"]  # the areas knowledge is grouped by, in this order (see The records)
ui_design = "atomic"     # the screens: atomic | none (rust: none; a stack of none has no ui_design)
absent = ["ui.templates"]  # layers or levels this project does not have
unchecked = ["scripts"]  # paths outside the layers that Rotproof does not look into
moving = ["legacy"]      # optional: paths of the project's own code that is not in a layer yet (see below)
todo_link = "number"     # optional, number | key: a TODO may stay when it names its issue (see below)
approved_max = 3         # optional, a count: the most approvals the project holds (see "Approving a forbidden import")
raw_html = "src/ui/atoms/RawHtml.tsx"  # optional, typescript: the one file that may write a string as HTML, once approved
raw_types = ["pydantic.JsonValue"]      # optional: the project's own raw types, by the full name its code writes (see below)
validated_types = ["pydantic.BaseModel"]  # optional, python: kinds of type that check their fields (see below)

[dependencies]           # optional: what the manifests and the tree cannot say (see "What `rotproof check` checks")
imports = { dotenv = "python-dotenv" }  # Python only: the distribution an import is of
without_import = ["openpyxl"]           # dependencies the code uses without importing them
allowed = { domain = ["pydantic"], "presentation.models" = ["zustand"] }  # Python and TypeScript: the packages an inner layer may import
```

`todo_link`, `approved_max`, `raw_html`, `raw_types`, `validated_types` and `allowed` (under `[dependencies]`, below)
are the keys of the declaration that `rotproof init` and `rotproof create` never write, but for the package of a kind
`validated_types` names in `allowed` (below): a project that wants one adds it by hand, and everything else is as
without it. Without `todo_link` the marker check below fails on every `TODO`; without `approved_max` the number of
approvals has no limit; without `raw_html` no file may write a string into the page as HTML; without `raw_types` only
the raw types of the language fail in the protocol layer. `raw_types` is a list of names, each the full name a library's
raw type is written with in the code: in Python the dotted name its import resolves to (`pydantic.JsonValue`), in
TypeScript the specifier of the import and the export (`type-fest.JsonValue`, `@prisma/client.Prisma.JsonValue`), in
Rust the path of the item (`serde_json::Value`). The declaration fails on a name that is empty, holds a space, or is not
written so (Python: at least two dotted parts, none empty; TypeScript: a dot in it, and not at its start or end; Rust:
at least two parts joined by `::`, none empty), and with `stack = "none"`, which has no code to read, whether the list
holds names or is empty. A name that no code writes passes: the list says what the project holds raw, and is no list of
what exists. `validated_types` (Python only) lists the kinds of type that check their fields when a value is made, which
a port of `protocol.inbound` takes: each a base class or a decorator, by the dotted name its import resolves to
(`pydantic.BaseModel`, `pydantic.dataclasses.dataclass`, or a base class of the project's own that checks the fields);
without it no class is of such a kind, so every type of data a port takes fails ("What `rotproof check` checks"). Which
kind checks is the user's to say, and Rotproof never reads whether it does. The declaration fails on a name that holds a
space or is not two dotted parts or more, none empty; on a kind of the standard library that checks nothing
(`dataclasses.dataclass`, `typing.TypedDict`, `typing_extensions.TypedDict`, `typing.NamedTuple`,
`typing_extensions.NamedTuple`, `collections.namedtuple`); in a project that is not Python; and with `stack = "none"`,
whether the list holds names or is empty. `todo_link` is `"number"` for `TODO(#123): what is left`, or `"key"` for
`TODO(ABC-123): what is left`; any other value fails, naming the two, and so does the key with `stack = "none"`, which
has no code to read. The declaration is read strictly, with a field Rotproof does not know failing it, so a Rotproof
older than the one that brought `todo_link` cannot read a declaration that holds it: a project pins an exact version of
Rotproof, and moves it before it adds the key. Whether a project declares any of them is a person's decision, which an
agent never makes to pass the check: the guide says so, and for `todo_link`, which the guide names only to a project
that declares it, the help of `rotproof check`.

`moving` lists the paths of the project's own code that is not in a layer yet, in a project that adopts Rotproof in the
middle of a refactoring. It is no `unchecked`: `unchecked` is for code that is never moved (generated or vendored
files), and `moving` for code that is to go into the layers. It is written as `unchecked` is, from the root with `/`,
and judged as it is: a path that holds or sits in a layer, that holds a unit (the finding names every unit it holds),
or that does not exist fails (but a path
of `unchecked` that the project's own `.gitignore` files leave out, which is code a build generates: it is listed
before the build, as on a fresh checkout, and passes there and after the build alike; `moving` has no such way, as it
lists code of the project that is there), and the code
in it is judged by no check (not the direction, not the markers, not the structure), with one exception: the imports of
the code of `moving` count as uses in the dependencies check, so that a manifest that lists what the code needs does not
fail for the code that has not moved yet (a runtime dependency that only that code imports is not unused). A path of `moving` that is, or
lies in, a place the layout reads as tests (Python's `tests/`, a TypeScript file named `*.test.*` or `*.spec.*`, a
`__tests__/` directory) fails too, since tests stay where they are and are no code to move into a layer: it is taken
out of `moving`, or listed in `unchecked` when no check is to read it. A path of `moving` that the project's own
`.gitignore` files leave out, there or not, fails as well: code a build generates is moved into no layer, and the
finding sends it to `unchecked`. A test in a broader path of `moving` is
neither counted nor given layers. What `rotproof check` does with
it is to count it and say which files to move first (see "The code that is moving"), and, as for `unchecked`, to list
every import of it by the code of an inner layer (see "The inner layers do no I/O"). `rotproof init` writes
`moving = []` into a declaration it makes, `rotproof create` adds it to none, and a Rotproof older than the one that
brought it cannot read a declaration that holds it, as for `todo_link`. A repository with `stack = "none"` has no code
to move, so `moving` must be empty there.

`[dependencies]` is the table that tells the check of the dependencies (see "What `rotproof check` checks") what the
manifests and the tree cannot: `imports` maps the name of an import to the distribution that provides it, as the code
writes the name (`dotenv`), and a dotted name covers the modules below it (`google.cloud.storage`), the longest entry
winning; and `without_import` lists the dependencies the code uses without importing them, as the manifest lists them
(`openpyxl`, which `pandas` loads). `imports` is Python's: an import and a dependency are one name in the other stacks,
so it fails there, and so does any key of the table with `stack = "none"`, which has no code. A name that
`without_import` lists and no manifest of the project lists as a runtime dependency fails, so the table does not keep
what is gone. `rotproof init` and `rotproof create` write none of it, a project adds the table by hand, and a Rotproof
older than the one that brought it cannot read a declaration that holds it, as for `todo_link`. The verdict is decided
from this table and the tree alone: nothing is installed, so it is the same on every machine and in CI.

`allowed` lists the packages the inner layers may import, in Python and TypeScript (see "Packages: what is allowed in an
inner layer"): a table whose keys are a layer (`domain`, `protocol`, `application`, `presentation`) or a level of one
(`protocol.inbound`, `presentation.models`) and whose values are lists of package names, as the manifest lists them (a
Python distribution, compared as PEP 503 compares names; an npm package as written, `@scope/name` included). A layer's
key covers its levels, and a level's key adds to that level. A `[[unit]]` table has an `allowed` of its own, **added**
to the project's for the code of that unit. A key written with a dot is written in quotes
(`"presentation.models" = ["zustand"]`): without them TOML reads `presentation.models = [...]` as the table `models`
inside the table `presentation`, which the declaration refuses, naming the key to quote. The declaration fails on: a key
that is no layer or level of the table; a key for `infrastructure`, `composition` or `ui` (and their levels), which
import any package; a key for a layer or level the project lacks, which is a project-level key that no unit has, or a
unit's own key for a place that unit lacks (declared absent, or left out by the UI, as `presentation` is with `ui =
"none"`); a value that is no list of names, or a name that is empty; a name allowed twice for the same code (in one
list, in a layer's key and the key of its level, in the project's list and a unit's, or one the layout allows already);
`allowed` in a Rust project, in the project's table or a unit's, and with `stack = "none"`, as for `imports`. A name that
no manifest of the project lists as a dependency of any kind fails, and so does one that no file of the layer or level
(of the unit, for a unit's own list) it is allowed for imports, so that the list does not keep what is gone; these two
are said under the heading of the check of the inner layers, and the first is not judged while no manifest of the
project was read. What the layout of the stack allows (TypeScript: `react` in `presentation.models`, and not
`react-dom`; Python: nothing) is in `layers/<stack>.toml`, is no name of the declaration, and is never judged gone.
Allowing a package is a person's decision: nothing drafts `allowed` from the code, and the guide tells an agent never
to add, change or take out a name to pass the check. One decision writes it: a kind `validated_types` names from a
package (`pydantic.BaseModel`) is the person's decision that `protocol.inbound` checks its data with that package, so
`rotproof create` (and the refresh of an upgrade) adds the package for `protocol.inbound` to `allowed` under
`[dependencies]` (a part's own, for a part) when `protocol.inbound` is not allowed it, and says so (`added to
.config/rotproof.toml: allowed for protocol.inbound: pydantic`); until it does, `rotproof check` names the kind under
the heading of the rule on what a port takes. The package is the module of the kind found in no directory of the
project, as the direction check finds a module, mapped to its distribution by `imports`; a kind of the project's own
code, or of the standard library, needs none. It is looked up from each `protocol.inbound`, as a file of it imports
the kind, and is needed where that one does not find it in the project and is not allowed it: a unit finds its own
package by its name, which is a package to another unit. It is written, never allowed unseen, and never taken out: a
package no file of `protocol.inbound` imports any longer fails as any name of `allowed` no file imports.

What the layers are is written once, in `layers/table.toml`, on the onion architecture:

| Layer | Its levels | May import |
|---|---|---|
| `composition` | | every layer: the one place that wires the program |
| `ui` | `pages` > `templates` > `organisms` > `molecules` > `atoms` (a level imports the levels below it) | `pages`: `presentation.models`, `presentation.display`, `protocol.inbound`. `templates`, `organisms`: `presentation.display`. `molecules`, `atoms`: nothing. Never `application` or `domain` |
| `presentation` | `models` (what a screen holds and decides) > `display` (the plain data handed to the view) | `models`: `protocol.inbound`. `display`: nothing |
| `infrastructure` | `inbound` (entry points: the command line, HTTP, events, jobs), `outbound` (connections: databases, clients, files) | `inbound`: `protocol.inbound` alone. `outbound`: `protocol.outbound` and `domain` |
| `application` | | `protocol`, `domain`: a use case implements an input port and calls output ports |
| `protocol` | `inbound` (input ports, with plain data), `outbound` (output ports) | `inbound`: nothing. `outbound`: `domain` |
| `domain` | | nothing |

One import is allowed beside the table: `protocol.inbound` imports, of its own unit's `domain`, the vocabularies (the
kinds a value may have, with no rule of the domain in them) by name, from the file that defines them (see "What
`rotproof check` checks").
The levels of a layer other than `ui` and `presentation` never import each other. A layer imports itself, its levels
included, and a level imports itself; no level imports the file of its own layer beside the levels (`ui/__init__.py`,
`src/ui/index.ts`). `ui` is the view and `presentation` the state and behaviour of the screens apart from it, the
Presentation Model (Fowler) held to the inward direction of the onion: a model calls the use cases through
`protocol.inbound`, as an entry point does, and draws nothing. A screen that serves several flows (a sign-in that
returns to the screen that opened it, a picker) does not decide where to go next: whatever opens it passes the
destination in (guidance in the role of `presentation.models` and in the guide; no check reads it). `ui_design` says
whether the project has screens, and `absent` which of the layers and levels it has it leaves out: with `ui_design =
"atomic"` the two come, and a project with `ui_design = "none"` has neither. A name in `absent` of a layer that the UI
leaves out fails `rotproof check` and does not stop `rotproof create`, so that an upgrade which adds `ui_design` to a
declaration still runs. A project with screens may declare `presentation` absent (a screen that holds no state of its
own, as a template the server renders), or a level of `ui`, but not both `ui` and `presentation`: that says `ui_design =
"none"` a second way, and the declaration fails, naming it. A unit has no `ui_design` of its own, so a unit with no
screens in a project that has them lists both in its own `absent`. In TypeScript, `presentation` also holds no view: a
`.tsx` or `.jsx` file there fails `rotproof check`, so the state and the hooks of a screen are `.ts` files and a
component goes in `ui` or `composition` (a provider keeps its context and state hook in `presentation` and its thin
component in `ui.pages`, or in `composition` for the whole program). The entry file is no layer, may import
`composition` alone, and is imported by no code (see "Imports of an entry file"). No layer holds general-purpose parts:
a part goes in the layer whose concept it speaks.

Where they live is written once per stack:

| Stack | A layer is | A level is | The entry file | Code Rotproof looks at |
|---|---|---|---|---|
| `python` | `<layer>/__init__.py`, the role as its docstring | `<layer>/<level>/__init__.py` | `__main__.py` | `.py` files anywhere (`.PY` too), except `tests/`; with `ui_design = "atomic"`, template files too (below) |
| `typescript` | `src/<layer>/index.ts`, the role as a doc comment | `src/<layer>/<level>/index.ts` | `src/main.tsx` (Vite's entry point) | every file in `src/`, except the tests (below) |
| `rust` | a crate, `crates/<layer>/`, the role as `//!` | a module, `crates/<layer>/src/<level>/mod.rs` (no UI yet: `ui_design = "none"`) | `src/main.rs` of the root package | every crate in `crates/`, and every `.rs` file in `src/` of the root package but the entry file |

`stack = "none"` declares a repository that keeps records only: `rotproof create` makes no layer, only `docs/`, the
guide and the project's files, and `rotproof check` checks only the records and prints that it did not check the
layers. It is a line in the declaration, not a flag, so the structure check is never switched off where the
declaration still declares layers. Such a declaration has no layer and no code to judge, so a field that speaks of them
fails it: a list in `absent`, `unchecked` or `moving` that is not empty, `ui_design`, `todo_link`, `raw_html`,
`raw_types`, `validated_types`, `approved_max`, a `[[unit]]` table, or a `[dependencies]` that holds anything.

What is declared absent is imported by no layer of the project (of the unit, once units are declared), though the
table allows it: the row of a layer is read without it, in the direction check, in the finding, which says that the
place is declared absent (see "Imports of what is declared absent"), and in the documentation `rotproof create` writes
into each layer. Between units the row holds as it is, since an app reads the layers of a shared unit that it lacks
itself (see "What a unit may import").

A level is declared absent by its dotted name (`absent = ["ui.templates"]`). A layer holds only its levels, so one
whose every level is in `absent` is not there either, and is declared absent as a layer: `absent = ["infrastructure"]`,
not both of its levels, which fails the declaration (it would otherwise make a directory with nothing in it, and
there would be two ways to write one thing). Files `.gitignore` excludes and
hidden files are not looked at, so a virtual environment or a build directory is not code (one thing looks at them, for
a Python project: the search for virtual environments, below; and a layer's import of such a file inside the layer
fails, see "What the layers import of a file inside a layer that no check reads"). A link in the tree is read as what it leads to: a
file it leads to is a file where the link is, and the files of a directory it leads to are files below the link, so
the code a link brings into a layer is checked and counted as that layer's, wherever it is kept, outside the
repository too; a file that two paths lead to is read at both, and counted in both. Two limits: a commit holds a
link as a link, and a checkout that does not make links (git on Windows without the privilege, `core.symlinks =
false`) has a small text file in its place, which is read as the file it is, so the same commit is read
differently there; and whether the `.gitignore` files reach what a link leads to was not measured. A code file is matched in any
case (`stray.PY`, `cargo.toml`): Windows runs or reads it all the same.

A project made of several pieces that each hold the layers declares them as units, with `[[unit]]` tables (see
"Units"); without them the whole project is one unit, which is what the rest of this file describes. A repository whose
code is in more than one stack declares a part of each, with `[[part]]` tables (see "Parts"), each read as a project of
its stack with the `stack` and `ui_design` above in the table.

### Tests

A test is no code of a layer, and every rule reads it as one thing, whatever the stack: where a stack's tests sit decides
only how Rotproof tells them.

- **Python:** a file in `tests/` (at the root of the project, and in the directory and the root of each unit): a place
  that is no layer (`not_layers` of the layout).
- **TypeScript:** a file named as Vitest and Jest take tests by default, since a TypeScript project has no place for
  tests outside `src/` and keeps them beside the code they test: a source file (`.ts`, `.tsx`, `.mts`, `.cts`, `.js`,
  `.jsx`, `.mjs` or `.cjs`) named `*.test.*` or `*.spec.*`, in any case, and any file, source or not, in a directory
  named `__tests__`, at any depth. It is a test wherever it sits in `src/`: in a layer, beside the levels of one, or in
  no layer. The names are the `tests` of `layers/typescript.toml`, which is data and not code; a project cannot
  change them. A test whose name says nothing (`src/domain/songs.ts` that only a runner reads) is code of its layer.
- **Rust:** a test is `#[cfg(test)]` code in a crate, or a file in the `tests/` of a crate or of the root package,
  which Cargo keeps apart from `src/`: no name tells one, and what this section says of the two stacks above does not
  apply.

What a test is in each rule that follows, the same in Python and TypeScript:

| Rule | A test |
|---|---|
| No code outside the layers, none beside the levels of a layer, and no view in `presentation` | is none of them, wherever it sits |
| The layers import only what the table allows | its imports are not read, so it imports any layer and another test |
| No code that is not a test imports a test | an import of a test fails, from a layer, the entry file and a unit's `__init__.py` |
| The manifest lists what is imported | its imports are read, as a test's: it uses development dependencies too |
| The code of a layer imports no development dependency | only a test may |
| A runtime dependency only tests import fails | the imports of tests are the ones that count |
| Only `infrastructure` reads the environment | it is not judged |
| No code writes a string into the page as HTML | it is not judged, and is no file `raw_html` may name |
| The inner layers do no I/O | it is not judged (see "The inner layers do no I/O") |
| The protocol layer writes no raw type | it is not judged |
| No marker (`TODO` and the like) in a comment, and no comment that switches the type checker off | its comments are read, as the code's |
| No file of code nests deeper than a person writes | it is read, as the code is |

In Rust no name tells a test: `[dev-dependencies]` are never judged, a crate's `tests/` are read by the dependencies
check with its `src/`, and the marker check and the check of `unsafe` read them. **The environment check and the check of the I/O of the inner
layers read a Rust test the same way,** by one judgement the two share: what `#[cfg(test)]` is written on, what holds a
`#![cfg(test)]`, the file of a `#[cfg(test)] mod x;` (`x.rs` or `x/mod.rs`, with the files under `x/`) and everything
outside a crate's `src/` (`tests/`, `benches/`, `examples/`, `build.rs`) are free. `#[cfg(test)]` is written on an item (a
module with a body, a function, a `use`, a `const` with the whole of its value), a statement, a field, a variant, a
parameter or an arm of a `match`, and frees that alone, not what comes after it. `#![cfg(test)]` frees what the braces
around it hold (the body of a module), or the whole file where it is outside any. Where the end cannot be told, the test
ends early and what is left of it is judged: a `<` that opens generics is told from one that compares by how `rustfmt`
writes them (`Vec<u8>`, `a < b`), and an arm that is a closure ends at the first `,` between its parameters
(`0 => |a, b| f(a, b)`). `cfg(all(test, ...))` and `cfg(any(test, ...))` are not read as tests, and a
`#[cfg(test)] mod x;` inside a module with a body is not followed to its file. A crate of its own inside a layer's
directory (`crates/domain/helper`, with its `Cargo.toml`), wherever it sits there, `tests/` and `examples/` included, is
the layer's code, as a subdirectory of a layer is in Python and TypeScript: the files of its `src/` are read as the
layer's `src/` is, by these checks and the check of raw types, and what is outside its `src/` is free as above.

A path in `unchecked` or `moving` is not read by any check, tests included (its lines of code are counted in "The size
of the code", which judges nothing), but for one rule: the imports of the code in `moving` count as uses in the
dependencies check (3, see "The dependencies of a Python project" and "The dependencies of a TypeScript project").
`rotproof check` prints, on every run and only for the TypeScript stack, how many source files it read as tests and by
which names, apart from the findings and failing nothing:

```text
tests: 12 files read as tests (*.test.*, *.spec.*, __tests__/)
```

It is printed with a count of 0 too (`tests: 0 files read as tests (...)`), so that a project whose tests are named
otherwise (`song.tests.ts`, a directory `test/`), and which Rotproof therefore reads as code, sees it on every run. The
count is of source files outside `unchecked` and `moving`, each once (a non-source file in `__tests__/`, a snapshot or a
fixture, is a test and is not counted).

### The inner layers do no I/O

The code of `domain`, `protocol`, `application` and `presentation`, and of their levels (`protocol.outbound`,
`presentation.models`), reads and writes nothing outside the program: the files, the network, the processes and the
terminal are `infrastructure`'s, behind a port in `protocol.outbound` that a use case is given. `rotproof check` fails an
**import of an entry of a table of what does I/O wholly**, which Rotproof keeps for each stack and a project cannot
change. The rule reads imports and, in Python and TypeScript, the names a file uses of a module it has imported; what a
module does only in part (`os`, `pathlib`, `time`, `datetime`, `logging` itself) is not in the table, and is judged by
the name it is used through: in Python by the lists of "Python: what is judged by the name", below; in TypeScript by
those of "TypeScript: what is judged by the name", after them (the globals, which are no import); in Rust by "Rust: what
is judged by the name", after TypeScript's (`std::env`, the clocks, the methods of a path).

- **Where:** the code of the four layers and their levels. Not `infrastructure` (it does the I/O), not `composition` and
  `ui` (they wire and draw), not the entry file, and not a test: in Python a file in `tests/`; in TypeScript a file named
  as a test (see "Tests"); in Rust what `#[cfg(test)]` or `#![cfg(test)]` marks (see "Tests"), the file of a module
  declared `#[cfg(test)] mod x;` (`x.rs` or `x/mod.rs` beside the file that declares it, in the directory of
  the file for `lib.rs`, `main.rs` and `mod.rs` and in the directory named as the file otherwise, and what is under it),
  and everything outside a crate's `src/` (`tests/`, `benches/`, `examples/`, `build.rs`). A `cfg` other than the plain
  `#[cfg(test)]` (`cfg(any(test, ...))`) is not read as a test, and a `#[cfg(test)] mod x;` inside a module with a body
  is not followed to its file.
- **The finding is a forbidden import,** kept as the layer table's are (see "Approving a forbidden import"): `rotproof
  approve <file> <entry> --reason "<why>"` approves it, the file and the **entry of the table** are what the approval is
  made for, and **one approval covers every use of that entry in that file**, whatever names it uses under it. The
  entry is the module (`shutil`, `urllib.request`, `asyncio.open_connection`), Node's module by its bare name (`fs` for
  `fs`, `node:fs` and `fs/promises`), a scheme by the scheme (`bun:`), and in Rust a row of the table: `std::fs`,
  `std::net`, `std::process`, `std::path` (for `std::path::absolute`), `std::io` (the terminal items and the print
  macros together; a name of `std::env` that is I/O is an entry `std::env`, see "Rust: what is judged by the name"),
  `std::os::fs`, `std::os::net` and `std::os::process` (the module of every platform of `std::os`: `std::os::unix::fs`
  and `std::os::windows::fs` are one entry), and a glob above them as `std::*` or `std::os::unix::*`. Each approval is
  printed on every run, as any is, **with the names the file now uses under the entry** (`; now used: copyfile,
  rmtree`), so that a reason that no longer fits the code is seen; an approval that matches nothing fails.
- **A finding starts with what to do,** by layer, then says what it found: "move the I/O into
  `infrastructure.outbound`, behind a port in `protocol.outbound` that the use case is given" for `domain`, `protocol` and
  `application`, and "a screen's model does no I/O: it gets what it needs from its page, or through a use case of
  `protocol.inbound` it is given" for `presentation` (whose models import only `protocol.inbound`; in TypeScript "from
  its page, through a hook in `ui.atoms`, or through a use case"). It names the line,
  the entry and the names used under it. Approving, renaming the import, or moving the code to a path in `unchecked` or
  `moving` is no fix, and the guide says so.
- **A file is one finding for each entry, with every line that uses it.** The key of an approval is the file and the
  entry, so the check says one finding for that key and not one for each line: a file that prints on 13 lines is one
  finding of the entry `terminal`. The finding starts with the first line (`domain/a.py:2: ...`), says what it found
  with the names used under the entry on every line (the names an approval prints as `now used`), ends that sentence
  with `, on lines 2, 3, 4, 5, 7, 8` (every line in ascending order, the first included; nothing when the entry is on
  one line), and shows the source text of the first line. The findings of a file are in the order of the first line of
  each. What is said differently is not one finding: a glob of an entry (`use std::fs::*;`), a scheme, a star import
  or a module used as a value says what it is, and a use of the same entry by name on other lines is a finding apart
  with the same key; a line that holds both is said once, as the glob, the scheme or whatever else differs from a use by
  name. This changes how the findings are printed and never which files fail or what an approval matches: the entries,
  the keys and the names are those of the check before, and so is every approval. The findings of the other checks (the
  direction of the layers, the environment, the markers) are one for each line, as they were.
- **What an inner layer reads of the code outside the layers is listed, and judged by no one.** The direction check
  lets a layer import the code of its own unit that is in no layer (the paths of `unchecked` and `moving` are there),
  and this check judges the file that imports it and not the file it imports, so the I/O of a helper moved to such a
  path would be seen by none. `rotproof check` prints, on every run and apart from the findings, as it does the
  approvals, every import by the code of `domain`, `protocol`, `application` or `presentation` (and their levels) of a
  file in a path of `unchecked` or `moving`, in the order of the file and the line, and fails nothing for it:

  ```text
  inner layers read code outside the layers (not judged) (2):
    domain/x.py:3 imports legacy.io_helper, in a path of moving
    domain/x.py:4 imports scripts.tool, in a path of unchecked
  ```

  The import is named as the direction check names it (a dotted name in Python, a specifier in TypeScript, the
  dependency in Rust, where the line is the line of the `Cargo.toml` that declares it), and the path is the one it lands
  in as an import is resolved there. The list asks for nothing and approves nothing: it says where to look, and whether
  such a helper moves into a layer, or out of the inner layers' reach, is the person's to do. Nothing is printed when
  there is none, or when the declaration lists no path. An import of a path that holds or sits in a layer (which
  switches nothing off), of a file that is in no listed path, and by `infrastructure`, `composition`, `ui`, the entry
  file or a test, is not listed.
- **Seen through every spelling the file binds an entry by.** In Python, an import is matched by its dotted name as a
  prefix of the entry: `urllib.request` is matched by `import urllib.request`, `import urllib.request as r`,
  `from urllib import request` and `from urllib.request import urlopen`, and not by `from urllib import parse`;
  `from m import *` is the import of `m`; an import under `if TYPE_CHECKING:` and a call of `importlib.import_module` with
  a literal are imports; and the names the file uses are read as Python's scopes read them, so `import urllib` then
  `urllib.request.urlopen(...)`, and `import asyncio` then `asyncio.open_connection(...)`, are uses of the entries
  `urllib.request` and `asyncio.open_connection`. A use in a type position (`def f(a: argparse.Namespace)`,
  `Callable[[argparse.ArgumentParser], None]`) is never judged, by the table either: the import it names fails at its
  own line, an `import argparse` under `if TYPE_CHECKING:` too. In TypeScript, a specifier is matched with `node:` or without it, a
  specifier of `import`, `export ... from`, `import()` and `require` with a literal included, `import type` too; a name
  taken from it is said (`"node:fs".readFile`). In Rust, an item is found as the scanner finds the items of a module
  (see the environment check, in "What `rotproof check` checks"): by its whole path, through a `use` of the module or of one above it, through a rename of
  either (`use std::fs as f;`, `use std as s;`), from `::std`, and a module that does I/O whatever is used of it is also
  found where it is imported (`use std::fs;`, `pub use std::os::unix::{fs, net};`). A glob of an entry, or of a module
  above one (`use std::fs::*;`, `use std::*;`), fails, as its names cannot be read.
- **The table is matched before the manifest.** A bare `fs` is Node's `fs` even when `package.json` lists a package of
  that name, or an alias of `paths` takes it: the table decides, and the dependencies check is a rule of its own. **A
  scheme other than `node:`** (`bun:`, `npm:`, `jsr:`, `https:`, `data:`, `virtual:`, any URL) **fails in an inner
  layer**, as what it names cannot be judged; it is approved by the scheme (`bun:`). A specifier starts with a scheme,
  for this check and for the dependencies check, when what is before its first colon is written as RFC 3986 writes a
  scheme: a letter, then letters, digits, `+`, `-` and `.` (`web+x:y`, `ms2:y` and `c:y`, as Node reads them; not
  `./a:b`, `@x:y/z` or `1a:b`). A specifier is placed before it is read as a scheme: one that lands in the project as
  the direction check places it, through an alias whose key holds a colon (`"app:*"` in `paths`), is a file of the
  project and no scheme.

**The table, by stack.** An entry is the module or the item; a module is matched with what is under it.

- **Python:** the network (`socket`, `socketserver`, `ssl`, `select`, `selectors`, `http.client`, `http.server`,
  `urllib.request`, `ftplib`, `smtplib`, `imaplib`, `poplib`, `xmlrpc.client`, `xmlrpc.server`, `wsgiref.simple_server`,
  `nntplib`, `telnetlib`, `asyncore`, `asynchat`, `smtpd`); storage and the file system (`sqlite3`, `dbm`, `shelve`,
  `mailbox`, `shutil`, `tempfile`, `filecmp`, `fileinput`, `glob`, `netrc`, `zipapp`, `py_compile`, `compileall`,
  `linecache`, `importlib.resources`, `importlib.metadata`, `logging.handlers`, `logging.config`); processes and what
  the processes of a program share (`subprocess`, `multiprocessing`, `concurrent.futures.process`,
  `concurrent.futures.ProcessPoolExecutor`, `asyncio.streams`, `asyncio.subprocess`, and the functions of `asyncio`
  that start a process or a connection when taken by name: `asyncio.create_subprocess_exec`,
  `asyncio.create_subprocess_shell`, `asyncio.open_connection`, `asyncio.start_server`,
  `asyncio.open_unix_connection`, `asyncio.start_unix_server`); the terminal, the console and the
  system around the program (`pty`, `tty`, `termios`, `fcntl`, `curses`, `readline`, `msvcrt`, `winreg`, `winsound`,
  `syslog`, `getpass`, `webbrowser`, `tkinter`, `turtle`, `pwd`, `grp`, `resource`, `pdb`, `code`, `pydoc`, `mailcap`,
  `nis`, `spwd`, `ossaudiodev`, `msilib`, `antigravity`, `argparse`, `optparse`, `platform`, `locale`); and the private
  twins the standard library holds, which are the C modules the public ones are made of (`_socket`, `_ssl`, `_sqlite3`,
  `_posixsubprocess`, `_winapi`, `_multiprocessing`, `_posixshmem`, `_curses`, `_curses_panel`, `_tkinter`, `_dbm`,
  `_gdbm`, `_locale`, `_msi`) and five private modules of the same kind that have no public name to be a twin of
  (`_overlapped`, the C half of asyncio's Windows event loop; `_bootsubprocess`; `_wmi`; `_scproxy`; `_pyrepl`). The
  names are those of `sys.stdlib_module_names` of Python 3.10 to 3.14, and a test keeps each entry among them.
  `multiprocessing` is an entry whole, so what of it only uses threads (`multiprocessing.pool.ThreadPool`,
  `multiprocessing.dummy`) and its exceptions fail with it: `concurrent.futures.ThreadPoolExecutor` is the way to
  threads in an inner layer. An approval or a baseline entry of `multiprocessing.connection` or
  `multiprocessing.shared_memory`, entries of their own before 2.0.0-rc.5, matches nothing now, and what says so names
  `multiprocessing`.
- **TypeScript:** Node's `fs` (and `fs/promises`), `net`, `dgram`, `dns` (and `dns/promises`), `tls`, `http`, `https`,
  `http2`, `child_process`, `cluster`, `readline` (and `readline/promises`), `repl`, `tty`, `wasi`, `process`, the
  internal aliases `_http_agent`, `_http_client`, `_http_common`, `_http_incoming`, `_http_outgoing`, `_http_server`,
  `_tls_common` and `_tls_wrap`, each with or without `node:`; `sqlite` with `node:` alone (a bare `sqlite` is a package
  of npm); and any other scheme.
- **Rust:** `std::fs` whole; `std::os::<platform>::fs`, `std::os::<platform>::net` and `std::os::<platform>::process`
  whole, for every platform `std::os` has; of `std::net`, `TcpListener`, `TcpStream`, `UdpSocket`, `ToSocketAddrs` and
  `Incoming`; of `std::process`, `Command`, `Child`, `ChildStdin`, `ChildStdout`, `ChildStderr` and `Stdio`; of `std::io`,
  `stdin`, `stdout`, `stderr`, `Stdin`, `Stdout`, `Stderr`, `StdinLock`, `StdoutLock`, `StderrLock` and `IsTerminal`,
  and the macros `print!`, `println!`, `eprint!`, `eprintln!` and `dbg!` (also written `std::println!`), which count
  under `std::io`; of `std::path`, `absolute`. The macros are found as words followed by `!`, not as a path of another
  crate (`log::println!`); a macro renamed with `use std::println as p;` is found at the `use` and not at `p!`.
  `std::env` has no row: it is judged by an allowlist of the names that are pure, in "Rust: what is judged by the name".

**What is out of the table, on purpose.** What is I/O only through some of its names or calls, which a later rule
judges: Python's `io`, `logging` itself, `asyncio` as a whole (its tasks, queues and locks are pure),
`concurrent.futures` (its threads, `Future`, `wait` and `as_completed`), `os`, `os.path`,
`pathlib`, `sys`, `time` and `datetime`; TypeScript's `os`, `crypto`, `stream`, `path`, `url`, `util`, `events`,
`buffer`, `zlib`, `worker_threads`, `timers`, `perf_hooks`, `console` and `test`; Rust's `std::process::exit`,
`ExitCode`, `std::net::IpAddr` and the other plain values of `std::net`, `std::io::{Read, Write, BufRead, Cursor,
Result, Error}` and `std::path` but for `absolute`. What is pure when it holds bytes in memory: `zipfile`, `tarfile`,
`gzip`, `bz2` and `lzma`, which read a file only when handed one, `mmap` and `ctypes`, which need a file or a library
to be given, and `json` and `csv`. A TypeScript global (`fetch`, `console.log`) is no import: it is judged by its name,
in the section after Python's.

**Not seen:** in every stack, a name bound in one
file and used through another (in Rust, `pub use std::fs;` in a module and `reexport::fs::read` in the next: the `use`
itself is found), a path a macro builds from pieces, a module of the project that is named as one of the table (a bare
`import code` is the standard library's), and a type-only import, which counts as any (but for the classes of
`pathlib.Path`, whose import is free when the file uses the name in a type position alone). What Python, TypeScript and Rust
do not see is in their sections that follow.

#### Python: what is judged by the name

What a Python module does only in part is judged by the name that is used, after the table, on the names the file's
scopes resolve (`import os as o` then `o.getcwd()` is `os.getcwd`; a parameter called `os` is nothing). A name that a
scope binds by an `import` is read as the import's, also where the same scope binds it by something else too; where it
binds the name by imports of two things (`try: import a as m` and `except ImportError: import b as m`), a use of it is a
use of each. A name that neither the table nor a list below judges, of a module of the standard library that is not
named here or of a package, is not I/O by its name. **A reference counts as a call** (`default_factory=datetime.now`, `f
= uuid.uuid4`), and a use in a type position is never judged (`x: sys.stdout`, `def f(a: os.PathLike)`), but a call
inside an annotation is (`Annotated[str, Field(default_factory=uuid.uuid4)]`). The finding is a forbidden import as the
table's are, approved by the file and the **entry**; a name of an allowlist-judged module is an entry of its own
(`os.getcwd`, `sys.platform`, `logging.basicConfig`, `pathlib.Path`, and `read_text` for a method of the net), and **an
act that more than one name does is one entry, a group**: `clock`, `random`, `terminal` and `argv`. The approval prints
the names the file uses under the entry now (`; now used: datetime.datetime.now, time.time`). The environment check's
names (`os.environ`, `os.getenv`, `os.putenv`, `os.unsetenv`, `os.environb`, `os.getenvb`, `os.path.expandvars`,
`os.path.expanduser`, `pathlib.Path.home`, and the star imports of `os`, `os.path` and `pathlib`) are left to it, and
are never reported twice; the environment check is not approved.

- **Allowlists: what is pure is listed, everything else of the module is I/O.** They start narrow: a name added later
  is a patch, a name taken away is a major change. The guide of a Python project prints each in full.
  - `os` (and `posix` and `nt`): `fspath`, `fsencode`, `fsdecode`, `PathLike`, `error`, `strerror`, `curdir`, `pardir`,
    `extsep`. The constants `sep`, `altsep`, `pathsep`, `name`, `linesep` and `devnull` are I/O for now. `os.urandom` and
    `os.getrandom` are randomness.
  - `os.path` (and `posixpath`, `ntpath` and `genericpath`): `join`, `split`, `splitext`, `basename`, `dirname`,
    `normpath`, `normcase`, `isabs`, `commonpath`, `commonprefix`, `splitdrive`, `splitroot`. `exists`, `isfile`,
    `getsize`, `realpath`, `abspath`, `relpath` and the rest are I/O.
  - `sys`: `version_info`, `version`, `hexversion`, `maxsize`, `maxunicode`, `byteorder`, `float_info`, `int_info`,
    `hash_info`, `implementation`, `getsizeof`, `intern`, `exc_info`, `exception`. `stdin`, `stdout`, `stderr` and the
    `__std*__` are the terminal, `argv` and `orig_argv` the arguments, and `exit`, `path`, `modules`, `platform`,
    `getrecursionlimit` and the rest are I/O.
  - `time`: `struct_time`, `strptime`, and `sleep`, which is on this side on purpose (waiting reads nothing from outside;
    the program that waits is the program that is given the clock); `gmtime`, `localtime`, `ctime` and `asctime` are pure
    only with an argument that is not `None` (no argument, `None`, a `*args` or a reference is the clock), and `strftime`
    only with two arguments. The clock is `time`, `time_ns`, `monotonic`, `perf_counter`, `process_time`, `thread_time`
    and `clock_gettime`, each with `_ns` where it has one; `mktime` (the time zone), `tzset`, `timezone`, `tzname`,
    `clock_settime` and the rest are I/O.
  - `logging`: `getLogger`, `Logger`, `LoggerAdapter`, `Filter`, `Formatter`, `LogRecord`, `getLevelName`, `NOTSET`,
    `DEBUG`, `INFO`, `WARNING`, `WARN`, `ERROR`, `CRITICAL`, `FATAL`. `basicConfig`, the functions of the root logger,
    every handler class, `disable`, `shutdown`, `captureWarnings`, `config` and `handlers` are I/O. A method of a logger
    (`logger.info`) is not seen, and is free.
- **The clock** (`clock`): `datetime.datetime.now`, `utcnow` and `today`, `datetime.date.today` (also through `from
  datetime import datetime`), and the clock of `time` above. Clocks of packages (`pendulum.now()`,
  `django.utils.timezone.now`) are in no table, and are not seen.
- **Randomness** (`random`): the functions of `random` (`random`, `randint`, `randrange`, `choice`, `choices`, `shuffle`,
  `sample`, `uniform`, `gauss` and the other distributions, `getrandbits`, `randbytes`, `seed`, `getstate`, `setstate`),
  `random.SystemRandom`, `random.Random()` with no seed or `None` (`random.Random(1)` is pure), all of `secrets` (found
  at its import), `uuid.uuid1` and `uuid.uuid4`, `os.urandom`. `uuid.uuid3`, `uuid.uuid5` and `uuid.UUID(...)` are pure.
- **The terminal and the files a builtin opens** (`terminal`): the builtins `print`, `input`, `open`, `breakpoint`,
  `exit`, `quit` and `help` (a bare name no scope of the file binds, read as `builtins.<name>`: a parameter called
  `input` is its own), `io.open`, `io.FileIO`, `io.open_code`, `codecs.open`, and the streams of `sys`. Archives
  (`zipfile`, `tarfile`, `gzip.open`) are not I/O here. A builtin is read as one also in a file with a star import,
  which may have shadowed it. The builtins are the names of `dir(builtins)` of Python 3.10 to 3.14 together, whichever
  version runs the check, with `exit`, `quit`, `copyright`, `credits`, `license` and `help`, which `site` adds when
  Python starts, and without the names a module has of its own (`__name__`, `__doc__`, `__file__`).
- **The command-line arguments** (`argv`): `sys.argv` and `sys.orig_argv`; the outer layers and the entry file read them.
- **`pathlib.Path`, `pathlib.PosixPath` and `pathlib.WindowsPath` are I/O by name:** a use of one fails (one entry for
  each): constructing it, `Path.cwd()`, `Path.home()` (the environment check's, so it is not reported for the call, but
  it counts as a use that runs), `isinstance(x, Path)`, a reference (`f = Path`), and any use outside a type position.
  Its import line fails with them, **but not when every other use of the imported name in the file is in a type
  position, or there is none:** `from pathlib import Path` with `def load_config(path: str | Path = "config.yaml")` is
  free, also under `if TYPE_CHECKING:` and through an alias (`from pathlib import Path as P`: the uses of `P` count; the
  uses are read as the name they resolve to, so two bindings of one class are not told apart, which changes no verdict
  since the file fails at the use that runs). A module of the table (`import argparse`) or a star import is not freed:
  only these three by-name entries are. The pure way is `PurePath`, `PurePosixPath` and `PureWindowsPath` (a path as a
  value), and `isinstance(x, PurePath)` narrows a `Path` too; the finding says so. A type checker may ask for `Path`
  where a `PurePath` is returned (a `Path` method called on it, a port that takes `Path`): writing `Path` in a type
  position alone is the way, and it is not judged. A switch per file that is stricter was rejected, since a `Path`
  value reaches files that never name `Path` through attributes and return values.
- **A method is judged by its name on any receiver, the net,** because the type of what it is called on cannot be read:
  `read_text`, `write_text`, `read_bytes`, `write_bytes`, `iterdir`, `rglob`, `mkdir`, `unlink`, `rmdir`, `symlink_to`,
  `hardlink_to`, `readlink`, `lstat`, `touch`, `chmod`, `lchmod`, `samefile`, `is_symlink`, `is_mount`, `is_junction`,
  `copy_into`, `move_into` and `absolute` always; `exists`, `is_file`, `is_dir`, `stat`, `owner` and `resolve`
  only called with no argument; `open` only called with no argument at all (`x.open()`: no positional argument, no
  keyword and nothing unpacked, which is a file read in practice), with a string literal first (the mode) or a keyword
  `mode`, `encoding`, `newline` or `buffering` (`x.open(name)` is not judged). `group` (`Path.group()`) is left out of the net on purpose, because
  `re.Match.group()` shares the name, is pure and is common in domain code. A call whose callee is a name of a module
  that is judged already
  (`os.mkdir(p)`, `shutil.rmtree(p)`) is judged as that name and not again by the net. **A name is left out of the net
  when the project defines a method of the same name and the same number of parameters** (a `def` in a class body,
  anywhere in the project, a test and a file in `unchecked` included; not counting `self`, `cls` of a `@classmethod`,
  and counting all of a `@staticmethod`; `*args` and `**kwargs` one each): a call of `mkdir` with one argument is left
  out when the project has a `mkdir(self, name)`, and one with none is not. `rotproof check` prints every name left out
  on every run, apart from the findings: `I/O net: left out, as the project defines a method of the same name and number
  of parameters: exists(0), mkdir(1)`; nothing is printed when the project defines none.
- **What cannot be read fails.** A module used as a value, other than through an attribute a rule judges: `sh = os`,
  `getattr(os, "system")`, `vars(os)`, `check(os)` (the modules of every list above, and `datetime`, `random`, `secrets`,
  `uuid`, `io`, `codecs`, `builtins` and `pathlib`; `from os import path` takes a module and is no value). `eval` and
  `exec`, called or referenced, and `importlib.import_module` and `__import__` with a name that is no string literal
  or is a relative one (`".x"`); their entries are `eval`, `exec`, `importlib.import_module` and `__import__`. A star
  import of a module with a name that is I/O (`from time import *`, `datetime`, `random`, `sys`, `logging`, `uuid`,
  `io`, `codecs`, `builtins`, `posix`, `nt`) fails, as the names it brings in cannot be read; the entry is the module.
- **Each finding starts with what to do,** by layer: for the clock, randomness and the arguments, pass the time, the id
  or the value in as an argument, or take it from a port in `protocol.outbound` that the use case is given (a port may be
  a callable alias: `Clock = Callable[[], datetime]`); a screen's model, which imports only `protocol.inbound`, gets it
  from its page or through a use case. The guide lists what is not a fix: approving it, renaming or respelling it,
  moving the code to a layer that is not judged or to a path in `unchecked` or `moving`, and listing it as allowed.

**What Python does not see:** a method on an object whose type the reader cannot know and whose name is not in the net
(`logger.info`, `connection.execute`), a name an object holds (`self.clock.now()`), a name reached through a module held
in a variable (`o = os` then `o.system`: the `os` of `o = os` is a module used as a value, and fails there), a string
annotation, a name a star import of a module without an entry brings in, a name taken through `globals()`, what a
function binds to a name it declares `nonlocal` (of a `from` import, the import itself is judged, and no later use of
the name), the name a class body takes from the module before it binds it (`os = os` in a class body: the name is the
class's, as it is for the whole of the body), `compile`, the clocks and ids of packages, and a method of the net on a
name an import brings in whose module is not one of the lists (`from app import repo`, then `repo.mkdir()`: judged by
the net, and left out only by a definition in the project).

#### TypeScript: what is judged by the name

A TypeScript or JavaScript global is judged by its name after the table, on the names the file's scopes resolve (a
parameter or a variable called `fetch` is its own, and `function f(process) { process.cwd() }` is no use of the global).
**A global is a name no scope binds, and what the global object holds is the global:** `window.fetch`,
`globalThis.fetch`, `self.fetch` and `global.fetch` are `fetch`, and `window.window.fetch` too; `undefined` and
`arguments` are never judged. **A reference counts as a call** (`useState(Date.now)`, `const f = fetch`), and a name in
a type position (`let x: Date`, `type T = typeof window`) and the operand of `typeof` (`typeof window !== "undefined"`)
are never judged, a name taken from a module included (`typeof fs.readFile`: the import fails at its own line). A name
taken from a module (`"node:fs".readFile`) is the table's.
The finding is a forbidden import as the table's are, approved by the file and the **entry**: a global is an entry of
its own by its name (`fetch`, `localStorage` for `localStorage.getItem`, `document`; the finding names the member), and
`process` by its member as a module is (`process.cwd`); **an act that more than one name does is one entry, a group:**
`clock`, `random`, `terminal` and `argv`, which the approval prints with the names the file uses under it now. The
environment check's `process.env` (and `import.meta.env`) is left to it, never reported twice, and not approved.

- **How a name is read:** as far as it is static, through `.name` and a literal in brackets (`window["localStorage"]`,
  or a template with no `${}` in it), and through parentheses, `?.`, `!`, `as`, `satisfies`, `<T>x` and an
  instantiation, so `(window as any).localStorage!.getItem` is `localStorage.getItem`. What comes after a call, a
  subscript that is no literal, a `#private` field or `this` is not part of it: `a.b[c].d` is `a.b`. A destructuring of
  a name (`const { fetch } = globalThis`, `const { cwd } = process`, with a default too) is a use of each name it takes,
  on the line of the key; a rest element, a key that is no literal and a pattern with no key are a use of what is taken
  apart (`const { ...all } = process` is `process` used as a value). What it binds is the file's own, so a later use
  through that name is not another.
- **An allowlist of the globals that are pure; every other global is I/O.** It starts narrow: a name added later is a
  patch, a name taken away is a major change. The guide of a TypeScript project prints it in full. Pure are `Object`,
  `Array`, `Map`, `Set`, `WeakMap`, `WeakSet`, `WeakRef`, `FinalizationRegistry`, `Promise`, `JSON`, `Math` (but
  `Math.random` is randomness), `Number`, `String`, `Boolean`, `Symbol`, `BigInt`, `Error` and its subclasses (`EvalError`,
  `RangeError`, `ReferenceError`, `SyntaxError`, `TypeError`, `URIError`), `AggregateError`, `RegExp`, `Date` (but see the
  clock), `Intl`, `Reflect`, `Proxy`, `ArrayBuffer`, `SharedArrayBuffer`, `DataView`, the typed arrays (`Int8Array`,
  `Uint8Array`, `Uint8ClampedArray`, `Int16Array`, `Uint16Array`, `Int32Array`, `Uint32Array`, `Float16Array`,
  `Float32Array`, `Float64Array`, `BigInt64Array`, `BigUint64Array`), `Atomics`, `Iterator`, `parseInt`, `parseFloat`,
  `isNaN`, `isFinite`, `encodeURI`, `encodeURIComponent`, `decodeURI`, `decodeURIComponent`, `undefined`, `NaN`,
  `Infinity`, `globalThis` alone, `structuredClone`, `queueMicrotask`, the timers `setTimeout`, `clearTimeout`,
  `setInterval` and `clearInterval` (waiting reads nothing from outside), `AbortController`, `AbortSignal`, `URL`,
  `URLSearchParams`, `TextEncoder`, `TextDecoder`, `Blob`, `atob`, `btoa`, `DOMException`, `EventTarget`, `Event`,
  `CustomEvent`, `Headers`, `Request`, `Response` (constructing them is pure; `fetch` is not) and `FormData`. `Function`
  is not on it: it is unreadable code. Everything else global is I/O, an entry of its own: `fetch`, `XMLHttpRequest`,
  `WebSocket`, `EventSource`, `document`, `window` and its members, `localStorage`, `sessionStorage`, `indexedDB`,
  `navigator`, `location`, `history`, `screen`, `alert`, `confirm`, `prompt`, `matchMedia`, `requestAnimationFrame`,
  `crypto` (but see randomness), `Worker`, `BroadcastChannel`, `Notification`, the observers, `Buffer`, `require`,
  `module`, `Temporal` (but `Temporal.Now` is the clock) and the rest.
- **`process`** is judged as a module is: `process.env` is the environment check's; `process.argv` is `argv`,
  `process.hrtime` is the clock, `process.stdin`, `process.stdout` and `process.stderr` are the terminal, and every
  other name (`process.cwd`, `process.platform`, `process.exit`, `process.uptime`) is I/O, an entry of its own
  (`process.cwd`). `process` used as a value (`const p = process`, `check(process)`) fails, as what is done through it
  cannot be read; `typeof process` does not.
- **The clock** (`clock`): `Date.now`, `new Date()` with no argument (and `new Date(...args)`, which may be none),
  `Date()` called (it is the time now as text whatever it is given), all of `performance`, `process.hrtime` and
  `Temporal.Now.*`. `new Date(x)`, `Date.parse` and `Date.UTC` are pure. Clocks of packages (`dayjs()`) are in no table,
  and are not seen.
- **Randomness** (`random`): `Math.random`, `crypto.randomUUID` and `crypto.getRandomValues`. The rest of `crypto`
  (`crypto.subtle`) is I/O under the entry `crypto`.
- **The terminal** (`terminal`): all of `console`, and the streams of `process`. **The command-line arguments** (`argv`):
  `process.argv`; the outer layers and the entry file read them.
- **What cannot be read fails.** `eval` and `Function`, called, constructed (`new Function(...)`) or taken as a value, and
  `import()` and `require` of what is no string literal; their entries are `eval`, `Function`, `import()` and `require`.
  A reference to `require` (`const r = require`, `require.resolve`) is I/O under the entry `require`; `require("m")`
  with a literal is the table's, by the module.
- **Each finding starts with what to do,** by layer, as Python's does: pass the time, the id or the value in as an
  argument, or take it from a port in `protocol.outbound` that the use case is given (a port may be a callable alias:
  `() => Date`). A screen's model, which imports only `protocol.inbound`, **has no exception:** the state of the browser
  it needs (`matchMedia`, `localStorage`, `document.title`) comes from a hook in `ui.atoms` that its page uses, or through
  a use case. The guide lists what is not a fix: approving it, renaming or respelling it, moving the code to a layer that
  is not judged or to a path in `unchecked` or `moving`, and listing it as allowed.

**What TypeScript does not see:** a method on an object whose type the reader cannot know (`client.fetch()`,
`store.getItem()`, `this.clock.now()`), a global reached through `window.top`, `window.parent` or `window.frames`, which
are the window itself and are not read as it (`window.top.fetch` is a use of `top`, not of `fetch`), a global reached
through a name assigned at run time (`const g = globalThis; g.fetch(x)`, `window[name]`), a global taken apart by the
default of a parameter or by an assignment (`function f({ fetch } = globalThis)`, `({ fetch } = globalThis)`), the
clocks and ids of packages (`dayjs()`, `uuid()`, `nanoid()`), and a global another file brings in (`declare global`),
which is a global and, not being on the list, fails. A name taken from a module is not judged by the allowlist (`import
{ fetch } from "./net"` is the project's own).

#### Rust: what is judged by the name

What the Rust standard library does only in part is judged by the name, after the table, on the names the scanner finds as
it finds the items of a module (see the environment check): by the whole path, through a `use` of the module or of one
above it, through a rename (`use std::time::Instant as I;`, `use std as s;`), and from `::std`. **A reference counts as a
call** (`let now = Instant::now;`). Only the code outside `#[cfg(test)]` is judged, as the table is: the items under it,
the file of a `#[cfg(test)] mod x;`, and what is outside a crate's `src/` (`tests/`, `benches/`, `examples/`,
`build.rs`) are free. The finding is a forbidden import as the table's are, approved by the file and the **entry**: a
name of `std::env` or of `std::path` that is I/O is an entry of its own under the module (`std::env`, which covers every
such name of it in that file, `std::path`), a method of the net by its name (`canonicalize`), `extern` for an `extern`
block, and **an act that more than one name does is one entry, a group:** `clock` and `argv`, which the approval prints
with the names the file uses under it now. The environment check's names are left to it, never reported twice, and the
environment check is not approved.

- **`std::env`: an allowlist of the names that are pure; everything else of it is I/O.** It starts narrow: a name added
  later is a patch, a name taken away is a major change. The guide of a Rust project prints it in full. Pure are
  `consts`, `split_paths`, `join_paths`, `VarError`, `JoinPathsError` and `SplitPaths`, and nothing else. `args` and
  `args_os` are the command-line arguments (`argv`: the outer layers and the entry file read them). The functions of the
  environment (`var`, `var_os`, `vars`, `vars_os`, `set_var`, `remove_var`, `home_dir`, `temp_dir`) are the environment
  check's. Every other name (`current_dir`, `set_current_dir`, `current_exe`, the type `Args`, ...) is I/O, an entry of
  its own by its name under `std::env`; the finding names it. A glob of `std::env` fails, as the names it brings in cannot
  be read. `std::env` is one place: it has no row in the table.
- **The clock** (`clock`): `std::time::SystemTime::now`, `std::time::Instant::now`, and `UNIX_EPOCH.elapsed()`, which is
  the time now as `now` is, written `std::time::UNIX_EPOCH.elapsed()`, `SystemTime::UNIX_EPOCH.elapsed()` or, after a
  `use` or a rename, `UNIX_EPOCH.elapsed()` and `E.elapsed()`. A glob of `std::time` (`use std::time::*;`) fails, as the
  names it brings in (`Instant`, `SystemTime`) cannot be read; it is an entry of its own, `std::time`. Randomness has no
  name in `std`. The clocks of crates (`chrono::Utc::now`, `time::OffsetDateTime::now_utc`) are in no table, and are not
  seen.
- **The method net, with no gate on the file:** a method is judged by its name on any receiver, because the scanner
  cannot know the type of what it is called on. **Always judged:** `canonicalize`, `read_dir`, `read_link`,
  `try_exists`, `symlink_metadata` and `is_symlink`. **Judged only with no argument:** `exists`, `is_file`, `is_dir` and
  `metadata` (with an argument, `.exists(x)` is another method). `std::path::absolute` is I/O, a row of the table under
  `std::path`; so is a method of `std::path::Path` named by its path (`Path::exists`, `.filter(Path::is_file)`), which is
  the standard library's whatever the project defines, an entry by the method's name (`exists`).
- **The exclusion:** a method name is left out of the net when the project itself defines a method (a `fn` in an `impl`
  block or a `trait`) of the **same name and the same number of parameters, not counting `self`**, anywhere in the
  project: any code file of it, a test, another layer, a file in `unchecked`. The names left out this way are printed on
  every run of `rotproof check`, in the one line that Python's are, so that the exclusion is not silent (`I/O net: left
  out, as the project defines a method of the same name and number of parameters: exists(0), read_dir(1)`). What the
  net leaves out only for the calls of that many arguments: `read_dir()` is still judged where the project defines
  `read_dir(path)`.
- **What cannot be read fails:** an `extern` block (`extern "C" { ... }`, `unsafe extern "C" { ... }`), which declares
  what another language defines; its entry is `extern`. `extern crate` and an `extern "C" fn` with a body are no block.
- **Each finding starts with what to do,** by layer, as Python's and TypeScript's do: pass the time now in as an
  argument, or take it from a port in `protocol.outbound` that the use case is given; **a port may be a callable alias**
  (`Box<dyn Fn() -> SystemTime>`, or a generic `F: Fn() -> SystemTime`). The arguments are read where the program
  starts. A screen's model, which imports only `protocol.inbound`, gets the value from its page or through a use case.
  The guide lists what is not a fix: approving it, renaming or respelling it, moving the code to a layer that is not
  judged or to a path in `unchecked` or `moving`, and listing it as allowed.

**What Rust does not see:** a method on a value whose type the scanner cannot know, where no definition in the project
leaves it out (`store.exists()` is judged, and left out only by a definition), `instant.elapsed()` on an `Instant` held
in a variable (the `Instant::now` that made it is seen), a name bound in one file and used through another
(`pub use std::time::Instant;` in a module, `reexport::Instant::now()` in the next), a path a macro builds from pieces,
a name a glob brings in (a glob of `std::time` fails, but the names it brought in are not followed after it is
approved), a function of the standard library held in a variable and called through it (`let f = std::path::absolute;
f(x)` is seen at `absolute`, but `let g = f; g(x)` only where `f` is), and the clocks of crates. A name a `use` renames
away (`UNIX_EPOCH` in `use std::time::UNIX_EPOCH as E;`) is read as still bound, which is the side that fails.

#### Packages: what is allowed in an inner layer

What a package of PyPI or npm does is unknown to Rotproof, so the same four layers import **no package unless it is
allowed for the layer or level**, in Python and TypeScript. An import of a package is what the check of the
dependencies calls one (see "What `rotproof check` checks"): not another unit, not the standard library or a builtin
of Node, and not a module of the project, whether the unit has a manifest or not, and `import type` and an import under
`if TYPE_CHECKING:` count as any. The package is the distribution the import is of (Python, through `imports` under
`[dependencies]`) or the name before the subpath (`zod/v4` is `zod`, `@shop/kernel/utils` is `@shop/kernel`).

- **Where it is allowed** is the list of `allowed` under `[dependencies]` of the declaration and of the unit (see "The
  layers", where the keys and what makes the declaration fail are written), added to what the layout of the stack
  allows: TypeScript allows `react` in `presentation.models` (a model keeps its state with React's hooks) and not
  `react-dom`, which draws; Python's layout allows nothing. A layer's key covers its levels, and a level's key adds to
  that level, so `presentation = ["zod"]` allows it in `presentation.display` too. The code of the same four layers and
  levels is judged as for I/O: not `infrastructure`, `composition` or `ui`, not the entry file, and not a test.
- **The finding** is a forbidden import of its own, kept as the I/O of the layers is, under the same heading, **one for
  each package in a file, with every line that imports it** (`, on lines 3, 9` after the sentence when it is imported
  on more than one; the key is the file and the package, as for the other entries of the heading), listed after the I/O
  findings of the same file: `domain/model.py:3: move the code that needs the
  package to infrastructure, behind a port the use case is given, or, when the package does no I/O, ask the person
  whether to allow it for domain (allowed under [dependencies] in .config/rotproof.toml; an agent never adds it to pass
  the check): imports requests.get, of the package requests, which domain may not import`. It is approved by its file
  and the package (`rotproof approve domain/model.py requests --reason "..."`), and one approval covers every import of
  that package in the file; the names it prints on every run (`; now used: requests.get`) are the imports the file
  makes of it. A package named as one of Node's modules (`fs` listed in `package.json`) is two findings under one
  key, the table's and this one, and one approval covers both.
- **Allowing is a person's decision.** The guide says, as for `approved_max`, that an agent never adds, changes or takes
  out a name to pass the check; `rotproof init` and `rotproof create` never write `allowed` but for the
  package of a kind `validated_types` names (see "The layers"), and nothing drafts it from the code. A finding is fixed
  by moving the code that needs the package to `infrastructure`, behind a port, or, when the package does no I/O, by
  asking the person whether to allow it for the layer.
- **The list keeps nothing that is gone:** a name that no manifest of the project lists, or that no file of the layer or
  level it is allowed for imports, fails, and so do the other forms of the declaration that cannot be kept (see "The
  layers"). A `@types/*` package is no exception: a package the code names is a package.
- **Rust has no list.** Cargo stops a crate that names a crate its `Cargo.toml` does not list, and the dependencies
  check fails a dependency that nothing names, so the `[dependencies]` of the crate of an inner layer is that layer's
  list, and a second one would hold one fact twice. `allowed` in a Rust project fails, in the project's table and in a
  unit's, and says so; the guide says that adding a dependency to the crate of an inner layer is a person's decision.

**What the rule does not see:** a package that is loaded by a name built at run time (the reader of Python and of
TypeScript fails it already, as what cannot be read), one a file takes through another file of the same layer that
re-exports it (the file that imports it is judged, in its own layer), and the packages a Python file reaches through the
module of the project it imports, as that module is judged for itself.

### Views that are templates

In a Python project with screens (`ui_design = "atomic"`), a view may be a template the server renders (Jinja, Django
templates), beside views written in Python or in place of them. No value of `ui_design` says so: whether a view is a
template is how it is written, not a shape of the screens, and which templates are read, and how, is the Python
layout's (`layers/python.toml`). The table above is the same for it.

- **A view is a template file in a level of `ui`**, which follows atomic design as for `ui_design = "atomic"` (a level refers
  to the levels below it, and to its own). A file of the extensions `.html`, `.htm`, `.jinja`, `.jinja2` and `.j2` (in
  any case) is code for the structure check, as a `.py` file is: one outside the levels of `ui`, or beside them in
  `ui/`, fails as code outside the layers, so a file that is no template (a generated page, a report) is listed in
  `unchecked`. A file of another extension (`.xml`, `.txt`) is not read, as a file that is not code is not. Templates
  hold no comment the marker check reads: it reads `.py` files alone.
- **A route function renders a template, and the table does not change.** The function, in `infrastructure.inbound`,
  names the template with a string (`render_template("pages/home.html", ...)`), which is no import, so it imports
  only `protocol.inbound`, as every entry point does, and `composition` registers it. A template draws the data the
  route passes it, and which template a route names is not judged. A template holds no state of its own, and cannot
  import `presentation`: a project whose screens are templates alone may declare `presentation` absent, and keeps it
  to hold the state of a screen in a model that a `.py` file of `ui.pages` uses.
- **A reference between templates is judged as an import is.** The tags `{% extends %}`, `{% include %}`,
  `{% import %}` and `{% from %}` name another template with a string, and the string is a path from the directory
  `ui/` of the unit, which is the directory the project's template loader is set to (Flask's `template_folder`, the
  `directory` of `Jinja2Templates`, Django's `DIRS`): `{% extends "templates/base.html" %}` names
  `ui/templates/base.html`. The reference lands in the level that holds that file, and a level may refer to what it
  may import: itself and the levels below it, so `atoms` refer to `atoms` alone, and no template refers to a level
  above its own. **Django reads some names otherwise**: one that starts `./` or `../` is read from the directory of
  the template that writes it, `..` in any name is resolved, and `{% include "a.html#part" %}` is of `a.html` (from
  Django 6). Jinja reads every name from `ui/`, drops `.`, and finds nothing for `..`. A reference is of each file that
  a language it is read as finds, and is one finding however many of them fail it. The finding names the file and the
  line as an import's does (`ui/atoms/a.html:2: includes pages/x.html, in ui.pages; ...`), and an approval keys it by
  the file and the name as written (`rotproof approve ui/atoms/a.html pages/x.html --reason ...`). A reference whose
  name is not a literal (a variable, a concatenation, a list, a condition), that climbs above `ui/`, starts with `/` or
  holds a `\` (empty parts of a name are dropped), or that names no file under `ui/` (a template of an installed
  package, as `admin/base.html`, or a template of a directory the loader also looks in) is not seen: Rotproof does not
  know the loader, so a name no file answers to is no finding. What is inside `{# #}`, `{% raw %}`, `{% verbatim %}` and
  `{% comment %}` is no tag. Not read: a template whose delimiters were changed from `{% %}`, Jinja's line statements, a
  reference by a template's other name, the `{% load %}` of Django and what a template imports in Python.
- **The syntax is the languages' own, so `rotproof check` says which it assumed, on every run that reads a
  template.** The layout names the template languages and the major versions the references are read as (now Jinja2
  3, which has all four tags, and Django 5 and 6, which have `extends` and `include`), and `rotproof check` prints, on
  every run for a project whose `ui` holds a template, after the approvals and the comments tied to an issue and before the warnings,
  `templates: references are read as the template languages Jinja2 3 and Django 5/6`, which fails nothing. A template
  does not say which language it is written in, so the tags are the union of those of the languages read. **When a unit's `pyproject.toml` asks for another version, the references are not read
  as that language**, and the check prints a line for the unit saying so and why: `templates: references are not
  read as Jinja2 3: pyproject.toml asks for jinja2>=4, which is not Jinja2 3` (the `import` and `from` tags are then
  no tag), and `templates: references are not judged: ...` when it asks for another version of every language. The
  unit's `pyproject.toml` is the manifest of the unit (in its `root`, or at the root of the project): the requirements
  of `project.dependencies`, `project.optional-dependencies` and `dependency-groups`, as PEP 508 writes them (a name,
  extras, a range of versions, a marker). A package it does not name is read, since a framework brings Jinja2 or Django
  in; a name with no upper bound (`jinja2`, `jinja2>=3`) is read, and so is one whose range holds a version that begins
  with a major version the layout names, in any requirement of the manifest (`jinja2>=3` anywhere is enough). A range
  that holds none (`jinja2>=4`, `jinja2<3`) leaves the language out. A requirement that cannot be read as a version
  (`jinja2===3.1`, `django @ https://...`), and a manifest that is no TOML, leave the language out and say so. The
  lock file and the settings of the loader are not read: no tool's own format is. Changing a requirement so that the
  check stops judging is no fix, and the guide says so.
- **Each unit is read as itself:** a project that declares units has a `ui` in each unit that holds one, its loader's
  directory is that unit's `ui/`, and the manifest is that unit's. A reference is looked up under its own unit's `ui/`
  alone, as the loader of one unit does not look in another's, so a template does not refer to another unit's.

## Units

A project is one unit unless it says otherwise: its layers sit where its stack puts them, and every rule above is
about them. A project made of several pieces that each hold the layers, such as the packages of a monorepo or the
modules of a modular monolith, declares them in `.config/rotproof.toml`, one `[[unit]]` table for each. Each unit
then holds the layers by itself, and the project holds none of its own: the units replace the one implicit unit.

```toml
[[unit]]
name = "billing"                       # required: a lowercase letter, then lowercase letters, digits and _
path = "packages/billing/src/billing"  # required: where its layers sit directly, from the root ("." is the root)
shared = true                          # optional, false by default: any unit may import it
entry = ["apps/cli/__main__.py"]       # optional, an array even for one path: the unit is an app, which wires the others
root = "packages/billing"              # optional, `path` by default: where the unit's manifest is
absent = ["domain"]                    # optional: the layers or levels this unit does not have
```

`rotproof init` writes a commented example at the end of the declaration, after `files` and `declined`, so that a
project that takes it out of the comment leaves them above the tables; in a monorepo it drafts the units there instead
(see "The units `rotproof init` drafts"). The `[[unit]]` tables come last in the file for
that reason: a key written after one belongs to it. The order of the tables orders what is said of the units (the
rows of `rotproof sizes`, the units one finding names) and decides nothing else: which unit a file is of, which
manifest it counts for and what a manifest `rotproof create` writes is named come from the paths and the roots alone
(from 2.0.0-rc.5). Once the project declares units, `absent` at the top is no unit's
and must be empty: each unit says what it lacks in its own `absent`, which names the same layers and levels, and an
app, which holds only `composition` and `infrastructure`, lacks the rest. `unchecked` is the project's, and so is
every other field above the tables; `stack = "none"` has no layers and so no units. A unit `rotproof create` makes is
made as the one unit is, in the directory of its `path`. A Python or TypeScript unit also gets its manifest at its
`root` when there is none there (from 2.0.0-rc.2): a `pyproject.toml` (`[project]` with a name, `0.1.0`,
`requires-python = ">=3.10"` and no dependencies) or a `package.json` (a name, `0.1.0`, `"private": true`), written
once for a root units share. The name is the root's, whatever order the units are declared in (from 2.0.0-rc.5): the
unit's for a root it has alone, the name of the directory for one that units share, and the project's (the part's,
for a part) at the root of the project, in lowercase in a `package.json`, as npm takes no capital letter. At the root
of a Python project the manifest is the project's file, which pins Rotproof, as when the project declares no unit,
and no other is written there. The check of a locked project fails a Python unit
without one, and the dependencies check does not compare a TypeScript unit's imports with any manifest until it has
one, so a new unit would otherwise fail its first check, or have its imports go unchecked; a manifest that is there is
the project's and never written over, and an upgrade, which makes no layer, writes none. A Rust unit's layers are crates, each named for its
unit (`billing_domain` for the layer `domain` of the unit `billing`, against `domain` in a project with no unit), since
Cargo refuses two crates of one name; the unit's directory holds the crates and has no manifest of its own. The root
`Cargo.toml` it writes then is a workspace with no package, naming each crate in `members` (a glob such as
`crates/*` would match the directory of a unit and fail in Cargo), and `src/main.rs` is not written. The entry file
of a unit is `<dir>/src/main.rs` in Rust, and `rotproof create` makes with it the package that holds it, `<dir>/Cargo.toml`
(named for the unit, and for the unit and its directory from its second entry on, and so outside the unit's own
directory, which holds no manifest: an app keeps its crates in a directory of their own, as the example `rotproof init`
writes does, `path = "apps/cli/crates"`, `root = "apps/cli"`, `entry = ["apps/cli/src/main.rs"]`), which lists no
dependency until the entry file names one (the unit's `composition`, which it calls), since the dependencies check fails
one the code does not name, and which `members` names; an entry file declared in another form, that is not there, fails
the run before anything is written, and one that is there is the project's, with its package. When the root `Cargo.toml`
is there already, `rotproof create` changes `members` and nothing else of it, only to add the crates and packages it
made that no member names or matches (a member is read part by part, where `*` is any run of characters and `?` any one,
within the part; the `[...]` and `**` of Cargo are not read, so a crate that such a member names already is added beside
it), and to replace the member `crates/*`, the glob Rotproof wrote before units, with the crates it matched once it
would match a directory that has no `Cargo.toml`; it says each change (`changed Cargo.toml: ...`). A project made by an
older Rotproof that declares no unit keeps its glob, and `rotproof create` leaves its `Cargo.toml` as it is.

A declaration that cannot be read as it is written fails every check, saying every reason at once, from the
declaration and the layout alone, before the tree is looked at:

- a name that is not `[a-z][a-z0-9_]*`, or two units with the same name;
- a `path` or `root` that is not written from the root with `/` as `unchecked` and `moving` are (`./a`, `/a`, `a/../b`, `C:/a`, a
  `\`, an empty one), and two units with the same `path`;
- a `root` that is neither the `path` nor a directory above it, and one above the `root` of another unit that holds
  the `path` (`unit "cli" has root ".", but its path "packages/b/src/cli" is inside the root of unit "b" (packages/b),
  the manifest its files are under: give it root = "packages/b", or move its path out of packages/b`): a file is under
  the innermost manifest, so the unit would declare one while its files are under another (from 2.0.0-rc.5);
- a unit inside a layer of another unit (a unit sits beside the layers of the unit around it, however deep, and nowhere
  in them), and a unit whose directory is named like a layer or like a path that is no layer (`tests`), which the
  unit around it would read as one;
- in Python, a unit whose name is not the name of the directory of its `path`, since Python imports a unit as that
  name (a unit at the root has none to name it); two units whose directories have one name (`two units are imported as
  billing (a/billing, b/billing)`), which Python cannot tell apart; and a unit whose directory is named like a module
  of Python's standard library (`queue`, `string`: every name of `sys.stdlib_module_names` in Python 3.10 to 3.14), for
  Python would import the unit or the module depending on how the program starts;
- an `entry` written as a string (`entry = "apps/cli/main.py"`): it is an array even for one path, `entry =
  ["apps/cli/main.py"]`, so that there is one way to write it;
- an `entry` that is not written from the root, is no code of the stack, lies inside the path of a unit other than
  the one that declares it (the innermost unit that holds an entry is its own, or none), or is declared by two units;
- a unit that is `shared` and has an `entry`: an app is imported by none, and a shared unit by all;
- a name in a unit's `absent` the layout does not have, as at the top for a project of one unit;
- a unit whose `absent` names every level of a layer but not the layer, as at the top for a project of one unit;
- an `absent` at the top, once units are declared.

What `rotproof check` checks of the tree holds in each unit as it does in a project of one, and a finding about a unit
names it (`domain of unit billing is missing: ...`), which a project that declares no unit never sees:

- The unit is there (`unit billing is missing: packages/billing/src/billing/`, which says all about it: its layers are
  not judged), and so is each entry file it declares (`the entry apps/cli/__main__.py of unit cli is missing`). The
  entry of a project of one unit stays optional, as it was.
- Every layer of the unit is present or in the `absent` of that unit, and no layer in it is there; the levels of a layer
  are judged by the layer of their own unit. Each unit holds at least one layer, so the floor is each unit's.
- No code sits outside the layers of a unit: every code file in its `path` is in a layer, or is one of its own entry
  files, or sits in a path the layout says is no layer (`tests/` in Python), or in a path `unchecked` or `moving` keeps, or in the
  `path` of a unit inside it, which is that unit's to judge. A Python unit whose `path` is not the root may hold an
  `__init__.py` directly in it, read as a place that imports no layer, of its own unit or of another; no other file, and
  none in a TypeScript or a Rust unit (`index.ts` at the top of a unit is code outside its layers). What the layout says
  of where code goes (a screen goes in `src/ui/pages`) is left out of a finding about a unit, whose directories are its
  own.
- Code in no unit's path fails too, as code outside the layers (`code outside the layers: helper.py (it is in no
  unit: ...)`), so that moving a file out of every unit does not escape the checks: the layout's scope is walked as in
  a project of one unit (Python: the whole project, TypeScript: `src/`, Rust: `crates/` and the `src/` of the root
  package), and a code file there that is in no unit's `path`, is no unit's entry file, is not in a path that is no
  layer (`tests/` in the scope, and in the root of each unit, where a package keeps its own) and is not kept by
  `unchecked` or `moving` fails. A unit at the root of the project holds every path. A unit whose `path` is outside the scope (a
  monorepo's `packages/billing/src/billing` in TypeScript) is walked all the same.
- A path in `unchecked` or `moving` neither holds nor sits in a layer, and does not hold a unit: `unchecked = ["packages/billing"]`
  would switch the unit off. A path inside a unit's `path` and outside its layers is what `unchecked` is for.
- A manifest (`pyproject.toml` in Python, `package.json` in TypeScript, `Cargo.toml` in Rust, in any case: the one
  kind of the stack) belongs to the unit whose `root` holds its directory, and a manifest elsewhere is a package no
  unit says it is: `apps/x/package.json is a manifest outside every unit's root: declare the unit whose root is apps/x
  (root = "apps/x"), or ask the person whether to list apps/x in unchecked in .config/rotproof.toml`. The manifest at
  the root of the project (a workspace's), one in a layer (a Rust layer is a crate of its own), and one in a path
  `unchecked` or `moving` keeps are not counted. A project that declares no unit is not asked, so a project that is one
  package with others of tooling in it is read as before.

A knowledge document that records why the code is divided so follows the table `.config/rotproof.toml::unit` (see
The records and "The document of the units"), and is read again when a unit changes, not when `areas` or `files` does.

### The units `rotproof init` drafts

In a monorepo, `rotproof init` writes a `[[unit]]` table for each package of the workspace that holds code (from
2.0.0-rc.5), when it writes the declaration for the first time and never again: a declaration that is there is the
project's, and once it declares a unit, `rotproof check` names each package that is in none (above). The tables are in
force, not in a comment, so that `rotproof check` fails until a person has read them and named what each unit lacks: a
TypeScript project that declares no unit is one package, whose code is in `src/`, and the packages beside it would pass
unread. `rotproof create` makes no layer of a unit without `--yes`, so a draft that is wrong makes nothing.

- **Where the packages are listed,** in a file at the root. TypeScript: `packages` of `pnpm-workspace.yaml` when that
  file is there, as pnpm reads no other, and `workspaces` of `package.json` when it is not (npm, Yarn and Bun; a list,
  or a table with the list in `packages`). Python: `members` and `exclude` of `[tool.uv.workspace]` in
  `pyproject.toml`. Each is a list of patterns, matched as `import.meta.glob`'s are, and one that starts with `!`, in
  the first two, leaves packages out wherever it is in the list (two of them cancel out, as npm counts them). A package
  is a directory they match that holds a `package.json` or a `pyproject.toml`: none in `node_modules`, none git ignores,
  and none out of the root.
- **Rust has none drafted.** A unit there is a directory that holds a crate for each layer and no manifest of its own,
  so a crate of a workspace is no unit until it is split, and `rotproof init` writes the example.
- **What a table says** is what the tree says: `name`, `path`, `root` when it is not the `path`, and `entry` when the
  layout's entry file is there (`src/main.tsx`, `__main__.py`): where a project of one unit has it, in a package of one
  unit, or directly in the directory of the unit. It never says `shared`, which opens a unit to every other, nor
  `absent`: a person adds them.
  - In TypeScript, `path` is the `src/` of the package when code is in it, and the package itself when not. The `name`
    is that of the package's directory, in lowercase and with `_` for what a name may not hold, none at either end
    (`ui-kit` is `ui_kit`).
  - In Python, there is a unit for each directory of the package's `src/` that holds code, or else for each directory
    in the package that holds an `__init__.py`, but `tests`; a package with neither is itself the `path`, and so is a
    directory that holds a layer already. The `name` is that of the directory, as Python imports it.
  - The root of the workspace is a package too, and drafted where it keeps code as a package does (`src/`, or in
    Python a directory with an `__init__.py`, or its layers): a script or a configuration beside the packages makes no
    unit of it. In TypeScript the unit of the root is named for the project, made a name as that of a directory is; in
    Python a unit that is the root itself is.
- **What has no table** is listed in a comment under them, with why, and said by the command: a package that holds no
  code, and one whose table would be one of the reasons a declaration cannot be read (above), such as a Python
  directory named `my-cli` or `queue`, or a second package of one name. The declaration `rotproof init` writes is
  always one it can read.
- **A workspace that cannot be read** (a file that is no JSON, a pattern with a `[` left open), or that has no package
  to draft, is said, and the declaration is written with the example, as for a project with no workspace.

### What a unit may import

A unit imports the layers of its own unit as the table says, without those it declares absent; an import into its own
directory outside its layers is not one the table refuses. Only direct imports are judged, as everywhere. Between units,
the rules are these, applied to an import from one unit's layer into another unit's, from the top:

1. An import that lands in the directory of another unit outside its layers fails: what is read from it afterwards
   cannot be seen (one of its entry file is said as that, see "Imports of an entry file"). A layer is named, never the
   unit as a whole: the finding says how the stack imports one (a Python module, `billing.protocol.inbound`; a
   TypeScript subpath of the unit's package, `@acme/billing/protocol/inbound`, which a package with no `exports` has
   with the directory of its layers in it, as `@acme/billing/src/protocol/inbound`, or its path from the importing file
   when the unit has no package; a Rust dependency on the crate of the layer, `billing_protocol`), with a layer the unit
   holds as the example: `billing.domain` for a unit that lacks `protocol`. A unit at the root of its project (`path =
   "."`) has no such directory: a name or a path that is in none of its layers is taken as any other, and not as code of
   that unit.
2. A unit that is not shared is imported by no other, except that the `composition` of an app (a unit with `entry`)
   wires the units: it imports the `composition` and the `protocol` (both levels) of the units it wires, and no other
   layer of them, and never another app's. Each unit builds its own insides in its own `composition`, and the app wires
   the units to each other. The `composition` of a unit that is no app imports no unit that is not shared. Of a shared
   unit it reads what rule 4 says.
3. A shared unit imports shared units only.
4. Into a shared unit, a layer imports what the table lets it import, the layers of the other unit standing where those
   of its own do (`infrastructure.inbound` imports `protocol.inbound` of a shared unit), and so the layer of its own
   name too (`billing.domain` imports `core.domain`), except that `application` never imports another unit's
   `application`, which `composition` passes in as use cases, and that the `composition` of a unit is imported by the
   `composition` of an app alone, and with two more. The `protocol.inbound` of any unit also imports the `domain` of a
   shared unit, where the value types used across units live: an input port that could not name them would copy their
   shape into its own data, and a copy drops what the original has (the currency of a sum of money). Of its own unit's
   `domain` it imports only the vocabularies, by name, and nothing of a unit that is not shared. And a `composition`
   imports of a shared unit its `protocol` and its `domain` (a kernel of value types such as `Money` and `OrderId` is
   what the ports take and the app builds), an app's its `composition` too, and no other layer of it: each unit, a
   shared one included, builds its own insides in its own `composition`, and the app wires them (a shared database
   client offers a factory there), as rule 2 says of a unit that is not shared.
5. An entry file imports the `composition` of its own unit alone, and no code imports it (see "Imports of an entry
   file").
6. Shared units do not import each other in a cycle. This finding names the cycle and the imports that close it, and
   cannot be approved.

An import across units that the rules forbid is approved as any other forbidden import is
(`rotproof approve <file> <import>`), except for the cycle. Only direct imports are judged across units too, and a chain
of allowed imports across units can reach a layer that one import could not, in four places:

- The entry file of an app, as in a project of one unit, imports its `composition`, which imports what the entry file
  may not.
- A `composition` builds its own unit, and the places it imports there import places of other units that it may not
  import itself; it imports the `protocol` of another unit (and the `domain` of a shared one), and an app's the
  `composition` too, which import what it may not read there (the ports of a `protocol` carry that unit's own `domain`,
  as they do in any unit).
- A place that imports a `protocol.inbound` (the `ui`, `presentation.models`, `infrastructure.inbound`, `application`
  and `composition`, in its own unit and, by rule 4, in another) meets the types of a shared unit's `domain` in the
  data of its ports, though it may not import that `domain`. This holds in what the data carries and in no import:
  nothing but a `protocol.inbound` imports that `domain`. A `protocol.inbound` of a shared unit that imports the
  `domain` of another shared unit, which imports the first one's `domain`, closes a cycle of shared units, which rule 6
  fails.
- A place that imports a `protocol.inbound` reaches the vocabularies of that unit's own `domain` that the
  `protocol.inbound` re-exports, as it does inside a unit: it uses the kinds the port takes and gives back, and never
  writes a list of its own.

### Who reads the shared units

A shared unit is imported by any unit, and nothing stops it from collecting what no one needs. A project that declares
a shared unit keeps `.rotproof/readers.md`, a list of what the other units read of each shared unit, which
`rotproof index` and `rotproof create` write from the imports of the code and `rotproof check` compares with what they
would write now. No rule fails for what the list shows: a library that one unit uses may be shared on purpose, and the
list is for the person who reads it, and for the diff that shows a name appearing or its readers changing.

```markdown
<!-- Generated by `rotproof index` from the imports of the code: do not edit. -->
# Who reads the shared units

...

## core

`packages/core/src/core`

| Name | Read by |
|---|---|
| `core.domain.score.count_star6` | billing, steps |

### Read by one unit

| Name | Read by |
|---|---|
| `core.domain.rank.top` | steps |
```

The shared units are in the order the declaration gives them, each with its `path`; the names under each are in byte
order, and each is followed by the names of the units that read it, in byte order too, and no file (a change of a line
moves nothing in the list). A name that exactly one unit reads is in the section `Read by one unit`, where what a
shared unit holds for a single reader stands out. A shared unit that no unit reads says `Read by no unit.`. A name is
what an import of another unit names in the shared unit, whether or not the rules between units allow it, as far as
the reader sees it:

- in Python, the dotted module as the import resolves it (`from m import n` is `m.n`, `import m.n` is `m.n`);
- in TypeScript, the path the import lands in, from the root and without its extension, and `: name` for each name it
  takes (`default`, `*` for `import * as ns` and `export * from`, the name as the module exports it for `{ a as b }`);
  an import that takes none (`import "x"`, `require("x")`, `import("x")`, `import.meta.resolve("x")`) is the path alone;
- in Rust, the path the `.rs` files in a crate's `src/` write through its dependency on a crate of the unit, from the
  crate (`core_domain::score::count_star6`, also through a name bound with `as`); a module imported whole (`use
  core_domain::score;`) is the module, and a crate bound to a name is the crate. A crate that declares the dependency
  and names nothing from it reads nothing.

An import of a unit's code outside its layers is no read of a name, nor is an import within a unit. The list is there
when at least one unit is shared, and is not otherwise: `rotproof index` takes away a list that is left when no unit is
shared any more, and `rotproof check` fails while it is there.

When the list is there and is not what the code says, the finding names what changed in the names, a line each under
it, so that a person sees which import moved the list and does not run `rotproof index` unread: the shared unit and
the name, as `core: core.domain.rank is read now, by billing` for a name the list lacks, `core: core.domain.old is
read no more (was read by steps)` for a name that no unit reads now, and `core: core.domain.score is read by billing,
steps (was billing)` for a name whose readers are not the ones listed; a unit that is shared no more but is still in the
list is `<unit> is listed, and is shared no more`. The lines are in the order of the unit's name and then the name's,
the first ten are said and the rest counted (`and 26 more`). They are read from the rows of the list's tables, so
nothing else that was edited in it is named, and a list that is missing says none.

### The document of the units

The rules above say what a unit may import. Why the code is split into these units, and why each edge between them
exists, are for a person to say, in a knowledge document that follows the declaration: `follows` takes the key
`.config/rotproof.toml::unit`, the units the file declares and not its other fields, so `rotproof check` fails
when a unit is added, removed or changed until the document is read against it again and pinned
(`rotproof follows knowledge/units.md .config/rotproof.toml::unit`). The key is hashed on what the declaration says
of the units, not on how their tables are written (see "The records"), so the units moved to other places in the file,
or a list of a unit written in another order, fail no document. What a unit may import is Rotproof's, and changes
with an upgrade: a document that says an edge is left out because the rules forbid it goes stale when they no longer
do, so the document follows the rules of the units too, their section of `.rotproof/layers.md`
(`.rotproof/layers.md::the-units`, see "The records"), which fails it when an upgrade changes them and not when another
rule changes. A document of the units written before 2.0.0-rc.5 follows the declaration alone: add the key with
`rotproof follows knowledge/units.md .rotproof/layers.md::the-units`, which `rotproof init` does not do, as it
rewrites no record but the pin of the units it moves.

`rotproof init` drafts that document when it runs on a project whose declaration declares units, and
neither a document of `docs/knowledge/` follows that key (a deprecated one counts, as it was deprecated on purpose) nor
a file named `units.md` is there, in any case. It writes `docs/knowledge/units.md` once, then the index of
`docs/knowledge/`, and says `drafted docs/knowledge/units.md`; a second run, with the document rewritten or not,
writes nothing, and it never writes over a file. Whether `files` is up to the version that runs does not matter: in a
project made with units declared, the draft comes on the first `rotproof init` after `rotproof create`, which drafts
none, and a run after the document is taken out drafts it again. The draft is a knowledge document that passes
`rotproof check` as it is written:

- the frontmatter has the type `Knowledge`, the title `Units`, the first of the `areas` as its tag, the status `stable`,
  and `follows` with the key above at the hash of the units as they are now, then the rules of the units at the hash of
  their section of `.rotproof/layers.md` as the same run wrote it;
- a `flowchart LR` of Mermaid has each unit as a node (a shared unit marked `(shared)`, an app `(app)`) and an arrow
  from each unit to each unit it imports, once, from the imports the direction check reads in all three stacks,
  whether or not the rules allow them: an import by the `composition` of an app of the units it wires, and the reads
  of the shared units, as "Who reads the shared units" lists them;
- each unit has a section, `## <unit>`, with a line that says its responsibility is not written yet: what the unit is
  responsible for, why the code is split this way, why each of its edges exists, and which edges are left out on
  purpose.

The edges are what the code has, as a start to write over, and the draft says so: one that should not be there is a
defect to fix. With no `areas` there is no tag to give it, so `rotproof init` writes nothing and says why, on every run,
until there is an area.

A project that declares parts (see "Parts") has its units in the `[[part.unit]]` tables, which the key `::unit` does not
reach, so its document follows `.config/rotproof.toml::part.unit`, the units of every part and nothing else of the
parts (`rotproof follows knowledge/units.md .config/rotproof.toml::part.unit`), hashed as the units are, each with the
root of its part: the parts moved to other places in the file fail no document, and a unit declared in another part
does. `rotproof init` drafts it
under the same conditions, from the units of every part: one node for each, and an arrow for each import found between
units of one part, since parts import nothing of each other. It follows the rules of the units of each stack one of
whose parts declares units, each under its heading on the page (`.rotproof/layers.md::the-units-of-the-python-parts`),
and not of a stack whose parts declare none.

## Parts

A project is written in one stack unless it says otherwise: `stack` at the top names it, and every rule above reads the
code as that stack's. A repository whose code is in more than one stack, such as a Tauri app (a Rust workspace and a
React front end in `ui/`) or a Python server beside a TypeScript front end, declares each stack's part in
`.config/rotproof.toml`, one `[[part]]` table for each. A part is a project of one stack inside the repository: its
`root` is where that stack's project starts, and the stack's layout places the layers under it as it places them
under the root of a project of one stack.

```toml
[[part]]
root = "."               # required: where the part starts, from the root ("." is the root)
stack = "rust"           # required: python, typescript or rust
ui_design = "none"       # required, as at the top of a project of one stack

[[part]]
root = "ui"
stack = "typescript"
ui_design = "atomic"
absent = ["domain"]      # optional: the layers or levels this part does not have
```

The first part's layers are `crates/domain/` and the rest, with its entry file `src/main.rs`; the second's are
`ui/src/ui/`, `ui/src/presentation/` and the rest, with `ui/src/main.tsx`. A project of one stack is the case of one
part at the root, written at the top: it declares no part, and nothing changes for it, in what it checks or in what it
says. The `[[part]]` tables come last in the file, as `[[unit]]` tables do: a key written after one belongs to it.

- **What moves into a part:** once a project declares parts, every field that names a layer or belongs to one stack is
  a part's, and the top no longer holds it: `stack`, `ui_design`, `absent`, `raw_html`, `raw_types`, `validated_types`,
  the units
  (`[[part.unit]]`) and `[dependencies]` (as `[part.dependencies]`, with the keys it has at the top). The top keeps what
  is the repository's alone or is written by path: `areas`, `files`, `declined`, `unchecked`, `moving`, `todo_link` and
  `approved_max`. A part has no `entry` of its own: a part that declares no unit is one implicit unit, whose entry file
  is the layout's under the part's root (`ui/src/main.tsx`), and a unit declares its own.
- **Units are a part's:** a part that is made of units declares them inside it, `[[part.unit]]`, with the fields of
  [Units](#units); their `path`, `root` and `entry` are written from the root of the repository and lie inside the
  part's `root`. A part that declares none is one implicit unit, as a project of one stack is. `[[unit]]` at the top
  fails once parts are declared, and so does a unit's name that another part's unit has: what the list of who reads the
  shared units and the document of the units say of a unit is by its name, so a name is one of the repository.
- **What a project of one stack reads at its root, a part reads at its root:** the manifest (`pyproject.toml`,
  `package.json`) and the `tsconfig*.json` files that give the aliases, the lock file and the virtual environment of
  Python, the `tests/` of Python, the bare module names a Python import starts with, and the `.venv` its message
  looks in. A Rust crate's workspace is found as Cargo finds it, from the crate up to the root of the repository.
  The module a Python file is, which a relative import starts from, is its path from the part's root, in every check
  (`apps/web/domain/m.py` of the part `apps/web` is `domain.m`, and, in its unit `svc`, `apps/web/svc/domain/m.py` is
  `svc.domain.m`): a relative import that climbs above the top package to the part's root is judged there, and one
  that climbs out above it is not read, as in a project of one stack.
- **A root that is a file:** a part starts at a directory. A `root` that is a file, or that lies in one, fails the
  declaration as the other reasons do (`.config/rotproof.toml: part web: root "web" is a file, not a directory: ...`,
  `rotproof check` under the tree and the other commands that read the parts with exit 2), and the code of no part is
  read until it is written again. A `root` that is not there is no such failure: the layers it lacks are missing.
- **Parts nest:** a part may lie inside another (`ui` inside `.`), and a part reads nothing inside the `root` of a part
  inside it, as a unit does not: the code files there are no code outside the layers of the outer part, no layer of it
  holds them, and no check of it reads them. A path that `unchecked` or `moving` names is the innermost part's whose
  `root` holds it: that part leaves it out and says what it holds (`part ui: moving: ...`), and the part around it says
  nothing of it, as it reads nothing there. A path no part holds is the first part's, which says once how the paths
  are written and whether they are there. An import that leaves its part passes where the whole repository lists the
  path it lands in, whichever part the path is given to: the front end of a Tauri app in `ui` imports `libs/helper.ts`,
  which lies in the Rust part `.`, once `unchecked` lists `libs`. Two parts with one `root` fail, and so does a part
  whose `stack` is `none`.
- **A finding about a part names its root:** every finding of a check that ran on a part starts with `part ui: `
  (`part ui: code outside the layers: ui/src/stray.ts (...)`; `part .: ` for the part at the root), also where its path
  shows the part already, so that one rule says it. A finding about a part that the declaration cannot be read for
  has it after the file's name (`.config/rotproof.toml: part ui: unit "a" ...`). A project that declares no part sees
  none of it.
- **What the repository has once:** these are read and judged once, however many parts there are, and a finding about
  one does not name a part:
  - the records (`docs/`), the links in the tree, and the log;
  - the declaration's own fields: `files` and `declined` (the update of the project's files), `areas`, how `unchecked`
    and `moving` are written and whether the paths in them are there, and `approved_max`;
  - the approvals file and the baseline: each is one file, and an entry names a file and an import, or a copy and the
    units or the functions it is of, so it is matched against what every part found together; a finding it makes is
    about the file, and `approved_max` counts its
    entries;
  - `.rotproof/AGENTS.md` (the guide), `.rotproof/layers.md`, `.rotproof/running.md` and the question whether the
    agent reads the guide. The guide and the page on the layers are each one text for the stacks of the parts, below;
  - the list of who reads the shared units, `.rotproof/readers.md`, from the units of every part;
  - the pin of Rotproof in `.github/workflows/ci.yml`, read whenever the workflow is there, as in every project; the
    pin in a part's manifest is the part's.

  The copies of a function are looked for across the parts at once, as two parts of one stack may hold one: a finding
  names no part, and the paths in it say which. The rest of the code is the parts': the direction, the environment, the
  I/O of the inner layers, the raw types, the markers and the
  comments that switch the type checker off, the reasons of `unsafe`, the nesting, the dependencies, the locked Python project, the structure and the
  size of the code are checked in each part, and the comments tied to an issue (`linked TODO`) are listed together in
  the order of their paths.
- **What `rotproof check` prints on every run besides the findings** comes once for each part that has it, with the
  part named: `part ui: tests: 3 files read as tests (...)`, `part .: sizes: ...`, the line of the methods the net of
  method names leaves out (`part .: I/O net: ...`), the code that is moving (`part ui: moving: ...`), what the inner
  layers read of the code outside the layers (`part ui: inner layers read code outside the layers (not judged) (1):`)
  and how the templates were read (`part ui: templates: ...`). `rotproof sizes` prints a table of each part's units
  under a line `part ui:`.
- **A part imports nothing of another part.** Two parts of one stack are no units of one project: code they share makes
  them one part, with units, and what they share a shared unit of it, so an import by the code of a part that lands in another part of its stack fails, one
  finding for each import, under the heading of the layer table, with the part it lands in:

  ```text
  part apps/web: apps/web/src/domain/a.ts:1: imports ../../../admin/src/domain/x (apps/admin/src/domain/x), in part
  apps/admin: a part imports nothing of another part: make the two one part, with units, and what they share a
  shared unit of it, or approve the import with a reason
  ```

  It is a forbidden import of the direction rule, keyed by its file and what it imports as every one is, so
  `rotproof approve` keeps one for a reason and `rotproof baseline` freezes the ones there are. The part it lands in is
  the innermost part whose root holds the path, so a part inside another and the part around it are two parts too, in
  both directions. How the landing is told, by stack:
  - **TypeScript:** the path the specifier resolves to, as for an import of a place: a relative path, an alias of the
    part's own `tsconfig` that leads out of it, or the package of a `[[part.unit]]` of another part by its name
    (`exports` followed). A subpath that this package does not export (not listed, `null`, or a target that is no
    path written `./...`) is of its part all the same, by the name of the package, and the finding is this one, saying
    `imports @acme/admin/no (which apps/admin/package.json does not export)`: exported, it would still be an import of
    another part. A package of no unit is a package of npm, as it is in a project of one stack. The package of a unit
    of another part, named by an import, is no package of npm either: the dependencies check does not ask the manifest
    to list it, and a dependency the manifest lists by that name is used by the import.
  - **Python:** the path the module is looked up at from the part's root (a part inside this one by its path; a unit of
    this part by the name of its directory); else, when the first name is that of a unit of another part, the path in
    the directory that holds that unit. A name this part has is its own, whatever another part has. Whether the module
    is there is not asked: one that is not is that part's all the same, as one in a place of the layers is the layer's.
    Such a module is no package: the dependencies check and the allowlist of the inner layers do not ask for it, so it
    is said once, as an import of another part. A manifest that lists the part as a dependency (a path dependency, by
    the distribution named like the first name of the module, or the one `imports` under `[dependencies]` maps it to)
    does not leave it unused: the import is a use of it, whether the import is approved or not. A module is not looked
    up from the root of the repository, where a program started there would find it: which directories Python looks in
    is set where the program starts, which Rotproof does not read, so a module of a part beside this one, named by its
    path from the root (`import apps.admin.domain.x`), is a package, as it is in a project of one stack. The one
    exception is what the declaration lists: a module whose path from the root of the repository lies in a path of
    `unchecked` or `moving` (`import scripts.run`, with `unchecked = ["scripts"]`) is that code, no package, and its
    import is listed as an import of a listed path is. One that is not listed fails as a package the manifest lacks and
    the inner layers may not import, and when a directory or a `.py` file of that name sits at the root of the
    repository, outside the part, both findings say it is likely code of the repository, to list in `unchecked`. A
    directory counts when it holds a `.py` file, in it or below, and is no part's: neither a directory that holds parts
    (`apps/`, around the part `apps/web`) nor the part's own root.
  - **Rust:** the path a crate's dependency comes from, directly or through its workspace, which Rotproof finds as
    Cargo does, the nearest `[workspace]` above the crate with no regard to parts. `rotproof sizes` and the dependencies
    check read the dependency as they read any other: the crate is named by the code that uses it, so a dependency whose
    import is approved is no unused dependency.

  It is judged before the place the import lands in, so a path in `unchecked` or `moving` that lies inside another part
  is no way out, and the import is no read of code outside the layers. An import that lands in a path no part holds (a
  directory beside the parts, not a part's root), or in a part of another stack, is no import of another part, as code
  of two stacks does not import each other: it is code no check reads, which fails until the declaration lists it (see
  "What the layers import of code no check reads").
- **`rotproof init` writes one stack, and a person writes the parts:** on a directory with
  no declaration it writes the one stack it is given, at the top, and no `[[part]]`; the person moves the fields that name
  a layer into the parts and adds one `[[part]]` for each stack. Run on a project that has parts, it is the upgrade of
  its files ("Upgrading Rotproof"), which never changes a stack or a UI: `--stack` and `--ui-design` are refused with
  exit 2, as a part has its own.
- **`rotproof create` makes each part as it makes a project of its stack that starts at the part's root:** the layers
  that are neither present nor declared absent in it (`rotproof create --yes`, and without `--yes` the layers of every
  part are listed together), the entry file and the manifest each of its units declares, and what the stack's layout
  writes once at the root of a project, under the part's root: a Rust part's workspace `Cargo.toml` (its members are the
  crates of that part, from its root) and `src/main.rs`, which a part that declares units has no entry file at, and which
  is written only with the part's `Cargo.toml`, as in a project of one stack; a Python
  part's `pyproject.toml`. A TypeScript part gets no manifest of its own, which is the project's (`package.json` is
  written by the tool that starts it). The package a part's workspace names as its root package, and the distribution
  of its `pyproject.toml`, are named for the part: the project's name for the part at the root of the repository, and
  the name of the part's directory for any other. In a Rust part a unit's entry file is in a package of its own, as in a
  project of one stack, and one at the root of the part, where the workspace is, is refused as it is at the root of a
  project.
  A Rust part may lie inside another Rust part (`apps/inner` in `.`): each writes a workspace at its root and lists its
  own crates alone in `members`, and Cargo takes the nearest `[workspace]` above a crate, so a crate of the inner part
  belongs to the inner workspace and none to the outer one. Cargo reads that layout (`cargo metadata` at either root and
  in a crate of either, with no network). It reads it as long as no `members` of the outer workspace names or matches
  a crate of the inner part, which the files Rotproof writes never do: they name each crate and use no glob.
- **`.rotproof/AGENTS.md` is one text for the project:** for a project that declares parts, whether they are of one
  stack or of several, it says once what a project of parts is told (the parts, that the paths of the layers are from
  the root of the part, what moves into a part, that a part imports nothing of another part), then one section of the
  layers and the rules of the code for each stack the parts use, in the order of the parts, each stack once and with
  the layers of the first part of that stack (the UI that part declares), then the records, which are said once. The
  header names the stacks (`stack "python"`, or `stacks "rust" and "typescript"`), the sections are
  `## The layers of the rust parts` and the like (parts of one stack have the one section), and `rotproof check`
  compares the file with that text. `rotproof guide` without `--stack` prints it for a project that declares parts. A
  project that declares no part has the guide of its stack, which says nothing of parts. `.rotproof/layers.md` is put
  together the same way, each section in full, and `rotproof guide --layers` prints it.
- **`.gitignore` is the lines of the file of each stack the parts use,** each line once, in the order of the parts and of
  the lines (`target/`, `.env`, `node_modules/` and `dist/` for a Rust part and a TypeScript part); for parts of one
  stack it is the file of the stack. Written once, as the project's files are.
- **Rotproof is installed as the project chooses.** The channels are PyPI (a Python part's `pyproject.toml` pins it in
  `dev` of `[dependency-groups]`, and the tool of its lock file installs it), npm (a TypeScript part's `package.json`
  pins it) and the GitHub Release (pinned by `ROTPROOF_VERSION` in the workflow). Where the parts are all of one stack,
  `rotproof create` writes the workflow and the README's instructions of that stack's channel, as for a project of one
  stack, and takes no choice. Where they are of several, the project chooses with
  `rotproof create --install <uv|poetry|pdm|pip|npm|release>`, any channel of its parts' stacks or the Release, when the
  workflow (`.github/workflows/ci.yml`) or the `README.md` is not there yet; without it `rotproof create` says so, writes
  nothing and exits 2 (when it would also make layers and was not told to, the one message says both). `uv`, `poetry`,
  `pdm` and `pip` name the tool that installs the lock of a Python part, which a project of one stack takes from the
  lock file it has. No field of the declaration holds the choice: it is used once, when the workflow is written, and the
  workflow is the project's from then on. A flag is refused, exit 2 and nothing written, when it names no channel, when
  the channel pins in the manifest of a stack no part is of (`--install npm` with no TypeScript part), and when the
  project declares no part or parts of one stack, which have no channel to choose. When the workflow is there already
  the flag is read as any other and changes nothing, and `not written: .github/workflows/ci.yml is there already, so
  --install <channel> changed nothing` says so: a project that wants another channel edits its workflow, as it edits
  any file Rotproof wrote once. `rotproof init`, which makes no choice for the project, leaves the workflow and the
  README of a project of several stacks that are not there to `rotproof create --install`, and says so under
  `not written`.
- **The pin goes in the manifest of one part, and the workflow runs in it.** Of the parts of the stack the channel pins
  in, the one at the root of the repository (`root = "."`) holds the pin, and else the first one in the declaration.
  Rotproof writes the `pyproject.toml` of a Python part that holds the pin with Rotproof pinned in it, and the
  `package.json` of a TypeScript part is the project's, so `rotproof create` says that the pin is to be added there
  (`the pin in ui/package.json`) and writes none, as in a project of one stack. When that part is not at the root, the
  workflow starts every step in its directory (`defaults.run.working-directory`) and runs `rotproof --root <the way
  back> check`, since the project of Rotproof is the repository, and the README's instructions say the same; the Release
  channel, which pins in the workflow, runs at the root. A Python part that does not hold the pin gets the manifest of a
  unit, with no dependency and no pin, when it has none (the check of a locked project fails a part without one), and its
  lock file, like the pinned part's, is a tool's to make: `rotproof create` says so for each part. `rotproof check` reads
  each pin where it is written (the manifest of every part, and the workflow whenever it is there), so a pin that is not
  the version that runs fails whichever channel the project chose.
- **`rotproof init` upgrades each part as a project of its stack** that starts at the part's root: what an update or a
  notice asks of a stack (the retired layers, the split of the UI, the lock of a Python project, `requirements-dev.txt`,
  the units of a Python project) is said of each part of that stack with its paths under the part's root, and what it
  says of the whole project (the knowledge documents, links, the protocol layer's raw types, the pins) once. The
  document of the units is drafted once for the units of every part, which follows the `[[part.unit]]` tables ("The document
  of the units").

A declaration fails, from the declaration and the layouts alone, with:

- `[[part]]` beside `stack`, `ui_design`, `absent`, `raw_html`, `raw_types`, `validated_types`, `[dependencies]` or
  `[[unit]]` at the top;
- a `root` not written from the root as `unchecked` is, and two parts with one `root`;
- a part with no `stack`, with `stack = "none"`, or with a `ui_design` its stack does not offer or with none (neither
  `rotproof create` nor `rotproof init` adds it to a part);
- a unit whose `path`, `root` or `entry` is outside its part's `root`, and two units with one name in two parts;
- every reason a unit of the part's stack fails with, in that part.

## The records

```
docs/
  index.md          generated
  log.md            what each task left behind, newest first
  knowledge/        how things are now, and why (type: Knowledge, status: stable or deprecated)
    rules.md        generated: the knowledge rules (type: Guide)
    index.md        generated
    <slug>.md       one document per file
```

Rotproof keeps two records, and nothing that is open. Open work (what is left, how far a task has come, the questions
it raised) is kept in the project's issues: it opens, moves and closes, and is no description of how things are. What
goes stale is a description of how things are once the code changes, and that is what Rotproof keeps from going stale.
The rest of `docs/` is the project's, and Rotproof reads none of it: the `docs/work/` of a project made before 1.0
stays as it is, no longer checked or written.

`knowledge/` holds how things are now, and why, as far as the code cannot tell it: why the code is so and what was
rejected, how it should behave where the code says only how it does, and what lies outside the repository (the
promises of a service it calls, the data in production, how to run or operate it). A summary of how the code works is
left out: the code says that, and a copy goes stale. A document is edited in place, git keeping its history, and is
deprecated, opening with `# Resolution`, only when it no longer holds. A document that describes code names it in
`follows`, each with its hash when the document was last reviewed: a file in any language; in Python, TypeScript,
JavaScript and Rust also a definition, written `<file>::<Name>.<Name>` in all of them (`src/api.py::Router.add`,
`src/api.ts::Router.add`, `crates/x/src/cli.rs::Command.Before`); in a `.toml` file also a table, written
`<file>::<name>` (`.config/rotproof.toml::unit`, `Cargo.toml::workspace.dependencies`); in a `.md` file also a
section, written `<file>::<anchor>` (`.rotproof/layers.md::the-layers`, `README.md::install-it`); or every file
Rotproof reads as code under a directory (`src/api/`: `.py`, `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs` and `.rs`, in any case,
whatever the stack of the project). Each key names a path from the root with `/`, a directory with a `/` at its end. Its
hash is the first 8 lower-case hex digits of the SHA-256 of what it names, read with every line ending as `\n` and
without a byte order mark, so a checkout with CRLF has the same one: of a file, its text; of a directory, every such
file under it, outside what the project's `.gitignore` files exclude, and hidden ones, each with its path; of a
definition, its source from its first decorator or attribute to its end, so a change elsewhere in its file does not fail
it. A name that is more than one piece in its file (overloads, a getter and its setter, a Python property and its
`@x.setter`, an interface merged with a class, the `impl` blocks of a Rust type) is hashed on all of them, in the order
they appear, joined with a line break. Every definition counts, exported or not, and each name of one is letters, digits
and `_`, not starting with a digit (in TypeScript and JavaScript `$` is a letter). A file with a syntax error is read as
far as its parser recovers, but a TypeScript or JavaScript file the parser gives up on cannot be read.

In Python, the definitions are every function and class at the top of the file and inside a class or a function (a
method, a function in a function), each from its first decorator; one that stands in any other statement (`if`, `try`,
`with`, `for`, `while`, `match`) is not named. In TypeScript and JavaScript, they are a function (an overload signature
too), class, interface, type, enum or namespace (`module` too); a variable (`export const f = () => ...`, the whole
statement, so that `const a = 1, b = 2;` is what both `a` and `b` name); the members of a class (a method, a getter or
setter, a property, an `accessor`), of an interface (a property or a method signature) and of an enum; what a namespace
declares, named after it; and `default` for an `export default` that has no name of its own. A definition runs from its
first decorator, or the `export` or `declare` before it, to its end. Left out are a comment before a definition (a JSDoc
block too), what the body of a function declares, a member named by a computed key that is not a string, by a number or
by `#name`, a call, construct or index signature, a static block, `declare module "x"` and `declare global`, and a
variable declared by destructuring.

In Rust, they are a `fn`, `struct`, `enum` and its variants, `union`, `trait` and its items, `type`, `const`, `static`,
`macro_rules!` and an inline `mod` with its items (`tests.helper`). A type's key covers its definition and every `impl`
block for it in the same module of the file, of a trait or not (a block in an inline `mod ext` is a piece of
`ext.Type`), and `Type.method` is the method of that name in any of them. A block is for the last name of the type after
`for`, or after `impl` where there is no `for`, references and pointers before it passed over: one for `Vec<Table>` is a
piece of `Vec`, one for `&mut Table` of `Table`, and one for a type with no name, as `[T]`, of none. A definition starts
at its first outer attribute or doc comment (`///` or `/** */`), wherever the doc comment stands among the attributes,
and leaves out the comments before that; it ends at its closing brace or semicolon, the first outside any brackets, the
`<` `>` of generics among them, so the `{` of a const argument or default (`Table<{ 3 }>`, `<const N: usize = { 3 }>`)
does not open its body. One named by a raw identifier (`pub fn r#match`) is written without the `r#`
(`src/lib.rs::match`). Not seen: what a macro defines, a `mod name;` without a body, an `extern` block, the fields of a
struct, and what stands in the body of a function or in the initializer of a `const` or a `static`, an `impl` block too.

A table is a heading, `[unit]` or `[[unit]]`, and a piece of it is that table as it is read, up to the next heading in
the file. A name selects every table whose heading begins with it, as a class holds its methods: `unit` is each
`[[unit]]` and each `[unit.x]` below one, `workspace` the `[workspace]` table and `[workspace.dependencies]`, and
`workspace.dependencies` that table alone; the pieces are joined in the order they appear, as an overload's are. The
keys above the first heading are in no table, so a document that follows `.config/rotproof.toml::unit` fails when a unit
changes and not when `areas` or `files` does (the file as a key fails for both). A table is hashed as it is read, not as
it is written: its heading and then each field on a line, `key = value`, in the byte order of the keys (a dotted key
written out in full), strings in double quotes with `\`, `"` and the control characters escaped, arrays and inline
tables on one line (an inline table's keys in order), so a comment, a blank line, the indentation, the quotes of a
string, how an array is wrapped, and the order of the keys leave the hash as it was, while a value written as another
one (`a = "x"` for `a = ["x"]`) is another value, and an array keeps the order it is written in. The units of the
declaration are hashed on what it says of them instead: `.config/rotproof.toml::unit`, and `::part.unit` in a project of
parts, on each unit's fields, the units in the order of their names, a path as it is compared (`.` and a `/` at its end
as for `unchecked`), a `root` left out as the `path` it defaults to, and the strings of `absent`, `entry` and each list
of `allowed` as sets, whatever form `allowed` is written in; a unit of a part with the root of its part. So the units,
or the parts, moved to other places in the file, a list written in another order, and a field written with the value it
has when it is left out (`shared = false`, `absent = []`) leave the hash as it was: the project declares the same. A
value written as another one is still another value, which is why a unit's `entry` has one way to be written (see
"Units"); a table below the units (`::unit.allowed`), the parts as a table (`::part`), and any table of another file are
hashed on their tables. Until 2.0.0-rc.5 the units were hashed on their tables too, and `rotproof init` pins again a
document that pinned them so while the declaration says of them what it said then (see "Upgrading Rotproof"). A name is
bare keys joined by dots (letters, digits, `-` and `_`). A table with no heading of its own (a value, `x = [{ ... }]`,
or one made by a dotted key) is not named, so it is "not there", except the units of the declaration, which are what the
declaration reads, `unit = [{ ... }]` too; a `.toml` file that is not TOML cannot be read, which the check says as it
says it of a TypeScript file the parser gives up on, and a declaration that cannot be read cannot have its units
followed. A `.toml` file is no code of a directory: `src/` is hashed on the same files as before. A section of a `.md`
file is named by the anchor a link to its heading writes after `#`, as GitHub makes it from the heading and the check
reads a link to a heading (lower case, a `-` for each space, punctuation dropped), and a heading repeated in its file by
`-1`, `-2`, ... as there: `## Install it` is `install-it`. It runs from the line of its heading to the next heading of
its level or above, or to the end, so it holds the sections below it, as a class holds its methods; it is hashed as it
is written, its code blocks and comments included, without the white space at its end. A heading in a fenced code block
or a comment starts no section and ends none, as it gives no anchor, and a heading gone is a section gone. A document
that restates what Rotproof's guide says follows its section of `.rotproof/layers.md`, which `rotproof init` rewrites on
an upgrade, so it fails when that section changes, and not when another one does. Once the document is reviewed against
the code, `rotproof follows knowledge/api.md <key>...` (or `docs/knowledge/api.md`, with `\` too, as a Windows shell
completes it) pins each key at its hash as the code is now, adding a key `follows` lacks with its hash quoted, and
writes all the keys or none: pinning changes the document, so its commit records the review. Nothing else in the
document changes: it keeps a byte order mark and its line endings (CRLF on every line when one line had it). Run it when
a document starts to follow something, and when `rotproof check` fails because what it follows changed since: the check
names the command to run. It pins only the keys named, needs no terminal, and leaves a key gone from the code to edit by
hand. It writes into a `follows` that has a key on each line, so one written otherwise, as `{...}`, is left to a person
to edit, and it pins no deprecated document. There is no command that re-pins every changed hash in one act: a hash says
only that the code changed, so each document is read against its code and pinned with the keys named.

Some knowledge matters only when something is seen: a service refuses an upload, a CI image moves. Such a document is
an alarm, with `# When` (what is seen and where, in the words of the output) and `# Do` (what to do then, usually
opening an issue), and optionally `match`, the short strings of the output that stay when its wording changes. It is
knowledge and not work: nothing waits yet, and it may never come, so an issue for it would stay open forever. The
knowledge index lists the alarms ahead of every area, under `# When something happens`, with what is seen and the
strings: whoever meets a message searches `docs/` for it, and reading the index before work watches for them.

Every knowledge document belongs to exactly one area: its only tag, one of the `areas` the declaration lists. The
index groups by area, in the order of `areas`, so the project puts the largest or most active area first. An area says
where a document belongs (the layers, billing), and never closes. A declared area that no document uses passes, so an
area is declared before its first document. Renaming an area is editing `areas` and the tag of every document in it,
deprecated ones included. Guides keep their optional tags, which name no area.

`docs/knowledge/index.md` lists, in this order: the guides under `# Guides`, so that the rules are found before the
records; the documents left out, under `# Left out`; the alarms that hold, under `# When something happens`; the other
documents that hold, each under its area, the areas in the order of `areas`; and the deprecated ones of every area,
under `# Closed`. A group with nothing in it has no heading, and within one the documents come in the order of their
file names. An entry is the title, linked to the document, and the description. The entry of an alarm adds what is seen
and its `match` strings, each as code, whatever it holds, and the entry of a closed document what replaced it. The index
shows no more than the first sentence under `# When` and under `# Resolution`, so write first the one that says it:

- The sentence is taken from the first paragraph of the section: its first line, and the lines after it up to one that
  is blank or starts a heading, a fenced code block, a quote, a table row or a list item (a line that opens with `#123`,
  `**bold**` or `1.5` starts none). The lines are joined with a space, and with none where one ends and the next begins
  in Japanese or Chinese (kana, an ideograph up to U+FFFF, a mark of full width), so a sentence wrapped onto the next
  line stays one.
- Bold text (`**...**`) that opens the paragraph and holds no `*` counts as a sentence on its own.
- Otherwise the sentence ends at `。`, or at a `.` followed by a space or the end of the paragraph, but not inside
  parentheses (`()` or `（）`, nested or not, either kind closing either) or inline code, where a full stop ends a
  sentence of the aside: `実装した（PR #1。CI は pass）。` is one sentence. A parenthesis or inline code left open is read as
  text, so the sentence ends where it would without it. A paragraph with no full stop is shown whole.

A knowledge document has this frontmatter; its body is free, apart from `# Resolution` and an alarm's two headings:

```markdown
---
type: Knowledge
title: Uploads are tried three times
description: 'The storage service drops about one upload in a thousand: why three tries, and why not more.'
tags: [storage]
status: stable
follows:
  src/infrastructure/outbound/storage.py::upload: "3e1f0a9c"
verified: {by: human:someone, at: 2026-10-01}
stale_after: 2027-01-01
---
```

- `tags`: exactly one, declared in `areas`; the index groups documents by it.
- `status`: `stable` = holds, `deprecated` = no longer holds, with `# Resolution` first: what replaced it.
- `follows`, optional: the code it describes, each key with its hash when the document was last reviewed.
- `match`, optional, an alarm's only: the strings of the output it is found by.
- `verified`, optional: who reviewed it, and the day (`at`). A datetime with a time zone passes too, read as its day
  there.
- `stale_after`, optional: the day from which to look at it again, for what it says of outside the code. From that
  day, as it comes on the clock of the machine that runs the check, in its zone, `rotproof check` warns of the document
  while it holds (a deprecated one is warned of no more), and fails nothing.

`rotproof new <slug>` starts a document: it writes `docs/knowledge/<slug>.md` with this frontmatter, the part that is
easy to write wrongly, and no body. `type`, a `title` made from the slug (its words, the first one capitalised, for a
person to change), `tags` with the area, and `status: stable` are written, and `description` is left empty, so
`rotproof check` fails (`description: empty`) until a person writes it, and a document half done cannot be committed.
`--area` names the area, one the declaration lists, and may be left out when it lists only one. It writes no
`follows`: a pin says the document was reviewed against the code, and a document with no body has nothing to review,
so `rotproof follows` pins the keys once the body says what the code does (from 2.0.0-rc.2; `--follows <key>`, which
pinned them as the document was started, is gone, and a command line that gives it exits 2). `--alarm` writes what
an alarm needs, `# When` and `# Do`, empty so that the check fails the same way until each is written, and
`--match <string>`, given any number of times with `--alarm`, the strings of `match` (each as the check reads one,
below: without the spaces around it, on one line and named once; with none, the
field is left out). Nothing else is written into the body: a heading left empty would be a record gone stale from its
first day, so the questions to ask are printed instead (why it is so, what was considered and dropped, how it should
behave, what one must know that lies outside the code), and the answers are the person's or the task's, not what the
code says. Before them it names the page to read first, `docs/knowledge/rules.md`, which says how a document is
written. The slug is lower-case words and digits joined by single hyphens, never `index`, `log` or `rules`, and it
never changes once the file exists, as commit messages and other documents refer to it. A document that is there already
is never written over, whatever the case of its name or the dots and spaces at its end (as Windows reads names). The
index is not written, as the document is not read until its description is: run `rotproof index` then. It exits 2,
writing nothing, when the slug, the area or a string of `match` is not as above, a document of that name is there
already, or `docs/knowledge/` is not.

The log holds one entry per task, under the day's `## YYYY-MM-DD` heading, newest first: the task, its issue, what went
wrong and what was learned, which is found nowhere else, and searchable in the repository when something breaks. What
changed is in the commits, what was measured and decided along the way in the task's issue, and what still holds in
`knowledge/`.

`rotproof log` adds the entry, so that nobody writes a day from memory or reads the whole log to place one. It reads
today from the clock of the machine (the day there, in its own zone: the check compares the days of the log with the
latest day anywhere, so a day written in any zone passes), writes the entry at the top under the `## YYYY-MM-DD`
heading of that day, and makes the heading when there is none, above the first heading of an older day, or at the end
when no day is older, so the days stay newest first; a blank line separates the entry from the next. The entry has the
form the check holds the log to, `* **<task>**` with `**Issue**`, `**Problems**` and `**Lessons**` as nested items, the
issue left out when there is none:

```sh
rotproof log --title <task> [--issue <owner/repo#n>] --problem <text>... --lesson <text>...
```

`--title` is the task. `--issue` is `owner/repo#n`. `--problem` and `--lesson` are each needed at least once, so that
a field forgotten is told from one with nothing in it: `--problem None` says that nothing went wrong. A field given
more than once is a list under its label, and given once it stays on the label's line. A line break in a value
becomes a space, so a value never opens a line of its own. A value that is empty is refused, and so is one whose `<!--`
would open a comment where the entry holds it (see "Comments in the records"): a value given once stands after its
label, where an unclosed `<!--` is text, and one of several starts a list item, where `<!-- x` is a comment. In
backticks it is code. The log keeps its line endings and its byte order mark, and the rest of
its text is as it was. It exits 2, writing nothing, when a value is not as above, `docs/log.md` is not there, or the
entry would break a rule the log kept: a heading of a day inside a comment or a code block, where no place for the
entry can be told, is one.

## What `rotproof check` checks

### The tree and the declaration

#### Links in the tree

- **Every link in the tree is followed:** a link that leads to nothing, to itself or into a circle of links, or to a
  directory it is in (which would be walked without end), is read by no check, so it fails, named with why
  (`domain/loop: leads to domain, a directory it is in`, `domain/a.py: leads to itself through domain/b.py`), in a
  repository of records only too. Rotproof reads such a link one link at a time to tell which it is, as each system
  says a circle by an error of its own, so the words are the same on every system. The walk goes on past it: the
  other checks read the rest.

#### Links out of the root

- **No file Rotproof writes lies behind a link out of the root:** every place a Rotproof command writes (see "Rotproof
  writes nothing outside the root" under "Usage") is judged as the command judges it: a file `create` writes once only
  where it is not there (a link to a file that is there passes, a link with no target does not), every other place
  whether it is there or not, and each link that takes one out of the root fails, once, with where it leads and the
  paths Rotproof writes through it
  (`.rotproof/AGENTS.md leads to /home/someone/.bashrc, outside the root, and Rotproof writes there`), in a repository of
  records only too, and in a directory whose name starts with a dot, which the walk of the files does not enter. The
  commands that write it stop on it, so CI tells of it before one is run.

#### The tree and what the declaration says of it

- **The tree matches `.config/rotproof.toml`, either way:** the declaration names a known stack and a UI it offers,
  and only layers that stack and UI have in `absent` (a misspelled field fails; a layer the UI leaves out, as `ui`
  with `ui_design = "none"`, fails until it is taken out, and so does a project with screens whose top `absent` lists
  both `ui` and `presentation`, which is `ui_design = "none"` written another way). Without a declaration nothing is checked, and `rotproof check`
  exits 2, not 1: CI tells a project that has not adopted Rotproof from one that breaks a rule. Every layer of the stack is present or declared
  absent, and no layer declared absent is present. A layer that is missing, or that is declared absent, is judged no
  further here: the finding of the layer stands for its levels and for the views in it. No code sits outside the layers,
  the stack's own paths (`tests/`), the entry file, `unchecked` and `moving`. In Rust, the root package's `src/` holds
  the entry file and nothing else: a `.rs` file there (`src/pricing.rs`, `src/lib.rs`, `src/bin/`, a module of
  `main.rs`) fails as code outside the layers, and the finding says where code goes, while what Cargo keeps outside
  `src/` in the root package (`build.rs`, `tests/`, `benches/`, `examples/`) and `xtask/` are not looked at. A path in
  `unchecked` or `moving` exists (or, in `unchecked`, is left out by the project's own `.gitignore` files: code a build
  generates) and neither holds nor sits in a layer, so a layer cannot be switched off by listing it. At least one layer
  is present: with every layer declared absent, nothing would be checked. A project that declares units (see "Units") is
  checked unit by unit: each unit's `path` and entry files are there, and each of its layers is present or in its own
  `absent`, with at least one present; its code outside the layers is looked for in its `path` up to the units inside
  it, and in the scope of the stack outside every unit's `path`; and every manifest of the stack outside the root of
  every unit fails. A layer with levels holds only its levels: code beside them fails, apart from the layer's own file
  (`ui/__init__.py`). What the whole UI shares goes in a level: a part that knows no project concept, visible or not
  (a design value, one behaviour, a provider of a theme), is an atom, and what a screen holds and decides goes in
  `presentation.models`. The finding names these places, without a level the unit declares absent. A directory of a
  layer of the table before 0.4.0 (`handler`, `utils`) is named with where
  its code goes now. In Python with `ui_design = "atomic"`, a template (`.html`, `.htm`, `.jinja`, `.jinja2`, `.j2`) is code
  too, so one outside the levels of `ui` fails as code outside the layers (see "Views that are templates"). In
  TypeScript, a `.tsx` or `.jsx` file in `presentation` fails, by its extension alone (case
  does not count): a view written with `createElement` in a `.ts` file passes, and so does a test, wherever it sits
  (`useForm.test.tsx`, `__tests__/wrapper.tsx`: see "Tests"), and one outside `src/`, which Rotproof does not read.
  A test is no code outside the layers and none beside the levels of a layer, in TypeScript as the files of `tests/`
  are in Python.

### What the layers may import

#### Python imports

- **The layers import only what the table allows** (Python): every `import` and `from ... import` in the layers,
  relative ones and those inside functions or under `if TYPE_CHECKING:` included, and those of the entry file. A
  layer may import itself and what its `imports` name (a layer with its levels, or one level); a level what its own
  `imports` name, and in `ui` and `presentation` the levels below it. Only direct imports
  are judged: what the table allows is closed under chaining, so a chain of allowed imports inside a unit never reaches
  a forbidden layer, but for the vocabularies `protocol.inbound` re-exports (below; between units it can: see "Units").
  `from m import n` is the import of `m.n`: the module `n` when there is one, and otherwise a name of `m`, placed where
  `m` is, unless `m.n` is a place of its own (`from ui import atoms`). Where a module is looked up, in a project that
  declares units or in one that declares none, is said under [Imports between units](#imports-between-units). A module
  is placed where its parts, as a path, land as the operating system that runs the check resolves them: on Windows,
  `Infrastructure.db` lands in `infrastructure`, as Python imports it with `PYTHONCASEOK` set. Imports of modules in no
  layer (the standard library, packages) are not judged. A call of `importlib.import_module` or `__import__` (also as
  `builtins.__import__`, or by a name imported with `from importlib import import_module`) whose module is a string
  literal is an import of that module, read as one; a module that is not a literal (a variable, an f-string, a
  concatenation with `+`) or is relative (`".x"`) is built at run time and is not seen. A file that is not UTF-8 or has
  a syntax error fails, since its imports cannot all be read.

#### Python imports of a test

- **No code that is not a test imports a test** (Python): a layer, the entry file and a unit's `__init__.py` import
  no module of `tests/` (at the root of the project, in the directory of a unit, and at its root), whatever the place
  they would be in: `imports tests.helper, in tests/, which holds tests; code that is not a test imports no test: move
  what it needs out of the test into a layer`. It is a forbidden import, approved as any other is by its file and its
  import (`rotproof approve domain/model.py tests.helper --reason ...`). The files of `tests/` are read by no check of
  the direction, so a test imports any layer, and another test. A project with no `tests/` directory has none to
  import: `import tests` names a package of someone else's there.

#### TypeScript imports

- **The layers import only what the table allows** (TypeScript): every `import` (`import type` too), `export ...
  from`, `import x = require(...)`, `import(...)` in a type, and `import(...)`, `import.meta.resolve(...)` and
  `require(...)` with a literal string (a template with no `${}` is one; a specifier built at run time is not seen), in
  the `.ts`, `.tsx`, `.js` and `.jsx` files (and `.mts`, `.cts`, `.mjs`, `.cjs`) of the layers, read with
  [oxc](https://oxc.rs/). What is called and the string are read through parentheses and TypeScript's casts
  (`(import.meta as any).resolve(...)`, `require!(...)`, `import("./x" as string)`), and what `import.meta.resolve`
  and `require` are given after the string is not read, as Node reads nothing of it. `require` is the global one, for
  every check that reads imports, by its name or on the global object (`globalThis.require(...)`): a call of a
  `require` the file binds (a parameter, a variable, a function, a name it imports) names no module. A `resolve`
  taken out of `import.meta` before it is called is not seen (`const { resolve } = import.meta`, then
  `resolve("./x")`). A URL made from the file is not read as an import (`new URL("./x.ts", import.meta.url)`), so
  `new Worker(new URL(...))` can start a module of a layer its file may not import: the same form names a file or a
  directory without importing it (`new URL("./data/", import.meta.url)`), and nothing in it says which is meant. In the
  inner layers `Worker` itself fails as I/O. The place of an import is the path it lands on, whether or not a file is
  there: a relative specifier from the file, one starting with `/` from Vite's root (that of the part the file is in,
  and of the repository where there is no part: see [Vite's `import.meta.glob`](#vites-importmetaglob)), and any other
  through `compilerOptions.paths` of the `tsconfig*.json` files at the root (and the local files they extend, where a
  field a config sets wins over those it extends, and a later one in `extends` over an earlier one), of whose patterns
  that take a specifier one without a `*` wins, then the one with the longest part before its `*`, and of two as long the
  one written first, as in TypeScript, then through their `baseUrl` when a module is there, those at the `root` of the
  unit that holds the file (the innermost, when units nest) before those at
  the project's root, then through the package of a unit when it starts with the `name` of the `package.json` at a
  unit's `root` (see below; the longest name, when the names of two do); otherwise it names a package, which is not
  judged. A query (`./logo.svg?url`) is no part of the path. A specifier written `@/...` or `~/...`, as an alias of the
  project's own files is and no package of npm is, names no package: when no `paths` maps it for the file, it fails as
  `src/domain/a.ts:1: imports @/infrastructure/db, which no compilerOptions.paths of a tsconfig*.json at the project's
  root or at the root of the file's unit maps, so its layer cannot be judged: map it in paths, which tsc reads where it
  does not read the bundler's alias, or import the file by its relative path`, which no approval covers, as an alias
  that only the bundler reads (`resolve.alias` of `vite.config.ts`) is not read. `~name` without the `/` is not such a
  spelling: a plugin of the bundler names its virtual modules so (`~icons/mdi/home`), and it is a package as before. The
  path is placed where it lands as the operating system that runs the check resolves it: on Windows,
  `../Infrastructure/db`, `../infrastructure./db` and a short name (`../INFRAS~1/db`) land in `infrastructure`, as Vite
  builds them, and links are followed everywhere. A `tsconfig*.json` that cannot be read, or a `paths` entry with more
  than one `*` or with more `*` in its target than in its pattern, fails rather than leaving its aliases unjudged, and
  so do two configs that map one pattern to two paths, as which a file uses is not known. One path spelled two ways is
  one (`./src/*` and `src/*`, through a `baseUrl` of `.` or not, as a config at the root is read again through
  `./tsconfig.json` by one that extends it); a target with `..` after its `*` is one only as written. Two limits: only
  the first target of a `paths` entry is used, and a config extended from a package is not read, so an alias defined
  only there is taken for a package. The `package.json` at the `root` of each unit is read (the root of the project too,
  when a unit's root is there), and in a project that declares no unit the one at the root of the project, whose package
  is the project's own; an import through a package's `name` and a subpath (`@acme/db/client`) is placed where that
  package says it lands, then judged between units as any import is, and one through the project's own name
  (`app/src/infrastructure/outbound/db`) is judged in the layer it lands in as one by the path of the file is: the
  package without `exports` takes the subpath as a path in the package (`@acme/db/src/domain`), and the package itself
  is its `types`, or its `main`, or its root; with `exports` (a string, a map of subpaths, a pattern with one `*`, a map
  of conditions, a list), only the subpaths it lists are the package's, each an exact key or the pattern with the
  longest prefix, and among conditions the first of `types`, `import` and `default` that leads to a path is taken. An
  import of a subpath a package with `exports` does not list (or lists as `null`) fails as `imports @acme/db/domain,
  which packages/db/package.json does not export, so Node and tsc fail it and its layer cannot be judged: export the
  subpath in packages/db/package.json, or import one that is exported`, which no approval covers: it is a failure, not
  an import skipped, and nothing is judged of it until it names a subpath the package exports (the package of a unit of
  another part is said as an import of that part instead: see "Parts"). An import of a subpath it
  lists whose target holds no file fails too, such as `@acme/db/domain/invoice.ts` through `"./*": "./src/*/index.ts"`,
  which leads to `src/domain/invoice.ts/index.ts`: it fails as `imports @acme/db/domain/invoice.ts, which
  packages/db/package.json exports as packages/db/src/domain/invoice.ts/index.ts, where no file is`, and is judged by
  where it leads all the same, so that a rule it breaks is not hidden by the path being wrong. A file is there when the
  path is one, or has an extension of source (`.ts`, `.tsx`, `.mts`, `.cts`, `.d.ts`, `.js`, ...) added, or holds an
  `index` of those, or is written `.js`, `.jsx`, `.mjs` or `.cjs` beside the source it is built from; a target that
  lands outside every unit (build output that is not there yet) says nothing. A package with no `exports`, which takes
  the subpath as a path, is held to the same. A `package.json` that cannot be read as JSON, or whose `exports` is not a
  string, a list or a map, fails too, and a package with no `name` is no package an import names. A specifier that
  starts with `#` (a subpath import of Node) and that neither `paths` nor a `baseUrl` takes resolves through the
  `imports` of the nearest `package.json` above the file, among those at the roots of the units and at the project's
  root (one with no `imports` ends the search, as Node stops there), read as `exports` is: an exact key, then the
  pattern with the longest prefix, and among conditions the first of `types`, `import` and `default`. A target written
  `./...` is a path in that package, judged where it lands as a relative path is; any other target that is no URL and
  does not start with `../` or `/` is a package's specifier (`"#dep": "lodash"`; one that starts with `#` again is
  followed no further), and the import is that package's, for the dependencies check, the I/O of the inner layers
  (`"#fs": "fs"` is `fs`), the packages an inner layer may import, the environment (`"#process": "process"` is
  `process`) and the project's own raw types too. One the `imports` do not map (absent, `null`,
  no condition of the three, a path with an empty part, `.`, `..` or `node_modules`), or with no `package.json` above
  it, fails as `src/domain/a.ts:1: imports #gone, which the imports of package.json do not map to a path written ./...
  or to a package, so Node and tsc fail it and its layer cannot be judged: map it in the imports of the package.json, or
  import the file by its relative path`, which no approval covers; an `imports` that is not a map of names starting with
  `#` fails as an `exports` that cannot be read does. Limits: a condition other than the three is not read, and an
  import through a package whose `exports` point to build output outside every unit's path (`./dist/client.js`) is not
  judged. Any other import that lands outside every unit is code no check reads, which fails until the declaration lists
  it. The imports of a test (a file named `*.test.*` or `*.spec.*`, or in `__tests__/`: see "Tests") are not read: it is
  no code of a layer.

#### Vite's `import.meta.glob`

- **A glob of Vite imports each file it matches** (TypeScript): a call of `import.meta.glob` (Vite's "Glob Import")
  in a file of a layer or the entry file (and in the code that is `moving`, for where it may go, with no finding of
  its own) is an import of each file its patterns match, on
  the line of the call and by the file's relative path (`./pages/home.tsx`), so every check of the direction judges it
  as an import of that file written by hand: the table, a test, another part, code no check reads, a file of a layer
  no check reads, and the list of who reads a shared unit. It takes the names `import` gives (`setup`), `*` for an
  `eager` call that gives none, `default` for `as: 'raw'` and `as: 'url'` that give none, and the module for a lazy
  one. The call is read through parentheses and TypeScript's casts (`(import.meta as any).glob(...)`,
  `import.meta.glob!(...)`), which are gone when Vite reads it. The patterns are read as Vite reads them: a string or
  an array of them; one that starts with `!` leaves the files it matches out; `/...` starts from Vite's root, `./...`
  and `../...` from the file's directory, or from `base` when the call gives one (`/...` from Vite's root, `./...` and
  `../...` from the file's directory); `**...`, which leaves out only, from the directory the patterns that take files
  share (each read up to its first part that holds a character a pattern reads otherwise, a last part with a dot left
  off as a file's name; then the parts all of them start with). Rotproof does not read Vite's config, so Vite's root is
  taken to be the root of the part the file is in (a part is read as a project of its stack that starts at its root: in
  a part `ui`, `/src/domain/*.ts` is `ui/src/domain/*.ts`, and written `/ui/src/domain/*.ts` it matches nothing), and
  the root of the repository where there is no part. Of a unit the Vite root is not known, and its own root is not taken
  for it: a file in a unit reads `/` from the root of its part or of the repository, and a unit whose Vite root is its
  own root writes the pattern with `./` or `../`. A pattern, or a `base`, that leads above the part's root is not read.
  An import written by hand reads its `/` from the same root (above), but one that leads above it (`/../src/db`) is
  placed where it lands, as Vite reads the file there.
  The file's directory and the path an alias leads to are read as written, as Vite escapes them (`src/[id]/a.ts` matches
  its neighbours with `./*.ts`); `base` is read as a pattern, as Vite reads it, and an empty one is none. Any other
  starts with an alias, which Vite resolves through `resolve.alias` of its config: Rotproof does not read it, and
  resolves the pattern through `compilerOptions.paths` as an import through an alias is (not through a `baseUrl`). One
  that starts with `#`, which Vite resolves through the `imports` of `package.json` as well, is resolved through them
  when `paths` does not map it, as an import of a `#name` is: the nearest `package.json` above the file among those at
  the roots of the units and the project, an exact key or the pattern with the longest prefix, and the path it leads to
  read as written, the `*` of the key being the text that follows its prefix in the pattern (`#infra/*.ts` through
  `"#infra/*": "./src/infrastructure/outbound/*"` is `src/infrastructure/outbound/*.ts`); unlike for an import, a `?` is
  a wildcard there and no query. The pattern is matched as Vite matches it: `*` and `?` within one part of a path, `**`
  as a part of its own for any parts (and as `*` anywhere else), `[ab]`, `[!ab]` and `[^ab]`, `{a,b}` (a choice may be
  empty) and braces inside them, and `\` before a character to take it as written; in the case written unless
  `caseSensitive` is `false`; never the file that calls it; nothing in `node_modules` unless `exhaustive` is `true`;
  and, as no check reads them, never a file the project's `.gitignore` files leave out or one under a name that starts
  with a dot, even with `exhaustive` or a pattern that writes the dot. `query` (`?raw`, `?url`, an object) is no part of
  the path, as for any import, and a file that is no code (`.svg`, `.css`) is judged as an import of it written by hand
  is. A pattern that matches no file and starts in what the project's `.gitignore` files leave out (code a build
  generates, which the walk yields none of) is no failure but an import of that place, written by hand from the file
  (`../../generated`) with the names the call takes, once for each place: `unchecked` lists it and it passes
  (`src/domain/x.ts:1 imports ../../generated, in a path of unchecked`), in a layer it fails as code no check
  reads, and anywhere else it fails as an import of it written by hand does. A pattern starts in its parts before
  the first that holds a character it reads otherwise (`*`, `?`, `[`, `]`, `{` or `}`; `\` takes the next as
  written): `generated` for `../../generated/*.ts`, and the file itself for a pattern with none
  (`../../generated/a.ts`). What git ignores is asked of the `.gitignore` files alone, whether the place is there
  or not, so it is the same on every machine, built or not; a place it does not ignore fails as a pattern that
  matches none does, below. Whether the pattern names code is told by its last part, the text after its last `/`,
  and never by the name of the place, which is not there to be read on a fresh checkout (`gen.v2` is a directory,
  and its dot no extension). The braces of the last part are expanded (`*.{ts,tsx}` is `*.ts` and `*.tsx`, nested
  braces too, up to 64 choices), and each choice is read by the text after its last `.` (a `\.` is a dot as well):
  an extension that is literal and that is source (`ts`, `tsx`, `mts`, `cts`, `js`, `jsx`, `mjs`, `cjs`, in any
  case) names code, and any other literal extension (`svg`, `css`) names none. A choice with no `.`, an empty
  extension, or an extension that holds `*`, `?`, `[`, `]`, `{` or `}` (`*`, `**`, `*.*`, `*.t?`, `*.[jt]s`) is not
  told, and neither is a part whose braces cannot be expanded. The pattern names no code only when every choice has
  a literal extension that is none (`*.svg`, `*.{png,svg}`): it is then judged as an import of such a file written
  by hand is, which is not at all, so it passes in a layer and out of it. Any other, a mix (`*.{ts,svg}`) or what
  is not told, names code, so that what cannot be told is judged and never passes in silence. A pattern that names
  code, over a directory whose name holds a dot, is the import of a module in it (`../../gen.v2/index`), as the
  import of the directory by that name would be read as a file. The dependencies check and the I/O of the inner layers are not asked: a pattern names
  files of the project, which no manifest lists and which are no module of Node. A call fails, and no approval
  covers it:
  - one whose arguments are not literals, the only arguments Rotproof reads, as it reads the call without running it
    (Vite's dev server refuses them too): the patterns no literal string or array of them (a variable, a template with
    `${}`, a spread), the options no object literal, an option no literal of its kind (`!0` and `!1` are `true` and
    `false`, as a minifier writes them), an option Rotproof does not know (it knows Vite's `as`, `base`,
    `caseSensitive`, `eager`, `exhaustive`, `import` and `query`; another may change what the call imports),
    a `base` that starts with none of `/`, `./` and `../`, a pattern that takes files and starts with `**` (which Vite
    reads from the root of the file system), and a pattern Rotproof cannot read as a glob (a `[` left open): `imports
    through import.meta.glob what cannot be judged, as its patterns are no literal string or array of literal strings,
    the only patterns Rotproof reads: write them as literals`;
  - a pattern whose alias no `paths` maps, as an import through it does: `src/ui/app.tsx:3: imports through
    import.meta.glob @/pages/*.tsx, which no compilerOptions.paths of a tsconfig*.json at the project's root or at the
    root of the file's unit maps, so its layer cannot be judged: map it in paths, which tsc reads where it does not read
    the bundler's alias, or write the pattern from the file (./) or from the root (/)`;
  - a pattern that starts with `#` that the `imports` of `package.json` do not map to a path of the project (absent,
    `null`, no condition of the three, a path Node refuses, a package's specifier such as `"#dep": "lodash"`, or no
    `package.json` above the file), as an import of it fails: `src/ui/app.tsx:3: imports through import.meta.glob
    #gone/*.ts, which the imports of package.json do not map to a path written ./... or to a package, so its layer
    cannot be judged: map it in the imports of the package.json, or write the pattern from the file (./) or from the
    root (/)`;
  - each pattern that takes files and matches none once the patterns that leave files out have, such as one left
    behind when its directory was renamed, unless it starts in what git ignores (above):
    `src/ui/app.tsx:3: imports through import.meta.glob ./pages/*.tsx, which
    matches no file, so it imports nothing: fix a pattern its files moved away from, or take it out (a file git
    ignores, one under a name that starts with a dot and, unless exhaustive is true, one in node_modules are matched by
    none)`. A pattern that leaves files out need not match any, and a call with no pattern that takes files (`[]`)
    imports nothing.

  Limits: a pattern that leads above the root is not read, as an import there lands on nothing a check reads; Vite's
  `resolve.alias` and `root` are not read (the root of the part stands for the second, above); a range in braces (`{1..3}`) and the extended forms (`@(a|b)`, which Vite turns off)
  are not read as picomatch reads them; and a file a glob would match that git ignores, or under a name that starts
  with a dot, is no import of its own, where an import of it written by hand fails as one no check reads (a pattern
  that matches nothing but such files is an import of the place it starts in, when git ignores that and the pattern
  names code: above). Where
  Vite's dev server
  (tinyglobby) and its build (rolldown's plugin) match a pattern otherwise, Rotproof matches as the build does, the
  stricter: a pattern that leaves out a directory by its name (`!../outbound/sub`) leaves out none of the files in it,
  as it matches no file; `(a|b)` is no group but the characters written; `[...]` in a pattern is a class, never a
  directory of that name (write it `\[id\]`); and a pattern that writes a leading dot (`./.storybook/*.ts`) matches no
  file, as no check reads one, so it fails as one that matches none.

#### TypeScript imports of a test

- **No code that is not a test imports a test** (TypeScript): a file of a layer or the entry file whose import lands on
  a test fails: `imports ../domain/song.test (src/domain/song.test), a test (*.test.*, *.spec.*, __tests__/); code that
  is not a test imports no test: move what it needs out of the test into a layer`. The import lands on a test when
  the path it resolves to (through the aliases and the packages of the units, as above) is in a directory named
  `__tests__`, or is a file named as a test, or is written without its extension and a file named as a test is there
  for it (`./song.test` for `song.test.ts`, `./__tests__` for the `index` in it). It is a forbidden import,
  approved as any other is by its file and its import; a test importing a test, or code, passes. The import is judged
  by this rule alone: a rule of the table that it would also break is not said, since a test is in no layer.

#### Imports of an entry file

- **No code imports an entry file** (Python and TypeScript): an entry file (that of the layout, `src/main.tsx` or
  `__main__.py`, and each `entry` of a unit, one inside a layer too) starts the program through `composition`, so what
  imports it reaches every layer. An import of one by a file of a layer or a level, `composition` too, by another entry
  file or by a Python unit's `__init__.py` fails as a forbidden import: `src/domain/a.ts:2: imports ../main (src/main),
  the entry file src/main.tsx; no code imports an entry file, which starts the program through composition and so
  reaches every layer: move a type, a rule or a constant needed of it into the layer that owns it, and import it from
  there; what composition builds is never imported: composition passes it to the code that needs it`. An entry file that
  imports another may import `composition` alone, so its finding ends `an entry file imports composition alone, so move
  what this one needs of it into composition, and import it from there`. It is approved or frozen as any forbidden
  import is, by its file and its import, and said once: what the table or the rules between units would also say of it
  is not said. Every way of writing the import is one (`import type`, `export ... from`, `require`, `import.meta.glob`,
  the package of a unit, a `#name`; in Python under `TYPE_CHECKING`, by `importlib`, or relative). An import is of an
  entry file when the module it lands on is that file: in TypeScript the file that makes the module there, or the path
  as written; in Python the longest part of the name that a file is (`from app.tool import x` is of `app/tool.py`). A
  Python import that names `__main__` by itself (`import __main__`, `from __main__ import x`) is of the program that
  started, whatever file that is, and no file is looked up: it fails from a shared unit too, saying `the program that
  started, which is an entry file`, and no manifest lists it as a package. What passes: an import written in a test, or
  in code that is `moving` or `unchecked`, as the direction check reads neither; an entry file that imports itself (in
  Python, one that names `__main__`); the import of a unit's `__init__.py`, which imports no layer and so reaches
  nothing; and one that only starts a worker or takes a URL, below. An entry file that is listed in `unchecked` or
  `moving` is imported no more than another. In Rust an entry file is the root of a binary, which no crate can depend
  on, so nothing more is checked.
- **An import that only starts an entry file as a worker, or takes its URL, passes in `composition`, `infrastructure`
  and `ui`** (TypeScript): one whose specifier has `worker`, `sharedworker` or `url` as a whole parameter of its query,
  as Vite reads it (`../worker?worker`, `?worker&inline`, `?url`). Vite gives such an import a class that starts the
  file, or its URL, and nothing of what is inside, so it reaches no layer. In `domain`, `protocol`, `application` and
  `presentation` it fails as any import of an entry file does, as `Worker` itself fails there as I/O, and so it does in
  an entry file outside every layer (`src/main.ts`), which imports `composition` alone. The layer a file sits in
  decides: such an import by an entry file declared inside `composition`, `infrastructure` or `ui` is judged as one by a
  file of that layer, and not by what an entry file may import. Any other query (`?raw`, `?workers`, `?worker=1`) fails,
  and so does `?raw&url`, of which Vite gives the text of the file. The query changes this rule alone: what else the
  import breaks (the table, another part, a test) is judged as without it. The `query` of `import.meta.glob` is not
  read, so a glob that matches an entry file fails whatever it asks for.

#### References between templates

- **The templates refer only to what the table allows** (Python, `ui_design = "atomic"`): every `{% extends %}`,
  `{% include %}`, `{% import %}` and `{% from %}` of the tags the template languages read have, with a literal name,
  in the templates of the levels of `ui`, judged by the level of each file it names under `ui/`, as each language read
  reads the name, as an import is. Which
  languages and versions the tags are read as is printed on every run, and a unit whose `pyproject.toml` asks for
  another version of a language is not read as it, or not judged at all, which is printed too (see "Views that are
  templates", which also says what is not seen). A forbidden reference is approved as a forbidden import is.

#### The crates of a Rust project

- **The layers import only what the table allows** (Rust): a crate is compiled only against the crates its
  `Cargo.toml` declares, so the declarations are read instead of `use`: every dependency in `[dependencies]` and
  `[build-dependencies]` (and `build_dependencies`), under `[target.<cfg>]` too, of the `Cargo.toml` files in the
  layers. The place of a dependency is where the path it comes from lands: its `path` from the crate, or with
  `workspace = true` the `path` of its entry in `[workspace.dependencies]` from the workspace, which is the directory
  `[package] workspace` names, or the nearest one up to the root that declares `[workspace]`. A path lands where the
  operating system that runs the check resolves it, as Cargo's does: on Windows, a path in another case, with dots or
  spaces at its end or with a short name (`DOMAIN~1`) lands in `domain`, and links are followed everywhere. A path
  that lands nowhere, where Cargo fails too, or outside the root is not judged. One that lands outside every unit is
  code no check reads, which fails until the declaration lists the crate. A renamed dependency (`package`) is
  placed by its path all the same. `[dev-dependencies]` serve the tests and are not judged; dependencies from a
  registry or git are not judged. A `Cargo.toml` that is not UTF-8 or
  TOML fails, and so does a dependency taken from a workspace that does not declare it. An entry file is read through
  the manifest of its package: the first `Cargo.toml` with a `[package]` from the entry's directory up to the root
  (the root package's for `src/main.rs`, and for `src/bin/w.rs` of a unit's package the unit's), so the entry files of
  every unit are read; an entry file that is there and has none fails, since what it imports cannot be judged (in a
  project that declares no unit too), and one that is not there says nothing. A dependency on another unit's crate is
  judged by the rules between units (below): in a project that declares units, `shipping_infrastructure` depending on
  `billing_protocol`, both not shared, fails, a shared unit's `core_protocol` may be depended on as `protocol` is, and
  `application` never depends on another unit's `application`; the levels of that crate are judged with the same rules
  where its code names them (the `inbound` module of a `protocol` crate may name the `domain` crate of a shared unit,
  and no other). Not seen: `[patch]` and `[replace]`, and source files taken from another crate's directory (`include!`,
  `[lib] path`, and `#[path]` in the crate of a layer with no levels).

#### The levels of a Rust crate

- **The levels of a crate import only what the table allows** (Rust): a level is a module of its layer's crate,
  which the manifest cannot tell apart, so the code of `src/` is read. Every path from `crate`, `super`, `self` or a
  dependency on another layer, in a `use`, an expression or the tokens of a macro, is judged by the level it lands in
  (`crate::outbound::Db` from `src/inbound/` fails, and so does `domain::Song` there). A path that lands in another
  level is judged as an import of that level, and one that lands at the crate's root (`crate::*`, an item of the root)
  as an import of the layer beside its levels. The crate's `src/lib.rs` only declares its levels' modules (`pub mod
  inbound;`, or with `pub(crate)` or no `pub`), with its inner attributes (`#![...]`), so no re-export lets one level
  reach another; every other file of `src/` sits in a level (under `src/<level>/`, or as `src/<level>.rs`), and
  `#[path]` fails. A path that starts with `::` (`::protocol::outbound::Port`) is the path without them, as from edition
  2018 on. A name bound with `as` is the path it renames (`use protocol as p;`, `extern crate protocol as p;` or `use
  crate as c;`, then `p::outbound::Port` from `src/inbound/` fails as `protocol::outbound::Port` does; `extern crate
  self as me;` binds `me` to the crate, as `use crate as me;` does, and not to the module it is written in), and so is a
  name bound to such a name. A path that goes through the modules of its own file to a name one of them binds is the
  path from that name: beside `use protocol as p;`, `self::p::outbound::Port`, `super::p::outbound::Port` in a `mod m {
  }` of the file and `crate::inbound::p::outbound::Port` are `p::outbound::Port`, and so is `m::p::outbound::Port` where
  `m` binds the `p`. Where a module `p` is declared in the same place, the path goes to that module. The `r#` of a raw
  identifier is no part of the name (`r#protocol::outbound::Port`). The file is read as one scope, so a name bound twice
  stands for both, and a name bound like a crate of another layer (`extern crate self as domain;`) stands for what it is
  bound to and for that crate, as it is the first in the module that binds it alone. A name bound to a path from itself
  (`use p::inbound as p;` in a function) is read from what else it stands for, and no longer chain of names comes back
  to one it went through. The finding of a path through such a name says the name. The binding itself is judged as the
  path it renames: `use protocol::outbound as o;` is an import of `protocol.outbound`, and `use protocol as p;` of
  nothing (written `use protocol::{self as p};` it is an import of `protocol`). Not seen: a path a macro builds from
  pieces, a name bound in one file and used through another, and a name a glob brings into a module of the file and a
  path then takes from that module (`use super::*;`, then `self::p::outbound::Port`).

#### The vocabularies a port imports

- **`protocol.inbound` imports of its own unit's `domain` only the vocabularies, by name, from the file that defines
  them** (every language), which the table alone would refuse: an input port names the kinds it takes and gives back,
  and the kinds are written once, in `domain`, and re-exported by the port, which the entry points, the screens and
  the tests use; `application` converts nothing between two copies. A vocabulary is a list of values with no rule of
  the domain in it, and at least one value:
  - TypeScript: a `const` at the top of the file bound to an array of string or number literals `as const` (with a
    `satisfies` after it, once at most), with no spread, hole or template, and a type alias with no type parameters,
    before or after it in the same file, that takes the elements of one (`type Kind = (typeof KINDS)[number]`). A plain
    union, an object `as const` and an `enum` are none.
  - Python: a class at the top of the module whose bases are `Enum`, `StrEnum`, `IntEnum`, `Flag` or `IntFlag` of the
    module `enum` (with `str` or `int` beside it; `enum` and its members are known by the `import` statements that stand
    directly in the module's body, and a name the module binds twice is not taken for one of them), with no keyword and
    no type parameter, decorated with `unique` or `verify(...)` alone, and whose body holds only members bound to a
    literal or to `auto()`, a docstring and methods named `__x__` or `_x_`. A subclass of an enum of the project, the
    functional form `Enum("K", "A B")` and an alias of `Literal[...]` are none, and a class that holds any other method
    is an enum with methods, which is none.
  - Rust: an `enum` with no generic parameters whose variants have no fields (a discriminant, attributes and derives may
    be there), while nothing in its crate gives it a rule: the crate is read whole, every file of `src/` but the items
    under `#[cfg(test)]`, the bodies of functions and the initializers of a `const` or a `static` too, and each path an
    `impl` block, a derive or a `type` alias is written with is resolved to the item it stands for in its module
    (through `use` and `use .. as`). An inherent `impl` that holds a function, an `impl` of a trait the crate defines
    that holds a function or whose trait has a method with a body, and a derive of any trait the crate defines take the
    enum out; an `impl` or a derive of a trait of the standard library or of another crate, and an `impl` that brings
    constants or types alone, leave it in.

    A path is read as the compiler follows it, in the module it is written in: `crate`, `self` and `super`, the modules
    below, the names the module defines, and the names it binds with `use` (`as` and groups too) or `type`, through at
    most 16 such links in a row. The names of a file are one scope for each module, and which block a name is written
    in is not told: a name bound in one (the body of a function, the initializer of a constant) is a name of the module
    around it, and stands there for everything it can be, what each block binds it to and what the module has of the
    name (a module below, an item, a `use`, or, with none of them, what a glob may bring). So an `impl` for a type that
    a function gives the name of an enum of the module takes the enum out too: give it another name. A path that starts
    with `crate`, `self` or `super` sees the names of the modules alone, and an associated type of an `impl` block or a
    trait binds none. The generic arguments of a path are dropped, and so are the references and pointers before the
    type of an `impl` block: an `impl` for `&Kind` is one for `Kind`, and an `impl` for a type that holds it
    (`Box<Kind>`) is one for that other type. A path that cannot be resolved (a name a glob may bring, one past the 16
    links, one that a module it goes down into does not have) is matched by the name it is lost at: its last one, or
    that of the path a `use` or a `type` binds it to (`Kind` for `K`, where `type K = Kind;` stands beside a glob). A
    name that starts a path, that the module neither defines nor binds and that no glob of the module may bring, is a
    crate's or the prelude's. Not followed: a name a macro defines, a path a macro builds, a `#[path]` attribute, a
    rename that only a glob or more than 16 links bring, and a glob in a block that brings an enum over an item of the
    module with the same name.

    What hides the rules of every enum fails every enum of the crate, with what and where: a `macro_rules!` whose body
    holds `impl`, a call of any macro with `impl` in its arguments, which cannot be read as code, an `include!`, and an
    `impl` for a type parameter (`impl<T: Bound> Rank for T`) of a trait the crate defines, when the block holds a
    function or the trait has a method with a body. An `impl` that a macro writes without the word standing in its body
    or in the call's arguments is not seen, and neither is a function that a macro writes inside an `impl`. Where a file
    of the crate cannot be read as text or parsed, a rule in it could not be seen, so no enum passes: every
    `protocol.inbound` import of it is judged by the table.

  The import names the vocabularies it takes, each defined in the file it lands in: in TypeScript, `import { KINDS,
  type Kind } from` and `export { KINDS } from` (the file being the first that makes the module there; where none is,
  or it cannot be parsed, the table judges the import); in Python, `from domain.song import Kind`; in Rust, a path the
  `inbound` module of the `protocol` crate writes into the `domain` crate of its own unit, through the module that
  defines the enum (`domain::song::Kind`, `domain::song::Kind::Major`). A name that the file defines more than once is a
  vocabulary only when each of its definitions is one, as an array `as const` and the type of its elements under one
  name are. A name a file only re-exports is not defined there, so it fails, as re-exports are followed by no rule of
  Rotproof, and so does an import that takes no name, whatever it brings in: `import * as`, a default import, `export *
  from` and an import for its side effect in TypeScript, `import domain.song` and `from domain.song import *` in Python,
  a glob or a module in Rust. In Python a name that is also a module of the one it is taken from (`m/n.py` or
  `m/n/__init__.py`, inside `domain`) is that module, so `from m import n` then takes no name. The finding says what
  each name is and how to write it instead: ``protocol/inbound/dto.py:3: imports domain.song.Song, in domain;
  protocol.inbound may import only vocabularies, by name, from the file of domain that defines them: `Song` is a record,
  class, function or type, no vocabulary: write the shape the port shows in protocol.inbound, and convert in
  application``; for an enum with methods, `move the methods into a function of domain that takes the kind`, with the
  file and the line of the `impl` block or the derive in Rust, the first one found (one that is surely the enum's before
  one that may be for another type of the name, in the body of a function or beside a glob, for which it says to give
  that type a name of its own too); for a TypeScript `enum`, write it as an array `as const`; for a name not defined
  there, import it from the file that defines it; for no name, import each vocabulary by name. A record is written again
  in `protocol.inbound` in the shape the port shows, since it changes for other reasons than the port does. Nothing
  checks a copy: a project that writes a vocabulary twice still passes. A refused import is approved as any other is, by
  its file and its import.

#### TypeScript `enum`

- **No layer holds a TypeScript `enum`** (TypeScript): every `enum` declared in a file of a layer or in the entry
  file, at the top or inside a namespace, `const` and `declare` ones too, fails: ``src/domain/song.ts:4: declares enum
  Mode, a TypeScript enum, which no layer holds: write it as an array `as const`, with a type of its elements``. A
  vocabulary is an array `as const`, which gives its values at run time and a type of them without the code an
  `enum` emits. The finding is approved as an import is, by its file and `enum <name>` (`enum Ns.Mode` inside a
  namespace).

#### Imports between units

- **Imports between units follow the units' rules** (every language): the units are the parts of the code that each
  hold the layers (see Units); a project that declares none is one unit, with no import between units. An import inside
  a unit is judged as above. What a unit may import of another is said under [What a unit may
  import](#what-a-unit-may-import); here is what the findings say of each:
  1. the code of another unit outside its layers fails (`imports billing, in the unit billing outside its layers`):
     import the module of a layer, such as `billing.protocol.inbound` (in TypeScript, a layer through the package of
     the unit, such as `@acme/billing/protocol/inbound`, or by its path from the importing file when the unit has no
     package; in Rust, depend on the crate of a layer, such as `billing_protocol`, since a dependency of Cargo is no
     import of a module). The example is a layer the unit holds: `protocol.inbound` when it has it, else the first it
     has of `protocol.outbound`, `domain`, `application`, `composition`, `infrastructure.inbound`,
     `infrastructure.outbound`, `presentation.models` and `ui.pages` (`billing.domain` for a unit that lacks
     `protocol`);
  2. a shared unit that imports one that is not (`the shared unit core imports only shared units, and billing is not
     shared`);
  3. a layer of a unit that is not shared that an app's `composition` may not read (`the composition of an app imports
     only the composition and protocol of a unit that is not shared: billing builds its own insides in its own
     composition`);
  4. a layer of a shared unit that a `composition` may not read (`the composition of a unit imports only the protocol
     and domain of a shared unit: core builds its own insides in its own composition`; of an app, `...imports only the
     composition, protocol and domain of a shared unit: ...`);
  5. a unit that is not shared, imported by any other code of a unit that is not shared (`shipping imports no unit that
     is not shared, and billing is not: an app's composition wires the two`; of an app, `...and cli is not: it has an
     entry, and no unit imports an app`).

  The shared units that import each other, one way round or more, fail once for each group of them that all reach each
  other, as one finding that names the units of the shortest way round from the first of the group by name, and the
  first import of each step, by file and line (`the shared units import each other in a cycle: core → steps → core
  (core/application/x.py:3 imports steps.domain.a; steps/domain/b.py:1 imports core.domain.c)`); it is no import of a
  file, so no approval covers it. In Python, a name that is a layer's alone (`domain`) that fails in another unit also
  says where the unit's own is: Python finds `domain` from where the program starts, and the unit's own layer is
  `billing.domain`.

  In Python a unit is imported as the name of its directory, so an import whose first part is that name is looked up
  in the directory that holds the unit (`packages/billing/src` for `packages/billing/src/billing`) and lands in a layer
  of the unit, or in the unit outside its layers: `import billing`, `from billing import models` and the like fail by
  the first rule (a module reached through an attribute, `billing.protocol` after `import billing.domain`, is not
  seen). A module whose first name is the name the unit's own `pyproject.toml` gives its package (`[project] name`,
  compared as PEP 503 compares names; or the import name `imports` under `[dependencies]` maps to it), where no unit is
  imported by that name and the root of the project holds no module of it (below), is looked up from the
  unit's directory with that name taken off, as the package installed, or a program started above a part (`uvicorn
  api.main:app` at the root of the repository), finds it: in the part `api`, whose package `rotproof create` names for
  its directory, `api.infrastructure.outbound.db` is the part's `infrastructure/outbound/db`, and lands in that layer.
  The unit is the one the declaration says the importing file is of, whichever check reads the file: the unit that
  declares it its entry, else the innermost whose `path` holds it, else the one unit whose manifest it is under (a
  test in the `tests/` of a unit's `root`). A file outside every unit's `path`, under a manifest several units share,
  is of none of them, whatever order the units are declared in, and an import from it by the name of that manifest's
  package is code of the package, of no unit: it lands in no layer, needs no package, and leaves every layer open to
  a file in `moving`. Only a file whose imports no check judges is of none (a test in `tests/` at the root, code in
  `moving`); a file a check judges is always of a unit, and one that came to be of none would fail as one whose
  import by that name lands in no layer.
  One that lands in no layer fails as `api/domain/a.py:1: imports api.nothing.x by api, the name of its own package,
  and lands in no layer, so its layer cannot be judged: import a module of a layer, through the name of the package or
  by the layer's name from the root of the project`, which no approval covers: the dependencies check takes the package's own name for
  its own code, and the check of the inner layers' packages for no package, so nothing else would say it. Any other
  module is looked up from the root of the project, as Python does when the program starts there: a bare layer name
  lands in the layer of a unit at the root (`path = "."`). Where the root holds no module of its first name, and it is
  no name of the standard library, it is looked up where else a program may start: in each directory above the
  importing file, the nearest first, which takes in the unit's own `path` and `root`. The directory of another unit
  is not looked in: a program that starts there is no program of this unit, so a name only that directory holds
  (`celery` for a `shop/celery.py` that `billing` imports as the package of that name) is found nowhere, and is a
  package to the dependencies check. A bare layer name the unit declares absent, though another unit has it, is not the
  other's (see "Imports of what is declared absent"). So a bare layer name the root lacks lands in the unit's own
  layer, and `from src.billing.infrastructure.outbound
  import db` in `packages/billing/src/billing/domain/a.py`, with the unit's `root` at `packages/billing`, lands in
  `infrastructure.outbound` and fails, as a program started in `packages/billing` finds it there. A directory holds a
  module of a name when it holds a file `<name>.py`, or a directory `<name>` with a `.py` file in it or below (as the
  walk of the checks finds files: not one the project's `.gitignore` files leave out); a directory with no `.py` file
  at all (`docker/` with a `Dockerfile`) is no module, and Python imports the package installed under the name before
  it. A module found nowhere is read at its path from the root of the project, so that code a build generates is told
  the same before the build and after it, and is a package to the dependencies check unless `unchecked` or `moving`
  lists its path: a package a build generates and git ignores (`gen/` in `.gitignore`) is found nowhere, before the
  build and after it, and is code of the project where `unchecked` lists it. The dependencies check looks a module up
  the same way: a module it takes for code of the project is one the direction check judges where it lands. A module
  whose first name the root holds is the root's, whatever else holds it: in a project whose root has a `src/` of its
  own, `from src.billing.infrastructure.outbound import db` is read in that `src/` and lands in no layer there, so a
  unit's own layers reached through a directory above them are not judged then. The `__init__.py` directly in a unit's
  directory is read as a place that imports no layer: it may import none, and the code of another unit outside its
  layers fails there as everywhere. A relative import is a path, never looked up elsewhere and never a package, and one
  that climbs above the top package to the root of the project (`from ..infrastructure.outbound import db` in
  `domain/x.py`) is the root's, as Python runs it when the root is a package imported from its parent, as is one in a
  file directly at the root, the root package's own (`from .infrastructure.outbound import db` in `__main__.py`); one
  that climbs out above the root is not read (see "What the layers import of code no check reads"). It lands where the
  path does; it is named by its full dotted name in a finding and in an approval.

#### Imports of what is declared absent

- **An import of a layer or level declared absent fails as one, however it is written**, though no file of it is there
  to be imported: in Python by a dotted name from the root, by a relative import or by the name of a unit; in
  TypeScript by a path, by `paths` or through the package of a unit; in Rust by a dependency by path on the crate of
  the layer, written in the manifest or in the workspace's. It is a forbidden import of the direction check, approved
  as any is. Where the table forbids the import whatever is declared, the finding is the table's. Where only `absent`
  forbids it, the finding says so after what the importer may import: `application/a.py:1: imports domain.x, in domain;
  application may import `protocol` (domain is declared absent in .config/rotproof.toml)`. Where the table does not
  tell it (a level the row of its own layer allows, a layer that another unit lacks), it ends `in protocol of unit kit,
  which .config/rotproof.toml declares absent`.
- **One import is one finding.** The dependencies check and the check of the inner layers' packages say nothing of a
  package for such an import, and a dependency the manifest lists by the name of the unit is used by it (in Rust a
  dependency on the crate of the layer is not said to be unused).
- **A name the manifest of the file lists stays the package's**: in Python a name that no directory of the project
  holds, and in TypeScript a specifier written as a package's, which `paths` take to where the place would be. A name
  that Python finds nowhere and the manifest does not list is looked for above the importing file too, as one of a
  layer that is there is found, so a bare `domain` in a unit that lacks it is that unit's.
- **Not judged**: a test, which the direction check does not read, and with it a `[dev-dependencies]` of Rust (what it
  imports is not there, which the test runner or cargo says); a path `unchecked` or `moving` lists; a module that a file
  outside the place makes (`domain.py` beside a `domain` that is declared absent); in TypeScript a bare name that only a
  `baseUrl` takes there, which is a package's where no file is; in Rust a `use` inside one crate of a level declared
  absent; and a template.

#### What the layers import of code no check reads

- **What the layers import of code no check reads, and the declaration does not list, fails.** An import by a layer or
  an entry file that lands outside every unit (a TypeScript `libs/` beside `src/`, a Rust crate outside `crates/`, a
  directory beside the parts) would otherwise be read with no trace: neither in the declaration nor in the list of what
  the inner layers read of code that is not judged (see "The inner layers do no I/O"), so a helper moved out of the
  layers to escape a rule would be seen by no one. It fails until `moving` (code of the project on its way into the
  layers) or `unchecked` (code that stays out of them: generated by a build, or taken from outside) lists the path, and
  from then on it passes, as an import of a listed path. One finding is said for each directory the imports land in, the
  narrowest (the directory of the file, the crate's own directory in Rust, or the file itself at the root), with the
  first three imports, how many more there are, and the line that lists it:

  ```text
  the layers import no code that Rotproof does not read and the declaration does not list:
    libs: src/domain/a.ts:1 imports ../../libs/helper; no check reads the code there, so what it does is judged nowhere: move what the layers need into a layer, or add "libs" to moving in .config/rotproof.toml for code of the project on its way into the layers; code that stays out of them goes in unchecked, which the person decides unless git ignores it (code a build generates)
  ```

  It has no approval and no baseline: the way out is the line of the declaration, which says where the code is kept and
  which a person sees in its diff. The guide tells an agent that `moving` is its to write, and `unchecked`, which no
  check reads ever again, the person's to decide, but for a path git ignores; the finding says so, as does the one for
  code outside the layers. What counts as code is the stack's: in TypeScript a path with an extension of source, a
  module whose file is source (`./vite.config` is `vite.config.ts`), or a module written without an extension where no
  file is yet (code a build generates, judged by the path the import names, so the answer is the same before the build
  and after it), and never an asset (`.css`, `.svg?react`, `.json`); in Rust every path dependency, which is a crate. A
  file nothing imports (`vite.config.ts`, `scripts/*.ts`) is no finding. In Python, which looks a module up by its name
  and not by a path, a module outside every unit is read as a package, as before (see "Parts"), and a relative import
  that climbs out above the root (`from ...elsewhere import thing` in `domain/x.py`) is not read at all: what it reaches
  is outside the project, where the program is imported from, which Rotproof does not read. In a project of parts the
  path is looked up in `unchecked` and `moving` of the whole repository, whichever part it is given to, and an import of
  code in a part of another stack (a TypeScript file in the directory of a Rust part) is code no check reads as well.

#### What the layers import of a file inside a layer that no check reads

- **What the layers import of a file inside a layer that no check reads fails.** The walk of a layer leaves out the
  files the project's own `.gitignore` files exclude, and every file under a name that starts with a dot below the
  layer's directory (`src/domain/.gen.ts`, `src/domain/.gen/x.ts`): no check reads them, so a file of the layer that
  imports one would be judged for what it says and never for what it brings in, and a file git tracks stays tracked when
  a `.gitignore` names it later, so a CI build passes while every check skips it. An import by a file of a layer or an
  entry file that lands on such a file fails, one finding for each file, with the first three imports of it (the
  importing file, its line and the import as written), how many more there are, why no check reads it, and the two ways
  out: let git track the file (take it out of `.gitignore`; for a name that starts with a dot, rename it and the
  directories above it below the layer), or move it out of the layers and list it in `unchecked`, which is the person's
  to decide unless git ignores the file. Listing a path inside a layer stays refused, in `unchecked` and in `moving` (a
  layer cannot be switched off: see the check that the tree matches the declaration), and there is no approval and no
  baseline for it:

  ```text
  the layers import no file of a layer that no check reads:
    src/domain/gen.ts: src/domain/a.ts:1 imports ./gen; no check reads it, though it sits in the layer domain (src/domain/), because git ignores it, so what it does is judged nowhere: let git track it by taking it out of .gitignore, or move it out of the layers and list it in unchecked in .config/rotproof.toml, which the person decides unless git ignores it (code a build generates)
  ```

  It is judged by the path the import writes, as the rule above is, so that a fresh checkout, where a file a build
  generates is not there yet, says what a machine that has built says: `.gitignore` is asked about the path whether the
  file is there or not. In TypeScript the file that is there decides (the first that can make the module: `./gen` is
  `gen.ts`, `gen.tsx`, ... or `gen/index.ts`), and where none is, the files the module may be, the one with an extension
  of source before the bare name, the first that is left out being the one named; a pattern of another file of the
  module (`*.js` beside a `gen.ts` that is tracked) leaves it read; an asset is no code, and a module written without an
  extension whose name itself starts with a dot, where no file is, is not told to be code. In Python the module and each
  package above it down to the layer is a `.py` file or the `__init__.py` of a directory (`from domain.io_helper import
  copy` asks about `domain/io_helper.py` and `domain/io_helper/__init__.py`, then `domain/__init__.py`): a file that is
  there decides for its module, and where none is, both are asked. In Rust the files read are the `src/` of each crate
  of a layer and the crates inside the layer's directory: a `mod x;` there (outside `#[cfg(test)]`, and through the
  modules with a body it sits in) is `x.rs` or `x/mod.rs` in the directory its file's module has (here too the file that
  is there decides, and both are asked where none is, as for code a build generates), and a dependency of a manifest on
  a crate by a path inside the layer's directory is that crate's directory and its `Cargo.toml`, the path being the one
  the manifest writes where the crate is not there. A file nothing imports is no finding, and neither is one that git
  ignores outside every layer, which is the rule above's. In a project of parts, each part is judged with its own
  layers, and every finding names its part.

### The manifests and the lock file

#### The dependencies of a Python project

- **The manifests list the dependencies the code imports, both ways** (Python): the manifest of a package says in the
  tree what its code depends on, and is compared with it as a layer is with the table, from the tree and the declaration
  alone. The manifest is the `pyproject.toml` at the root of each unit, and at the root of the project when it declares
  none; the code is what the direction check reads (the layers, the entry file, a unit's `__init__.py`), which counts
  for the manifest of its unit, and the tests, the code files in `tests/` of a unit's directory or its root, which are
  no layer and count for the manifest they are under, whichever unit's directory names them. A path in `unchecked` is not read,
  and one in `moving` is read for rule 3 alone. A unit with no `pyproject.toml` at its root is not compared with one (the next rule fails it), and a `pyproject.toml` that cannot be read as
  UTF-8 or TOML fails. What is listed is read as the tools that write the file say: `[project] dependencies` (each a PEP
  508 string, whose distribution is cut out of its extras, version and marker) and the keys of
  `[tool.poetry.dependencies]` but `python`, which is the interpreter, are the runtime dependencies, each list of
  `[project.optional-dependencies]` is optional, and each group of `[dependency-groups]`, `[tool.uv] dev-dependencies`,
  each group of `[tool.pdm.dev-dependencies]`, and Poetry's `[tool.poetry.dev-dependencies]` and
  `[tool.poetry.group.<name>.dependencies]` are for development. An entry of a group that is a table (`{ include-group =
  ... }`) names no distribution, and a requirement that names none (a path, a URL) is left out. The name of a package is
  `[project] name`, or else `[tool.poetry] name`. Names compare as PEP 503 says (case and runs of `-`, `_` and `.` count
  for nothing). Then, in each manifest:
  1. **an import of a package the manifest does not list fails**, once for the package, at its first import, with how
     many more there are; the extras a dependency brings are no dependency of the package, so importing what one brings
     fails as well. The message says to add it to `dependencies` in `[project]`, and to a group of `[dependency-groups]`
     when every import of it is in a test, since a runtime dependency that only tests import fails (3). A package is
     the distribution an import is of: the entry of `imports` under `[dependencies]` of the
     declaration that covers it, or else the one named like its first part, and the message says to map it when it may
     be another. An import of a unit of another manifest needs that unit's package, by the `name` its `pyproject.toml`
     gives, or by the name of the unit when it has none; an import of a module of the unit itself, of a unit of the
     same manifest (units that share a `root` are one package, whatever order they are declared in), of that package
     by its name from a file of none of its units, of the standard library, or of the project outside every layer
     needs nothing. The standard library is the union of Python 3.10 to 3.14; a module
     of the project outside the layers is one the direction check finds in the project, as it looks a module up (a
     directory with no `.py` file is none);
  2. **the code of a layer uses runtime and optional dependencies only**: an import of one a group of
     `[dependency-groups]` alone lists fails, and says to move it, or to import it in a test; a test uses all of them;
  3. **a runtime dependency that no code imports fails**, and one that only tests import fails too, and says to move it
     to a development group. An optional or development dependency is never judged unused: `ruff` and `mypy` are
     imported by nothing. A dependency the code uses without importing it (a driver a library loads by name) is listed
     in `without_import`, which counts as an import; the package of the manifest itself is no dependency of it. The
     imports of the code in `moving` count as uses of a runtime dependency (of a unit's package too), by code that is no
     test, so a dependency only moving code imports is neither unused nor imported by tests only: a project that adopts
     Rotproof keeps its manifest while the code moves. They are counted for the manifest the file is under (the one at
     the innermost `root` of a unit that holds it, the project's when it declares no unit; a file under no unit's `root`
     counts for none) and judged by no other rule: an import of a package the
     manifest lacks (1) or lists for development only (2) is no finding of code that is moving. `unchecked` is not
     read, so a dependency only code there imports is listed in `without_import`.

  When the project has a `.venv` (at the root of the manifest, or of the project), the message of a missing dependency
  names the distribution the environment provides the module as, from the metadata of each `*.dist-info` (the top-level
  names its `RECORD` installs), and the lines to add. This only words the message: the environment is ignored by git and
  differs from one machine to another, so the verdict never reads it.

#### The lock file and the environment of a Python project

- **A Python project is locked, and keeps one virtual environment** (Python): whether a machine runs Python in a virtual
  environment is not in the tree (`.venv` is ignored, and CI starts from nothing), so the rule asks for what the tree
  shows. A package that happens to be installed globally lets an import pass that no manifest lists, and nobody sees it
  until a clean machine runs the code; the lock file makes every machine install the same packages.
  1. **Each unit has a `pyproject.toml` at its root** (the root of the project when it declares no unit), which lists its
     dependencies: `requirements*.txt` files are no declaration, and a project that has only those fails as one that
     has nothing;
  2. **a lock file is committed at that root or in a directory above it**: `uv.lock`, `poetry.lock`, `pdm.lock`,
     `pylock.toml` or `pylock.<name>.toml` (PEP 751), any of them, compared exactly by name. The one in a directory
     above is a workspace's, which is one for all its members (a uv workspace has one at its root). It is in the tree
     the walk reads, so a lock file the project's `.gitignore` excludes is not committed, and fails as a missing
     one. A project that declares units is judged by the root of each of them. A project that uses only the standard
     library has a lock file too: Rotproof is a development dependency of every project, pinned in the `dev` group;
  3. **a virtual environment is `.venv` beside a lock file, and ignored**. A directory that holds a `pyvenv.cfg` is a
     virtual environment, whatever it is called, so a renamed one is found and a directory called `env` or a file
     `.env` is not. The directories looked at are the direct children of each directory the walk reads (the root
     included), the ignored and hidden children too, and never what is below a child the walk leaves out, so
     `node_modules/` and a `.tox/py312` of tox, which are ignored, are not entered, and an environment at any depth of
     the project's own directories is found. One named otherwise than `.venv` fails (`venv/ is a virtual
     environment ...: delete venv/ and use .venv`), the name uv, PDM and Poetry (set to keep it in the project) give by
     default, so that a tool run as it is makes no second one. A `.venv` fails when no lock file is in its own directory
     (not only above it): with one lock file at the root of a workspace, the one `.venv` is the root's, and a
     `packages/api/.venv` is a second environment. A `.venv` that the `.gitignore` files of the project do not exclude
     fails, as it can be committed; one whose own `.gitignore` holds `*`, as uv writes it, is excluded as git reads it.
     A path in `unchecked` or `moving` is not looked at.

  The search for environments is the one place a check reads what the project's `.gitignore` hides, and the one place
  its answer comes from the machine and not from the commit: CI, which has no environment of its own before it installs
  one, finds the `.venv` of the lock beside it and passes, and a machine with a `venv/` fails where the harm is done (a
  package installed in only one of two environments hides a dependency nobody listed). It is the one exception to
  "the same files, the same answer", made on purpose; the other `.gitignore` files that differ between machines (a
  global excludes file, `.git/info/exclude`) are still never read. The findings are listed in the byte order of their
  paths, and only for a project of the `python` stack.

#### The dependencies of a TypeScript project

- **The manifests list the dependencies the code imports, both ways** (TypeScript): the manifest is the `package.json`
  at the root of each unit, and at the root of the project when it declares none; the code is the source files the
  direction check reads (the layers and the entry files in `src/`) and the tests (see "Tests": the files named
  `*.test.*` or `*.spec.*`, or in `__tests__/`, wherever they sit in the `path` of the unit, in no layer too, outside
  `unchecked` and `moving`), with the imports it collects (`import`, `export ...
  from`, `import(...)` and `require(...)` with a literal string). A unit with no `package.json` at its root is not compared
  with one, and one that cannot be read as UTF-8 or JSON fails. The runtime dependencies are `dependencies`; the
  optional ones `peerDependencies` and `optionalDependencies`; the development ones `devDependencies`. Names are npm's,
  compared as written. An import is placed as the direction check places it: a relative path, one from the root, an
  alias of `paths` and a module under a `baseUrl` are files of the project and need nothing; a specifier that starts
  with the `name` of another unit's `package.json` (`@shop/kernel/domain`, wherever it lands, or if its subpath is not
  exported) needs that package, which the importing unit's manifest lists by that name (`"@shop/kernel":
  "workspace:*"`), and the message names the unit it lands in (the package, for one that units share when the import
  lands in none of them); a subpath import (`#name`) is what the `imports` of the nearest `package.json` map it to, a
  file of the project or a package's specifier read as written there, and needs nothing where they map it to neither
  (the direction check fails it); `node:` names, a path, a scheme (`npm:`, `virtual:`) and a specifier written `@/...`
  or `~/...` (which the direction check fails when no `paths` maps it) need nothing; any other specifier needs the
  package it names, without its subpath (`lodash/fp` is `lodash`, `@shop/kernel/utils` is `@shop/kernel`). A name Node
  reads as a builtin without `node:` (`fs`, `path/posix`, `buffer`; the names `module.builtinModules` gives in Node 22
  and 24) is Node's, unless the manifest lists a package of that name, which then is used. Then, in each manifest:
  1. **an import of a package the manifest does not list fails**, once for the package with how many more imports there
     are of it; any kind of dependency lists it. The message says to add it to `dependencies`, and to `devDependencies`
     when every import of it is in a test, as in Python. A unit below the root of the project may also use the
     `devDependencies` of the project's own `package.json`, which npm hoists to every package of the workspace;
  2. **the code of a layer uses runtime and optional dependencies only**, as in Python: an import of a package that
     only `devDependencies` lists (the unit's own, or the root's hoisted) by a file that is not a test fails, once for
     the package with how many more imports there are, and says to move it to `dependencies` (to list it there, for the
     root's), or to import it in a test alone (`imports vitest, which package.json:8 lists for development only: the
     code of a layer uses runtime dependencies only, so move vitest to dependencies, or import it in a test alone (a
     file named *.test.* or *.spec.*, or in __tests__/)`). A test uses all of them. The types of `@types/*`
     may be named anywhere, since they are erased when the code is built;
  3. **a package in `dependencies` that no source file imports fails**, unless `without_import` lists it, and one that
     only tests import fails too, and says to move it to `devDependencies`. The development, peer and optional
     dependencies are never judged unused, nor is `@types/*`, which declares types and is imported by nothing. As in
     Python, the imports of the code in `moving` count as uses of a package in `dependencies`, by code that is no test,
     for the manifest the file is under, and are judged by no other rule; `unchecked` is not read.

  `imports` of the declaration is not used: an import and a dependency are one name. Not read: a file outside `src/`
  (`vite.config.ts`), so a package only that file imports is listed in `devDependencies`, or in `without_import`.

#### The dependencies of a Rust project

- **The manifests list the dependencies the code imports, both ways** (Rust): Cargo stops a crate that names a crate its
  `Cargo.toml` does not list, so the other half is judged: a dependency in `[dependencies]` (`[target.<cfg>.dependencies]`
  too, from a registry, git or a path alike) that no code of the crate names fails. The crates are those the direction
  check reads, the crate of each layer and the package of the entry files of each unit, and the code is the `.rs` files in
  the crate's `src/`, `tests/`, `benches/` and `examples/`, where Cargo lets a crate use `[dependencies]` (not
  `build.rs`). A dependency is named by a path that starts with it (`serde::Serialize`, in a `use`, an expression, an
  attribute or the tokens of a macro, `serde_json::json!` too), by a name bound to it with `as`, by `extern crate`, and by
  a `use` of the crate alone, in code with the comments and the literals taken out (`::serde` counts as `serde`); `-`
  and `_` are one name, and a dependency renamed with `package = ...` is named by the key it is listed under.
  `[dev-dependencies]` and `[build-dependencies]` (the latter are used by a script that is not read) are never judged,
  and neither are the entries of `[workspace.dependencies]`, which are no crate's dependency until one takes them with
  `workspace = true`. A dependency the code uses without naming it (a `-sys` crate that is only linked) is listed in
  `without_import`, as the manifest lists it (`openssl-sys` or `openssl_sys`); `imports` of the declaration is not used.
  This reads the `use` of the crates of every layer, which the direction check does only for a crate that depends on a
  crate of a shared unit. A manifest that cannot be read is the direction check's finding. Not read: a `[lib] path` or
  `[[bin]] path` that puts a crate's code outside those directories, a file taken in with `include!` or `#[path]`, a
  name a macro builds from pieces, and the name a dependency gives its library in its own `Cargo.toml`, which is not in
  the project: a crate whose code is named otherwise than its package with `-` as `_` (`md-5`, written `md5::`) fails as
  unused, and passes, still judged, when it is listed under the name the code writes (`md5 = { package = "md-5", version
  = "0.10" }`).

### The environment, the I/O and what a project keeps

#### The environment variables

- **Only `infrastructure` reads or writes the environment variables:** the environment is input from outside, as
  unchecked as a request, so `infrastructure` reads it into a settings type it validates, and `composition` passes
  that on. The code of every other layer, the entry file and the package file of a unit (a Python unit's
  `__init__.py` directly in its `path`) fails on `os.environ`, `os.environb`, `os.getenv`,
  `os.getenvb`, `os.putenv` and `os.unsetenv` in Python, and on the two functions that expand a variable or the home
  directory, `os.path.expandvars` and `os.path.expanduser` (also as `posixpath`, `ntpath` and `genericpath` name
  them), and on `pathlib.Path.home` (also `PosixPath.home` and `WindowsPath.home`); `process.env` and
  `import.meta.env` in TypeScript; and `std::env::var`, `var_os`, `vars`, `vars_os`, `set_var`, `remove_var`,
  `home_dir` and `temp_dir` in Rust. Each is found through an alias the file binds too (`import os as o`,
  `from os import getenv as g`, `import os.path as p` then `p.expanduser`, `from pathlib import Path` then
  `Path.home()`, `import { env } from "node:process"`, `const { env } = process`, `use std::env;` then `env::var`,
  `use std::env as e;` then `e::var`, `use std as s;` then `s::env::var`, `::std::env::var`, and through the
  modules of its own file, as "The levels of a Rust crate" says, `self::env::var`), and in Python and TypeScript at the
  import (`from os import getenv`, `import { env } from "node:process"`) and at each line that then uses the name. A
  star import of a module whose names count fails too, as the names it brings in cannot be read, so name them: in Python
  `from os import *`, `from os.path import *` (also `posixpath`, `ntpath`, `genericpath`) and `from pathlib import *`,
  in Rust a glob of `std::env` or of `std` (`use std::env::*;`, `use std::*;`, then `use std::env::var;`). In Rust a
  file is read as one scope, so a name bound twice stands for both. Python's names are read as Python's scopes read them
  (module, function and lambda, class body, comprehension; a name is the one of the scope it is bound in at all, by
  assignment, parameter, `def`, `class`, `import`, `for`, `with`, `except ... as`, `match`, `:=`, `del`, `global` and
  `nonlocal`): a parameter or a variable that is called `os` is not the module, and `os.getenv` through it passes,
  unless the same scope binds the name by an `import` too, as an `import os` in one function does not bind `os` in
  another; an import under `if TYPE_CHECKING:` is an import as any. TypeScript's names are read as the language's scopes read them (a parameter, a
  `var` hoisted to its function, a `let` or `const` of its block, a `catch` binding, a function or class name, an
  import, and a name the file `declare`s): a `process` that a function, a block or the module binds is not the global,
  and `process.env` through it passes, while the `process.env` outside that scope is read. What the global object holds
  is the global, so `window.process.env`, `globalThis.process.env`, `self.process.env` and `global.process.env` read as
  `process.env`, also through parentheses, a cast (`(globalThis as any).process.env`), `!`, optional chaining and a
  literal in brackets (`process["env"]`, `window["process"].env`). `process` imported from `process` or `node:process`,
  by default or as a namespace, is the global, and so is `env` imported from them, which is also read at the import; a
  `#name` that the `imports` of `package.json` map to `process` is `process` (see "TypeScript imports").
  What `require` and `import()` with a literal string bind is read as an import binds it, wherever the declaration is: a
  `const`, `let` or `var` whose initializer is exactly the call, optionally awaited (in parentheses or not), cast (`as`,
  `satisfies`, `!` or `<T>`) and followed by `.default`, binds the namespace (`const process = require("process")`, `const p =
  await import("node:process")`, then `p.env`), and a destructuring binds the names it takes, each read at its key as a
  named import is (`const { env } = require("process")`), only when `require` is the global one; a `require` or
  `import()` of what is no literal is not seen. `const { env } = process`, `const { env: e } = globalThis.process` and
  `const { env: { A } } = process` take it apart; `import.meta.env` is read whole (`const all = import.meta.env`), by a
  member (`import.meta.env.VITE_URL`) and by a destructuring that takes a name Vite does not set itself or a rest
  element. A type position of TypeScript (`type T = typeof process.env`) is not a read, and neither is `import type`; in
  Python a name in an annotation counts as any other (`x: os.environ` fails). Not judged: the command line (`sys.argv`,
  `std::env::args`), `env!`, `option_env!` and a crate's `build.rs` (read when Rust compiles), the values of
  `import.meta.env` Vite sets itself (`DEV`, `PROD`, `MODE`, `BASE_URL`, `SSR`), what is built at run time (`getattr(os,
  "environ")`, `process[key]`, `globalThis["pro" + "cess"]`, `eval`), in Python and TypeScript a name bound through an
  assignment (`o = os`, then `o.environ`; `const p = process`, then `p.env`; `const { process } = globalThis`, then
  `process.env`) and, in TypeScript, a `require` or `import()` that is no declarator's whole initializer
  (`wrap(require("process"))`, `require("process").env.A`, `(await import("process")).env.A`) and a name assigned after
  it is bound (`let p = require("path"); p = process`, which stays the module), what a rest element or an array pattern
  takes from a `require` or `import()` (`const { A, ...rest } = require("process")`, then `rest.env`), a destructuring
  that is an assignment (`({ env } = process)`) or a parameter's default (`function f({ env } = process)`), and `export
  { env } from "node:process"` or `export * from` it; a method of an object (`Path("~").expanduser()`, which needs the
  type of what it is called on), a name a star import of another module brings in and a name in a string annotation, in
  Rust a name bound in one file and used through another (`pub use std::env;` in one file, `reexport::env::var` in the
  next), a name a glob brings into a module and a path takes from it (`use super::*;`, then `self::env::var`) and a path
  a macro builds from pieces, and the code outside the layers (`tests/` in Python) and the tests (in TypeScript, the
  files named `*.test.*` or `*.spec.*`, or in `__tests__/`; in Rust, the items under `#[cfg(test)]`, the file of a
  `#[cfg(test)] mod x;` and what is outside a crate's `src/`, as the check of the I/O reads them: see "Tests").

#### The I/O of the inner layers

- **The inner layers do no I/O** (see "The inner layers do no I/O"): the code of `domain`, `protocol`, `application` and
  `presentation`, and of their levels, imports nothing of the table Rotproof keeps of what does I/O wholly (in Python
  `shutil`, `subprocess`, `socket`, `urllib.request`, `tempfile` and the like; in TypeScript Node's `fs`, `net`,
  `child_process`, `http` and the like, with or without `node:`, and any other scheme; in Rust `std::fs`,
  `std::process::Command`, `std::net::TcpStream`, the terminal items of `std::io` and the print macros). The table is
  Rotproof's, and a project cannot change it. `infrastructure`, `composition`, `ui`, the entry file and the tests are
  not judged. It is a forbidden import as the layer table's are: it is approved by its file and the entry of the table
  (`rotproof approve domain/report.py shutil --reason "..."`), the approval is printed on every run with the names the
  file now uses under the entry, and one that matches nothing fails. Each finding says first what to do (move the I/O
  into `infrastructure.outbound`, behind a port in `protocol.outbound` the use case is given; a screen's model gets what
  it needs from its page or through a use case), and approving it, renaming it or moving the code to a path in
  `unchecked` or `moving` is no fix. In Python the rule also judges what a module does in part by the name used (the
  allowlists of `os`, `os.path`, `sys`, `time` and `logging`, the clock, randomness, the terminal, the command-line
  arguments, `pathlib.Path`, the net of method names, and what cannot be read), by entries of its own: a name
  (`os.getcwd`), a group (`clock`, `random`, `terminal`, `argv`) or a method (`read_text`); it prints on every run the
  methods of the project that the net leaves out. In TypeScript it judges the globals by the name used (an allowlist of
  the pure ones, `process`, the clock, randomness, `console`, the arguments and what cannot be read), by entries of its
  own: a global (`fetch`, `localStorage`, `process.cwd`) or a group (`clock`, `random`, `terminal`, `argv`). In Python
  and TypeScript the same four layers import **only the packages they are allowed** (`allowed` under `[dependencies]`,
  and the layout's `react` for `presentation.models` in TypeScript): a package no list allows for the layer or level is
  a finding of its own under the same heading, approved by its file and the package, and a list that keeps a name no
  manifest lists or no file of its place imports fails (see "Packages: what is allowed in an inner layer"). In Rust the
  `[dependencies]` of the crate of the layer is that list, and `allowed` fails. What these layers import of a path in
  `unchecked` or `moving`, which no check judges, is listed on every run, apart from the findings, and fails nothing.

#### The approvals and the baseline

- **Every approval matches a forbidden import or a copy** (see "Approving a forbidden import"): a forbidden import with
  an entry
  in `.config/rotproof-approved.toml` for its file and import passes, and is printed on every run; an entry that
  matches none fails, and so does a file that is not TOML, an entry with a field missing, empty or unknown, an
  `approved.at` that is not a datetime with a time zone, and two entries for one import. A copy of a function kept
  apart is held to the same: its entry fails when no function, or none of a unit it names, is that copy (see "Keeping a
  copy of a function"). A file named otherwise
  (`Rotproof-Approved.toml`) approves nothing, and fails. With `approved_max` in the declaration, **the approvals stay
  within it**: more entries than it lets fails, as one finding that names both files.
- **Two functions that change together are the same**: the functions of each `[[together]]` of
  `.config/rotproof-approved.toml` are there, one in each of two parts or more, and their bodies are the same to the
  last name and string (see "Keeping a copy of a function").
- **A baseline, where a project froze one, keeps what it froze and nothing more** (see "Freezing the violations there
  are"): what the approvals leave of the forbidden imports, the uses of I/O of the inner layers and the raw types, and
  the copies of a function, is judged by
  `.config/rotproof-baseline.toml`, and a violation with an entry there for its file and import passes, with one line
  printed on every run (how many entries remain); one without fails. An entry that matches none fails, so does a file
  that cannot be read (a `count` missing, an unknown field, an entry with a field empty, two entries for one import,
  a file named otherwise), and more entries than its `count` fails, as one finding that names the file.

### The version, the pin and the pages Rotproof writes

#### The version the files are up to

- **The project's files are up to this version of Rotproof** (see "Upgrading Rotproof"): `files` in the declaration
  (0.1.0 when it is missing) is a version as SemVer writes it, with no `v` before it, no build metadata (`+...`) and no
  number with a leading zero (`02.0.0`), a pre-release such as `2.0.0-rc.1` included, neither older nor newer than the
  running Rotproof, and every name in
  `declined` is an update or `guide-pointer`. `files` older says to run `rotproof init`; `files` newer says that an
  older Rotproof than the project's files is running, and to run the one the project pins (`uv run rotproof`, `npx
  rotproof`, the one its CI installs), as an older one on the `PATH` may be what ran. The versions are compared as
  versions, so `2.0.0-rc.10` is newer than `2.0.0-rc.9`.

#### The pin of Rotproof

- **The project pins the Rotproof that runs** (see "Upgrading Rotproof"): `rotproof check` runs by the rules of the
  Rotproof that runs, so it looks at its own installation, which a binary installed by hand or an older one left on the
  `PATH` would otherwise leave unseen. A pin is written in one of three forms, the ones Rotproof writes or tells the
  project to write, and each must be one exact version, the version that runs:
  - **a dependency named `rotproof`** in the manifest of a Python or a TypeScript project, at the root of the project
    and at the root of each unit: the `pyproject.toml` (in any table of dependencies: `[project]` and its extras,
    `[dependency-groups]`, the tables of uv, PDM and Poetry) and the `package.json` (`dependencies`,
    `devDependencies`, `peerDependencies`, `optionalDependencies`). In `pyproject.toml` a PEP 508 string is exact with
    `==` or `===` (extras, parentheses and a marker may stand around it: `rotproof[extra]==2.0.0rc3 ; ...`); in a table
    of Poetry's, as poetry-core reads a constraint, a bare version (`"2.0.0rc3"`), `"=2.0.0rc3"` and `"==2.0.0rc3"`,
    the `version` of an inline table too; in `package.json` `"2.0.0-rc.3"` and `"=2.0.0-rc.3"`, with a `v` before the
    version and build metadata (`+...`) that npm's `semver` leaves out of a comparison. A number with a leading zero
    (`"=02.0.0"`), which npm reads past, is no version here;
  - **`ROTPROOF_VERSION`** in `.github/workflows/ci.yml`, in every project that has the file, whatever its stack (the
    workflow is the project's, and a project of any stack may install Rotproof from the GitHub Release; `rotproof
    create` writes the key for `rust` and `none`, and for parts that choose the Release): the line that starts with the
    key, past its indentation, whose value is the version as SemVer writes it (no `v` before it, and no build metadata),
    quoted or not, followed by a comment or not. The file is read by its lines, as text, and no YAML: a workflow the
    project wrote again without that key is not followed, and a project with no such line pins nothing there.

  A range (`>=2`, `~=2.0`, `^2.0.0`, `~2.0.0`, `*`, `==2.*`, `x`), a tag (`latest`), a URL, a path, a source (`git`) and
  a list of requirements are no one exact version, and fail, with the exact way to write the version that runs. A
  version is compared as a version: a Python pin as PEP 440 writes it, in every spelling that normalizes to one
  (`2.0.0rc3`, `2.0.0-rc.3`, `2.0.0.RC3`, `2.0` for `2.0.0`), the others as SemVer, ordered as SemVer orders them (a
  pre-release before its release, `rc.10` after `rc.9`); a PEP 440 version no Rotproof is (an epoch, a post-release, a
  development or local version, a fourth number) is exact and differs from every version that runs. The finding names
  the file, the line, the version pinned and the one that runs, and the way out by the direction: when the Rotproof
  that runs is newer, raise the pin in a commit of its own, install it, and run `rotproof init`; when it is older, run
  the Rotproof the project pins (`uv run rotproof`, `npx rotproof`, the one its CI installs), as an older one on the
  `PATH` may be what ran:

  ```text
  pyproject.toml:12: pins rotproof 2.0.0rc2, and this Rotproof is 2.0.0-rc.3, which is newer than the pin: raise the pin to `rotproof==2.0.0rc3` ... then `rotproof check`
  package.json:7: pins rotproof as `"rotproof": "^2.0.0"`, which is not one exact version: pin the version this Rotproof is (2.0.0-rc.3) as ...
  ```

  A lock file is not read (`uv.lock`, `poetry.lock`, `package-lock.json`): the tools refuse a lock that disagrees with
  the manifest themselves. A project with no pin passes, a binary installed by hand being a way to run Rotproof; the
  finding for a `files` newer than the running version catches an older binary there too. A manifest that cannot be read
  as TOML or JSON, or a file that is not UTF-8, fails as one whose pin cannot be compared. The pin is no import: it is
  neither approved nor frozen by the baseline. Not read as a pin: `[tool.uv.sources]`, which can point a dependency to
  another place, a requirement that names no distribution (a bare URL or path), and a package that is Rotproof under
  another name (`"rp": "npm:rotproof@2.0.0-rc.3"`).

#### The pages Rotproof writes

- **`.rotproof/AGENTS.md` is up to date:** it equals what `rotproof create` writes for the stack with this version of
  Rotproof (see "Upgrading Rotproof"), so it fails after an upgrade until `rotproof init` has run, and when edited by
  hand. The finding names the command that applies: `rotproof create` when `files` names the running version (the
  guide changed under it, as in a development build, or by hand), `rotproof init` otherwise.
- **`.rotproof/layers.md` is up to date,** in a project that has layers: it equals what `rotproof create` writes, and
  fails when missing or edited, with the command that applies as for the guide. **In a project with no layers it is not
  there:** it fails as ``left over, run `rotproof create`: .rotproof/layers.md`` (`rotproof init` when `files` is older)
  while the file is there, under the heading "Rotproof's page on the layers is there only in a project that has
  layers", and `rotproof create` removes it.
- **`.rotproof/running.md` is up to date:** it equals what `rotproof create` writes, and fails when missing or edited,
  with the command that applies as for the guide.

#### The pointer to the guide

- **The project answered whether its agent reads the guide:** the root's `AGENTS.md` or `CLAUDE.md` names
  `.rotproof/AGENTS.md`, or `declined` names `guide-pointer` (see "Upgrading Rotproof", at the guide). It reads only
  whether the path is in those files, never what else they say.

### The code itself

#### Markers in comments

- **No comment holds `TODO`, `FIXME`, `XXX`, `HACK` or `NOTE`**: in upper case, as whole words, in any code file
  outside `unchecked` and `moving` (a path there that holds or sits in a layer skips nothing), `tests/` included; in TypeScript, the `//` and `/* */` comments of the source files in `src/`, the tests among them,
  JSX text not counted; in Rust, the `//` and `/* */` comments (doc comments too) of every `.rs` file in `crates/`,
  a crate's `tests/` and `build.rs` included, and in the root package's `src/`, where the entry file is, read by
  Rotproof's own scanner, which skips strings, raw strings and character literals as Rust's lexer does. The first four put off a finding: it is fixed now, written as one line in
  the task's issue, or let go, and the comment taken out. `NOTE` keeps knowledge where only someone reading that code
  finds it, and is printed under a heading of its own: what explains only the code beside it stays as a plain comment
  without the word, and what spans files, says how to run or operate something, or lies outside the repository moves
  to `docs/knowledge/`, tied to the code by `follows`. A line that holds both is named under the first heading alone,
  as taking the comment out settles both. Only comments count: `Status.TODO` and `"XXX-XXXX"` are not markers, and docstrings are
  strings. Comments in other files (a stylesheet, a `Cargo.toml`) are not read. The check has a floor: when no code file
  was read, it fails (`no code file was read: the <stack> layout finds none in the tree`) instead of passing with
  nothing read. A project that declares `todo_link`
  may keep a `TODO` that names the issue tracking its work: see "Work put off that an issue tracks".

#### Raw types in the protocol layer

- **The protocol layer and its levels write no raw type**: a type that holds any value says nothing of what crosses the
  boundary, and the ports and the plain data of `protocol.inbound` and `protocol.outbound` are that boundary. The code
  of `protocol` and of its levels, in every unit, fails on the following, and no other layer does, nor the entry file,
  a test (as the check of the I/O reads tests: see "Tests") or the code that is `unchecked` or `moving`:
  - **Python:** `typing.Any` (`typing_extensions.Any` too) and `object`, anywhere in a type position, nested too
    (`list[Any]`, `dict[str, Any]`); a generic container written with no type arguments (`dict`, `list`, `tuple`, `set`,
    `frozenset`, and the same of `typing` (`Dict`, `List`, `Tuple`, `Set`, `FrozenSet`, `Mapping`, `MutableMapping`,
    `Sequence`, `MutableSequence`, `Iterable`, `Iterator`, `Collection`) and of `collections.abc`); a parameter with no
    annotation (`*args` and `**kwargs` too; not the first of a method, `self` or `cls`, unless the method is a
    `@staticmethod`) and a function or method with no return annotation (not the `__init__` of a class), neither of them
    asked of a function defined in the body of another. A type position is what a module or a class says outside any
    function body: the annotation of a parameter, a return or an attribute, the value of a `type` statement or of `X:
    TypeAlias = ...`, the value of an assignment to a name with no annotation when it is written as a type (`Json =
    Any`, `Payload = dict[str, Any]`, `Maybe = Any | None`: a name, an attribute, one subscripted, or a union of them
    with `|`), which a type checker reads as an alias, and a bound or default of a type parameter; not what a function's
    body annotates, a call in an annotation or assigned (`SENTINEL = object()`), a literal assigned, a base class
    (`class C(object)`) or a string annotation, which is not resolved.
  - **TypeScript:** the keyword type `any` anywhere in a type (`any[]`, `Array<any>`, `Record<string, any>`), and a
    parameter with no annotation and no default in a function declaration (an overload and `declare function` too), a
    method, accessor or constructor of a class (an abstract one too), a method, call or construct signature of an
    interface or a type literal, and a function type or a constructor type (`new (x) => T`), a destructured parameter
    and `...rest` counting as any other; not in an arrow function, a function expression or the method of an object
    literal, which may be typed from where it is written. `unknown` is not raw, no return is asked of, and nothing is
    read inside a function body, a `static {}` block or a cast (`as`, `satisfies`, `<T>x`). A `.js` file has none.
  - **Rust:** `std::any::Any`, and `core::any::Any`, the same trait as the core library names it (all a `#![no_std]`
    crate has), each named by its path, through a `use`, a rename or a glob of its module (`std::any`, `core::any`),
    outside `#[cfg(test)]`, and named as it is written: a file that writes both is two findings.
  - **The project's own raw types** (`raw_types` in the declaration, see "The layers"): each name is raw wherever it is
    written, and is resolved as the code of the language resolves it. In Python the dotted name an import gives the
    name, in a type position (`from pydantic import JsonValue` then `JsonValue`, `p.JsonValue` after `import pydantic
    as p`, subscripted or not); in TypeScript the specifier of the import and the export, in a type reference of the
    same places (`JsonValue` after `import type { JsonValue } from 'type-fest'`, `J` after `{ JsonValue as J }`,
    `tf.JsonValue` after `import * as tf from 'type-fest'`, `Prisma.JsonValue` after `import { Prisma } from
    '@prisma/client'` as `@prisma/client.Prisma.JsonValue`, and `import('type-fest').JsonValue`), where a name that no
    import binds (a type of the file, a type parameter, a global such as `Record`) is never resolved and never raw, and
    where a `#name` that the `imports` of `package.json` map to a package is found by the package (`JsonValue` of `#json`
    as `type-fest.JsonValue`), but as it is written when the list names it so (`#json.JsonValue`): one finding for a
    name, so that a `#name` that was listed, and approved, stays as it was; in Rust the path of the item, found as
    `std::any::Any` is.

  A finding is one for each file and each thing it names, with every line it is on, as `path:line: what, on lines ...`
  and the text of the first line, under the heading `the protocol layer and its levels write no raw type`, which says
  the way out: give the value a type of the fields it has, approve what cannot be fixed now, or freeze it. It is a
  forbidden import as the I/O of the inner layers is (see "Approving a forbidden import"): its key is the name the
  finding prints, with no line (`typing.Any`, `object`, `dict without type arguments`, `parameter x of f has no
  annotation`, `f has no return annotation`, `any`, `parameter x of f has no type annotation`, `std::any::Any`,
  `core::any::Any`, or a name of `raw_types`), so `rotproof approve <file> typing.Any --reason "..."` approves every `Any` of that file, an
  approval that matches nothing fails, and `rotproof baseline` freezes it. Two functions of one name that both lack the
  same parameter are one key. A name bound through another module is not followed (`from .types import Json`, where
  `Json` is an alias of `Any` written elsewhere): the alias is judged where it is written, and only if that is in the
  protocol layer. Aliasing a raw type is no fix: it is the type that crosses.

#### The types a port takes

- **A port of `protocol.inbound` takes only types that check their fields when they are made** (Python): a
  `dataclass`, a `TypedDict` or a plain value checks nothing, so data written into one honestly passes whatever it
  holds, where a type that checks its fields runs its check whenever the value is made. A port is a class defined at the
  top of a module of `protocol.inbound` (under an `if` or a `try` too, not in a function or another class), in any unit,
  with `typing.Protocol` (`typing_extensions.Protocol` too) among its bases and a method in its body; a `Protocol` with
  no method is a type of data. A class of a kind is read at the same places; a base written with a subscript counts as
  what is subscripted (`Protocol[T]` is `Protocol`), and a decorator that is a call as what is called
  (`@dataclass(frozen=True)` is `dataclass`). Each parameter of each method of a port, but the first of one that is no
  `@staticmethod` and those of `__exit__` and `__aexit__` (what a `with` block hands them is the interpreter's, which no
  port chooses; no other method is left out so), is read to the types at its leaves: a union (`X | None`, `Optional`,
  `Union`) is each alternative and `None` none; `Annotated[X, ...]` is `X`; a subscript of a container (`list[X]`,
  `dict[K, V]`, `tuple[X, ...]`) is its arguments, and so is one of `Literal` or `Unpack`, which is no type of its own;
  any other subscript (`Page[X]`, `queue.Queue[X]`) is what is subscripted, a leaf as it would be without one, and its
  arguments too; a `Callable` (of `typing`, `typing_extensions` or `collections.abc`) is no data, and passes with
  whatever it holds. A leaf passes when it is a port; a class of `protocol.inbound` of a kind `validated_types` names,
  by a decorator or a base it lists, or by a base that is such a class of `protocol.inbound` again, followed across its
  files; a definition of the `domain` of a shared unit, which is not judged; or a name `validated_types` lists itself. A
  name a file imports is found as the direction check finds the module it is taken from. Every other leaf fails: a
  builtin (`str`, `int`), a class of the standard library (`Path`, `datetime`) or of a package, an `Enum` (a vocabulary
  of the unit's own `domain` too), a class of `protocol.inbound` of no such kind, a type variable, and an annotation
  that is no name, as a string (`"Req"`), which is not resolved. A parameter with no annotation is a raw type's finding,
  not this one, and what a method gives back is not judged. Not judged either: another layer or level, the entry file, a
  test, and the code that is `unchecked` or `moving`. A finding is one for each parameter, as `path:line: parameter x of
  Port.method takes <leaves>, which is of no kind validated_types names` and the text of its line, under the heading `a
  port of protocol.inbound takes only types that check their fields when they are made`. It is a forbidden import as a
  raw type is (see "Approving a forbidden import"): its key is the parameter (`parameter limit of Search.run`), with no
  line, so `rotproof approve` approves it with a reason (data a function checks rather than its type), an approval that
  matches nothing fails, and `rotproof baseline` freezes it. The guide says that which kind checks is the user's to say,
  and that a name of `validated_types` is never added, taken out or changed to pass the check. A kind of a package needs
  the package allowed for `protocol.inbound`, which `rotproof create` writes (see "The layers", `allowed`).
- **A container is a name of this list, never one by its shape**: `dict`, `list`, `tuple`, `set`, `frozenset` and
  `type`; of `typing` `Dict`, `List`, `Tuple`, `Set`, `FrozenSet`, `Type`, `Deque`, `DefaultDict`, `OrderedDict`,
  `Counter` and `ChainMap`; of `collections` `deque`, `defaultdict`, `OrderedDict`, `Counter` and `ChainMap`; of
  `typing` and `collections.abc` `Mapping`, `MutableMapping`, `Sequence`, `MutableSequence`, `Iterable`, `Iterator`,
  `Collection`, `Container`, `MappingView`, `MutableSet`, `Reversible`, `KeysView`, `ItemsView`, `ValuesView`,
  `Generator`, `AsyncIterable`, `AsyncIterator`, `AsyncGenerator`, `Awaitable` and `Coroutine`, with
  `typing.AbstractSet`, `collections.abc.Set` and `types.MappingProxyType`. A name of `typing_extensions` is the one of
  `typing`. A name that a star import brings is not resolved, so a container taken so is judged as any name that is not
  known is: import it by its name.

#### Copies of a function

- **No function is a copy of another**: when the rule a function holds changes in one place, its copy keeps the old one,
  and nothing says so. Between units a copy is also the way around the rule that no unit imports another: the code goes
  there with no import. What is compared is the body of each function, wherever it is written (a method, a function
  inside another or under an `if`, one given as an argument; a `lambda` of Python and a closure of Rust are no function
  here), in the code of every layer, `composition` with them, and in the entry files, never its name or its signature. A
  body is its tokens:
  names, literals (a string, a number), and marks (a keyword, an operator, a bracket), with the depth of the blocks in
  Python. A name inside a string that takes names (`f"{x}"`, a template literal, `"{x}"` in Rust) is a name. In Rust
  every string is read so, as which call reads it is not told: two bodies of which one holds such a name in a string
  where the other holds none, as a route (`"/items/{id}"`) may, are not found to be copies.
  - **What a formatter decides by the width of a line is left out,** as the same function stands deeper in one file than
    in another: line breaks, a comma before a closing bracket (but for the one that makes a tuple of one value, `(x,)`,
    which is another value than `(x)`), the parentheses round a whole value (`return (a and b)`), in TypeScript those
    round a union in a tuple and round a conditional type in a branch of another, how the text of a JSX element is
    broken over lines, with the `{" "}` that writes a space there, the braces round the one value of a `match` arm or a
    closure in Rust and the semicolon after a `return`, a `break` or a `continue` that stands alone in its braces, the
    `|` before the first type of a union in TypeScript and the semicolon after the last member of an object type or a
    mapped type, and whether a string is written in one piece or in several (in an f-string of Python `{{` is the one
    brace it writes, as in a piece that takes no name), as are the kind of quotes round a string of Python that is not
    in triple quotes and the break in one of Rust that a `\` carries on in the next line. So are comments and
    docstrings. What a formatter writes one way everywhere is not left out (quotes in TypeScript, the other semicolons,
    `(x) => y` for `x => y`, an `if` and its block on one line): in a project that runs one, every copy has it alike.
  - **A body of fewer than 30 tokens is not compared,** nor is a type, a constant, or what a module runs as it is
    loaded. The 30 leave out the depth of the blocks.
  - **Two functions of two units are a copy** when their bodies are the same but for literals; when they are the same
    but for names, each name of one standing for one name of the other throughout; and when the whole body of one stands
    in the body of the other, names and all, whatever its literals. Two that differ in names and in literals both are
    not: a save and a delete of another table have the form of each other and no rule in common.
  - **Two functions of one unit are a copy** only when their bodies are the same, names and literals included.
  - **Functions that are each a copy of a third are one copy with it,** whatever they are to each other. A longer
    function in which two copies stand whole is named with each, and does not make them one. A function that holds
    another's body only because it defines a copy of that function inside itself is not named: the one inside is.
  - **Two parts of one stack are compared as two units are,** and two languages never. A project that declares no unit
    is one unit.
  - **Not read:** a test (in Rust an item under `#[cfg(test)]` too, and a function under `#[test]`, or under another
    attribute whose last name is `test`, as `#[tokio::test]`, with what it holds), the code that is `unchecked` or
    `moving`, a file with a syntax error, which the direction check names (in Rust one that leaves a bracket, a string
    or a comment open, which this check names), a function that stands in 50 others or more, and in Rust one written in
    the arguments of a macro. A file that a link brings to a second place is one file, of the unit it is in and not of
    the one that has the link; one that only links bring into the code is of the unit of the first of them, by their
    paths.

  A finding is one for each copy, whatever number of functions hold it, under the heading `no function is a copy of
  another`: its key, `copy:` and the first 8 hex digits of the hash of its form (the language, and the body with each
  name as its place in the order they appear, and no literal), then how the bodies are alike, each function as
  `path:line name` (a body that stands in longer ones is named first, and those after `which stands whole in`), and what
  ends it. Two copies can have one form and be none of each other, as a save and a delete that each stand in two units:
  each is a finding of its own, and while both are there each goes by a key of its own, so that neither passes under
  what was kept of the other. The hash of that key holds, beside the form, the names or the literals of its functions,
  whichever more of them share, or both when all are of one unit. A copy answers to such a key for as long as two of its
  functions share what the key was made of, when the other copy is gone as well, and when a function comes to it or
  leaves it.

  ```text
  copy:ed67102f: one body but for strings or numbers in mail/domain/fee.py:3 total and orders/domain/cost.py:9 total:
  move it into a shared unit (core), and call it from mail and orders
  ```

  A copy of a function that holds others is said once, not again for each function inside it. Two functions that each
  hold the same third one and are no copies of each other take nothing along: a copy between functions inside those two
  is still said. A shared unit is said to have the function only where it is one to call: not where it stands in a
  longer one, or is defined inside another. The way out within a unit is to call the one that is kept, and between units
  a shared unit that holds it: a rule in its `domain`, I/O in its `infrastructure`, a use case in its `application`,
  which the app's `composition` passes in, with what differs as an argument. Between two parts, the finding says how to
  make them one part, or to say that the functions change together. `rotproof baseline` freezes the copies there are
  (see "Freezing the violations there are"), and `rotproof approve --apart` keeps one of two rules that are only written
  alike (see "Keeping a copy of a function"). The guide says that writing a copy in other words, or cutting it up, to
  pass the check ends nothing: this check reads how a function is written, and cannot tell a rule written twice in two
  ways.

  Beside the copies between two units, functions of those units that are nearly alike are named, as `no copy by the
  rule, but each 88% alike or more to another, or to a copy of it: ...: see whether it was copied too`: bodies of 60
  tokens or more that share 85 of 100 or more of their runs of 4 tokens, literals aside. A copy that such a function is
  like is named by one of its places. Two functions that are copies of each other, or that stand in two that are, are
  not named so again, also when the copy is one the project keeps. Such a line comes with a finding and is none by
  itself: it is for the person who joins the copies, as a function that was copied and then changed is found so and by
  no rule.

#### HTML written as a string

- **No code writes a string into the page as HTML** (TypeScript): React escapes what an element holds, and the DOM
  does when text is set as text; a string put in as HTML is parsed, and runs whatever it holds. Whether the string was
  cleaned first cannot be read from the code, so each form fails where it is written, in the code of every layer and in
  the entry file: the attributes `dangerouslySetInnerHTML`, `srcDoc` and `srcdoc`, on a JSX element and as a key of an
  object with a static name (the props of `createElement`, an object spread into an element, a shorthand `{
  dangerouslySetInnerHTML }`); an assignment to `innerHTML`, `outerHTML` or `srcdoc` (`=`, `+=`, `||=`, a member in a
  destructuring or at the head of a `for`); a call of `insertAdjacentHTML`, `setHTMLUnsafe`, `createContextualFragment`
  or `parseHTMLUnsafe` (`a.name(x)`, `a?.name(x)`); a call of `setAttribute` whose first argument is the literal string
  `"srcdoc"` (a template with no expression is one too), and of `execCommand` whose first argument is `"insertHTML"`, in
  any ASCII case, as an HTML document folds the name of an attribute and of a command to lower case
  (`a.setAttribute("srcDoc", x)`, `a.execCommand("insertHTML", false, x)`); and `document.write` and `document.writeln`,
  called or taken as a value. A property is told by its name alone, also written with a literal in brackets
  (`el["innerHTML"]`), as the type of what holds it is not read: an object of the project's own with a property called
  `innerHTML` fails as an element does. `document` is the global, by the scopes the environment check reads names with:
  a parameter called `document` is not, and `window.document.write` is. The document of an `iframe` fails whatever its
  `sandbox` says, as what a `sandbox` allows is not judged. Not judged: `setHTML`, which cleans the string as it parses
  it; `DOMParser`, whose document runs nothing until its nodes are put into the page, and which reads XML and SVG as
  often; a test; the code that is `unchecked` or `moving`; a name built at run time, a method taken as a value and
  called another way (`el.insertAdjacentHTML.call(el, x)`), an attribute or a command named by anything but a literal
  string (`setAttribute(name, x)`), jQuery's `.html(x)`, as `html` is a method of many other libraries and its name
  alone tells nothing, and what a package does inside. **A project that must write such a string keeps it in one file,**
  which it names in the declaration, from the root (`raw_html = "src/ui/atoms/RawHtml.tsx"`): one path and never a list,
  so that whether a string is safe is read in one file, where it is cleaned before it is written, and how it is cleaned
  is the reason its approval gives. That file fails too until it is approved as it is, by the command, the file and the
  reason of a forbidden import (see "Approving a forbidden import"): the finding names the lines and prints the command
  with the key, `raw-html:` and the hash of the file's text. Any change to the file is another key, so the file fails
  again and the entry of the old key matches nothing: what was taken out or added beside the write is read before it is
  approved again. Every other file fails as without `raw_html`. A `raw_html` that names a file the check does not read
  (no code of a layer, a test, a path written otherwise than from the root with `/`) fails, and so does one that names a
  file that writes no such string, and one in a project that is not TypeScript; with `stack = "none"`, which has no code
  to read, the declaration fails, as with `todo_link`. The baseline does not freeze the file, and `rotproof init` and
  `rotproof create` never write the key. The guide says that naming the file and approving it are a person's decisions.

#### Comments that switch the type checker off

- **No comment switches the type checker off**, in the comments the marker check reads: in Python, `# type: ignore`
  and `# mypy: ignore`, `# pyright: ignore`, `# pyrefly: ignore` or `# ty: ignore`, with or without codes, and any
  option of a checker's comment that starts with `ignore`, as the file-level `ignore-errors` of mypy and Pyrefly does,
  also after another comment (`# noqa # type: ignore`) and after another option of the checker's comment, which mypy
  splits at the commas (`# mypy: warn-unreachable, ignore-errors`); in TypeScript, `@ts-ignore` and `@ts-expect-error`
  where the compiler reads them, at the start of a `//` comment or of the last line of a `/* */` comment, and
  `@ts-nocheck` at the start of a `//` comment; as the compiler does, the start of the name counts (`@ts-ignored`
  silences it too). Data from outside becomes a validated type where it comes in, and a comment that hides the checker's
  error hides where that is missing. Lint suppressions (`eslint-disable`, `# noqa`) are not read. Any other comment of
  those four checkers is a warning, which fails nothing, unless every option in it only makes the checker stricter:
  `strict` and `report<Rule>=error` for Pyright, and an option that starts with `disallow-`, `warn-`, `strict-` or
  `enable-error-code` for mypy (which reads an `_` in the name as `-`), but for one of the first three set to a value
  mypy reads as false (`0`, `no`, `false` or `off`, in any case, quoted or not), which turns it off (`# pyright: basic`,
  `# mypy: allow-untyped-defs` and `# mypy: disallow-untyped-defs=False` warn). Rust has no such comment.

#### `unsafe` without a reason

- **Every `unsafe` says why it is sound**, in the Rust files the marker check reads, tests included. `unsafe` marks
  what the compiler cannot prove, and one with no reason beside it leaves no one able to tell whether it holds: the
  comment does not prove it either, and is read by the person who reviews or changes the code. What uses `unsafe`
  needs a comment that says why it is sound: an `unsafe` block, an `unsafe impl`, an `unsafe extern` block, an unsafe
  attribute (`#[unsafe(no_mangle)]`, `#[unsafe(export_name = ..)]`) and any other `unsafe` but those below. The comment
  is on the lines just above the line the `unsafe` is on, or above the attribute it is in, with nothing between them
  but comment lines and attribute lines, so a blank line or a line of code ends the search (a comment above the
  statement is not read when the `unsafe` is on a later line of it); a block may hold it first inside it instead,
  before its first token (`unsafe { // SAFETY: ..`). One of its lines starts with `SAFETY:`, in any case, after the
  comment's delimiters (`//`, `///`, `/*`, a `*` that starts a line of a block comment), and text follows it, on that
  line or a later one of the same run of comment lines: an empty `// SAFETY:` gives no reason and fails. One comment
  above a line covers every `unsafe` on it, and one above several attributes covers each of them. What declares
  `unsafe`, an `unsafe fn` (`unsafe extern "C" fn` with it) and an `unsafe trait` (`unsafe auto trait` too), needs a
  `# Safety` section in its doc instead, which says what its caller or implementor must keep: a heading of any level
  whose title is `Safety`, in any case, in a `///` or `/** */` comment above it (attributes may stand between), with
  text under it before the next heading. A method of an `impl` of a trait (a block with `impl` and a `for` that is not
  `for<`) keeps the section of the trait and is not read, and nor is an item of an `extern` block, which the block's
  comment covers. Not read: a function pointer type (`unsafe fn(u8)`, `unsafe extern "C" fn(u8)`), which names a type
  and claims nothing; an `unsafe` in a string or a comment; and the raw identifier `r#unsafe`. Whether the reason is
  true is not judged. A finding names the line and what it lacks; no approval or baseline covers it, as the comment is
  the way out. A brace that opens an `impl` and holds a brace of its own before its body (`impl Tr<{ N }> for X`) is
  not told as the body of an `impl` of a trait, so its methods need their section. Python and TypeScript have no
  `unsafe`.

#### Nesting

- **No file of code nests deeper than a person writes**, in the files the marker check reads: a file whose code goes
  more than 50 levels deep fails, once, at the line it first goes past them. A level is an open bracket (`(`, `[` or
  `{`) not closed yet, and in Python an indented block too; a bracket in a string, a comment, a template's text or a
  regular expression is none, as the reader of the language tells it (Ruff's tokens, oxc's, and Rotproof's scanner of
  Rust), while the braces of an f-string's expression are code. A person writes code some twenty levels deep at most,
  and a tool writes it deeper, so such a file is generated or minified code, or code to split. The ways out are to
  split it, to let git ignore what a build generates (no check reads it then), and to move it out of the layers and
  list it in `unchecked`, which the person decides. The file is read all the same, and every other check judges it.
  What nests without a bracket (a sum of many terms, `a ? b : a ? b : ...`) is not counted. A run of `rotproof check`
  has a stack of 256 MiB, which reads such a file some 100,000 levels deep; one deeper still ends the run.

### The checks of the records

#### The files, the names and the areas

- **The bundle is there:** `docs/knowledge/`, `docs/index.md` and `docs/knowledge/rules.md` exist, and the declaration
  with its `areas` can be read. Without them every other check would pass with nothing checked.
- **Every name is compared exactly,** wherever Rotproof looks for a file or a directory: a link's target, the files
  above, the layers and the declaration. Rotproof reads the names the directories hold instead of asking the
  operating system, which on Windows also finds `README.md` for `readme.md`, `README.md.`, `README.md `, a stream
  (`README.md:secret`) or a short name (`README~1.MD`). Linux and GitHub find none of them, so each fails, and the
  message says what the disk has.
- **The areas are distinct headings:** none is empty, has a space at either end or a line break, and no two differ only in case.

#### The format of a knowledge document

- **Every knowledge document keeps the format:** `type`, `title`, `description`, `status` (`stable` or `deprecated`)
  and exactly one declared area in `tags`, and, once it is deprecated, a non-empty `# Resolution` as the first
  heading. A field Rotproof does not know passes as an extension, as OKF allows, unless it looks like a misspelling of
  a field a knowledge document has (`stale_afer`, `staleAfter`, `Title`): that fails, as a misspelled optional field
  would otherwise be silently dropped. A field looks like a misspelling when it is the same once case, `_` and `-` are
  ignored, or a few edits from it (a letter added, left out or changed, or two neighbours swapped): one edit for a name
  of 4 to 6 letters, two for a longer one, and none for a shorter one. The `by` of `verified` and of `generated` is an
  actor as OKF writes one: `human:<id>` for a person, `process:<id>`, or `<producer>/<version>` for an agent (a producer
  with no `:`), with no white space in it. The `at` of `verified` and `stale_after` are a day, or a datetime with a time
  zone read as its day there. A day is written `YYYY-MM-DD` with every digit, as a heading of the log is: `2026-9-5`
  fails. A required text is not blank (spaces alone are empty), and no tag is empty. What the
  index lists (`title`, `description` and the tags) is on one line: a line break would end the entry and start a
  heading or an entry of its own, and so no control character stands in it (a tab, ESC, NUL, U+0085), nor a line
  or paragraph separator of Unicode (U+2028, U+2029), which a reader of text may break a line at. A title is written into the index with `[`, `]` and `\` escaped, so it stays the text
  of its own link. The one tag is a declared area, and the message lists the declared ones. An alarm has both
  `# When` and `# Do`, neither empty, and only an alarm has `match`: a list of strings, each on one line and named
  once (a whole number counts as its digits, so `match: [403]` holds `403`; any other number is written in quotes). A
  string of `match` is kept and compared without the spaces around it (`" 403 "` is `403`), is not empty, and holds none
  of the characters above but a tab, which the output it is copied from may hold; `rotproof new --match` writes a string
  by the same rule. A document that breaks one of these is left out of the index, which names it under `# Left out`,
  after its guides, with why.

The frontmatter is the YAML between a first line of `---` and the next line that is `---` and nothing more (`----` or
`--- x` closes nothing). It is read as YAML 1.2: quoting a date or a datetime never changes whether it passes. It holds
no comment: a `#` after a space or at the start of a line starts one, which YAML reads as nothing, so an unquoted
`title: PR #1` would be the title `PR`; quote a value that holds one. Its closing `---` may end the file. The body is
read as GitHub renders it: an HTML comment (see "Comments in the records") or a fenced code block (``` or ~~~, indented
by up to 3 spaces, running to the end when it is not closed) is not text, so a heading, a link or the only text of a
section inside one counts for nothing. A fence opens with a line of three or more backticks or tildes; a line of
backticks with another backtick further on is inline code instead. It is closed by a line of the same character and
nothing else, at least as long, indented by up to 3 spaces, and what looks like a comment inside it is code, as a fence
inside a comment is none. A heading is 1 to 6 `#`, then a space or a tab before its text; it may be indented by up to 3
spaces, and a closing run of `#` after a space (`## Notes ##`) is not part of it. One with no text has no anchor, and
ends a section as any heading does. The sections the format names (`# Resolution`, `# When`, `# Do`) are what stands
under a heading of the first level, up to the next one, and one written twice holds the text of both.

#### Comments in the records

- **A comment opens and closes only in what Markdown reads as raw HTML,** as on GitHub: in an HTML block (which a
  line that starts with a tag or `<!--`, up to 3 spaces in, opens), or in a tag or a comment inside a paragraph, which
  holds a comment only when it is closed there. What lies between `<!--` and `-->`, or the `--!>` that a browser takes
  for it, is hidden, text and headings too, over as many lines as it takes, and the text before and after it on those
  lines stays.
- So a `<!--` in inline code, in a code block, in a link or its title, in an attribute, or in a paragraph that does not
  close it, opens nothing, and what follows it is read. A `-->` in ordinary text, which the page shows as text, closes
  nothing: a comment that a list item, a quote or a `<div>` leaves open hides all that follows, up to the next `-->` in
  raw HTML or to the end. `<!-->` and `<!--->` are whole comments, as the dashes of `<!--` may begin a `-->`; they
  begin no `--!>`, so `<!---!>` is left open. In `<pre>` or `<script>`, a comment opens as anywhere in raw HTML; CDATA,
  a processing instruction and a declaration open none.
- Not read as GitHub reads it: a line of raw HTML that looks like a heading (inside a `<div>`, after the end of a
  comment on its line, or below a comment that starts its line and only a `--!>` ends, as Markdown reads raw HTML on to
  the next `-->`) is taken for a heading; a table is read as a paragraph, so a comment that starts in one cell and ends
  in another is taken for one, where GitHub shows both cells; and a tag that GitHub writes out as text (`<script>`,
  `<style>`, `<textarea>`, `<title>` and the like) is read as a tag, so a `<!--` in its attribute opens nothing here.

#### The code a document follows

- **Every knowledge document matches the code it follows:** each key of `follows` names a file, a directory, a
  definition, a table or a section, with the hash it was last pinned at, and that hash is what it names now (what a key
  may name, and what of it is hashed: see "The records"). What is not there fails, and so does a directory that holds no
  file read as code (`migrations/` of `.sql` files alone): its hash would be that of nothing, which no change there
  moves, so it would pass forever; `rotproof follows` refuses to pin it, and the message says to follow its files one by
  one, which are followed in any language. A deprecated document no longer holds, so what it follows is not read.

#### Links in the records

- **Every link in `docs/knowledge/` and the log resolves:** each read from the document's own directory, with heading
  anchors computed as GitHub computes them (the heading in lower case, its letters, numbers, marks, `-`, `_` and spaces
  kept and every other character dropped, punctuation and symbols of full width too, then each space made a `-`, so two
  spaces give two), a link from the log into the `docs/work/` of an older project included. A link that is an anchor
  alone (`#how`) names a heading of the document itself, and fails when it has none. A query (`rules.md?plain=1`,
  `rules.md?plain=1#how`) is no part of the file's name and is not checked. A target is cut into its path, query and
  fragment before it is decoded, as a URL is read, so an encoded `#` or `?` is part of the name (`a%23b.md` is the file
  `a#b.md`, and `x.md%23how` names no heading). A path with a drive letter (`C:/...`) or a `file:` URL fails: it names a
  file on one machine. Only a URL (`https:`, `mailto:`) is not checked, and a file name with a line number
  (`check.rs:104`) is a path, not a URL. A path is separated with `/`: only Windows reads a backslash as a separator, so
  a path with one fails. A path that climbs above the repository fails: GitHub serves only the repository. Links are
  read as a CommonMark reader reads them: with a title (`[a](b.md "title")`), in angle brackets, with parentheses in the
  target (`b(1).md`) or escaped brackets in the text, as reference links defined in the document, as images, and as
  `href` in HTML, and not inside code or comments. A link to a file of code (`.py`, `.rs`, and TypeScript and JavaScript
  source, in any case) shows a name the check has looked up: its text is one code span, either the name of a definition
  in the file, written as a key of `follows` writes it after `::` (``[`render_index`](../src/bundle.py)``, a method with
  its type ``[`Router.add`](../src/api.ts)``, a Rust type covering its definition and every `impl` block for it in its
  module ``[`Table`](../src/table.rs)``), or the file's own name (``[`bundle.py`](../src/bundle.py)``) or a path that
  ends in it (``[`src/bundle.py`](../src/bundle.py)``): its last parts, whole and spelled exactly, from a directory
  boundary, with none that is empty, `.` or `..` (`rc/bundle.py`, `Bundle.py`, `lib/bundle.py` for a file in `src/` and
  `/src/bundle.py` fail), which tells a reader which file when several share a name (`lib.rs`, `index.ts`). The names
  are those a key of `follows` can name (see "The records"), so a `def` line inside a string or a docstring does not
  count. A text in prose (`[the router](../src/api.ts)`), a name not in a code span, a call (`render_index()`), a method
  without its type (`add`) and a fragment (`#L12`, whose number goes stale without a word) fail; when the text names
  nothing, the message says which name to write or lists the names the file defines. A file that cannot be parsed far
  enough to read its definitions can be linked by its own name or a path ending in it only.

#### The log and its days

- **The log exists, and its second-level headings are dates, newest first,** each day once. Below the title, the log is
  a flat list of entries grouped under the dates (OKF 0.2, section 9): every entry is a list item with a bullet (`*`,
  `-` or `+`), and its indented lines (wrapped text, nested items) belong to it. A task heading (`### ...`), a date
  written at another level, a paragraph, or an entry before the first date fails. A new log, with only its title and
  HTML comments, or with nothing, passes. Its entries' fields are not checked: an entry written before 1.0 keeps the
  fields it had.
- **No day in the log is later than today:** its date headings are read from the clock when written, and one that
  has not come was guessed. Each is compared with the latest day anywhere (the day in UTC+14), so CI in UTC passes a
  day written in Tokyo before 09:00. Time alone only makes one pass, so this never turns CI red with no change.
- **No day in verified is later than today:** the `at` of each entry of `verified`, in a knowledge document and in a
  guide of `docs/knowledge/`, deprecated or not, says when someone looked, and is compared as a date heading of the
  log is. `stale_after` is not: it is the day to look again, which is to come. A document that breaks the format is
  not read for it until it is fixed.

#### The documents and the generated files

- **Every markdown file under `docs/knowledge/` is a document Rotproof reads:** it sits in `docs/knowledge/` itself (a
  markdown file in a directory under it fails, as Rotproof would not read it; a picture there passes), is named `.md`
  in lowercase (GitHub shows a `.MD` file, but Rotproof would not read it), is not `log.md`, a name OKF reserves for
  the log in `docs/`, and is a knowledge document or a guide. The fields OKF defines for a document pass as OKF writes
  them (`generated` needs only `by`; every entry of `sources` needs a `resource`; `usage_window` is a `{from, to}`
  range), and every timestamp in `generated`, `sources` and `usage_window` is a datetime with a time zone, so a date
  alone fails there. A guide (`type: Guide`) has a `title` and a `description`, on one line each, and may have `status`
  (`draft`, `stable` or `deprecated`), `tags`, `verified` and `stale_after`. An unknown field of a guide passes unless
  it looks like a misspelling of one a guide has, and a field of a knowledge document alone (`follows`, `match`), or a
  misspelling of one, fails: it is a sign of the wrong `type`, under which what the field says would go unchecked.
- **Every file Rotproof generates equals what `rotproof index` writes:** `docs/index.md` and `docs/knowledge/index.md`,
  so nobody maintains a list by hand, and `docs/knowledge/rules.md`, so the rules a project reads are the rules its
  Rotproof checks. A project's own rules go in another guide beside it. When one of them is there only under another
  spelling (`docs/knowledge/Index.md`), `rotproof index` and `rotproof create` write none of the three, name it and
  exit 2, on every machine: Windows would write into that file and leave its name, and this check, which compares
  names exactly, would ask for `rotproof index` without end.
- **The list of who reads the shared units equals what `rotproof index` writes:** `.rotproof/readers.md` is there, as
  written from the imports of the code now, when a unit is shared, and is not there when none is (see "Who reads the
  shared units"). It fails as ``out of date, run `rotproof index`: .rotproof/readers.md``, for a list that is missing,
  edited, or no longer what the code says, with the names that changed under it (see "Who reads the shared units").

### The order of the findings, and the warnings

What a check finds file by file (the layers' imports, the markers, `NOTE`, the environment variables, the strings written as HTML, the I/O of the inner layers, the raw types and the
type-checker suppressions; the dependencies by manifest, each in the order of the files that need it) is listed in the byte order of the whole path, written with `/` from the root and compared
as bytes compare: `Beta.py`, `_under.py`, `alpha.py`, and `mid2.py` before `mid2/x.py`, since `.` comes before `/`. It
is the same on every operating system, whatever order its file system lists files in (a copy of a function, which stands
in several files, comes in the order of the first of them), so two machines that run the
check on the same tree print the same lines in the same order, but for what a `.venv` changes in a Python project (the
words of the hint of a missing dependency, and the environments the lock rule finds: see "The lock file and the
environment of a Python project"). The list of linked `TODO` comments keeps the order it had (path, then line), which
this order agrees with.

`rotproof check` prints in this order: for a repository of records only, the line that says the layers are not checked;
the approvals; the line of the baseline; the list of linked `TODO` comments; what it says of the code on every run (the
code that is moving, what the inner layers read of the code outside the layers, how the templates were read, the files
read as tests, the shares of the lines of code, and the names the I/O net leaves out), for a project that declares parts
once for each part that has it; the warnings; and the findings.

After what a check of the layers found, under the same heading, comes one line for each rule it breaks, which names the
lines of `.rotproof/layers.md` that say the rule in full (what it allows, how to fix a finding, what is the person's
decision), so that the rule is read before a finding is fixed or approved, and the rest of the page is not:

```text
before you fix or approve it, read lines 102-135 of .rotproof/layers.md: The inner layers do no I/O
```

It is said once however many findings the heading has, is no finding, and starts at the left edge, where a finding is
indented. A project of parts in several stacks, whose page has the rule once for each, has the places on one line, each
with whose it is (`read lines 60-93 (the python parts) or 300-331 (the rust parts) of ...`). The lines are counted in
the page this version writes, so nothing is said of them while the page in the project is another text, which is a
finding of its own. The checks of the rules the guide says itself (a comment, a record) have no such line, and nor
have the pin of Rotproof, the links and the files Rotproof writes, which are no rule of the page: their heading says
what to do.

One thing is a warning and fails nothing, besides the comments that may make a type checker check less and the map in
`AGENTS.md` (below): **a knowledge document whose `stale_after` has come** (the day in the time
zone of the machine that runs the check) is printed on every run from that day, with what to do: measure again what it
says of outside the code, which `follows` cannot watch, then write the day in `verified` and the next day in
`stale_after`. Failing would turn CI red with no change, from the clock alone. A deprecated document is not read for
it.

### The code that is moving

While `moving` lists a path, `rotproof check` prints, on every run and apart from the findings and the warnings,
what is left to move and which files to move next with the layers each could go in, and fails nothing for it. No date
is set: the count falls only when a file is moved, and a path is taken out of `moving` once its code is.

```
moving: 5 files are not in a layer yet, and none is checked. Move these next (they import no other file still moving), each with the layers it could go in:
  legacy/a.py, legacy/b.py import each other, so move them together:
    legacy/a.py: any layer
    legacy/b.py: domain, protocol.outbound, application, infrastructure.outbound, composition
  legacy/money.py: any layer
  and 2 more that import no other file still moving
```

- **The count is the code files in the listed paths:** `.py` files in Python, source files in TypeScript (`.ts`,
  `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`), `.rs` files in Rust. Outside `.gitignore` and the hidden
  directories, as everywhere, and not the tests the layout reads (a TypeScript `*.test.*` in a listed directory). A
  project that lists no path hears nothing; one whose listed paths hold no code says to
  take them out.
- **The order is the import graph's, from its leaves.** An import of a file that is moving too (a module or a package
  of Python; in TypeScript, the file an import resolves to as it does for the files in a layer) is a wait: the file
  goes into a layer after what it imports. The files named are those that wait for no file still moving, in the byte
  order of their paths: the first five are named and the rest counted. An import of a file in a layer, of the standard
  library, of a package outside the project or of a file that is not listed is no wait, and an import that cannot be
  resolved is not said: no check reads this code. A file that cannot be read, or has a syntax error, is counted and
  leaves out what it could not give.
- **Files that import each other are one group,** named together: neither can go first, so they are moved together.
  A group that imports a file outside it waits for that file.
- **Its imports of a package keep a manifest from failing as unused.** The dependencies check counts what the files
  that are moving import as uses of a runtime dependency (see "The dependencies of a Python project" and "The
  dependencies of a TypeScript project"), and judges them by no other rule. Rust has nothing to count: a crate that is
  moving is no crate of a layer or an entry file, whose manifests are the ones compared.
- **The layers a file could go in are the places where the direction check would pass it,** innermost first: every
  layer, and every level of a layer that has levels (such a layer holds only its levels), of the unit whose directory
  holds the file, or of every unit when none does. A place passes when each import the file makes of a layer, as an
  import from that place, and each import of the file by a file in a layer or by an entry file, as an import of that
  place, is allowed by the table and by the rules between units. `any layer` says that every place passes, as for a file
  that imports nothing of a layer and that no layer imports; none passing is said as it is. A file that imports a test
  or an entry file fails wherever it goes, so none passes, and the import is said (`no layer passes the direction check:
  it imports __main__.container, the program that started, which is an entry file, and no code imports an entry file`);
  one that only starts an entry file as a worker, or takes its URL, is offered the places of `composition`,
  `infrastructure` and `ui` that pass for the rest (see "Imports of an entry file"). A name says its unit when the
  project declares units (`domain of unit billing`). Only the places that are there are offered, and a file's imports of
  the other files that are moving are not counted: where those go is not known yet. Which of the layers that pass is the
  one is decided by what the code is for, and Rotproof never says it: that a file belongs to `domain` or to
  `application` is for the person who moves it.
- **In Python and TypeScript, a place the check of the I/O of the inner layers judges is left out for a file that
  would fail it there** (see "The inner layers do no I/O"): `domain`, `protocol`, `application` and `presentation`, and
  their levels. The file is read by the same functions that read a file in those layers, as if it sat in the place:
  an import of an entry of the table (`shutil`, `fs`), a name judged by its name (the allowlists of `os`, `sys`, `time`
  and `logging`, the clock, randomness, the terminal, the arguments, `pathlib.Path`, a TypeScript global, a method of a
  path unless the project defines a method of that name and number of parameters anywhere, a test and the code outside
  the layers included), a star import and what cannot be read (`eval`, an import by a name built at run time) fail the
  file in each of those places; a package that the `allowed` of the project and of the unit holding the file, and the
  layout's, do not list for a place fails it in that place alone. The places that judge nothing (`infrastructure`,
  `composition` and `ui`) are offered as before. A file left with no place, because a layer that may not import what
  is left imports it, is told as none passing. Rotproof still never says that a file belongs in `infrastructure`, or in
  `domain` or in `application`: it says where the check would pass it and, by what it sees of its I/O, where it would
  not. What it does not see (a method on an object whose type cannot be known and whose name is no path's, a name an
  object holds) narrows nothing, as in a layer.
- **In Rust the files are counted and no order is given:** a layer is a crate, and what a crate imports is the
  dependencies of its manifest, which are no files' to order.

### The size of the code

`rotproof check` prints, on every run and apart from the findings and the warnings, the share of the lines of code that
each layer holds, and fails nothing for it. `rotproof sizes` gives the numbers behind it. Rotproof states them and
judges none: no share is too little or too much, which is for the reader to say from what the project is for (the page
on running Rotproof, `.rotproof/running.md`, says how to read them, with no line that judges).

```
sizes: domain 61%, application 22%, infrastructure 16%, protocol 2%, composition <1% of the lines of code
sizes: no code in presentation
sizes: domain defines 14 types and no function
```

- **What is counted:** the lines of code of the code files in the layers, in the entry files and in the paths of
  `moving` and of `unchecked` (the package file of a unit, a Python unit's `__init__.py` directly in its `path`, is
  counted with the entry files of the unit, in the row `entry`): a line with something on it that is not white space, not a comment, not documentation
  and not a test. A line that holds code and a trailing comment is a line of code, and so is a line inside a string.
  Comments are read by the readers of the language (`#` in Python, `//` and `/* */` in TypeScript, `//`, `///`, `//!`
  and `/* */` in Rust), and a docstring (a string that stands first in a module, a class or a function) is
  documentation, as a doc comment is in Rust. A file that is not code (a template, JSON) is not counted. A code file
  that is not UTF-8 is left out of the count, and `rotproof sizes` does not say so: `rotproof check` names one in a
  layer, and none in `moving` or `unchecked`.
- **Tests are left out as the checks of the code leave them out:** in Python what is in `tests/`, in TypeScript the
  files the layout names as tests (`*.test.*`, `*.spec.*`, `__tests__/`), in Rust the items under `#[cfg(test)]` and
  the files of a `#[cfg(test)] mod x;`. A file is counted once: one that is in `moving` is not also in `unchecked`.
- **The share is of all the lines counted in the unit:** the layers, the entry files, `moving` and `unchecked`. A level
  of a layer is counted in its layer too, and is a row of its own under it in `rotproof sizes`, not a part of the total.
  Shares are whole percents, rounded to the nearest; `<1%` is some code that rounds to none, so that no code is said to
  be nothing, and `0%` is none.
- **The line of `rotproof check`** lists the layers that hold code, the one with the most lines first, then `entry`,
  `moving` and `unchecked` when they hold some, so that the shares add up. It is one line for each unit when the project declares
  units (`sizes (billing): ...`), and a repository of records only has none. A project that declares parts has them
  for each part, named (`part ui: sizes: ...`; see "Parts"). Two more lines are printed only when they
  are so: the layers that hold no code, and a `domain` whose files define at least one type and no function
  (`domain defines 14 types and no function`; `1 type` for one). A function is a free function or a method with a
  body (in a class, an `impl` or a trait), and a name bound to an arrow function or a function expression in
  TypeScript; a type is a class, struct, enum, union, interface, type alias, trait or protocol. A constant, a variable,
  a module, a variant, an `impl` block, an associated type and a trait's signature with no body are neither, and so
  is anything under `#[cfg(test)]`. A `domain` that holds code and defines neither a function nor a type (constants
  alone) says `domain holds 40 lines of code and defines no function or type`. The kind is read from the outline of each
  file, the one that `follows` reads, which it does not change.
- **`rotproof sizes`** prints, for each unit (`unit <name>:`, and `unit outside the units:` for code in `moving` or
  `unchecked` that is of no unit, each part's units under a line `part <root>:` for a project that declares
  parts), a table with the files, the lines and the share of each layer, its levels
  under it, then the entry files, `moving` and `unchecked` (a row for each field the declaration lists a path in), and
  the total; the layers with the most lines come first. A file of `moving` or `unchecked` is of the unit whose `path`
  holds it (the innermost), else of the one unit whose `root` it is under; one outside every unit's `path`, under no
  unit's `root` or under one that units share, is of none, whatever order the units are declared in, and so is one
  outside the `root` of a project's only unit (in a part that declares no unit, code outside the part). Under the
  table, the three files of each layer with the most lines, the longest first. It writes nothing and fails nothing: it
  exits 2 when the declaration cannot be read or a file cannot be read at all, and says so when there is nothing to
  measure (`stack = "none"`). That file may be one the direction check reads to tell what each file imports
  (`pyproject.toml` and the templates in Python, `tsconfig*.json` and `package.json` in TypeScript, the `Cargo.toml`
  of a crate in Rust), as the section below is made from it. It prints text only.
- **The imports between layers** are printed by `rotproof sizes` alone, never by `rotproof check`, which reads nothing
  more for them: for each unit, after its table and before the longest files, a section that says how many of the
  files of a layer import another layer, or code in `unchecked` or in `moving`.

  ```
  imports between layers (share of the files of the first that import the second; a file with no line of code is not counted):
    application -> domain          41% of files (12 of 29)
    application -> protocol        86% of files (25 of 29)
    infrastructure -> protocol     50% of files (7 of 14)
    infrastructure -> unchecked     7% of files (1 of 14)
  ```

  A row is a pair of layers: the files of the first that import the second, as a share of the files of the first, in
  whole percents as the table's shares are (`<1%` for some that rounds to none, `0%` for none), and the two counts it
  is made of. The files of the first are those of the files the table counts for it that hold a line of code, so no
  test is among them, and neither is a file with no line of code, such as an empty package file, which imports nothing
  and would only lower every share. A file that imports the second layer by several imports, or by one of its levels
  and another, is one file. A level counts as its layer: a file in `protocol.inbound` is a file of `protocol`, and an
  import that lands in `ui.pages` is an import of `ui`. A file with code that imports nothing the table counts is in
  no numerator but is in every denominator of its layer.
  - **What a file imports:** in Python and TypeScript, what the direction check reads of it, whatever its verdict. In
    Rust, where the check reads the manifests and no file, a file imports the crate of another layer when its code
    names it, as the dependencies check reads a crate named: a path that starts with it, in a `use`, an expression, a
    type, an attribute or a macro, a name bound to it with `as`, `extern crate` and a `use` of the crate alone. The
    names are those the `[dependencies]` of the file's crate give it (`-` written `_`), and only a dependency that lands
    in a layer, or in a path of `unchecked` or `moving`, makes a row; what a file names under `#[cfg(test)]` is a test
    and is not read, as it is not counted.
  - **Only layers import and are imported:** an entry file and the package file of a Python unit are no layer, so they
    are in no row. An import counts only when it lands in a layer of the same unit as the file: one that lands in
    another unit, or in the code of a unit that sits in none of its layers, is in no row. A layer's import of itself is
    no row.
  - **Which rows:** a layer with a file that holds a line of code has a row for every other layer of its unit that
    holds a file, empty or not, and that the layer table lets it import, with `0%` when no file does (an inner layer
    nobody imports is the fact to read), and for any other layer a file of it imports, which the table forbids
    (approved, frozen in the baseline or failing: the verdict is `rotproof check`'s); a layer that holds no file is in
    none, and one whose files all hold no line of code has none of its own. Then, for each of `unchecked` and `moving`
    that the declaration lists a path in, a row `<layer> -> unchecked` or `<layer> -> moving` for each layer with a
    file that imports code in it, and none where no file does. The rows come in the order of the rows of the unit's
    table: the layers as it lists them, and for each layer the layers it imports in that order, `unchecked` and
    `moving` last.
  - **Where nothing is said:** a unit with no row has no section. A project of units has the section under each unit's
    table.
  - **It judges none:** no share is too high or too low, and no row fails or warns of anything.

### The map in `AGENTS.md`

`AGENTS.md` is the project's own file, which Rotproof never writes. A project may keep a map of its layers in it: a
table under `## Map` with a row for each layer present, whose first cell is the layer's path. The map goes behind when the declaration changes later: a
layer declared absent and made afterwards, a unit added, a layer taken out. `rotproof check` warns of it, on every run
and failing nothing, under `the map in AGENTS.md lists the layers .config/rotproof.toml declares`: a line for each layer
present that has no row (`AGENTS.md has no row in its map for packages/cli/src/cli/protocol/, the layer protocol of the
unit cli: add it, or declare the layer absent in .config/rotproof.toml`), and for each row of a layer declared absent;
after six lines it counts the rest. `rotproof init` says the same, each line after `note: `. The words of a row are the
project's and are never judged, and a file with no `## Map` and table, or none at all, is not read: a project may keep
its map as it likes.

### Work put off that an issue tracks

The marker check exists so that put-off work does not rot where nothing asks when it is done. A project may let a
`TODO` stay when an issue already tracks the work, by declaring `todo_link` (see "The layers"). Then a `TODO` passes
into a list, printed on every run, when it has exactly this form, on one line:

| `todo_link` | The form | Reference listed |
|---|---|---|
| `"number"` | `TODO(#123): what is left` | `#123` |
| `"key"` | `TODO(ABC-123): what is left` | `ABC-123` |

The number has no leading zero. The key is an upper-case letter, one or more upper-case letters or digits, `-` and
digits. The reference is followed by `): ` and a description with a character in it. One issue goes with one `TODO`:
`TODO(#1, #2): x` fails. Everything else still fails, a `key` where `number` is declared and the reverse included
(`TODO later`, `TODO #123`, `TODO(#123)`, `TODO(#123) x`, `TODO(me): x`), and so does `FIXME`, `XXX`, `HACK` or `NOTE`
in the same form. The reference between the parentheses is not read for markers (`TODO(XXX-12): x` is no `XXX`); the
description is read as any comment. A line that holds a linked `TODO` and another marker, or a `TODO` not in the form,
fails as it does without the key, and is not listed. A line that also holds `NOTE` is listed, and its `NOTE` is a
finding of its own kind, as when it stands alone. Without `todo_link`, none of this applies and the output has nothing
new. When a `TODO` fails and `todo_link` is declared, the heading names the form, after the three ways out. The guide
says the form too, to a project that declares the key and to no other: run `rotproof create` after declaring it.

```text
linked TODO (2)
  src/app/handler/upload.py:42  #123
  src/app/domain/price.py:10    #130
```

The list is no finding and no warning: it never changes the exit code, and it is printed apart from both (after the
approvals, before the warnings), nothing at all when it is empty. The form of its lines is kept, so that a CI step can
read it: a line is two spaces, `path:line`, padding, and the reference, sorted by path and then by line; the
first field is the place, the last the reference (a path that holds a space is the one case where the place is every
field but the last).

`rotproof check` does not look at whether the issue exists or is open: it reads files alone and runs offline, so it
gives the same answer every time (but for the one exception of "The lock file and the environment of a Python project"),
and an invented number passes. Without a step that asks the tracker, nothing but the guide in `.rotproof/AGENTS.md`
stops one. In GitHub Actions, with `todo_link = "number"`, a step that fails on a linked `TODO` whose number is closed,
missing, or a pull request's (the job needs `issues: read`, and a `key` needs the tracker's own lookup in place of
`gh`):

```yaml
      - name: Every linked TODO names an open issue
        env:
          GH_TOKEN: ${{ github.token }}
        run: |
          list=$(rotproof check || true)
          failed=0
          while read -r place ref; do
            state=$(gh api "repos/{owner}/{repo}/issues/${ref#\#}" \
              --jq 'if .pull_request then "a pull request" else .state end' 2>/dev/null) || state=missing
            if [ "$state" != open ]; then
              echo "::error::$place: issue $ref is $state"
              failed=1
            fi
          done < <(printf '%s\n' "$list" | awk '/^linked TODO/ {on=1; next} on && /^  / {print $1, $NF; next} {on=0}')
          exit $failed
```
