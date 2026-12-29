# MAP.md (Rotproof)

The modules of the code, one table for each directory of modules, as the map in `AGENTS.md` holds the top-level paths.
Open it to find where something is; `AGENTS.md`, which every agent loads, holds no module table, as this one grows
with the code. A row says what a module is and where to look, in at most `MAX_ROW` characters
(`xtask/src/drift.rs`), and states no rule: the rules are in `SPECIFICATION.md`, and how a module does its part is in
its `//!` doc. `cargo xtask ci` fails while a module tracked is not in its table, or one in a table is not tracked, and
on a longer row.

| Module of `src/` | Content |
|---|---|
| `main.rs` | The entry file: `composition::run` |

| Module of `crates/composition/src/` | Content |
|---|---|
| `lib.rs` | The layer's role, and `run`: the machine of `infrastructure::outbound` given to the commands of `application`, and those to the command line of `infrastructure::inbound` |

| Module of `crates/infrastructure/src/` | Content |
|---|---|
| `lib.rs` | The layer's role, and its two levels |

| Module of `crates/infrastructure/src/inbound/` | Content |
|---|---|
| `mod.rs` | The level's role |
| `cli.rs` | The command line: each command a call of `protocol::inbound::Commands`; what `rotproof check` prints, in what order, and how it exits are decided here, as are the removed `stop-hook` and `time-hook` |
| `help.rs` | The help text: what every help says after the commands, what `rotproof new` says to read and asks, and the long help of `rotproof check`, whose `{markers}` `cli.rs` fills in |
| `lines.rs` | The lines `rotproof check` prints besides its findings: `linked TODO`, the code that is moving, what the inner layers read outside the layers, templates, tests, and the warnings |
| `out.rs` | Where the command line writes: `say!` and `tell!` keep the first failed write and stop writing rather than panic; `failed` says what was lost, nothing for a closed pipe |
| `sizes.rs` | What `rotproof check` and `rotproof sizes` print of the size of the code: `summary`, one line a unit, and `detail`, its tables of layers, imports and longest files |

| Module of `crates/infrastructure/src/outbound/` | Content |
|---|---|
| `mod.rs` | The level's role, and `Local`: the `Machine` Rotproof runs on, from the modules below (the readers remembering what they read) and the local clock |
| `python.rs` | Reading Python with Ruff's parser: imports (`Source::forms`), comments, docstring ranges, uses, calls of an attribute, methods and types; `python/` holds uses, outline, shape, bodies |
| `typescript.rs` | Reading TypeScript and JavaScript with oxc: `read` (imports, comments, uses, raw HTML, types, `unread`) and `aliases`; parsing and `literal` are shared with `typescript/` |
| `pyproject.rs` | Reading a `pyproject.toml` with toml_edit: runtime, optional and development dependencies of uv, PDM, Poetry and PEP 735 with their lines and `Requirement`, and the package's name |
| `cargo.rs` | Reading a crate's `Cargo.toml` with toml_edit: the dependencies that name a path, its workspace, and `listing`, every dependency by the name the code uses |
| `toml_read.rs` | What the readers of `Cargo.toml` and `pyproject.toml` share: the parse error as a line and a message, a value as a table in any form, and the line of a key |
| `readers.rs` | `Readers`, the `Parsers` of code, and `Remembering`, which gives a file the reading it had before for the same path and text, so a run reads each file once |
| `disk.rs` | `Disk`, the `Tree`, `Writer` and `Files` of a project's root on the file system: `files` in byte order, the project's own `.gitignore` files (`ignored`, `ignores`), links, the name |
| `git.rs` | The name `rotproof approve` signs with, git's `user.name` |

