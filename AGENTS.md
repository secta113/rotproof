# AGENTS.md (Rotproof)

This file holds **the map of this repository**, its top-level paths, and **short rules that apply to every change**.
The modules of the code are in `MAP.md`. What Rotproof checks, keeps and writes is in `SPECIFICATION.md`, and what it
gives, how to start with it and what a version promises is in `README.md`.

## Map

| Path | Content |
|---|---|
| `crates/` | The tool, one crate per layer: `composition`, `infrastructure`, `application`, `protocol` and `domain`, each with its modules (in `MAP.md`) |
| `src/` | The entry file of the root package `rotproof`, the binary named for what it ships: `main.rs` calls `composition` alone |
| `tests/` | `cli.rs`: the tests that run the binary as a user runs it |
| `layers/` | The layer definitions, built into the binary: `table.toml` (what the layers are, in every stack) and one layout per stack (`python.toml`, `typescript.toml`, `rust.toml`) |
| `records/` | The records skeleton, built into the binary: `knowledge-rules.md` (the rules of `docs/knowledge/` Rotproof writes into every project) and `log.md` (the log `rotproof create` starts) |
| `project/` | What Rotproof writes into a project outside `docs/`, built into the binary: each file named for its target, no leading dot, `.in` added, so no agent here loads it |
| `xtask/` | `cargo xtask ci`, with the checks of Rotproof's own layers, manifests, purity, comment width, rules and map (`layers.rs` and the rest), and `cargo xtask licenses` |
| `.cargo/` | The `cargo xtask` alias |
| `.github/` | GitHub Actions: `ci.yml` (CI in the container, the wheels through `smoke.sh`), `licenses.yml`, and `release.yml` (a pushed tag to PyPI, npm and GitHub Releases) |
| `npm/` | The npm packages `release.yml` makes with `pack.py`: `rotproof/`, which runs the binary of its platform's package, and one per platform (`linux-x64/`, `win32-x64/`) |
| `Cargo.toml` | The root package `rotproof` and the workspace: the one place that names Rotproof's version and each dependency's version or path |
| `rust-toolchain.toml` | The one place that names the toolchain. The Dockerfile and CI install from it |
| `Dockerfile`, `compose.yaml` | The development container: the Linux of CI, with the packaging tools and cargo-about |
| `pyproject.toml` | The pip package: a wheel that carries only the binary and the licenses (maturin, `bindings = "bin"`, built from the root `Cargo.toml`) |
| `requirements-build.txt` | The one place that names the packaging tools (maturin, cargo-xwin). The Dockerfile and CI install from it |
| `THIRD-PARTY-LICENSES.txt` | The licenses of every crate the binary links, which go with the binary: in the wheel next to Rotproof's own. Generated, never edited by hand |
| `about.toml`, `about.hbs` | What cargo-about writes `THIRD-PARTY-LICENSES.txt` from: the licenses Rotproof may ship, and the file's template |
| `README.md` | What Rotproof gives, how to install it, a tutorial, what a version promises, and how to build it. It is the page on PyPI and npm: every link in it to another file is a full URL |
| `README.ja.md` | The README in Japanese, without development and the release; the English one holds when they differ. It is pinned to the README by a hash (below) |
| `MAP.md` | The modules of the code, one table for each directory of modules: where each part of Rotproof is |
| `SPECIFICATION.md` | What Rotproof checks, keeps and writes, in full: the commands, the project's files, the layers, the records and every rule of `rotproof check` |
| `LICENSE-MIT`, `LICENSE-APACHE` | The license: MIT OR Apache-2.0 |

Also tracked, as in most repositories: `.gitattributes`, `.gitignore`, `Cargo.lock`, `AGENTS.md`, and `CLAUDE.md`
(which only imports `AGENTS.md`).

**The modules of `src/`, of each crate's `src/` and of the directories of modules below them are in `MAP.md`,** one
table for each directory. Open it to find where something is.

## How this repository differs from what Rotproof keeps

- **No `docs/` here.** Rotproof's own records (its knowledge, its log, and the specs and work items it kept before 1.0)
  are kept outside this repository.
