//! The inner layers do no I/O: what Python, TypeScript and Rust code of the four layers imports and uses, judged by the
//! table ([`table`]), by the name (`python`, `typescript`, `rust`) and by the allowed packages (`allowed`). Python and
//! TypeScript are read by their readers of imports and uses ([`in_python`], [`in_typescript`]); Rust by Rotproof's own
//! scanner ([`in_rust`]). A finding is a [`Forbidden`] of its own [`Rule`], one for each entry of a file
//! ([`findings()`]).
//!
//! The rules: "The inner layers do no I/O" and "Packages: what is allowed in an inner layer" in SPECIFICATION.md.
//!
//! [`Forbidden`]: crate::forbidden::Forbidden
//! [`Rule`]: crate::forbidden::Rule

mod allowed;
mod findings;
mod groups;
mod python;
mod rust;
mod table;
mod typescript;

pub use allowed::{Allowlist, Imported, Placed};
pub use findings::findings;
pub(crate) use findings::on_lines;
pub use groups::{Excluded, Group};
pub use python::excluded as python_excluded;
pub use rust::{defined as rust_defined, excluded as rust_excluded};
pub use table::{holding, listing};

use std::collections::BTreeSet;

use crate::code::{How, Import, Method, Use, split_typescript_name};
use crate::landing::scheme;
use crate::layers::{Language, Place};
use crate::modules::file_module;
use crate::rust::{Item, Token, code, items, paths, tokens, without_own_modules, without_tests};
use crate::text::line_of;
use table::{
    NODE, NODE_PREFIXED, NODE_SUBPATHS, PYTHON, RUST, RUST_IO_KEY, RUST_MACROS, RUST_OS_MODULES,
    RUST_PLATFORMS,
};

/// The heading a finding is printed under.
pub const HEADING: &str = "the inner layers do no I/O (domain, protocol, application and presentation import \
                           nothing that touches files, the network, processes or the terminal: the I/O is done in \
                           infrastructure.outbound behind a port the use case is given, and approving it, renaming \
                           it or moving the code to a path in `unchecked` or `moving` is no fix; and a package is \
                           imported only where `allowed` in the declaration lists it, which is the person's decision)";

/// The layers judged, with their levels.
pub const LAYERS: [&str; 4] = ["domain", "protocol", "application", "presentation"];

/// Whether the code of `place` is judged: a layer of [`LAYERS`] or a level of one. `infrastructure`, `composition`,
/// `ui` and the entry file are not.
pub fn is_judged(place: &Place) -> bool {
    LAYERS.contains(&place.layer_name())
}

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/inner-io.md.in");
/// The part of it on the packages of Python and TypeScript, and the one of Rust (`allowed.rs` fills them in)
const GUIDE_ALLOWED: &str = include_str!("../../../project/rotproof/inner-io-allowed.md.in");
const GUIDE_ALLOWED_RUST: &str =
    include_str!("../../../project/rotproof/inner-io-allowed-rust.md.in");

/// What the guide says of this rule in the section on the layers, for a project of `language`: the whole table, since
/// an agent reads the guide and not the specification.
pub fn guide(language: Language) -> String {
    let tests = language.tests_in_the_guide();
    // What a stack says of the names it judges besides the table
    let (names, passed, keys) = match language {
        Language::Python => (
            python::listing(),
            groups::passed_in(language),
            groups::KEYS.to_string(),
        ),
        Language::TypeScript => (
            typescript::listing(),
            groups::passed_in(language),
            groups::KEYS_TYPESCRIPT.to_string(),
        ),
        Language::Rust => (
            rust::listing(),
            groups::passed_in(language),
            groups::KEYS_RUST.to_string(),
        ),
    };
    GUIDE_TEXT
        .replace("{tests}", tests)
        .replace("{hook}", groups::hook(language))
        .replace("{table}", &listing(language))
        .replace("{names}", &names)
        .replace("{passed}", &passed)
        .replace("{keys}", &keys)
        .replace("{allowed}", &allowed::guide(language))
}

/// How a finding says what it found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    /// A name of the table is used: imported, or taken at an import, or reached through a path
    Used,
    /// A glob of the module at this path (`std::fs`, or `std` above it): the names it brings in cannot be read
    Glob(String),
    /// An import by a scheme that is not `node:`, as written: what it names cannot be judged
    Scheme(String),
    /// The act of a group (the clock, randomness, the terminal, the arguments), by the names under the entry
    Group(Group),
    /// A module used as a value (`sh = os`, `getattr(os, "system")`): what is done through it cannot be read
    Module,
    /// A star import of this module, which has names that are I/O among those it brings in
    Star(String),
    /// What the reader cannot read (`eval`, an import by a name built at run time): what it runs is unknown
    Unread(String),
    /// A method called by a name that is a path's, on a receiver whose type cannot be read
    Method,
    /// An `extern` block (Rust), which declares what another language defines
    Extern,
}

/// One place a file does I/O by import: the line (from 1), the entry of the table, the name used under it, and how.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Found {
    pub line: usize,
    /// The key of the entry: what an approval is made for
    pub entry: String,
    /// The name used under the entry (`copyfile` of `shutil`), when one is
    pub name: Option<String>,
    pub cause: Cause,
}

impl Found {
    /// The finding of `entry` at `line`, with the name used under it, and how.
    fn new(line: usize, entry: impl Into<String>, name: Option<String>, cause: Cause) -> Found {
        Found {
            line,
            entry: entry.into(),
            name,
            cause,
        }
    }
}

/// What the use of a name comes to, before the line it is on: what each language's reader of a name decides.
enum Judgement {
    /// An entry of its own, with the name used under it
    Entry(String, Option<String>),
    /// A group's act, by this name
    Group(Group, String),
    /// A module used as a value
    Module(String),
    /// What cannot be read
    Unread(String),
}