| Module of `crates/infrastructure/src/outbound/python/` | Content |
|---|---|
| `bodies.rs` | The body of each function of a Python file, wherever it is written, as `domain::bodies::Token`s, from the tokens Ruff gives, without the parentheses that only group a whole value |
| `outline.rs` | The outline of a file: every function and class with its names and range, and a class at the top with the shape `Bindings` of `shape.rs` gives it |
| `shape.rs` | The shape of a class at the top of a module, read from what the module binds (`Bindings`): a vocabulary, a vocabulary with methods, or plain |
| `uses.rs` | The one reader of names the Python checks share, with Python's static scopes: `domain::code::Use`, `Method`, `Defined` and the `Typing` of the contract, and what it leaves `unread` |

| Module of `crates/infrastructure/src/outbound/typescript/` | Content |
|---|---|
| `bodies.rs` | The body of each function of a TypeScript or JavaScript file, wherever it is written, as `domain::bodies::Token`s, from the tokens oxc collects, and the name each goes by |
| `chains.rs` | A chain of names (`a.b["c"]`) through parentheses, casts and the global object, and what a callee names: the global `require`, `import.meta.resolve` |
| `uses.rs` | The one reader of names the TypeScript checks share, on `oxc_semantic`'s scopes: `domain::code::Use` of imports, `require` and globals, and what it leaves in `unread` |
| `outline.rs` | The outline of a TypeScript or JavaScript file: each definition with its names, range and shape (vocabulary consts and enums), and `Err` when oxc gives up |
| `raw_html.rs` | Where a TypeScript or JavaScript file writes a string as HTML, for `domain::raw_html`: a JSX attribute, an object key, an assigned property, a call and its first argument |
| `typing.rs` | What a TypeScript file says of types, for `domain::raw_types`: each `any`, the parameters with no annotation, and the import each type reference takes; none from JavaScript |
| `aliases.rs` | The aliases of the project: the `tsconfig*.json` files at its root (a part's root) and what they extend, read as JSON with comments; each `paths` entry is an alias |
| `imports.rs` | What a TypeScript or JavaScript file imports: each form that names a module with a literal string, and each call of `import.meta.glob` |
| `globs.rs` | A call of Vite's `import.meta.glob` as its arguments are written: the patterns and options, or why it cannot be read (not literals, an option Vite does not know) |
| `dependencies.rs` | What a `package.json` lists as dependencies and its package's name: runtime, optional and development, each with its line and `Requirement` |
| `packages.rs` | The packages of the units: each unit's `package.json` (`name`, `exports`, `types`, `main`) and the `imports` a `#name` resolves through, with what cannot be read |

| Module of `crates/protocol/src/` | Content |
|---|---|
| `lib.rs` | The layer's role, and its two levels |

| Module of `crates/protocol/src/inbound/` | Content |
|---|---|
| `mod.rs` | The input port: `Commands`, one method per command, and the plain data each takes and returns (`Made`, `Initialized`, `Report`, `PartLines` for each part, `Indexed`, `Drift`) |

| Module of `crates/protocol/src/outbound/` | Content |
|---|---|
| `mod.rs` | The output ports: `Tree` and `Writer` (together `Files`), `Parsers` (the readers of code) and `Machine`, which gives each for a root, with git's `user.name` and the clock |

| Module of `crates/domain/src/` | Content |
|---|---|
| `lib.rs` | The layer's role, and its modules |
| `approvals.rs` | The approvals file `.config/rotproof-approved.toml`: forbidden imports approved with a reason, keyed by file and import (`sort`, `shown_all`, `over_limit`, `with_kept`, `without`), and the text of the copies it keeps |
| `kept_copies.rs` | The copies of a function a project keeps: `Apart` (each may change alone, in the units named) and `Together` (the same in each part, on every run), judged against the copies found (`judge`) |
| `baseline.rs` | The baseline file `.config/rotproof-baseline.toml`, written once by `rotproof baseline`: violations no approval covers, keyed like approvals, copies of a function too, with a `count` (`sort`, `over_count`) |
| `entries.rs` | What approval and baseline entries share: the key (file and import), the imports an entry covers, and findings on one file's entries (empty field, key twice, covers nothing) |
| `forbidden.rs` | `Forbidden`, the finding of an import that a rule forbids and an approval can cover (layer table, I/O, raw type, vocabulary, raw HTML), or a copy, which the baseline alone keeps, and the `Rule` that found it |
| `bodies.rs` | The body of each function as tokens every language gives in one form (`Token`, `Body`), cut from the tokens of a file by the functions a reader `Found`, without what the width of a line decides |
| `bundle.rs` | The part of `docs/` Rotproof keeps, as one OKF bundle: the knowledge documents once read (`knowledge`), the generated files (index files, rules), and their tags (`record_tags`) |
| `schema.rs` | The frontmatter of a knowledge document and of a guide |
| `follows.rs` | What a knowledge document follows: the forms of a `follows` key (file, directory, definition, TOML table), its hash and drift (`drifted`), and pinning it in the frontmatter |
| `definitions.rs` | The outline of a file as `Definition`s (`Kind`, `Shape`, `Impl`), and the one rule that joins a key's pieces into the text `follows` hashes (`pieces`, `selected`) |
| `records.rs` | The rules of the records `rotproof check` runs: files in `docs/knowledge/` it would not read (`unread_paths`), `stale_after` come (`due`), `verified` to come, the floor |
| `scaffold.rs` | A new knowledge document as `rotproof new` starts it: the slug (`slug_problem`), the area (`pick_area`), a title from the slug, and the text, with `description` left empty |
| `log.rs` | The log: its structure and its days not yet come (`log_problems`, `log_days_to_come`), and an entry as `rotproof log` writes it (`entry`, `one_line`) and places in the text (`inserted`) |
| `tree.rs` | How Rotproof reads a file's text, how it writes the text back as the file was written (its line endings and byte order mark), and how Windows reads a name |
| `code.rs` | What the readers give, as plain values (`Form`, `Use`, `Typing`, `Method`, `Import`), and the rules on them: TypeScript sources, the files a Python module can be |
| `landing.rs` | Where a TypeScript import lands: `paths` aliases, `baseUrl`, the `imports` of `package.json`, a unit's package (`Aliases`, `Reach`), and what a specifier is (`scheme`, a query, an alias spelling) |
| `upgrade.rs` | Upgrading a project's files: the named updates a later version brings, which a project takes (`pending`), what each does, `declined`, and what `check` finds in `files` |
| `settings.rs` | The edits an update makes to Claude Code's `.claude/settings.json`: the hooks and the deny rule Rotproof wrote, taken out by exact match, with the other keys and their order kept |
| `version.rs` | A version as SemVer writes and orders it, the version of Rotproof that runs, and a version as PEP 440 writes it (`pep440`, `pep440_spelling`) |
| `pin.rs` | The pin of Rotproof in a project: the three places it is written, what is one exact version in each dialect, and the finding for a pin that is not exact or not the running version |
| `crossing.rs` | What `rotproof init` says when an upgrade crosses a version that changed the layers or how a record is written: the versions, what each moved, whether one is crossed. Nothing moves |
| `direction.rs` | The direction check: every layer imports only what `layers/table.toml` allows, within a unit and between units, with the cycles of shared units, and the findings of a test, a part and an entry file |
| `vocabulary.rs` | The vocabularies of a unit's `domain` that its `protocol.inbound` may import, by name, from the file that defines them (`Defined`, `Crate`, `judged`, `enum_written`) |
| `members.rs` | The members of an existing Rust workspace that `rotproof create` extends (`extended`), the package of a unit's entry file (`entry_package`), and `workspace_dirs` |
| `modules.rs` | The levels inside a Rust crate: the module each file is (`crate_module`), each path it names judged by the level it lands in, the root holding only its levels' modules, no `#[path]` |
| `moving.rs` | The code moving into the layers: the files in `moving`, in the order to move them (leaves first, import cycles as a group), each with the layers it could go in (`candidates`, `Does`) |
| `outside.rs` | What layers import of code no check reads: files in `unchecked` or `moving` (`Outside`, `said_in_check`), code in neither (`Unread`), files in a layer no check sees (`Unseen`) |
| `file_imports.rs` | What each file imports, as facts of one file (`Site`, `Target`, `FileImport`), and the shares of files importing another layer, for `rotproof sizes` (`shares`) |
| `layers.rs` | The layer definitions in `layers/`: the table, one layout per stack with its places, and the questions asked of them (levels, code files, tests, `Layout::allowed`, `Layout::rooted`) |
| `declaration.rs` | A project's declaration `.config/rotproof.toml`: what it says (`Declaration`, `UnitDeclaration`, `PartDeclaration`, `[dependencies]`) and read against its layout (`Declared`) |
| `declaration_text.rs` | The text Rotproof writes into a declaration: the comment above each field, the fields `rotproof create` adds (`ADDED`), and the text `rotproof init` writes, with the units drafted or an example |
| `declaration_upgrade.rs` | What an upgrade reads from a declaration and sets in it: `Fields` (`PartFields`), `files` and `declined` set (`with_files`), and `ui` renamed `ui_design` (`renamed_ui`) |
| `units.rs` | The units of a project (`Unit`): where its layers and manifest sit, shared or not, entry files, the implicit unit of a project with none, and every reason declared ones cannot be read |
| `owners.rs` | Which unit and which manifest a file is of, as the declaration says it whatever order it writes the units in: the unit whose path holds it (`holding`), the manifest it is under (`manifest_dir_of`), the units of one manifest (`sharing`), and `owner`, none for a file the declaration gives no unit |
| `links.rs` | Whether a link in a record resolves: by its target alone, then by the exact names of its files and a heading that is there, and, in a file of code, by the name its text shows |
| `markers.rs` | The marker check: no comment holds `TODO`, `FIXME`, `XXX`, `HACK` or `NOTE`; with `todo_link`, a `TODO` that names its issue (`TodoLink`) is listed in `Markers::linked` instead |
| `inner_io.rs` | The check that the inner layers do no I/O, by import: an entry of Rotproof's table in what a file imports (`in_python`, `in_typescript`, `in_rust`), `unread` |
| `environment.rs` | The environment check: only `infrastructure` reads or writes environment variables, judged from the uses of a Python or TypeScript file and from the scanner's items in Rust |
| `sizes.rs` | How many lines of a file are code: those with something on them outside the ranges of comments, docstrings and tests it is given |
| `suppressions.rs` | The suppression check: no comment switches the type checker off (`# type: ignore`, `@ts-ignore`), and a warning for one that may make a Python checker check less |
| `safety.rs` | The check of `unsafe` in Rust: each says why it is sound, in a `// SAFETY:` comment above a use or a `# Safety` section on a declaration |
| `nesting.rs` | The nesting check: how deep a file of code nests, by its brackets and, in Python, its indented blocks |
| `raw_html.rs` | The check of HTML written as a string in TypeScript, seen by name alone; the one file `raw_html` names may, approved by the hash of its text, which no baseline freezes |
| `raw_types.rs` | The raw types that say "anything goes" (`typing.Any`, `any`, `std::any::Any`, a missing annotation) in the `protocol` layer: `in_python`, `in_typescript`, `in_rust`, `findings` |
| `validated_types.rs` | What a Python port of `protocol.inbound` takes: a type of a kind `validated_types` names, found across files (`Target`, `findings`), and what the declaration may name |
| `copies.rs` | When two functions are one written twice, between units or in one: the pairs of one form (`groups`), what ends each (`findings`), and what is nearly alike beside them (`near`) |
| `templates.rs` | The templates of a Python project with screens: the references one makes to another by a literal name, the template languages and versions read, and which a manifest leaves out |
| `python_requirements.rs` | The requirements of a Python manifest as PEP 508 writes them (`requirements`): the package each names and the versions it asks for; `version_spec`, which the pin reads too |
| `hook.rs` | The commands of the stop hook and the time hook Rotproof wrote into Claude Code's settings before, which `rotproof init` takes out |
| `import_glob.rs` | Vite's `import.meta.glob`: where each pattern starts (`./`, `/`, `base`, `**`, an alias through `paths` or `imports`), its dialect, and the import each file it matches makes |
| `guide.rs` | The guide `.rotproof/AGENTS.md`, which `rotproof create` rewrites: the line to the running page, the layers and their table, the rules of units, the records, the form of `todo_link` where it is declared; `guide_of` for parts |
| `in_full.rs` | Where the page on the layers says a rule in full: the lines `rotproof check` names after what a check of the layers found (`in_full`), counted in the page it writes; the rules a check names (`Said`) |
| `rule_changes.rs` | The rules of the guide and of the page on the layers that are not as they were before an upgrade: each named by its sentence in bold, its text read from the page, the table a rule too |
| `running.rs` | The page on running Rotproof, `.rotproof/running.md`, which `rotproof create` rewrites: how to upgrade and when to run which command, the same text for every project |
| `pointer.rs` | Whether the project points its agent at the guide (`guide-pointer`): answered when `AGENTS.md` or `CLAUDE.md` names the guide's path, or `declined` does; the line to add |
| `locked.rs` | The locked Python project: the lock files and their tool (`Locked`), and the findings for a missing manifest or lock file or a virtual environment `.gitignore` leaves out |
| `project.rs` | The files `rotproof create` writes once outside `docs/` (`project_files`, `parted_files`: README, `.gitignore`, the workflow and its pin of Rotproof) |
| `map.rs` | The map of the layers a project may keep in its `AGENTS.md`: what it has gone behind on (`stale_map`), and the heading of the warning (`MAP_HEADING`) |
| `units_doc.rs` | The draft of `docs/knowledge/units.md`, which `rotproof init` writes once: the units as a Mermaid flowchart, an edge for each import between them (`Link`), a section for each unit |
| `units_draft.rs` | The units a new declaration starts from in a monorepo: one for each package of the workspace that holds code (`drafted`), kept when `units::declared` reads it and left out with what it says when not |
| `python_builtins.rs` | The names of Python's builtins, the union of those of Python 3.10 to 3.14, which a name no scope binds is `builtins.<name>` by |
| `python_stdlib.rs` | The names of the modules of Python's standard library (Python 3.10 to 3.14): what a unit's directory must not be named like, and what an import needs no dependency for |
| `dependencies.rs` | The dependencies check: what a manifest lists against what the code imports (`Listing`, `Dep`, `Use`, `judge`, `judge_with_moving`); `dependencies/` names packages per language |
| `readers.rs` | The list of who reads each shared unit, `.rotproof/readers.md`: `Read`, the text written from them, and `changes` between a list as written and what the code says now |
| `structure.rs` | The structure check: the tree agrees with `.config/rotproof.toml`, either way, unit by unit when units are declared, from the paths it names and the code files it lists |
| `glob.rs` | Patterns of paths matched against the paths of a project (`Globs`, `Dialect`, `Expansion`), with globset: the core of `import.meta.glob` and of the members of a workspace |
| `workspace.rs` | The packages of a workspace, as `package.json`, `pnpm-workspace.yaml` or uv's table in `pyproject.toml` lists them (`Members`): the patterns read, and the directories of the project they match |
| `frontmatter.rs` | Splitting a document into frontmatter and the sections of its body |
| `markdown.rs` | What GitHub renders as text (where a comment starts and ends), headings and their anchors as GitHub computes them, and links |
| `sentence.rs` | The first sentence of a paragraph, as the index shows it: the paragraph read as markdown reads it, in any language, with no sentence ending inside parentheses or inline code |
| `rust.rs` | Reading Rust source with a scanner of Rotproof's own: paths, what `use` and `as` bind, the items of a module and the modules of a file; `rust/` holds the scanner, the tests of a file, macros and attributes, outline, names and bodies |
| `paths.rs` | Paths from the root with `/`: the parent, the name, a join, the path from one directory to another, whether one sits in another, and paths in messages |
| `text.rs` | The line at a position in a text, for messages, the finding that names one (`finding`), and `Lines`, the line breaks of a text found once for a reader that asks the line of many offsets |
| `toml_text.rs` | The edits of the text of a TOML file that keep its comments and spacing: a value replaced, and entries of an array of tables put in or taken out (approvals and baseline) |
| `written.rs` | The places Rotproof writes in every project, with the commands that write each (`places`), and what is said of one a link takes out of the root (`Outside`, `stopped`) |

| Module of `crates/domain/src/dependencies/` | Content |
|---|---|
| `python.rs` | Python's names: PEP 503 comparison, the distribution a PEP 508 requirement names, the distribution an import is of (via `imports`), and what a `*.dist-info` and its `RECORD` install |
| `rust.rs` | A crate's name as its code writes it (`-` is `_`), and every place the code of a crate names a crate it lists: a path, `as`, `extern crate`, `use` of the crate alone |
| `typescript.rs` | What a specifier needs: a builtin of Node (`node:` and the names Node had before it), a package by its name (`lodash/fp` is `lodash`), or neither (a path, an alias, a scheme) |

| Module of `crates/domain/src/inner_io/` | Content |
|---|---|
| `allowed.rs` | The packages the inner layers may import (Python, TypeScript): `Allowlist::allows` by layer or level, every reason a list cannot be kept, `findings` as a `Forbidden`, and `stale` |
| `findings.rs` | What the check says of what it found (`findings`): one finding for each entry of a file, with what to do about it by layer, what it does and its lines (`on_lines`) |
| `groups.rs` | What the stacks share beyond the table: the groups of one act (`clock`, `random`, `terminal`, `argv`), what a finding says to do by layer, and the method net's exclusion (`Excluded`) |
| `python.rs` | Python's names that do I/O in part: the allowlists of `os`, `os.path`, `sys`, `time`, `logging`, the groups of one act, `pathlib.Path`, and the net of method names |
| `rust.rs` | Rust's names that do I/O in part: the allowlist of `std::env`, the clocks, `std::path::Path` and the net of `Path` method names, and `extern` blocks as what cannot be read |
| `table.rs` | Rotproof's table of what does I/O wholly, which a project cannot change: Python's modules, Node's modules and Rust's rows (`std::fs`, `std::net`, `std::process`, `std::io`) |
| `typescript.rs` | TypeScript's globals that do I/O: the allowlist of pure ones, `process` by its member, the clocks, randomness, `console`, `process.argv`, and `eval` and `Function` as unreadable |

| Module of `crates/domain/src/rust/` | Content |
|---|---|
| `bodies.rs` | The body of each function of a Rust file outside its tests, from the scanner's tokens, with the names a string takes (`"{name}"`) as names |
| `macros.rs` | The macros and the attributes of a Rust file: the `derives` of its enums, `invocations`, the macros whose calls or bodies hold a word (`calls_holding`, `macros_holding`), and `attributes` |
| `outline.rs` | The outline of a Rust file from the scanner's tokens: every definition with its variants and `impl` items, the shape of each (vocabulary, trait, `impl`), `nested_impls` and `functions` |
| `own_modules.rs` | The code of a Rust file without the modules of the file itself in each path that goes through them to a name one of them binds (`self::p::X` beside `use protocol as p;` is `p::X`), which the readers of the names of other crates look for |
| `resolve.rs` | The names of a Rust crate (`Names`): its modules, what each defines and binds, and `resolve`, what a path stands for: an item, a module, an outside crate, or what cannot be told |
| `scan.rs` | The scanner of a Rust file: its comments, the code alone with literals blanked (`code`), its tokens (`tokens`), and where an item ends among them (`item_end`) |
| `test_code.rs` | What of a Rust file is a test: where what `#[cfg(test)]` is written on ends (`item_end` for an item), `without_tests`, `test_spans` and `test_modules` |

| Module of `crates/application/src/` | Content |
|---|---|
| `lib.rs` | The layer's role, and its modules |
| `approvals.rs` | The approvals file, read from the tree, and `rotproof approve`: entries added for forbidden imports and copies kept, unmatched ones removed (`--prune`), the file written back as it was; what the checks of the layers found (`LayerChecks`, read by `check` too) |
| `baseline.rs` | The baseline file, read from the tree, and `rotproof baseline`: every violation no approval covers written once, entries that match nothing removed (`--prune`) |
| `bundle.rs` | Reading `docs/knowledge/` from the tree |
| `check.rs` | `rotproof check`: every check run against one repository, each with its floor, what each found under its heading, and for a project with parts each code check run on every part |
| `commands.rs` | `protocol::inbound::Commands` implemented: each command opens the project at its root through the `Machine` `composition` passes in, and runs its use case |
| `create.rs` | `rotproof create`: makes the layers, records skeleton, entry files and manifests a project lacks and completes the declaration; for an upgrade, the same without layers |
| `tree.rs` | Reading a project's files through `Tree`: exact names, where an import lands (`Resolver`), the code of a layer that is no test (`program_files`), `Seen`, `Masked`, `per_view` |
| `code.rs` | Where a TypeScript import lands (`paths`, `baseUrl`, `imports` of `package.json`, a unit's package), whether on a test, the file no check reads, and what `import.meta.glob` imports |
| `declaration.rs` | Reading a project's `.config/rotproof.toml`, and the parts whose root is a file or lies in one (`file_roots`), said as the declaration's own reasons are |
| `links.rs` | Whether a link in a record resolves, read from the tree: the file it names looked up and read |
| `glob.rs` | Patterns of files expanded over the tree: `expand` walks the bases of `domain::glob::Globs` and gives the files that the patterns match |
| `follows.rs` | What a knowledge document follows, read from the tree and hashed as it is now, and the pin of `rotproof follows` |
| `environment.rs` | The environment check, read from the tree: the code of every layer but `infrastructure` and the entry file, no test, read by the reader of its language and judged by `domain` |
| `raw_html.rs` | The check of HTML written as a string, read from the tree: the code of every layer and entry file of a TypeScript project, no test; the one file `raw_html` names is approved by key |
| `raw_types.rs` | The check of raw types, read from the tree: the `protocol` layer and its levels in every unit, no test, judged by `domain::raw_types`; findings are `Forbidden` of their own rule |
| `validated_types.rs` | The check of what a port takes, read from the tree: `protocol.inbound` of a Python project, each import found as `direction::lookup` finds it; `Forbidden` of their own rule |
| `copies.rs` | The check of copies, read from the tree: the functions of the layers and the entry files of every unit of every part, judged together by `domain::copies`; `Forbidden` of their own rule |
| `inner_io.rs` | The check that the inner layers do no I/O, read from the tree and judged by `domain::inner_io`: methods of the project, packages against allowlists, `of_files` for moving code |
| `pin.rs` | The pin of Rotproof, read from the tree: manifests at the root of the project (each part) and of each unit, and the workflow; judged by `domain::pin`; `rotproof init` asks `pins` too |
| `locked.rs` | The locked-project check of a Python project, read from the tree: each unit's manifest and lock file, and the virtual environments found beside them, judged by `domain::locked` |
| `markers.rs` | The checks of the comments, read from the tree: markers, suppressions, and in Rust `unsafe` (`domain::safety`), from every code file read once |
| `index.rs` | `rotproof index`: every index file written from the frontmatter. `rotproof create` writes them by the same function: those out of date, and none when one is there only under another spelling |
| `log.rs` | `rotproof log`: the entry added to `docs/log.md` under the day the machine's clock gives, the file read and written back as it was written (its line endings and byte order mark) |
| `scaffold.rs` | `rotproof new`: a knowledge document written with its frontmatter, the area chosen from the declaration, a name taken refused; no `follows` is pinned and the index is not written |
| `project.rs` | `rotproof guide`: the guide for a stack; what the map of the project's own `AGENTS.md` has gone behind on; and whether the project has answered if its agent reads the guide |
| `finding.rs` | A finding or a warning of `rotproof check`, made from what a check found and the heading it is printed under |
| `readers.rs` | The list of who reads each shared unit, read from the tree: compared with the file by `rotproof check`, and written or taken away by `rotproof index` and `create` |
| `records.rs` | The checks of the records, read from the tree: the areas, the floor, the links of `docs/knowledge/` and the log, the log, the knowledge documents and the generated files |
| `sizes.rs` | The size of the code, read from the tree: files and lines of each layer and level per unit, entry files, `moving` and `unchecked` code, longest files, imports between layers |
| `structure.rs` | The structure check, read from the tree: the paths the rules name, the code files of the directories they list, less the tests (counted), every manifest for units; per part |
| `written.rs` | The places Rotproof writes, read from the tree: a writing command checks its own before it writes (`refuse`), and `rotproof check` names a link out of the root (`links_out`) |

| Module of `crates/application/src/init/` | Content |
|---|---|
| `mod.rs` | `rotproof init`: writing a project's declaration, or, when it exists, upgrading its files to the running version; parts one by one |
| `workspace.rs` | The units of a new declaration, drafted from the workspace of a monorepo: the file that lists the packages and the files of the project read from the tree, and what to say of them |
| `updates.rs` | One update of `domain::upgrade` applied to its file: read as the project wrote it and written back in its line endings and byte order mark, or what the update leaves to a person |
| `draft.rs` | The knowledge document of the units, drafted once for a project that declares units: the links the direction check read, the units and their area, and the index written again |
| `crossing.rs` | What an upgrade tells a project that crosses a table that changed the layers or locks it: where retired layers' code goes, what the lock asks, what `check` now fails, the pin |
| `repin.rs` | The knowledge documents that pinned the units of the declaration as Rotproof hashed them before 2.0.0-rc.5, pinned again as they are hashed now while the declaration says of them what it said then |

| Module of `crates/application/src/dependencies/` | Content |
|---|---|
| `mod.rs` | The dependencies check, read from the tree: manifests compared by `domain::dependencies` with what the code imports; `packages` and `packages_of` serve the allowlists |
| `rust.rs` | The dependencies check of a Rust project: the `[dependencies]` of each crate the direction check reads, against the crates named in its `src/`, `tests/`, `benches/`, `examples/` |
| `typescript.rs` | The dependencies check of a TypeScript project: the `package.json` of each unit against the imports of its source files and its tests (which may use `devDependencies`) |
| `python.rs` | The dependencies check of a Python project: the `pyproject.toml` of each unit against the imports of its layers, entry file, package file and tests, each placed as unit or package |
| `venv.rs` | What a `.venv` provides, from the metadata of the distributions installed in it, to word the hint of a message: never the verdict |

| Module of `crates/application/src/direction/` | Content |
|---|---|
| `mod.rs` | The direction check, read from the tree: `read` hands the declared places to each language's reader and adds cycles among shared units; gathers readers, `outside`, `unseen`, `crates`. `At` and what the three walks record alike |
| `vocabulary.rs` | What the readers share to judge a `protocol.inbound` importing its own unit's `domain` vocabularies: `outline_of`, `Landings` and `domain_crate` |
| `moving.rs` | The code in the paths `moving` lists, read from the tree: its code files, which import which, which layer places import it, and what each does that the I/O check fails |
| `python.rs` | The direction check of a Python project: every import of a `.py` file in a layer, the entry file and a unit's `__init__.py`, placed in a layer or outside; parts |
| `lookup.rs` | Where a Python module is in the project (`Lookup`): the one lookup the direction and dependencies checks share, and what makes a directory a module (`has_python`) |
| `typescript.rs` | The direction check of a TypeScript project: every import of a source file in a layer or entry file, resolved through aliases and packages, judged by place; an `enum` is one |
| `rust.rs` | The direction check of a Rust project: each dependency of a crate resolved to its path and judged by place, entry files' packages, levels inside a crate |
| `templates.rs` | The direction check of the templates of a Python project with screens: each reference in a `ui` template looked up from that `ui` and judged by the level it names, as an import is |