- **In layers, and no `.config/rotproof.toml`.** Every layer of the Rust layout Rotproof keeps (specification) is a crate of
  its own in `crates/`, with the levels of `infrastructure` and `protocol` as modules, the entry file is `src/main.rs`
  of the root package, and it declares `ui_design = "none"`, the one UI that layout offers. `cargo xtask ci` runs on
  them what `rotproof check` runs on a project's code, with the declaration written in `xtask/src/layers.rs` in place of
  the file, and reads the comments of `xtask/` for markers too, which the layout leaves out; the records are kept
  outside, so they are not checked here. `domain` calls no port and does no I/O, stricter than what `rotproof check`
  asks of a project: a rule takes the values `application` has read, so `domain` takes a port nowhere, and no function,
  closure or iterator where `application` can pass one. `xtask/src/pure.rs` says which forms it finds.

## Rules for every change

- **A module's row goes in its table in `MAP.md`, never in a module table here, and a row of either map is at most
  `MAX_ROW` characters (`xtask/src/drift.rs`).** Every agent loads this file, so the tables of modules, which grow
  with the code, are kept out of it; a row says what a path or a module is and where to look, and states no rule: what
  Rotproof fails and passes is in `SPECIFICATION.md` (below), and how a module does its part is in its `//!` doc. `cargo
  xtask ci` fails while a module tracked is not in `MAP.md`, or one in it is not tracked, while a module table is
  written here, and on a longer row. The limit keeps down the tokens the map costs, not a number: when a row that says
  no more than that does not fit, raise `MAX_ROW` rather than cut the row or put the code in another module to keep it
  out of the map.
- **A layer changes in `layers/`, not in code; a stack, in `layers/` and in three tables of code.** The table says
  what the layers are once; a layout says only where they live in one stack. A new stack is also named in `STACKS`
  (`crates/domain/src/layers.rs`, which builds its layout into the binary), in `GITIGNORE` with its file in
  `project/gitignore/`, and in `CHANNEL` with where it installs Rotproof from (both in `crates/domain/src/project.rs`).
  The tests read every definition and every one of those tables, so a layout that names a layer the table lacks
  fails, and so does a stack left out of a table.
- **Write Rotproof where prose names the tool, and `rotproof` for the command, the package, the crate and file
  names,** as Ruff and `ruff` are written. A sentence that starts with the command still writes it in backticks.
- **Wrap a line that holds a comment at 120 characters.** rustfmt wraps code, not comments; `cargo xtask ci` fails on
  a longer one in any tracked `.rs` file (`xtask/src/width.rs`).
- **Change `README.ja.md` with `README.md`.** It names the hash of the README it was translated from, and `cargo
  xtask ci` fails once the README is another text (`xtask/src/drift.rs`): bring the Japanese text to it in the same
  commit, then write the hash the failure names. The hash says only that the README changed, so read the two against
  each other before pinning.
- **Write a rule of Rotproof once, in `SPECIFICATION.md`, under a heading of its own:** what it fails, what it passes,
  what it cannot see and what a project reads when it fails; and what Rotproof keeps and writes. A module's `//!` says
  the module's role, and then `The rule: "<Heading>" in SPECIFICATION.md.`; a `///` says what the item takes and gives
  and what its caller must do; a comment beside code says why the code is so. None of them says the rule again, and a
  change to a rule changes the specification in the same commit. Who decided a rule, and what was rejected, goes in the
  records kept outside this repository. The checks of `xtask/` are no rules of the specification: each is written in its
  module's `//!`. `cargo xtask ci` fails on a comment that names a heading the specification lacks, and on one that
  shares a run of words with it (`xtask/src/rules.rs`); a rule said in other words passes, so look for it in review.
- **Link to the specification from the README with a full URL** (`https://github.com/secta113/rotproof/blob/main/...`):
  the README is the page on PyPI and npm, which take it as it is, so a relative link breaks there. A link inside the
  page (`#heading`) works on both. `cargo xtask ci` fails on a link in the README to another file that is not a full
  URL, and on a link, inside the page or into this repository, whose file is not tracked or whose heading is not there
  (`xtask/src/drift.rs`).