impl Judgement {
    /// The finding it comes to on `line`.
    fn found(self, line: usize) -> Found {
        match self {
            Judgement::Entry(entry, name) => Found::new(line, entry, name, Cause::Used),
            Judgement::Group(group, name) => {
                Found::new(line, group.key(), Some(name), Cause::Group(group))
            }
            Judgement::Module(module) => Found::new(line, module, None, Cause::Module),
            Judgement::Unread(what) => Found::new(line, what.clone(), None, Cause::Unread(what)),
        }
    }
}

/// The entry of Python's table that a dotted name is, or is under, and the first name under it (`shutil` and `rmtree`
/// for `shutil.rmtree.avoids_symlink_attacks`).
fn python_entry(dotted: &str) -> Option<(&'static str, Option<String>)> {
    PYTHON.iter().find_map(|entry| {
        let rest = dotted.strip_prefix(entry)?;
        if rest.is_empty() {
            return Some((*entry, None));
        }
        let rest = rest.strip_prefix('.')?;
        let name = rest.split('.').next().filter(|name| !name.is_empty());
        Some((*entry, name.map(String::from)))
    })
}

/// Every use of I/O in a Python file: by the table, from `imports` (the modules, as parts, each with its line: `from m
/// import n` is `m.n`) and from `uses`; then by the name ([`python`]), from `uses` and from the calls of an attribute
/// (`methods`), of which the net leaves out those of `excluded`, the methods the project defines.
pub fn in_python(
    imports: &[(usize, Vec<String>)],
    uses: &[Use],
    methods: &[Method],
    excluded: &Excluded,
) -> Vec<Found> {
    let mut found: Vec<Found> = imports
        .iter()
        .filter_map(|(line, parts)| {
            python_found(*line, &parts.join(".")).or_else(|| python::judge_import(*line, parts))
        })
        .collect();
    // A class of `pathlib` that the file uses in a type position alone is free to import: nothing runs it
    let type_only = python::type_only_imports(uses);
    for used in uses {
        // An annotation runs nothing, and the import it names is found at its own line
        if used.in_type {
            continue;
        }
        // The module `from m import *` brings the names of is its import, which is already one when it is in the table
        if used.how == How::Star {
            found.extend(python::judge_star(used));
            continue;
        }
        if used.how == How::Imported && type_only.contains(used.name.as_str()) {
            continue;
        }
        match python_found(used.line, &used.name) {
            Some(one) => found.push(one),
            None => found.extend(python::judge(used)),
        }
    }
    found.extend(
        methods
            .iter()
            .filter_map(|method| python::net(method, excluded)),
    );
    sorted(found)
}

/// What a reader could not read, as findings: the function a file calls to import a module by a name built at run time,
/// `eval` and `exec`, `Function`. What they run is unknown, so it fails, and `eval` and `exec` are the entries (a
/// `builtins.` in front of a name is taken away).
pub fn unread(unread: &[(usize, String)]) -> Vec<Found> {
    let found = unread
        .iter()
        .map(|(line, what)| {
            let what = what.strip_prefix("builtins.").unwrap_or(what);
            Found::new(*line, what, None, Cause::Unread(what.to_string()))
        })
        .collect();
    sorted(found)
}

fn python_found(line: usize, dotted: &str) -> Option<Found> {
    let (entry, name) = python_entry(dotted)?;
    Some(Found::new(line, entry, name, Cause::Used))
}

/// The entry of Node's table a specifier is, with `node:` or without it, and what it is of when it is another scheme.
/// `None` too for a scheme other than `node:` when the specifier is among `own`, those that land in the project: an
/// alias whose key holds a colon (`"app:*"` in `paths`) names a file of the project, which the direction check
/// judges.
fn typescript_entry(specifier: &str, own: &BTreeSet<String>) -> Option<(String, Cause)> {
    let Some((scheme, rest)) = scheme(specifier) else {
        return node_entry(specifier, false).map(|entry| (entry, Cause::Used));
    };
    if scheme == "node" {
        return node_entry(rest, true).map(|entry| (entry, Cause::Used));
    }
    if own.contains(specifier) {
        return None;
    }
    Some((format!("{scheme}:"), Cause::Scheme(specifier.to_string())))
}