- **Run CI with `cargo xtask ci`, on the host or in the container (`docker compose run --rm dev cargo xtask ci`).** The
  container is the Linux of CI and needs only Docker. On Windows, the host needs Visual Studio's C++ tools and the
  Windows SDK; without the SDK, linking fails (`kernel32.lib` not found), and Git Bash's own `link` gets in the way.
  To run the tests alone, `cargo test --workspace --no-fail-fast`: a bare `cargo test` at the root runs only the root
  package's tests, and stops at the first suite that fails, so a failing test of a crate passes unseen.
- **Before you commit a new or changed test, break the product as the test's name says, and see that test fail.** One
  that still passes checks something else: its input never reaches the rule, or its expectation is made from the output.
- **Check one meaning in one test.** The forms of a rule are tried where the rule is; a test of what calls it tries one
  or two, to see that the call is made.
- **Change the toolchain version only in `rust-toolchain.toml`,** and the base image (`Dockerfile`, the `container`
  in `.github/workflows/ci.yml`) to the same version. Change the packaging tools only in `requirements-build.txt`.
- **Add or bump a dependency in `[workspace.dependencies]` of the root `Cargo.toml`,** and take it in a crate with
  `<name>.workspace = true`. `cargo xtask ci` fails on a crate that names a dependency's version or path itself (in
  any table of dependencies, under `[target.*]` too), so a dependency two crates use cannot drift to two versions.
- **After a change to the dependencies, run `cargo xtask licenses` and commit `THIRD-PARTY-LICENSES.txt` with it.**
  It needs cargo-about, at the version the `Dockerfile` installs (the container has it; on the host, the command
  prints how to install it). `cargo xtask ci` fails while the file misses a crate `cargo tree` says the binary links,
  or lists one it does not; it does not run cargo-about, which takes minutes to build. `licenses.yml` checks the text
  with `cargo xtask licenses --check`, only on a push that changes what the text is made from. A license outside
  `accepted` in `about.toml` fails the generation: adding one is a decision of its own, not part of a bump.
- **cargo-about is pinned in the `Dockerfile` and `.github/workflows/licenses.yml`, to the same version,** and
  `cargo xtask ci` fails when they differ; `cargo xtask licenses` fails when the installed one is another: another
  version may write another text. After changing it, run `cargo xtask licenses`.
- **The `oxc_*` crates are pinned to one exact version, and move together,** for the same reason as the Ruff crates
  below: oxc's API changes between minor versions. Bump them when TypeScript gains syntax Rotproof fails to read.
- **`ruff_python_parser`, `ruff_python_ast` and `ruff_text_size` are pinned to one exact version, and move
  together.** They are internal crates of Ruff, whose API changes between any two versions. Bump them by hand when the
  toolchain changes (a new Ruff may need a newer Rust) and when Python gains syntax Rotproof fails to read.
- **Try a wheel as a user gets it:** build it (README) and `pip install` it into a fresh venv, outside the build tree.
- **From 1.0, a release that can make something that worked under the previous version fail or behave otherwise raises
  the major version, and goes out first as release candidates; one that only adds raises the minor version; anything
  else raises the patch version** (README, "Compatibility"). Major: a new or stricter rule, a command, flag or field
  removed, renamed or given another meaning, a command line that succeeded and now stops or exits otherwise, a fix that
  rejects what was wrongly accepted. Minor: a new command, a new optional flag or field. Patch: a fix that accepts what
  was wrongly rejected or stops a crash, the words of a message, documentation. When in doubt, major. Projects pin the
  exact version, so they take the change in a commit of their own.
- **Raise the version in `Cargo.toml` and every `pip install rotproof==<version>` and `npm install -D -E
  rotproof@<version>` in `README.md`, `README.ja.md` and `SPECIFICATION.md` together;** `cargo xtask ci` fails while
  they differ (the README is the page on PyPI and on npm). Release by pushing the tag `v<version>` of that commit. Before the tag, `gh workflow run release.yml` builds and tests the release without publishing it.