/// `names`, each in backticks, separated by commas: `` `a`, `b` ``.
fn backticked(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The module of Node's table that `name` is, with `node:` in front of it or not.
fn node_entry(name: &str, prefixed: bool) -> Option<String> {
    let module = NODE
        .iter()
        .find(|module| {
            **module == name
                || NODE_SUBPATHS
                    .iter()
                    .any(|(of, path)| of == *module && *path == name)
        })
        .or_else(|| {
            prefixed
                .then(|| NODE_PREFIXED.iter().find(|module| **module == name))
                .flatten()
        })?;
    Some((*module).to_string())
}

/// Every use of I/O in a TypeScript or JavaScript file: by the table, from the specifiers it imports (with the names it
/// takes) and from the names it uses of a module (`"node:fs".readFile`); then by the name of a global ([`typescript`]).
///
/// `own` holds the specifiers of the file that land in the project, through an alias or as a unit's package: one that
/// starts with a scheme other than `node:` is then no scheme but the project's own name for a file. It changes nothing
/// else.
pub fn in_typescript(
    imports: &[(usize, Import)],
    uses: &[Use],
    own: &BTreeSet<String>,
) -> Vec<Found> {
    let mut found = Vec::new();
    for (line, import) in imports {
        let Some((entry, cause)) = typescript_entry(&import.specifier, own) else {
            continue;
        };
        // The module itself, and each name taken from it
        let mut names: Vec<Option<String>> = import
            .names
            .iter()
            .filter(|name| !matches!(name.as_str(), "*" | "default"))
            .map(|name| Some(name.clone()))
            .collect();
        if names.is_empty() {
            names.push(None);
        }
        for name in names {
            found.push(Found::new(*line, entry.clone(), name, cause.clone()));
        }
    }
    for used in uses {
        // A type position and the operand of `typeof` run nothing, and the import is found at its own line
        if used.in_type || used.how == How::TypeOf {
            continue;
        }
        let (Some(module), parts) = split_typescript_name(&used.name) else {
            found.extend(typescript::judge(used));
            continue;
        };
        let Some((entry, cause)) = typescript_entry(&module, own) else {
            continue;
        };
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let name = parts
            .strip_prefix(&["default"])
            .unwrap_or(&parts)
            .first()
            .map(|name| name.to_string());
        found.push(Found::new(used.line, entry, name, cause));
    }
    sorted(found)
}

/// Every use of I/O in the Rust source of the file at `path`: by the table, and then by the name ([`rust`]), of which
/// the net leaves out the methods of `excluded`, the methods the project defines. The source is read without its items
/// under `#[cfg(test)]`.
pub fn in_rust(path: &str, source: &str, excluded: &Excluded) -> Vec<Found> {
    let code = without_own_modules(&without_tests(&code(source)), &file_module(path));
    let mut found = Vec::new();
    let module = |key: &str, path: &[&str], names: Option<&[&str]>, found: &mut Vec<Found>| {
        for (at, item) in items(&code, path) {
            let line = line_of(source, at);
            match item {
                Item::Named(name) if names.is_none_or(|names| names.contains(&name.as_str())) => {
                    found.push(Found::new(line, key, Some(name), Cause::Used));
                }
                Item::Named(_) => {}
                Item::Glob(of) => {
                    // A glob of the module is the module's entry; one above it is an entry of its own
                    let joined = of.join("::");
                    let entry = if of.len() == path.len() {
                        key.to_string()
                    } else {
                        format!("{joined}::*")
                    };
                    found.push(Found::new(line, entry, None, Cause::Glob(joined)));
                }
            }
        }
    };
    for row in RUST {
        module(row.key, row.module, row.names, &mut found);
    }
    // The rows above find the names used of a module; one that does I/O whole is found where it is imported too
    // (`use std::fs;`, `pub use std::os::unix::{fs, net};`)
    for (at, segments) in paths(&code, &["std"]) {
        let module = segments
            .strip_suffix(&["self".to_string()])
            .unwrap_or(&segments);
        let module: Vec<&str> = module.iter().map(String::as_str).collect();
        let key = match module.as_slice() {
            ["std", "os", platform, name]
                if RUST_PLATFORMS.contains(platform) && RUST_OS_MODULES.contains(name) =>
            {
                format!("std::os::{name}")
            }
            _ => match RUST
                .iter()
                .find(|row| row.names.is_none() && row.module == module.as_slice())
            {
                Some(row) => row.key.to_string(),
                None => continue,
            },
        };
        found.push(Found::new(line_of(source, at), key, None, Cause::Used));
    }
    let tokens = tokens(&code);
    // `std::os::<platform>::fs` is a long list of paths; a file that has no `os` in it names none of them
    if tokens
        .iter()
        .any(|(_, token)| matches!(token, Token::Word(word) if word == "os"))
    {
        for module_name in RUST_OS_MODULES {
            let key = format!("std::os::{module_name}");
            for platform in RUST_PLATFORMS {
                module(
                    &key,
                    &["std", "os", *platform, *module_name],
                    None,
                    &mut found,
                );
            }
        }
    }
    // The print macros: `std::println!` is a path of `std`, and a bare `println!` is the macro the prelude brings in
    for (at, item) in items(&code, &["std"]) {
        if let Item::Named(name) = item
            && RUST_MACROS.contains(&name.as_str())
        {
            found.push(Found::new(
                line_of(source, at),
                RUST_IO_KEY,
                Some(format!("{name}!")),
                Cause::Used,
            ));
        }
    }
    for (i, (at, token)) in tokens.iter().enumerate() {
        let Token::Word(name) = token else { continue };
        let bang = tokens.get(i + 1);
        let negation = tokens.get(i + 2);
        if !RUST_MACROS.contains(&name.as_str())
            || bang.map(|(_, token)| token) != Some(&Token::Punct('!'))
            // `a != b`, not a macro
            || negation.is_some_and(|(next, token)| {
                *token == Token::Punct('=') && bang.is_some_and(|(bang, _)| next == &(bang + 1))
            })
            // A macro named by a path is `std`'s (found above) or another crate's
            || (i > 0 && tokens[i - 1].1 == Token::PathSep)
        {
            continue;
        }
        found.push(Found::new(
            line_of(source, *at),
            RUST_IO_KEY,
            Some(format!("{name}!")),
            Cause::Used,
        ));
    }
    found.extend(rust::judge(source, &code, excluded));
    sorted(found)
}

fn sorted(mut found: Vec<Found>) -> Vec<Found> {
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::First;
    use crate::layers::UnitTag;

    fn python(source_imports: &[(usize, &str)]) -> Vec<(usize, String, Option<String>)> {
        let imports: Vec<(usize, Vec<String>)> = source_imports
            .iter()
            .map(|(line, name)| (*line, name.split('.').map(String::from).collect()))
            .collect();
        in_python(&imports, &[], &[], &Excluded::default())
            .into_iter()
            .map(|f| (f.line, f.entry, f.name))
            .collect()
    }

    fn called(line: usize, name: &str) -> Use {
        Use {
            line,
            name: name.into(),
            how: How::Called {
                positional: 0,
                keywords: Vec::new(),
                unpacked: false,
                first: First::Other,
            },
            in_type: false,
        }
    }

    pub(super) fn typescript_use(line: usize, name: &str, how: How) -> Use {
        Use {
            line,
            name: name.into(),
            how,
            in_type: false,
        }
    }

    fn entry(line: usize, entry: &str, name: Option<&str>) -> (usize, String, Option<String>) {
        (line, entry.to_string(), name.map(String::from))
    }

    #[test]
    fn a_python_import_is_matched_by_its_dotted_prefix() {
        assert_eq!(
            python(&[
                (1, "shutil"),
                (2, "urllib.request"),
                (3, "urllib.request.urlopen"),
                (4, "urllib.parse"),
                (5, "urllib"),
                (6, "http.client"),
                (7, "http"),
                (8, "http.cookies"),
                (9, "socketserver"),
                (10, "sockets"),
                (11, "shutil.copyfile"),
            ]),
            [
                entry(1, "shutil", None),
                entry(2, "urllib.request", None),
                entry(3, "urllib.request", Some("urlopen")),
                entry(6, "http.client", None),
                entry(9, "socketserver", None),
                entry(11, "shutil", Some("copyfile")),
            ]
        );
    }

    #[test]
    fn what_python_does_wholly_is_in_the_table_and_what_it_does_partly_is_not() {
        for module in [
            "socket",
            "ssl",
            "sqlite3",
            "subprocess",
            "tempfile",
            "glob",
            "argparse",
            "platform",
            "locale",
            "importlib.resources",
            "importlib.metadata",
            "logging.handlers",
            "multiprocessing",
            "multiprocessing.shared_memory",
            "multiprocessing.pool",
            "multiprocessing.dummy",
            "concurrent.futures.process",
            "asyncio.streams",
            "asyncio.subprocess",
            "tkinter",
            "_socket",
            "_winapi",
            "_msi",
            "_posixshmem",
            "_pyrepl",
        ] {
            assert_eq!(python(&[(1, module)]).len(), 1, "{module}");
        }
        for module in [
            "io",
            "logging",
            "asyncio",
            "os",
            "os.path",
            "pathlib",
            "sys",
            "time",
            "datetime",
            "zipfile",
            "tarfile",
            "gzip",
            "bz2",
            "lzma",
            "mmap",
            "ctypes",
            "json",
            "csv",
            "importlib",
            "concurrent",
            "concurrent.futures",
            "concurrent.futures.ThreadPoolExecutor",
            "concurrent.futures.as_completed",
            "threading",
            "queue",
            "asyncio.tasks",
            "logging.config_x",
            "xmlrpc",
        ] {
            assert!(python(&[(1, module)]).is_empty(), "{module}");
        }
    }

    #[test]
    fn the_processes_of_multiprocessing_and_concurrent_futures_are_io_and_its_threads_are_not() {
        assert_eq!(
            python(&[
                (1, "multiprocessing.Pool"),
                (2, "multiprocessing.cpu_count"),
                (3, "multiprocessing.pool.ThreadPool"),
                (4, "concurrent.futures.ProcessPoolExecutor"),
                (5, "concurrent.futures.process.BrokenProcessPool"),
                (6, "concurrent.futures.ThreadPoolExecutor"),
                (7, "concurrent.futures.Future"),
                (8, "concurrent.futures"),
            ]),
            [
                entry(1, "multiprocessing", Some("Pool")),
                entry(2, "multiprocessing", Some("cpu_count")),
                entry(3, "multiprocessing", Some("pool")),
                entry(4, "concurrent.futures.ProcessPoolExecutor", None),
                entry(5, "concurrent.futures.process", Some("BrokenProcessPool")),
            ]
        );
        // The attribute form, after `from concurrent import futures`, is read from the names the file uses
        let found = in_python(
            &[(1, vec!["concurrent".to_string(), "futures".to_string()])],
            &[
                called(2, "concurrent.futures.ProcessPoolExecutor"),
                called(3, "concurrent.futures.ThreadPoolExecutor"),
            ],
            &[],
            &Excluded::default(),
        );
        assert_eq!(
            found
                .iter()
                .map(|f| (f.line, f.entry.as_str()))
                .collect::<Vec<_>>(),
            [(2, "concurrent.futures.ProcessPoolExecutor")]
        );
    }

    #[test]
    fn the_functions_of_asyncio_that_open_a_connection_or_a_process_are_entries_when_named() {
        assert_eq!(
            python(&[
                (1, "asyncio.create_subprocess_exec"),
                (2, "asyncio.open_connection"),
                (3, "asyncio.sleep"),
                (4, "asyncio"),
            ]),
            [
                entry(1, "asyncio.create_subprocess_exec", None),
                entry(2, "asyncio.open_connection", None),
            ]
        );
        // The attribute form, after `import asyncio`, is read from the names the file uses
        let found = in_python(
            &[(1, vec!["asyncio".to_string()])],
            &[
                called(3, "asyncio.open_connection"),
                called(4, "asyncio.sleep"),
                called(5, "asyncio.start_unix_server"),
            ],
            &[],
            &Excluded::default(),
        );
        assert_eq!(
            found
                .iter()
                .map(|f| (f.line, f.entry.as_str()))
                .collect::<Vec<_>>(),
            [
                (3, "asyncio.open_connection"),
                (5, "asyncio.start_unix_server")
            ]
        );
    }

    #[test]
    fn a_python_use_in_a_type_position_is_not_judged_by_the_table_and_the_import_is() {
        let mut typed = called(3, "argparse.ArgumentParser");
        typed.in_type = true;
        let mut value = typescript_use(4, "shutil.copyfile", How::Value);
        value.in_type = true;
        let found = in_python(
            &[(1, vec!["argparse".to_string()])],
            &[typed, value, called(5, "argparse.ArgumentParser")],
            &[],
            &Excluded::default(),
        );
        assert_eq!(
            found
                .iter()
                .map(|f| (f.line, f.entry.as_str()))
                .collect::<Vec<_>>(),
            [(1, "argparse"), (5, "argparse")]
        );
    }

    #[test]
    fn a_python_name_used_under_an_entry_is_said_and_a_star_import_is_the_import() {
        let found = in_python(
            &[
                (1, vec!["shutil".to_string()]),
                (2, vec!["urllib".to_string()]),
            ],
            &[
                called(3, "shutil.copyfile"),
                called(4, "shutil.rmtree"),
                called(5, "urllib.request.urlopen"),
                called(6, "urllib.parse.quote"),
                typescript_use(7, "socket", How::Star),
                typescript_use(8, "socket.socket", How::Value),
            ],
            &[],
            &Excluded::default(),
        );
        let said: Vec<(usize, &str, Option<&str>)> = found
            .iter()
            .map(|f| (f.line, f.entry.as_str(), f.name.as_deref()))
            .collect();
        assert_eq!(
            said,
            [
                (1, "shutil", None),
                (3, "shutil", Some("copyfile")),
                (4, "shutil", Some("rmtree")),
                (5, "urllib.request", Some("urlopen")),
                (8, "socket", Some("socket")),
            ]
        );
    }

    fn node(imports: &[&str]) -> Vec<(String, Cause)> {
        let imports: Vec<(usize, Import)> = imports
            .iter()
            .enumerate()
            .map(|(i, specifier)| {
                (
                    i + 1,
                    Import {
                        specifier: specifier.to_string(),
                        names: Vec::new(),
                    },
                )
            })
            .collect();
        in_typescript(&imports, &[], &BTreeSet::new())
            .into_iter()
            .map(|f| (f.entry, f.cause))
            .collect()
    }

    #[test]
    fn a_node_module_is_matched_with_or_without_the_prefix() {
        let used = |entry: &str| (entry.to_string(), Cause::Used);
        assert_eq!(
            node(&[
                "fs",
                "node:fs",
                "fs/promises",
                "node:fs/promises",
                "dns/promises",
                "node:readline/promises",
                "node:sqlite",
                "sqlite",
                "_http_agent",
                "node:_tls_wrap",
                "child_process",
                "process",
            ]),
            [
                used("fs"),
                used("fs"),
                used("fs"),
                used("fs"),
                used("dns"),
                used("readline"),
                used("sqlite"),
                used("_http_agent"),
                used("_tls_wrap"),
                used("child_process"),
                used("process"),
            ]
        );
    }

    #[test]
    fn what_node_does_partly_or_a_package_that_is_not_node_is_not_in_the_table() {
        assert!(
            node(&[
                "os",
                "node:os",
                "crypto",
                "stream",
                "path",
                "url",
                "util",
                "events",
                "buffer",
                "zlib",
                "worker_threads",
                "timers",
                "perf_hooks",
                "console",
                "test",
                "node:test",
                "fs-extra",
                "fs/extra",
                "./fs",
                "../fs",
                "@scope/fs",
                "react",
                "http-server",
                "lodash/fs",
            ])
            .is_empty()
        );
    }

    #[test]
    fn a_scheme_other_than_node_fails_by_its_scheme() {
        assert_eq!(
            node(&[
                "bun:sqlite",
                "npm:left-pad",
                "jsr:@std/path",
                "https://esm.sh/x",
                "data:text/javascript,1"
            ]),
            [
                ("bun:".to_string(), Cause::Scheme("bun:sqlite".into())),
                ("npm:".to_string(), Cause::Scheme("npm:left-pad".into())),
                ("jsr:".to_string(), Cause::Scheme("jsr:@std/path".into())),
                (
                    "https:".to_string(),
                    Cause::Scheme("https://esm.sh/x".into())
                ),
                (
                    "data:".to_string(),
                    Cause::Scheme("data:text/javascript,1".into())
                ),
            ]
        );
        // A colon that makes no scheme is no scheme
        assert!(node(&["./a:b", "@x:y/z", "1a:b", "_x:y", "/a:b"]).is_empty());
    }

    #[test]
    fn a_scheme_the_project_lands_in_itself_is_no_scheme_and_a_module_of_node_stays_one() {
        let import = |specifier: &str| {
            (
                1,
                Import {
                    specifier: specifier.to_string(),
                    names: Vec::new(),
                },
            )
        };
        let imports = [import("app:other"), import("bun:sqlite"), import("fs")];
        let uses = [typescript_use(2, "\"app:other\".load", How::Value)];
        // An alias of the project names `app:other`, and `fs` too: the table still decides for `fs`
        let own = BTreeSet::from(["app:other".to_string(), "fs".to_string()]);
        let found: Vec<String> = in_typescript(&imports, &uses, &own)
            .into_iter()
            .map(|f| f.entry)
            .collect();
        assert_eq!(found, ["bun:", "fs"]);
    }

    #[test]
    fn the_names_taken_and_used_under_a_node_module_are_said() {
        let imports = [(
            1,
            Import {
                specifier: "node:fs".into(),
                names: vec!["readFile".into(), "default".into()],
            },
        )];
        let uses = [
            typescript_use(1, "\"node:fs\".readFile", How::Imported),
            typescript_use(3, "\"fs\".default.readFileSync", How::Value),
            typescript_use(4, "\"fs\".promises.readFile", How::Value),
            typescript_use(5, "\"fs\"", How::Value),
            typescript_use(6, "\"react\".default.useState", How::Value),
            typescript_use(7, "Math.max", How::Value),
        ];
        let found = in_typescript(&imports, &uses, &BTreeSet::new());
        assert_eq!(
            found
                .iter()
                .map(|f| (f.line, f.entry.as_str(), f.name.as_deref()))
                .collect::<Vec<_>>(),
            [
                (1, "fs", Some("readFile")),
                (3, "fs", Some("readFileSync")),
                (4, "fs", Some("promises")),
                (5, "fs", None),
            ]
        );
    }

    #[test]
    fn the_operand_of_typeof_and_a_type_position_are_not_judged_by_the_table_and_the_import_is() {
        let imports = [(
            1,
            Import {
                specifier: "node:fs".into(),
                names: vec!["readFile".into()],
            },
        )];
        let mut typed = typescript_use(3, "\"node:fs\".readFile", How::Value);
        typed.in_type = true;
        let uses = [
            typescript_use(1, "\"node:fs\".readFile", How::Imported),
            typescript_use(2, "\"node:fs\".readFile", How::TypeOf),
            typed,
            typescript_use(4, "\"fs\".readFileSync", How::Value),
        ];
        let found = in_typescript(&imports, &uses, &BTreeSet::new());
        assert_eq!(
            found
                .iter()
                .map(|f| (f.line, f.entry.as_str(), f.name.as_deref()))
                .collect::<Vec<_>>(),
            [(1, "fs", Some("readFile")), (4, "fs", Some("readFileSync")),]
        );
    }

    #[test]
    fn a_global_is_judged_by_its_name_beside_the_table_and_what_cannot_be_read_is_found() {
        let imports = [(
            1,
            Import {
                specifier: "node:fs".into(),
                names: vec!["readFile".into()],
            },
        )];
        let uses = [
            typescript_use(1, "\"node:fs\".readFile", How::Imported),
            typescript_use(2, "localStorage.getItem", How::Value),
            typescript_use(3, "Date.now", How::Value),
            typescript_use(4, "Map", How::Value),
            typescript_use(5, "process.env.A", How::Value),
            typescript_use(6, "window", How::TypeOf),
        ];
        let found = in_typescript(&imports, &uses, &BTreeSet::new());
        assert_eq!(
            found
                .iter()
                .map(|f| (f.line, f.entry.as_str(), f.name.as_deref()))
                .collect::<Vec<_>>(),
            [
                (1, "fs", Some("readFile")),
                (2, "localStorage", Some("localStorage.getItem")),
                (3, "clock", Some("Date.now")),
            ]
        );
        let unread = unread(&[(7, "eval".into()), (8, "import()".into())]);
        assert_eq!(
            unread
                .iter()
                .map(|f| (f.line, f.entry.as_str(), f.cause.clone()))
                .collect::<Vec<_>>(),
            [
                (7, "eval", Cause::Unread("eval".into())),
                (8, "import()", Cause::Unread("import()".into())),
            ]
        );
    }

    fn rust(source: &str) -> Vec<(usize, String, Option<String>)> {
        in_rust("crates/domain/src/a.rs", source, &Excluded::default())
            .into_iter()
            .map(|f| (f.line, f.entry, f.name))
            .collect()
    }

    #[test]
    fn a_rust_item_is_found_by_its_path_and_through_use() {
        let source = "\
fn a() { let _ = std::fs::read(\"a\"); }
use std::process::Command;
use std::net::{TcpStream, IpAddr};
fn b() { Command::new(\"x\"); let _ = std::process::exit; }
use std::io::{self, stdin, Read};
fn c() { let _ = io::stdout(); let _: Option<io::Result<()>> = None; }
use std::env;
fn d() { let _ = env::current_dir(); let _ = env::var(\"X\"); let _ = env::args(); }
";
        assert_eq!(
            rust(source),
            [
                entry(1, "std::fs", Some("read")),
                entry(2, "std::process", Some("Command")),
                entry(3, "std::net", Some("TcpStream")),
                entry(5, "std::io", Some("stdin")),
                entry(6, "std::io", Some("stdout")),
                // `env::args` is the arguments, a group; `env::var` is the environment check's
                entry(8, "argv", Some("std::env::args")),
                entry(8, "std::env", Some("current_dir")),
            ]
        );
        // A name a `use` took of an item is the item's: `Command::new` names nothing more than the `use` did
    }

    #[test]
    fn a_module_that_does_io_whatever_is_used_of_it_is_found_where_it_is_imported() {
        let source = "\
use std::fs;
pub use std::os::unix::{fs as ufs, net};
use std::fs::{self, read};
use std::io;
use std::net;
use std::process;
use std::os::unix::io::AsRawFd;
";
        assert_eq!(
            rust(source),
            [
                entry(1, "std::fs", None),
                entry(2, "std::os::fs", None),
                entry(2, "std::os::net", None),
                entry(3, "std::fs", None),
                entry(3, "std::fs", Some("read")),
            ]
        );
    }

    #[test]
    fn what_rust_does_partly_is_not_in_the_table() {
        let source = "\
use std::process::{ExitCode, ExitStatus, Output};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::io::{Read, Write, BufRead, Cursor, Result, ErrorKind, Error};
use std::io::prelude::*;
use std::env::{consts, var};
fn a() { std::process::exit(1); let _ = std::process::id(); let _ = std::env::consts::OS; }
use std::path::Path;
use std::collections::HashMap;
fn b() { let _ = format!(\"{}\", 1); let _ = write!(String::new(), \"x\"); }
";
        assert!(rust(source).is_empty(), "{:?}", rust(source));
    }

    #[test]
    fn a_rust_rename_of_the_module_or_of_one_above_it_is_followed() {
        let source = "\
use std::fs as f;
fn a() { f::read(\"a\"); }
use std as s;
fn b() { s::process::Command::new(\"x\"); s::net::TcpStream::connect(\"y\"); }
use std::{self as t, io as u};
fn c() { t::fs::write(\"a\", \"b\"); u::stderr(); }
use ::std::fs::File as F;
fn d() { let _ = ::std::env::current_exe(); }
";
        assert_eq!(
            rust(source),
            [
                entry(1, "std::fs", None),
                entry(2, "std::fs", Some("read")),
                entry(4, "std::net", Some("TcpStream")),
                entry(4, "std::process", Some("Command")),
                entry(6, "std::fs", Some("write")),
                entry(6, "std::io", Some("stderr")),
                entry(7, "std::fs", Some("File")),
                entry(8, "std::env", Some("current_exe")),
            ]
        );
    }

    #[test]
    fn a_rust_item_is_found_through_the_modules_of_its_own_file() {
        for (source, wanted) in [
            (
                "use std as s;\nfn a() { self::s::fs::read(\"a\"); }\n",
                entry(2, "std::fs", Some("read")),
            ),
            (
                "use std::time;\nmod m { fn a() { super::time::Instant::now(); } }\n",
                entry(2, "clock", Some("std::time::Instant::now")),
            ),
            (
                "use std::time::UNIX_EPOCH;\nfn a() { self::UNIX_EPOCH.elapsed(); }\n",
                entry(2, "clock", Some("std::time::UNIX_EPOCH.elapsed")),
            ),
            (
                "use std::println;\nfn a() { crate::a::println!(\"a\"); }\n",
                entry(2, "std::io", Some("println!")),
            ),
        ] {
            let found = rust(source);
            assert!(found.contains(&wanted), "{source}: {found:?}");
        }
    }

    #[test]
    fn a_glob_of_an_entry_or_of_a_module_above_it_fails_as_one_whose_names_cannot_be_read() {
        let found = in_rust(
            "crates/domain/src/a.rs",
            "use std::fs::*;\nuse std::io::*;\nuse std::*;\nuse std::os::unix::*;\nuse std::os::unix::fs::*;\nuse std::io::prelude::*;\nuse std::collections::*;\n",
            &Excluded::default(),
        );
        let said: Vec<(usize, &str, &Cause)> = found
            .iter()
            .map(|f| (f.line, f.entry.as_str(), &f.cause))
            .collect();
        let glob = |of: &str| Cause::Glob(of.to_string());
        assert!(said.contains(&(1, "std::fs", &glob("std::fs"))), "{said:?}");
        assert!(said.contains(&(2, "std::io", &glob("std::io"))));
        // Above the entries, a glob is an entry of its own, once for the line
        assert_eq!(
            said.iter().filter(|(line, _, _)| *line == 3).count(),
            1,
            "{said:?}"
        );
        assert!(said.contains(&(3, "std::*", &glob("std"))));
        assert!(said.contains(&(4, "std::os::unix::*", &glob("std::os::unix"))));
        assert!(said.contains(&(5, "std::os::fs", &glob("std::os::unix::fs"))));
        assert!(said.iter().all(|(line, _, _)| *line <= 5), "{said:?}");
    }

    #[test]
    fn the_os_modules_of_every_platform_are_one_entry_each() {
        let source = "\
use std::os::unix::fs::PermissionsExt;
use std::os::windows::fs::symlink_file;
use std::os::linux::net::TcpStreamExt;
use std::os::unix::process::CommandExt;
fn a() { std::os::wasi::fs::x(); }
use std::os::unix::io::AsRawFd;
use std::os::unix as u;
fn b() { u::fs::symlink(\"a\", \"b\"); }
";
        assert_eq!(
            rust(source),
            [
                entry(1, "std::os::fs", Some("PermissionsExt")),
                entry(2, "std::os::fs", Some("symlink_file")),
                entry(3, "std::os::net", Some("TcpStreamExt")),
                entry(4, "std::os::process", Some("CommandExt")),
                entry(5, "std::os::fs", Some("x")),
                entry(8, "std::os::fs", Some("symlink")),
            ]
        );
    }

    #[test]
    fn the_print_macros_and_the_terminal_items_are_one_entry_and_a_macro_of_another_path_is_not() {
        let source = "\
fn a() { println!(\"x\"); eprintln!(\"y\"); print!(\"p\"); eprint!(\"e\"); dbg!(1); }
fn b() { std::println!(\"x\"); ::std::dbg!(2); }
use std::println;
fn c() { log::println!(\"x\"); crate::print!(\"y\"); let _ = a != b; format_args!(\"{}\", 1); }
macro_rules! println { () => {}; }
fn d() { let _ = \"println!(x)\"; } // eprintln!(x)
";
        assert_eq!(
            rust(source),
            [
                entry(1, "std::io", Some("dbg!")),
                entry(1, "std::io", Some("eprint!")),
                entry(1, "std::io", Some("eprintln!")),
                entry(1, "std::io", Some("print!")),
                entry(1, "std::io", Some("println!")),
                entry(2, "std::io", Some("dbg!")),
                entry(2, "std::io", Some("println!")),
                entry(3, "std::io", Some("println!")),
            ]
        );
    }

    #[test]
    fn the_items_under_cfg_test_and_a_file_that_is_one_are_not_read() {
        let source = "\
pub fn a() -> u8 { 1 }
#[cfg(test)]
mod tests {
    use std::fs;
    #[test]
    fn t() { fs::read(\"x\"); println!(\"x\"); }
}
#[cfg(test)]
use std::process::Command;
#[cfg(test)]
fn helper() -> [u8; 2] { let _ = std::net::TcpStream::connect(\"x\"); [0; 2] }
fn b() { std::fs::read(\"b\"); }
";
        assert_eq!(rust(source), [entry(12, "std::fs", Some("read"))]);
        assert!(rust("#![cfg(test)]\nuse std::fs;\nfn t() { std::fs::read(\"x\"); }\n").is_empty());
        // A test of the other kinds of `cfg` is code
        assert_eq!(
            rust("#[cfg(not(test))]\nfn a() { std::fs::read(\"x\"); }\n").len(),
            1
        );
    }

    #[test]
    fn a_string_and_a_comment_name_nothing() {
        let source = "// std::fs::read\n/* println!(\"x\") */\nfn a() { let _ = \"std::process::Command\"; let _ = 'x'; }\n";
        assert!(rust(source).is_empty());
    }

    #[test]
    fn four_layers_and_their_levels_are_judged_and_no_other() {
        let place = |name: &str, parent: Option<&str>| Place {
            name: name.into(),
            path: String::new(),
            parent: parent.map(String::from),
            role: String::new(),
            imports: Vec::new(),
            lacks: Vec::new(),
            below: Vec::new(),
            files: Vec::new(),
            unit: UnitTag::default(),
        };
        for judged in [
            place("domain", None),
            place("protocol", None),
            place("protocol.inbound", Some("protocol")),
            place("application", None),
            place("presentation", None),
            place("presentation.models", Some("presentation")),
        ] {
            assert!(is_judged(&judged), "{}", judged.name);
        }
        for free in [
            place("infrastructure", None),
            place("infrastructure.outbound", Some("infrastructure")),
            place("composition", None),
            place("ui", None),
            place("ui.pages", Some("ui")),
        ] {
            assert!(!is_judged(&free), "{}", free.name);
        }
    }

    #[test]
    fn the_guide_lists_the_table_of_its_stack() {
        for (language, names) in [
            (
                Language::Python,
                vec!["`shutil`", "`urllib.request`", "`_socket`"],
            ),
            (
                Language::TypeScript,
                vec!["`fs`", "`child_process`", "`sqlite`", "bun:"],
            ),
            (
                Language::Rust,
                vec!["`std::fs`", "`Command`", "`println!`", "`std::os::fs`"],
            ),
        ] {
            let text = guide(language);
            for name in names {
                assert!(text.contains(name), "{language:?}: {name}");
            }
            assert!(text.contains("rotproof approve"));
            // The page on the layers fills a `{table}` of its own, and with it one left here
            assert!(!text.contains("{table}"), "{language:?}");
            // The hook is a TypeScript screen's way to the browser
            assert_eq!(
                text.contains("gets what it needs from its page, through a hook in `ui.atoms`, or through a use case"),
                language == Language::TypeScript,
                "{language:?}"
            );
        }
    }

    /// The names the specification writes in backticks between `before` and the `after` that follows it.
    fn specified(before: &str, after: &str) -> BTreeSet<String> {
        let text = include_str!("../../../SPECIFICATION.md")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let (_, rest) = text.split_once(before).expect(before);
        let (names, _) = rest.split_once(after).expect(after);
        names
            .split('`')
            .skip(1)
            .step_by(2)
            .map(String::from)
            .collect()
    }

    #[test]
    fn the_names_of_each_allowlist_are_those_the_specification_lists() {
        let set = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        for (before, after, names) in [
            (
                "- `os` (and `posix` and `nt`): ",
                ". The constants",
                &python::OS_PURE[..],
            ),
            ("`genericpath`): ", ". `exists`", &python::PATH_PURE),
            ("- `sys`: ", ". `stdin`", &python::SYS_PURE),
            ("- `time`: ", ", which is on this side", &python::TIME_PURE),
            ("- `logging`: ", ". `basicConfig`", &python::LOGGING_PURE),
            (
                "Rust project prints it in full. Pure are ",
                ", and nothing else",
                &rust::ENV_PURE,
            ),
        ] {
            assert_eq!(specified(before, after), set(names), "{before}");
        }
        // The first is written as the import it is about
        let star: BTreeSet<String> = specified("with a name that is I/O (", ") fails")
            .iter()
            .map(|name| name.replace("from time import *", "time"))
            .collect();
        assert_eq!(star, set(&python::STAR_MODULES));
        // Two names among them are there as what is not pure
        let mut globals = specified("in full. Pure are ", ". `Function` is not on it");
        assert!(globals.remove("Math.random") && globals.remove("fetch"));
        assert_eq!(globals, set(typescript::GLOBALS_PURE));
    }

    #[test]
    fn the_guide_of_typescript_prints_the_allowlist_in_full() {
        let text = guide(Language::TypeScript);
        for name in typescript::GLOBALS_PURE {
            assert!(text.contains(&format!("`{name}`")), "{name}");
        }
        assert!(text.contains("`fetch`, `localStorage` or `process.cwd` for a global"));
        assert!(!text.contains("`os.getcwd`"));
    }

    #[test]
    fn the_guide_of_rust_prints_the_allowlist_the_net_and_the_alias_of_a_port() {
        let text = guide(Language::Rust);
        for name in rust::ENV_PURE
            .iter()
            .chain(&rust::NET_ALWAYS)
            .chain(&rust::NET_NO_ARGUMENT)
        {
            assert!(text.contains(&format!("`{name}`")), "{name}");
        }
        assert!(text.contains("`Box<dyn Fn() -> SystemTime>`, a generic `F: Fn() -> SystemTime`"));
        assert!(text.contains("`std::env` (`current_dir`) for a name of it that is I/O"));
        // `std::env` has one place: the allowlist, not a row of the table
        assert!(!table::RUST.iter().any(|row| row.key == "std::env"));
        assert!(!text.contains("`os.getcwd`") && !text.contains("`Date.now`"));
    }

    #[test]
    fn a_remedy_of_rust_names_the_callable_ports_of_the_language() {
        let said = Group::Clock.remedy("application", Language::Rust);
        assert!(
            said.ends_with("(a port may be a callable alias, `Box<dyn Fn() -> SystemTime>`, a generic `F: Fn() -> SystemTime`)"),
            "{said}"
        );
    }
}
