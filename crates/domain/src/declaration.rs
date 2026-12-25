//! The project's declaration, `.config/rotproof.toml`: what it says and how it is read.
//!
//! - **The declaration is the project's.** Rotproof reads it, and writes into it only what a project lacks (a field of
//!   [`ADDED`], `files`, `declined`), each under a comment that says what the field is, and never changes a value the
//!   project wrote.
//! - **A declaration is read in two steps.** [`Declaration`] is what the file says; [`Declared`] is the declaration
//!   together with the layout it names, which fails with every reason the two do not fit.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::declaration_text::ADDED;
use crate::inner_io::Allowlist;
use crate::layers::{
    Language, Layout, NO_UI, Place, RECORDS_ONLY, STACKS, Table, known_stacks, layout, table, uis,
};
use crate::markers::TodoLink;
use crate::paths::{inside, miswritten, within};
use crate::text::quoted;
use crate::units::{self, Unit, shown, written};

/// Where a project declares its structure, from the root
pub const DECLARATION: &str = ".config/rotproof.toml";
/// What to do when the declaration is missing, with every stack: a test keeps the list equal to [`known_stacks`]
pub const MISSING: &str = "missing: .config/rotproof.toml. Write it with `rotproof init --stack <stack>` (python, \
                           typescript, rust, or none for records only) and `--ui-design atomic` or `--ui-design none` \
                           for python and typescript";
/// Which command brings a project's files into line, said the same way wherever a file or a field is missing: after an
/// upgrade of Rotproof it is `rotproof init`, which also sets `files` and says what to do by hand, and `rotproof
/// create` only otherwise
pub const INIT_OR_CREATE: &str =
    "run `rotproof init` after an upgrade of Rotproof, `rotproof create` otherwise";

/// The field of the declaration that lists the paths whose code no check reads, as a message names it.
pub const UNCHECKED: &str = "unchecked";
/// The field of the declaration that lists the paths of the code that is moving into the layers, as a message names it.
pub const MOVING: &str = "moving";

/// What every command says of a declaration that cannot be read, for `why`.
pub fn unreadable(why: &str) -> String {
    format!("{DECLARATION}: {why}")
}

/// What a project declares in `.config/rotproof.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    /// The stack of a project of one stack. Read as a string that may be left out, so that a declaration with parts,
    /// which holds none, reads: [`parse_declaration`] fails with the field it lacks when there is no part either
    #[serde(default)]
    pub stack: String,
    /// The areas the records are grouped by, in this order. Required, so a declaration written before areas existed
    /// fails with the field it lacks rather than with every record's tag
    pub areas: Vec<String>,
    /// The UI, which picks the layers of the screens: one of [`uis`] of the stack. Required with a stack that has
    /// layers, and `rotproof create` adds it ([`ADDED`]); never set for a repository of records only. Read as optional
    /// so that a declaration without it reaches the check that names it, rather than failing to read
    #[serde(default, rename = "ui_design")]
    pub ui: Option<String>,
    #[serde(default)]
    pub absent: Vec<String>,
    #[serde(default)]
    pub unchecked: Vec<String>,
    /// Paths of the project's own code that is not in a layer yet. Rotproof does not check it, as it does not check
    /// `unchecked`, and no deadline is set for it; it is a field of its own because `unchecked` is for what is never
    /// moved (generated or vendored code), and what is still to move is counted. Optional, and never written by
    /// `rotproof create`
    #[serde(default)]
    pub moving: Vec<String>,
    /// How the reference of an issue is written in a comment that keeps the first marker of the marker check, one of
    /// [`TodoLink::KNOWN`]. Optional, and never written by `rotproof init` or `rotproof create`: absent, every marker
    /// fails. Read as a string so that an unknown value reaches the check that names it. A declaration that holds the
    /// key fails to read in a Rotproof that lacks it, as it does for any field it does not know
    #[serde(default)]
    pub todo_link: Option<String>,
    /// The most approvals, entries of the approvals file (`approvals.rs`), the project holds: `rotproof check` fails
    /// above it. Optional, and never written by `rotproof init` or `rotproof create`: absent, there is no limit.
    /// Raising it is the project's decision, which shows in the diff of this file
    #[serde(default)]
    pub approved_max: Option<u32>,
    /// The one file, from the root, that may put a string into the page as HTML (`raw_html.rs`), once it is approved
    /// as it is. Optional, and never written by `rotproof init` or `rotproof create`: absent, no file may. One path
    /// and never a list, so that a second place shows in the diff of this file
    #[serde(default)]
    pub raw_html: Option<String>,
    /// The project's own raw types, by the full name its code writes (`raw_types.rs`): a type of a library that holds
    /// any value, which the `protocol` layer may not write as it may not write `Any`. In Python the dotted name an
    /// import resolves to (`pydantic.JsonValue`), in TypeScript the specifier of the import and the export
    /// (`type-fest.JsonValue`), in Rust the path of the item (`serde_json::Value`). Optional, and never written by
    /// `rotproof init` or `rotproof create`: absent, only the raw types of the language fail. `None` and an empty
    /// list are told apart, so that the field in a project with no code fails however it is written
    #[serde(default)]
    pub raw_types: Option<Vec<String>>,
    /// The kinds of type that check their fields when a value is made (`validated_types.rs`), which a port of
    /// `protocol.inbound` takes: a base class or a decorator, by the dotted name an import resolves to
    /// (`pydantic.BaseModel`). Python only. Optional, and never written by `rotproof init` or `rotproof create`: which
    /// kind checks is the user's to say. Absent, no class is of such a kind
    #[serde(default)]
    pub validated_types: Option<Vec<String>>,
    /// The version of Rotproof the project's files are up to (`upgrade.rs`). `None` is the first release; only
    /// `rotproof init` writes it
    #[serde(default)]
    pub files: Option<String>,
    /// The updates of the project's files it declines, by name (`upgrade.rs`)
    #[serde(default)]
    pub declined: Vec<String>,
    /// What the declaration says of the dependencies the manifests list (`dependencies.rs`): the distribution each
    /// import of Python is of, and the dependencies the code uses without importing them. Optional, and never written
    /// by `rotproof init` or `rotproof create`
    #[serde(default)]
    pub dependencies: DependenciesDeclaration,
    /// The units the code is made of, each a `[[unit]]` table. None: the whole project is one unit. Read as the file
    /// says, and checked against the layout in [`Declared::new`]
    #[serde(default, rename = "unit")]
    pub units: Vec<UnitDeclaration>,
    /// The parts of a repository whose code is in more than one stack, each a `[[part]]` table: a project of one stack
    /// inside the repository. None: the whole repository is one project, of the `stack` at the top. Checked against
    /// the layouts in [`Declared::new`]
    #[serde(default, rename = "part")]
    pub parts: Vec<PartDeclaration>,
}

/// One `[[part]]` of the declaration: a project of one stack inside the repository, with the fields a project of one
/// stack holds at the top of the declaration that name a layer or belong to its stack.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartDeclaration {
    /// The directory, from the root, where the part starts, written as `unchecked` writes a path; `.` is the root
    pub root: String,
    /// Read as a string that may be left out, so that a part with no stack is refused with its root named
    #[serde(default)]
    pub stack: String,
    /// As `ui_design` at the top
    #[serde(default, rename = "ui_design")]
    pub ui: Option<String>,
    #[serde(default)]
    pub absent: Vec<String>,
    /// The part's own `raw_html`, from the root of the repository
    #[serde(default)]
    pub raw_html: Option<String>,
    #[serde(default)]
    pub raw_types: Option<Vec<String>>,
    #[serde(default)]
    pub validated_types: Option<Vec<String>>,
    #[serde(default)]
    pub dependencies: DependenciesDeclaration,
    /// The units the part is made of, each a `[[part.unit]]` table. None: the whole part is one unit
    #[serde(default, rename = "unit")]
    pub units: Vec<UnitDeclaration>,
}

/// What is wrong with the `[dependencies]` of a declaration of a stack with code: `imports` is Python's, since an
/// import and a dependency are one name in the others, and a name is written once as the manifest lists it.
fn dependency_problems(declaration: &Declaration) -> Vec<String> {
    let dependencies = &declaration.dependencies;
    let mut found = Vec::new();
    if declaration.stack != "python" && !dependencies.imports.is_empty() {
        found.push(format!(
            "{DECLARATION}: imports under [dependencies] says which distribution a Python import is of, and the {} \
             stack imports a package by the name its manifest lists: take it out",
            declaration.stack
        ));
    }
    for (name, distribution) in &dependencies.imports {
        if name.is_empty() || name.split('.').any(str::is_empty) || distribution.trim().is_empty() {
            found.push(format!(
                "{DECLARATION}: imports under [dependencies] maps {name:?} to {distribution:?}: write an import name \
                 (dotted when it is a package below another, as in google.cloud.storage) and the distribution that \
                 provides it"
            ));
        }
    }
    for name in &dependencies.without_import {
        if name.trim().is_empty() {
            found.push(format!(
                "{DECLARATION}: without_import under [dependencies] lists an empty name: write the name the \
                 manifest lists"
            ));
        }
    }
    found
}

/// The `[dependencies]` table of the declaration: what the manifests and the tree cannot say, which the check of the
/// dependencies reads (`dependencies.rs`). The verdict is decided from this and the tree alone.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependenciesDeclaration {
    /// Python only: the distribution each import is of, by the name the code imports (`dotenv = "python-dotenv"`).
    /// A name may be dotted, and covers the modules below it (`google.cloud.storage`). An import that is not here is of
    /// the distribution named like its first part
    #[serde(default)]
    pub imports: std::collections::BTreeMap<String, String>,
    /// The dependencies the code uses without importing them, by the name the manifest lists: a package another one
    /// loads (`openpyxl` for `pandas`), a driver chosen by name, a `-sys` crate. They are never unused
    #[serde(default)]
    pub without_import: Vec<String>,
    /// The packages the inner layers may import, by the layer or level that may (`domain`, `presentation.models`), as
    /// the manifest lists them: a person's decision, which `rotproof create` writes only for the package of a kind of
    /// `validated_types`, for `protocol.inbound` (`inner_io/allowed.rs`). Python and
    /// TypeScript only
    #[serde(default)]
    pub allowed: BTreeMap<String, Allowed>,
}

/// What a key of `allowed` holds. It is a list of names; the other two shapes are read only so that the declaration
/// is refused with how to write it, as an `entry` that is a string is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Allowed {
    Names(Vec<String>),
    /// What TOML makes of `presentation.models = [...]` written without quotes: the table `models` in the table
    /// `presentation`
    Table(BTreeMap<String, Allowed>),
    /// Anything else (a string, a number, a list of numbers)
    Other(toml::Value),
}

/// One `[[unit]]` of the declaration: a part of the code that holds the layers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDeclaration {
    /// What the unit is called: the prefix of a crate's name in Rust, and in Python the name its package is imported as
    pub name: String,
    /// The directory, from the root, where its layers sit: `.` for the root
    pub path: String,
    /// Whether any unit may import it
    #[serde(default)]
    pub shared: bool,
    /// The files the program starts from, when the unit is an app: an array of paths, even for one
    #[serde(default)]
    pub entry: Entries,
    /// The directory, from the root, where the unit's manifest is: its `path` when it says none
    #[serde(default)]
    pub root: Option<String>,
    /// The layers and levels the unit does not have, as the top-level `absent` names them for a project of one unit
    #[serde(default)]
    pub absent: Vec<String>,
    /// The packages the unit's inner layers may import besides those the project allows (`[dependencies]`): added to
    /// them for this unit's code
    #[serde(default)]
    pub allowed: BTreeMap<String, Allowed>,
}

/// The `entry` of a unit: an array of paths, which is the one way to write it. A string reads as `One` only so that the
/// declaration can be refused with how to write it (`entry = ["x"]`), naming the unit, as `Unit` does; a project
/// would otherwise hold two ways to write one thing, and a document that follows the units would fail when one was
/// changed for the other.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Entries {
    One(String),
    Many(Vec<String>),
}

impl Default for Entries {
    fn default() -> Self {
        Entries::Many(Vec::new())
    }
}

impl Entries {
    /// The paths, in the order they are written.
    pub fn to_vec(&self) -> Vec<String> {
        match self {
            Entries::One(path) => vec![path.clone()],
            Entries::Many(paths) => paths.clone(),
        }
    }
}

/// What a knowledge document that follows the units is hashed on (`follows.rs`): the `[[unit]]` tables of the
/// declaration, or the `[[part.unit]]` tables of every part (`in_parts`), as what they say and not as they are written.
/// Each unit is a block of lines, `key = value`, of every field it has, the blocks in the order of the names of the
/// units: a path as it is compared (`.` and a `/` at its end as `units::written` reads them), the root a unit leaves
/// out as the path it defaults to, and the strings of `absent`, `entry` and each list of `allowed` as sets, in order.
/// A unit of a part says which part it is of, by its root, so that one moved to another part is another unit. `None`
/// when there is no unit there.
pub fn units_followed(declaration: &Declaration, in_parts: bool) -> Option<String> {
    let mut blocks: Vec<(&str, String)> = if in_parts {
        declaration
            .parts
            .iter()
            .flat_map(|part| {
                part.units
                    .iter()
                    .map(|unit| followed_unit(unit, Some(&part.root)))
            })
            .collect()
    } else {
        declaration
            .units
            .iter()
            .map(|unit| followed_unit(unit, None))
            .collect()
    };
    if blocks.is_empty() {
        return None;
    }
    blocks.sort();
    let blocks: Vec<String> = blocks.into_iter().map(|(_, block)| block).collect();
    Some(blocks.join("\n"))
}

/// One unit as [`units_followed`] writes it, with its name, which the blocks are ordered by; `part` is the root of
/// the part it is of, as written.
fn followed_unit<'a>(unit: &'a UnitDeclaration, part: Option<&str>) -> (&'a str, String) {
    // Every field, named, so that a field added to a unit does not compile until it is said here how it is followed
    let UnitDeclaration {
        name,
        path,
        shared,
        entry,
        root,
        absent,
        allowed,
    } = unit;
    let path = written(path);
    let root = root.as_deref().map_or(path.clone(), written);
    let mut lines = vec![
        if part.is_some() {
            "[[part.unit]]"
        } else {
            "[[unit]]"
        }
        .to_string(),
        format!("name = {}", quoted(name)),
    ];
    if let Some(part) = part {
        lines.push(format!("part = {}", quoted(&written(part))));
    }
    lines.push(format!("path = {}", quoted(&path)));
    lines.push(format!("root = {}", quoted(&root)));
    lines.push(format!("shared = {shared}"));
    // A path written as a string is not the array of it: the declaration refuses it, naming the array
    let entry = match entry {
        Entries::One(path) => quoted(path),
        Entries::Many(paths) => as_set(paths),
    };
    lines.push(format!("entry = {entry}"));
    lines.push(format!("absent = {}", as_set(absent)));
    for (key, value) in allowed {
        lines.push(format!(
            "allowed.{} = {}",
            quoted(key),
            followed_allowed(value)
        ));
    }
    (name, lines.join("\n"))
}

/// The strings of `list` in order, each once, as an array on a line.
fn as_set(list: &[String]) -> String {
    let set: BTreeSet<String> = list.iter().map(|item| quoted(item)).collect();
    format!("[{}]", set.into_iter().collect::<Vec<_>>().join(", "))
}

/// A value of `allowed` as [`units_followed`] writes it: a list of names as a set, and the shapes the declaration
/// refuses each in a form of its own, so that one is never the same as a list.
fn followed_allowed(value: &Allowed) -> String {
    match value {
        Allowed::Names(names) => as_set(names),
        Allowed::Table(table) => {
            let fields: Vec<String> = table
                .iter()
                .map(|(key, value)| format!("{} = {}", quoted(key), followed_allowed(value)))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
        Allowed::Other(value) => format!("({value})"),
    }
}

/// What is wrong with a list of areas. An area becomes a heading, so it has text, no space at either end, and no other
/// area differs from it only in case.
pub fn area_problems(areas: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (i, area) in areas.iter().enumerate() {
        if area.trim().is_empty() {
            found.push(format!("{DECLARATION}: areas has an empty area"));
        } else if area.trim() != area {
            found.push(format!(
                "{DECLARATION}: areas has {area:?}, with a space at one end"
            ));
        } else if area.contains(['\n', '\r']) {
            // A heading is one line: the rest would become text, or a heading of its own
            found.push(format!(
                "{DECLARATION}: areas has {area:?}, on more than one line: an area is one heading"
            ));
        }
        if let Some(earlier) = areas[..i]
            .iter()
            .find(|earlier| earlier.to_lowercase() == area.to_lowercase())
        {
            found.push(format!(
                "{DECLARATION}: areas has {earlier:?} and {area:?}, two names for one heading"
            ));
        }
    }
    found
}

/// The declaration `text` holds, or why it cannot be read.
pub fn parse_declaration(text: &str) -> Result<Declaration, String> {
    let declaration: Declaration = toml::from_str(text).map_err(|e| {
        let why = e.message().to_string();
        // A field an older Rotproof wrote under another name: the upgrade renames it
        if why.starts_with("unknown field `ui`,") {
            return format!("{why}: {RENAMED_UI}");
        }
        // The stack is the first field a declaration lacks, as it was when it was required
        if why == MISSING_AREAS && names_no_stack(text) {
            return MISSING_STACK.to_string();
        }
        // A field a newer Rotproof requires: the upgrade is not to look the field up
        match ADDED
            .iter()
            .find(|f| why == format!("missing field `{}`", f.name))
        {
            Some(_) => missing_field(&why),
            None => why,
        }
    })?;
    if declaration.stack.is_empty() && declaration.parts.is_empty() && names_no_stack(text) {
        return Err(MISSING_STACK.to_string());
    }
    Ok(declaration)
}

const MISSING_STACK: &str = "missing field `stack`";
const MISSING_AREAS: &str = "missing field `areas`";

/// Whether the declaration `text` names neither a `stack` nor a `[[part]]`: what a project must do, one of the two.
fn names_no_stack(text: &str) -> bool {
    toml::from_str::<toml::Table>(text)
        .is_ok_and(|table| !table.contains_key("stack") && !table.contains_key("part"))
}

/// What a declaration that still names the field `ui` says: it is `ui_design` from 2.0.0-rc.2, and the upgrade renames
/// it
pub const RENAMED_UI: &str = "the field ui is named ui_design from Rotproof 2.0.0-rc.2: run `rotproof init`, which renames it";

/// What a declaration that lacks a field of [`ADDED`] says: which command adds it. A declaration written by an older
/// Rotproof lacks one, and `rotproof create` adds it but does not set `files` nor say what the upgrade asks of the
/// project by hand, so the upgrade is `rotproof init`. The declaration cannot tell the two cases apart when it cannot
/// be read, so the words are those of every other file that is missing.
fn missing_field(why: &str) -> String {
    format!("{why}: {INIT_OR_CREATE}; either adds it")
}

/// The paths of `list`, as compared: without a `/` at the end.
fn compared(list: &[String]) -> impl Iterator<Item = &str> {
    list.iter().map(|path| path.trim_end_matches('/'))
}

/// A layer that holds only its levels, with every one of them in the `absent` of a unit and the layer itself not: the
/// layer would be made as a directory with nothing in it, and `rotproof create` would list it as missing. The layer is
/// what is absent, and one way to say so, as `rotproof check` pins a unit's table on what it says, so the declaration
/// is refused and says which to write.
fn levels_without_their_layer(units: &[Unit], places: &[Place]) -> Vec<String> {
    let mut found = Vec::new();
    for unit in units {
        let own = || places.iter().filter(|p| p.unit.name == unit.name);
        for layer in own().filter(|p| p.is_layer() && !unit.absent.contains(&p.name)) {
            let mut levels = own().filter(|p| p.parent.as_ref() == Some(&layer.name));
            if levels.clone().next().is_some() && levels.all(|p| unit.absent.contains(&p.name)) {
                let name = &layer.name;
                let whose = if unit.declared {
                    format!("unit {:?} names", unit.name)
                } else {
                    "absent names".to_string()
                };
                found.push(format!(
                    "{DECLARATION}: {whose} every level of {name} in absent, but not {name} itself, which holds only \
                     its levels: list {name}, so that it is not made as a directory with nothing in it"
                ));
            }
        }
    }
    found
}

/// A project with screens that lists both `ui` and `presentation` in its `absent` has none: that is what
/// `ui_design = "none"` says, and a second way to write it would let two declarations of one project differ. Only the
/// `absent` of a project without units is judged: a unit has no `ui_design` of its own, so a unit with no screens in a
/// project that has them says so in its `absent`.
fn screens_absent(declaration: &Declaration, layout: &Layout) -> Option<String> {
    let lists = |name: &str| declaration.absent.iter().any(|a| a == name);
    (declaration.units.is_empty() && layout.ui != NO_UI && lists("ui") && lists("presentation")).then(|| {
        format!(
            "{DECLARATION}: absent lists both ui and presentation, which leaves the project no screens: declare \
             ui_design = \"none\" and take them out of absent"
        )
    })
}

/// What the units list in `absent` that is no place of theirs: a name the layout does not have is a problem, added to
/// `found`, and one the declared UI leaves out is kept, as [`Declared::left_out`] says, each once, in the order of the
/// units and of their `absent`.
fn absent_without_place(
    declaration: &Declaration,
    layout: &Layout,
    units: &[Unit],
    places: &[Place],
    found: &mut Vec<String>,
) -> Vec<(String, String)> {
    let mut left_out: Vec<(String, String)> = Vec::new();
    for unit in units {
        for name in unit
            .absent
            .iter()
            .filter(|name| !places.iter().any(|p| &p.name == *name))
        {
            if !layout.leaves_out(name) {
                found.push(if unit.declared {
                    format!(
                        "{DECLARATION}: unit {:?} names {name:?} in absent, which the {} layout does not have",
                        unit.name, declaration.stack
                    )
                } else {
                    format!(
                        "{DECLARATION}: absent names {name:?}, which the {} layout does not have",
                        declaration.stack
                    )
                });
            } else if !left_out.contains(&(unit.name.clone(), name.clone())) {
                left_out.push((unit.name.clone(), name.clone()));
            }
        }
    }
    left_out
}

/// What a declaration with parts holds at the top that is a part's: each field a project of one stack holds there that
/// names a layer or belongs to its stack, with where it goes instead.
fn held_at_the_top(declaration: &Declaration) -> Vec<String> {
    let dependencies = &declaration.dependencies;
    let held = [
        ("stack", "stack", !declaration.stack.is_empty()),
        ("ui_design", "ui_design", declaration.ui.is_some()),
        ("absent", "absent", !declaration.absent.is_empty()),
        ("raw_html", "raw_html", declaration.raw_html.is_some()),
        ("raw_types", "raw_types", declaration.raw_types.is_some()),
        (
            "validated_types",
            "validated_types",
            declaration.validated_types.is_some(),
        ),
        (
            "[dependencies]",
            "[part.dependencies]",
            !dependencies.imports.is_empty()
                || !dependencies.without_import.is_empty()
                || !dependencies.allowed.is_empty(),
        ),
        ("[[unit]]", "[[part.unit]]", !declaration.units.is_empty()),
    ];
    held.into_iter()
        .filter(|(_, _, held)| *held)
        .map(|(name, inside, _)| {
            unreadable(&format!(
                "{name} at the top, and the project declares parts: it is each part's own, so write it in the [[part]] it \
                 belongs to ({inside}) and take it out of the top"
            ))
        })
        .collect()
}

/// The root of `part` as it is compared (`.` is ""), or `None`, with the reason in `found`, when it is not written as
/// `unchecked` writes a path.
fn part_root(part: &PartDeclaration, found: &mut Vec<String>) -> Option<String> {
    let raw = part.root.as_str();
    // `.` is the root; every other path is written as `unchecked` writes one
    let why = (raw != ".")
        .then(|| miswritten(raw.trim_end_matches('/')))
        .flatten();
    match why {
        Some(why) => {
            found.push(unreadable(&format!(
                "part has root {raw:?}: {}",
                why.advice("ui or apps/web")
            )));
            None
        }
        None => Some(written(raw)),
    }
}

/// Why the stack of `part` (whose root is shown as `said`) cannot be one: none is named, or it is `none`, which has no
/// layers to make a part of. A stack Rotproof does not know is the layout's to say.
fn stack_problem(part: &PartDeclaration, said: &str) -> Option<String> {
    let known: Vec<&str> = STACKS.iter().map(|(name, _)| *name).collect();
    if part.stack.is_empty() {
        Some(unreadable(&format!(
            "part {said} has no stack: write stack = one of {}",
            known.join(", ")
        )))
    } else if part.stack == RECORDS_ONLY {
        Some(unreadable(&format!(
            "part {said} has stack = \"{RECORDS_ONLY}\", which has no layers: a part is a project of a stack with code \
             ({}); to leave its code unread, list its path in unchecked and take the part out",
            known.join(", ")
        )))
    } else {
        None
    }
}

/// What a declaration says of a part that names no `ui_design`: the part says it itself, as the top does in a project
/// of one stack, but no command adds it, so it names the values the stack offers.
fn part_without_ui(part: &PartDeclaration) -> String {
    let offered = uis(&part.stack).unwrap_or_default();
    unreadable(&format!(
        "missing field `ui_design`: a part names its UI itself, and neither `rotproof create` nor `rotproof init` adds it \
         (known for the {} stack: {})",
        part.stack,
        offered.join(", ")
    ))
}

/// `line`, a reason a part cannot be read, as the declaration says it of the part whose root is shown as `said`.
fn in_part(said: &str, line: &str) -> String {
    let lead = format!("{DECLARATION}: ");
    match line.strip_prefix(&lead) {
        Some(rest) => format!("{lead}part {said}: {rest}"),
        None => format!("part {said}: {line}"),
    }
}

/// The units that two parts name alike: what `.rotproof/readers.md` and the document of the units say of a unit is
/// by its name, so a name is one unit of the repository. Each name is said once, with the parts that declare it.
fn units_named_alike(views: &[Declared]) -> Vec<String> {
    let mut named: Vec<(&str, Vec<&str>)> = Vec::new();
    for view in views {
        let part = view.part.as_deref().unwrap_or_default();
        for unit in view.units.iter().filter(|unit| unit.declared) {
            match named.iter_mut().find(|(name, _)| *name == unit.name) {
                Some((_, parts)) => parts.push(part),
                None => named.push((&unit.name, vec![part])),
            }
        }
    }
    named
        .into_iter()
        .filter(|(_, parts)| parts.len() > 1)
        .map(|(name, parts)| {
            unreadable(&format!(
                "two units are named {name:?}, in the parts {}: the name of a unit is one of the repository, so name \
                 them apart",
                parts.join(" and ")
            ))
        })
        .collect()
}

/// The layout a declaration names, by its stack and the `ui_design` that picks the layers of its screens, or the one
/// reason it names none.
fn named_layout(declaration: &Declaration) -> Result<Layout, Vec<String>> {
    let Some(offered) = uis(&declaration.stack) else {
        return Err(vec![format!(
            "{DECLARATION}: unknown stack {:?} (known: {})",
            declaration.stack,
            known_stacks().join(", ")
        )]);
    };
    let Some(ui) = &declaration.ui else {
        return Err(vec![unreadable(&missing_field(
            "missing field `ui_design`",
        ))]);
    };
    let Some(layout) = layout(&declaration.stack, ui) else {
        return Err(vec![format!(
            "{DECLARATION}: unknown ui_design {ui:?} for the {} stack (known: {})",
            declaration.stack,
            offered.join(", ")
        )]);
    };
    Ok(layout)
}

/// A part of the repository, as another part sees it: where it starts, how a finding names it, and what a module or a
/// package of its stack is looked up by.
#[derive(Debug, Clone)]
pub struct Beside {
    /// The directory, from the root of the repository, where the part starts: "" for the root
    pub home: String,
    /// The `root` of the part as the declaration writes it (`.` for the root), which a finding names it by
    pub said: String,
    /// The language of its stack
    pub language: Language,
    /// Its units, which Python imports by the name of their directory and TypeScript by the name of their package
    pub units: Vec<Unit>,
}

impl Beside {
    /// The view `part` of a project that declares parts, as another sees it. `None` for the project itself.
    fn of(part: &Declared) -> Option<Beside> {
        Some(Beside {
            home: part.home.clone(),
            said: part.part.clone()?,
            language: part.layout.as_ref()?.language,
            units: part.units.clone(),
        })
    }
}

/// A declaration together with the layout it names. `Err` is every reason the two do not fit, for the check.
#[derive(Debug)]
pub struct Declared {
    pub declaration: Declaration,
    /// `None` for a repository that keeps records only (`stack = "none"`)
    pub layout: Option<Layout>,
    /// The units of the project, in the order it declares them: the one implicit unit when it declares none, and none
    /// for a repository of records only
    pub units: Vec<Unit>,
    /// The places of every unit, a unit's together, in the order of `units`
    pub places: Vec<Place>,
    /// What `absent` names in a layer the declared UI leaves out (`ui` with `ui_design = "none"`): it says nothing, and
    /// the structure check fails on it. It does not stop `rotproof create`, so an upgrade that adds `ui` still runs.
    /// Each is the name of the unit that lists it ("" for the implicit unit) and the name it lists
    pub left_out: Vec<(String, String)>,
    /// How a comment that keeps the first marker names its issue, from `todo_link`: `None` when it is not declared
    pub todo_link: Option<TodoLink>,
    /// The packages the inner layers may import: what the layout allows, the project's `allowed` and each unit's
    pub allowed: Allowlist,
    /// The directory, from the root of the repository, where the project this is the view of starts: "" for a project
    /// of one stack and for a part at the root, and the part's `root` otherwise. The layout, the units and the places
    /// are under it, and so is everything a project of one stack reads at its root (the manifest, the `tsconfig` files,
    /// the lock file)
    pub home: String,
    /// The roots of the parts inside this part, from the root of the repository: the code under them is theirs, so the
    /// checks of this part read none of it
    pub inner: Vec<String>,
    /// The `root` of the part this is the view of, as the declaration writes it (`.` for the root), which a finding
    /// names it by: `None` for a project that declares no part
    pub part: Option<String>,
    /// Every other part of the repository, as this part sees it: where an import that leaves the part lands
    /// ([`Declared::elsewhere`]). Empty for a project of one stack
    pub beside: Vec<Beside>,
    /// The view of each part, in the order the declaration lists them, when the project declares parts: the checks of
    /// the code run on each of these, and the declaration of the project has no layout, units or places of its own.
    /// Empty for a project of one stack, which is its own one view ([`Declared::views`])
    pub parts: Vec<Declared>,
    /// Whether the checks of this view say what the declaration says of the repository as a whole, once: how
    /// `unchecked` and `moving` are written and whether the paths they list are there. True for a project of one
    /// stack, and for the first part of a project that declares parts
    pub lists: bool,
    /// The paths of `unchecked` and of `moving` of the whole repository, whichever part each is given to: the paths
    /// an import that leaves this part may land in, and pass, as code there is no part's to read. The declaration's own
    /// for a project of one stack
    pub everywhere: Everywhere,
}

/// The paths `unchecked` and `moving` list in the whole repository, as the declaration writes them.
#[derive(Debug, Clone, Default)]
pub struct Everywhere {
    pub unchecked: Vec<String>,
    pub moving: Vec<String>,
}

impl Everywhere {
    fn of(declaration: &Declaration) -> Self {
        Everywhere {
            unchecked: declaration.unchecked.clone(),
            moving: declaration.moving.clone(),
        }
    }
}

impl Declared {
    /// The declaration with the layout or layouts it names. A declaration with parts is read part by part, each as a
    /// project of its stack that starts at the part's root, and fails with every reason any of them does.
    pub fn new(declaration: Declaration) -> Result<Self, Vec<String>> {
        if declaration.parts.is_empty() {
            Self::of_one(declaration, "", Vec::new())
        } else {
            Self::parted(declaration)
        }
    }

    /// The views the checks of the code run on: one for each part, or the project itself when it declares none.
    pub fn views(&self) -> Vec<&Declared> {
        if self.parts.is_empty() {
            vec![self]
        } else {
            self.parts.iter().collect()
        }
    }

    /// Whether the project declares parts.
    pub fn is_parted(&self) -> bool {
        !self.parts.is_empty()
    }

    /// The stacks the code of the project is in, each once: the project's own, or those of its parts in the order the
    /// declaration lists them.
    pub fn stacks(&self) -> Vec<&str> {
        let mut stacks: Vec<&str> = Vec::new();
        for view in self.views() {
            let stack = view.declaration.stack.as_str();
            if !stacks.contains(&stack) {
                stacks.push(stack);
            }
        }
        stacks
    }

    /// Whether some layer of some part is checked: not a repository of records only.
    pub fn has_layers(&self) -> bool {
        self.layout.is_some() || self.is_parted()
    }

    /// What a finding about this view starts with: `part ui: ` for a part, nothing for a project of one stack.
    pub fn said_of(&self) -> String {
        self.part
            .as_ref()
            .map_or_else(String::new, |root| format!("part {root}: "))
    }

    /// The part whose view holds the file at `path`: the innermost part whose root holds it. `None` for a project that
    /// declares no part, and for a path no part holds.
    pub fn part_of(&self, path: &str) -> Option<&Declared> {
        self.parts
            .iter()
            .filter(|part| inside(path, &part.home))
            .max_by_key(|part| part.home.len())
    }

    /// Whether `path`, from the root of the repository, lies in no part and holds none: code of the repository that no
    /// part reads, as a directory beside the parts is. Never for a project of one stack, whose root holds every path.
    pub fn in_no_part(&self, path: &str) -> bool {
        std::iter::once(self.home.as_str())
            .chain(self.beside.iter().map(|other| other.home.as_str()))
            .all(|root| !inside(path, root) && !inside(root, path))
    }

    /// The other part of the repository, of this part's stack, that holds the file or directory at `path`: the
    /// innermost part whose root holds it, when that is not this one. A path inside a part inside this one is that
    /// part's, and so is one outside this part's root that the part around it holds. `None` for a path of this part's
    /// own, for one that no part holds, and for one that a part of another stack holds, as code of two stacks does not
    /// import each other.
    pub fn elsewhere(&self, path: &str) -> Option<&Beside> {
        let holder = self
            .beside
            .iter()
            .filter(|other| inside(path, &other.home))
            .max_by_key(|other| other.home.len())?;
        // This part holds the path as well, when its root does: the nearer root is the path's part
        let own = inside(path, &self.home);
        let same_stack = self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.language == holder.language);
        ((!own || holder.home.len() > self.home.len()) && same_stack).then_some(holder)
    }

    /// `path`, from the root of the repository, as the project this is the view of reads it: from where the project
    /// starts. A part is a project that starts at its root, so a Python file of it is the module its path from there
    /// says (`apps/web/domain/m.py` is `domain.m`), and the file is read under that path, whatever the check. The path
    /// itself for a project of one stack, and for one that is not under `home`.
    pub fn in_project<'p>(&self, path: &'p str) -> &'p str {
        if self.home.is_empty() {
            return path;
        }
        path.strip_prefix(self.home.as_str())
            .and_then(|rest| rest.strip_prefix('/'))
            .unwrap_or(path)
    }

    /// A project that starts at `home` and holds the parts at `inner` inside it, read as a project of one stack.
    fn of_one(
        declaration: Declaration,
        home: &str,
        inner: Vec<String>,
    ) -> Result<Self, Vec<String>> {
        if declaration.stack == RECORDS_ONLY {
            return Self::records_only(declaration);
        }
        let layout = named_layout(&declaration)?.rooted(home);
        let table = table();
        let mut found = Vec::new();
        let units = if declaration.units.is_empty() {
            vec![Unit::implicit(&layout, &declaration.absent).at(home)]
        } else {
            if !declaration.absent.is_empty() {
                found.push(format!(
                    "{DECLARATION}: absent lists {:?}, and the project declares units: name what each unit lacks in its own absent, and take this one out",
                    declaration.absent
                ));
            }
            let (units, problems) = units::declared(
                &declaration.stack,
                &layout,
                &table,
                home,
                &declaration.units,
            );
            found.extend(problems);
            units
        };
        let places: Vec<Place> = units
            .iter()
            .flat_map(|unit| unit.places(&layout, &table))
            .collect();
        let left_out = absent_without_place(&declaration, &layout, &units, &places, &mut found);
        found.extend(levels_without_their_layer(&units, &places));
        found.extend(screens_absent(&declaration, &layout));
        found.extend(dependency_problems(&declaration));
        found.extend(crate::raw_types::problems(
            layout.language,
            declaration.raw_types.as_deref().unwrap_or_default(),
        ));
        if let Some(kinds) = &declaration.validated_types {
            found.extend(crate::validated_types::problems(layout.language, kinds));
        }
        let (allowed, problems) = Allowlist::read(&declaration, &layout, &units, &places);
        found.extend(problems);
        let todo_link = declaration.todo_link.as_deref().and_then(|value| {
            let link = TodoLink::parse(value);
            if link.is_none() {
                found.push(format!(
                    "{DECLARATION}: unknown todo_link {value:?} (known: {})",
                    TodoLink::KNOWN.join(", ")
                ));
            }
            link
        });
        if !found.is_empty() {
            return Err(found);
        }
        Ok(Declared {
            everywhere: Everywhere::of(&declaration),
            declaration,
            layout: Some(layout),
            units,
            places,
            left_out,
            todo_link,
            allowed,
            home: home.to_string(),
            inner,
            part: None,
            beside: Vec::new(),
            parts: Vec::new(),
            lists: true,
        })
    }

    /// A declaration with parts: each part read as a project of its stack that starts at its root
    /// ([`Declared::of_one`]), so that a check of a project of one stack runs on it as it is. The project itself has
    /// no layer: it holds the views of the parts, and what is the repository's alone (`areas`, `files`, `declined`,
    /// `unchecked`, `moving`, `todo_link` and `approved_max`).
    fn parted(declaration: Declaration) -> Result<Self, Vec<String>> {
        let mut found = held_at_the_top(&declaration);
        let mut roots: Vec<Option<String>> = Vec::new();
        for part in &declaration.parts {
            roots.push(part_root(part, &mut found));
        }
        let mut said_twice: Vec<&str> = Vec::new();
        for (i, root) in roots.iter().enumerate() {
            let Some(root) = root else { continue };
            let again = roots[..i].iter().flatten().any(|earlier| earlier == root);
            if again && !said_twice.contains(&root.as_str()) {
                said_twice.push(root);
                found.push(unreadable(&format!(
                    "two parts have root {:?}",
                    shown(root)
                )));
            }
        }
        let mut todo_link = None;
        if let Some(value) = declaration.todo_link.as_deref() {
            todo_link = TodoLink::parse(value);
            if todo_link.is_none() {
                found.push(format!(
                    "{DECLARATION}: unknown todo_link {value:?} (known: {})",
                    TodoLink::KNOWN.join(", ")
                ));
            }
        }
        // A path of `unchecked` or `moving` is the part's whose root holds it, the innermost: the part around it reads
        // nothing of an inner part, so it would find no code there and say the path is empty. A path no part holds,
        // or one not written as a path, goes to the first part, which says how the paths are written once
        let first = roots.iter().flatten().next().cloned();
        let owner = |path: &str| -> Option<String> {
            let path = path.trim_end_matches('/');
            miswritten(path)
                .is_none()
                .then(|| {
                    roots
                        .iter()
                        .flatten()
                        .filter(|root| inside(path, root))
                        .max_by_key(|root| root.len())
                        .cloned()
                })
                .flatten()
                .or_else(|| first.clone())
        };
        let owned = |paths: &[String], root: &str| -> Vec<String> {
            paths
                .iter()
                .filter(|path| owner(path).as_deref() == Some(root))
                .cloned()
                .collect()
        };
        let mut views: Vec<Declared> = Vec::new();
        for (part, root) in declaration.parts.iter().zip(&roots) {
            let Some(root) = root else { continue };
            let said = shown(root).to_string();
            if let Some(why) = stack_problem(part, &said) {
                found.push(why);
                continue;
            }
            let inner = roots
                .iter()
                .flatten()
                .filter(|other| *other != root && inside(other, root))
                .cloned()
                .collect();
            let one = Declaration {
                stack: part.stack.clone(),
                areas: declaration.areas.clone(),
                ui: part.ui.clone(),
                absent: part.absent.clone(),
                unchecked: owned(&declaration.unchecked, root),
                moving: owned(&declaration.moving, root),
                // Said once, above, and set on each view below
                todo_link: None,
                approved_max: declaration.approved_max,
                raw_html: part.raw_html.clone(),
                raw_types: part.raw_types.clone(),
                validated_types: part.validated_types.clone(),
                files: declaration.files.clone(),
                declined: declaration.declined.clone(),
                dependencies: part.dependencies.clone(),
                units: part.units.clone(),
                parts: Vec::new(),
            };
            match Self::of_one(one, root, inner) {
                Ok(mut view) => {
                    view.part = Some(said);
                    view.lists = views.is_empty();
                    view.todo_link = todo_link;
                    view.declaration.todo_link = declaration.todo_link.clone();
                    views.push(view);
                }
                Err(lines) => found.extend(lines.iter().map(|line| {
                    // `rotproof create` and `rotproof init` add the UI of a project of one stack from its tree, and
                    // none to a part, whose UI is the person's to name
                    if *line == unreadable(&missing_field("missing field `ui_design`")) {
                        in_part(&said, &part_without_ui(part))
                    } else {
                        in_part(&said, line)
                    }
                })),
            }
        }
        found.extend(units_named_alike(&views));
        if !found.is_empty() {
            return Err(found);
        }
        // Each part knows the others, so that what it imports of one is told from what it imports of its own
        let besides: Vec<Beside> = views.iter().filter_map(Beside::of).collect();
        let everywhere = Everywhere::of(&declaration);
        for view in &mut views {
            view.everywhere = everywhere.clone();
            view.beside = besides
                .iter()
                .filter(|other| Some(&other.said) != view.part.as_ref())
                .cloned()
                .collect();
        }
        Ok(Declared {
            everywhere,
            declaration,
            layout: None,
            units: Vec::new(),
            places: Vec::new(),
            left_out: Vec::new(),
            todo_link,
            allowed: Allowlist::default(),
            home: String::new(),
            inner: Vec::new(),
            part: None,
            beside: Vec::new(),
            parts: views,
            lists: true,
        })
    }

    /// A repository that keeps records only (`stack = "none"`) has no layers, units or code to judge: every field that
    /// says otherwise is a problem, and when none does the declaration is kept with no layout, unit or place.
    fn records_only(declaration: Declaration) -> Result<Self, Vec<String>> {
        let mut found = Vec::new();
        for (field, values) in [
            ("absent", &declaration.absent),
            (UNCHECKED, &declaration.unchecked),
            (MOVING, &declaration.moving),
        ] {
            if !values.is_empty() {
                found.push(format!(
                    "{DECLARATION}: stack = \"none\" has no layers, so {field} must be empty: {values:?}"
                ));
            }
        }
        if let Some(ui) = &declaration.ui {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no ui: take out ui_design = {ui:?}"
            ));
        }
        if let Some(link) = &declaration.todo_link {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no code to read and no todo_link: take out todo_link = {link:?}"
            ));
        }
        if let Some(path) = &declaration.raw_html {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no code to read and no raw_html: take out raw_html = {path:?}"
            ));
        }
        if let Some(names) = &declaration.raw_types {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no code to read and no raw_types: take out raw_types = {names:?}"
            ));
        }
        if let Some(names) = &declaration.validated_types {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no port to read and no validated_types: take out validated_types = {names:?}"
            ));
        }
        if let Some(max) = declaration.approved_max {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no import to approve and no approved_max: take out approved_max = {max}"
            ));
        }
        if !declaration.units.is_empty() {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no units: take out [[unit]]"
            ));
        }
        let dependencies = &declaration.dependencies;
        if !dependencies.imports.is_empty()
            || !dependencies.without_import.is_empty()
            || !dependencies.allowed.is_empty()
        {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no code, so it has no dependencies to judge: take out \
                 [dependencies]"
            ));
        }
        if !found.is_empty() {
            return Err(found);
        }
        Ok(Declared {
            everywhere: Everywhere::default(),
            declaration,
            layout: None,
            units: Vec::new(),
            places: Vec::new(),
            left_out: Vec::new(),
            todo_link: None,
            allowed: Allowlist::default(),
            home: String::new(),
            inner: Vec::new(),
            part: None,
            beside: Vec::new(),
            parts: Vec::new(),
            lists: true,
        })
    }

    /// The entry files of every unit, each as a place of its own: what the checks that read code outside the layers
    /// start from. Empty for a repository of records only, and for a stack without an entry file.
    pub fn entries(&self, table: &Table) -> Vec<Place> {
        let Some(layout) = &self.layout else {
            return Vec::new();
        };
        self.units
            .iter()
            .flat_map(|unit| unit.entry_places(layout, table))
            .collect()
    }

    /// The directories, from the root, where code is looked for: the layout's `scope`, the directories of its
    /// `also_code` (the root package's `src/` in Rust, where the entry file of a project with no unit is), then the
    /// root of each unit; each left out when another holds it, so a file is read once.
    pub fn scopes(&self) -> Vec<String> {
        let Some(layout) = &self.layout else {
            return Vec::new();
        };
        let candidates: Vec<&String> = std::iter::once(&layout.scope)
            .chain(layout.also_code.iter().map(|also| &also.scope))
            .chain(self.units.iter().map(|unit| &unit.root))
            .collect();
        let mut scopes: Vec<String> = Vec::new();
        for (i, dir) in candidates.iter().enumerate() {
            // Held by another, or the same as one before it
            let held = candidates
                .iter()
                .enumerate()
                .any(|(j, other)| (other != dir && inside(dir, other)) || (other == dir && j < i));
            if !held {
                scopes.push((*dir).clone());
            }
        }
        scopes
    }

    /// The unit a place sits in.
    pub fn unit_of(&self, place: &Place) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.name == place.unit.name)
    }

    /// Declared absent itself, or inside a layer declared absent, by the unit it sits in.
    pub fn is_absent(&self, place: &Place) -> bool {
        let absent = self
            .unit_of(place)
            .map_or(&self.declaration.absent, |unit| &unit.absent);
        absent.contains(&place.name) || place.parent.as_ref().is_some_and(|p| absent.contains(p))
    }

    /// The layers that are there, in the order of the places: no level of one, and none declared absent.
    pub fn layers(&self) -> impl Iterator<Item = &Place> {
        self.places
            .iter()
            .filter(|place| place.is_layer() && !self.is_absent(place))
    }

    /// The paths in `unchecked`, as compared: without a `/` at the end.
    pub fn unchecked(&self) -> impl Iterator<Item = &str> {
        compared(&self.declaration.unchecked)
    }

    /// The paths in `moving`, as compared: without a `/` at the end.
    pub fn moving(&self) -> impl Iterator<Item = &str> {
        compared(&self.declaration.moving)
    }

    /// The layer or level a path in `unchecked` or `moving` holds or sits in. Such a path switches nothing off: a
    /// layer cannot be.
    pub fn overlapped(&self, path: &str) -> Option<&Place> {
        self.places
            .iter()
            .find(|p| within(&p.path, path) || within(path, &p.path))
    }

    /// Whether the file at `path` sits in a path the project lists in `unchecked`. A path that holds or sits in a layer
    /// switches nothing off, as the structure check says of it: the code in that layer is read all the same.
    pub fn is_unchecked(&self, path: &str) -> bool {
        self.is_in(self.unchecked(), path)
    }

    /// Whether the file at `path` sits in a path the project lists in `moving`, with the same limit as
    /// [`Declared::is_unchecked`]: a path that holds or sits in a layer switches nothing off.
    pub fn is_moving(&self, path: &str) -> bool {
        self.is_in(self.moving(), path)
    }

    /// Whether the file at `path` sits in a path the repository lists in `unchecked`, whichever part the path is given
    /// to, with the same limit as [`Declared::is_unchecked`]: where an import that leaves this part passes.
    pub fn is_unchecked_anywhere(&self, path: &str) -> bool {
        self.is_in(compared(&self.everywhere.unchecked), path)
    }

    /// Whether the file at `path` sits in a path the repository lists in `moving`, whichever part the path is given to,
    /// as [`Declared::is_unchecked_anywhere`] says of `unchecked`.
    pub fn is_moving_anywhere(&self, path: &str) -> bool {
        self.is_in(compared(&self.everywhere.moving), path)
    }

    /// Whether the file at `path` sits in one of `listed`, the paths of `unchecked` or of `moving`, leaving out those
    /// that hold or sit in a layer.
    fn is_in<'a>(&self, listed: impl Iterator<Item = &'a str>, path: &str) -> bool {
        listed
            .filter(|kept| self.overlapped(kept).is_none())
            .any(|kept| within(path, kept))
    }

    /// Whether `path` is, or lies in, a place the layout reads as tests: a path that is not a layer and holds tests
    /// (Python's `tests/`, at the root of the project and in the directory and the root of each unit), or a test the
    /// layout tells by its name (TypeScript's `*.test.*`, `__tests__/`). A test is no code to move into a layer.
    pub fn is_tests(&self, path: &str) -> bool {
        let Some(layout) = &self.layout else {
            return false;
        };
        let mut places = layout.not_layers_in(&layout.scope);
        for unit in &self.units {
            places.extend(layout.not_layers_in(&unit.path));
            places.extend(layout.not_layers_in(&unit.root));
        }
        places.iter().any(|place| within(path, place))
            || layout.is_test_file(path)
            // A directory the layout names for tests (`__tests__`) holds no file by this name, so ask for one in it
            || layout.is_test_file(&format!("{path}/x"))
    }

    /// Whether no check reads the file at `path`: it sits in a path of `unchecked` or of `moving`.
    pub fn is_not_checked(&self, path: &str) -> bool {
        self.is_unchecked(path) || self.is_moving(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration_text::{First, completed, declaration_text, lacking};
    use crate::declaration_upgrade::{fields, with_files};

    #[test]
    fn the_line_for_a_missing_declaration_lists_every_stack() {
        let listed = MISSING.split_once('(').unwrap().1;
        for stack in known_stacks() {
            assert!(listed.contains(stack), "{stack} is not in: {MISSING}");
        }
        // Nothing more: a stack removed from `layers/` leaves the line too
        assert_eq!(listed.matches(',').count() + 1, known_stacks().len());
    }

    #[test]
    fn a_project_with_screens_starts_with_presentation_and_may_declare_it_absent() {
        let text = declaration_text("python", "atomic");
        assert!(text.contains("\nabsent = []\n"), "{text}");
        assert!(
            text.contains("# atomic | none\nui_design = \"atomic\""),
            "{text}"
        );
        let text = text.replace("absent = []", "absent = [\"presentation\"]");
        let present = |text: &str| -> Vec<String> {
            let declared = Declared::new(parse_declaration(text).unwrap()).unwrap();
            declared
                .places
                .iter()
                .filter(|place| !declared.is_absent(place))
                .map(|place| place.name.clone())
                .collect()
        };
        let names = present(&text);
        assert!(names.contains(&"ui.pages".to_string()) && names.contains(&"ui.atoms".to_string()));
        assert!(
            !names.iter().any(|n| n.starts_with("presentation")),
            "{names:?}"
        );
        // The same project with `presentation` taken out of `absent` has it
        let kept = present(&text.replace("absent = [\"presentation\"]", "absent = []"));
        assert!(kept.contains(&"presentation.models".to_string()));
    }

    #[test]
    fn the_ui_picks_the_layers_of_the_screens() {
        let declared = |text: &str| Declared::new(parse_declaration(text).unwrap());
        let names = |declared: &Declared| -> Vec<String> {
            declared.places.iter().map(|p| p.name.clone()).collect()
        };
        let atomic = declared("stack = \"python\"\nareas = []\nui_design = \"atomic\"\n").unwrap();
        assert!(names(&atomic).contains(&"ui.pages".to_string()));
        assert!(names(&atomic).contains(&"presentation.models".to_string()));
        let none = declared("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap();
        assert!(
            !names(&none)
                .iter()
                .any(|n| n.starts_with("ui") || n.starts_with("presentation")),
            "{:?}",
            names(&none)
        );
        // Nothing imports a layer that is not there: composition loses ui and presentation
        let composition = none
            .places
            .iter()
            .find(|p| p.name == "composition")
            .unwrap();
        assert!(!composition.imports.contains(&"ui".to_string()));
        // absent naming a layer the UI leaves out reads, so an upgrade still runs, and is kept for the check to name
        let left = declared("stack = \"python\"\nareas = []\nui_design = \"none\"\nabsent = [\"ui\", \"presentation.display\"]\n")
            .unwrap();
        let names = |declared: &Declared| -> Vec<String> {
            declared
                .left_out
                .iter()
                .map(|(_, name)| name.clone())
                .collect()
        };
        assert_eq!(names(&left), ["ui", "presentation.display"]);
        assert_eq!(
            declared("stack = \"python\"\nareas = []\n").unwrap_err(),
            [
                ".config/rotproof.toml: missing field `ui_design`: run `rotproof init` after an upgrade of Rotproof, `rotproof create` otherwise; either adds it"
            ]
        );
        assert_eq!(
            declared("stack = \"rust\"\nareas = []\nui_design = \"atomic\"\n").unwrap_err(),
            [
                ".config/rotproof.toml: unknown ui_design \"atomic\" for the rust stack (known: none)"
            ]
        );
        assert!(
            declared("stack = \"none\"\nareas = []\nui_design = \"none\"\n").unwrap_err()[0]
                .contains("has no ui")
        );
    }

    #[test]
    fn todo_link_is_one_of_two_values_and_needs_code_to_read() {
        let declared = |text: &str| Declared::new(parse_declaration(text).unwrap());
        let python = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";
        assert_eq!(declared(python).unwrap().todo_link, None);
        assert_eq!(
            declared(&format!("{python}todo_link = \"number\"\n"))
                .unwrap()
                .todo_link,
            Some(TodoLink::Number)
        );
        assert_eq!(
            declared("stack = \"rust\"\nareas = []\nui_design = \"none\"\ntodo_link = \"key\"\n")
                .unwrap()
                .todo_link,
            Some(TodoLink::Key)
        );
        // Any other value fails, naming the two known ones, as an unknown ui_design does
        for value in ["Number", "issue", "", "#"] {
            assert_eq!(
                declared(&format!("{python}todo_link = {value:?}\n")).unwrap_err(),
                [format!(
                    ".config/rotproof.toml: unknown todo_link {value:?} (known: number, key)"
                )]
            );
        }
        // Not a string, or twice as bad: every reason is named
        assert!(parse_declaration(&format!("{python}todo_link = 1\n")).is_err());
        assert_eq!(
            declared(&format!(
                "{python}todo_link = \"x\"\nabsent = [\"nowhere\"]\n"
            ))
            .unwrap_err()
            .len(),
            2
        );
        // No layers, no code to read: whatever the value, it says nothing
        for value in ["number", "key", "x"] {
            let found = declared(&format!(
                "stack = \"none\"\nareas = []\ntodo_link = \"{value}\"\n"
            ))
            .unwrap_err();
            assert_eq!(found.len(), 1);
            assert!(
                found[0].contains("stack = \"none\" has no layers")
                    && found[0].contains(&format!("take out todo_link = \"{value}\"")),
                "{found:?}"
            );
        }
        // The declaration init writes does not hold it: it is documented in the specification alone
        for stack in known_stacks() {
            assert!(!declaration_text(stack, "none").contains("todo_link"));
        }
    }

    #[test]
    fn raw_html_needs_code_to_read() {
        let declared = |text: &str| Declared::new(parse_declaration(text).unwrap());
        // No layers, no code to read: the file it names is never read, so the key fails as todo_link does
        let found = declared("stack = \"none\"\nareas = []\nraw_html = \"src/ui/atoms/Raw.tsx\"\n")
            .unwrap_err();
        assert_eq!(
            found,
            [
                ".config/rotproof.toml: stack = \"none\" has no layers, so it has no code to read and no raw_html: \
              take out raw_html = \"src/ui/atoms/Raw.tsx\""
            ]
        );
        // With code, the declaration holds it, and the check of HTML written as a string reads the file
        let typescript = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n";
        assert_eq!(
            declared(&format!(
                "{typescript}raw_html = \"src/ui/atoms/Raw.tsx\"\n"
            ))
            .unwrap()
            .declaration
            .raw_html
            .as_deref(),
            Some("src/ui/atoms/Raw.tsx")
        );
    }

    #[test]
    fn raw_types_are_names_in_the_form_of_the_language_that_nothing_writes() {
        let declared = |text: &str| Declared::new(parse_declaration(text).unwrap());
        let python = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";
        assert!(declared(python).unwrap().declaration.raw_types.is_none());
        let listed = declared(&format!(
            "{python}raw_types = [\"pydantic.JsonValue\", \"typing_extensions.Any\"]\n"
        ))
        .unwrap();
        assert_eq!(
            listed.declaration.raw_types.as_deref().unwrap_or_default(),
            ["pydantic.JsonValue", "typing_extensions.Any"]
        );
        // Each in the form the language writes a name, or it could never match
        for (head, name, shape) in [
            (python, "JsonValue", "a dotted name"),
            (
                "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n",
                "JsonValue",
                "the specifier of the import",
            ),
            (
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
                "serde_json.Value",
                "a path to an item of a module",
            ),
        ] {
            let found = declared(&format!("{head}raw_types = [{name:?}]\n")).unwrap_err();
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(
                found[0].starts_with(&format!(
                    ".config/rotproof.toml: raw_types lists {name:?}, which is not {shape}"
                )),
                "{found:?}"
            );
        }
        // Not a list of strings
        assert!(parse_declaration(&format!("{python}raw_types = \"a.B\"\n")).is_err());
        assert!(parse_declaration(&format!("{python}raw_types = [1]\n")).is_err());
        // No layers, no code to read: it fails as raw_html does
        let found = declared("stack = \"none\"\nareas = []\nraw_types = [\"a.B\"]\n").unwrap_err();
        assert_eq!(
            found,
            [
                ".config/rotproof.toml: stack = \"none\" has no layers, so it has no code to read and no raw_types: \
              take out raw_types = [\"a.B\"]"
            ]
        );
        // An empty list too: the field says something of code the project does not have
        let found = declared("stack = \"none\"\nareas = []\nraw_types = []\n").unwrap_err();
        assert_eq!(
            found,
            [
                ".config/rotproof.toml: stack = \"none\" has no layers, so it has no code to read and no raw_types: \
              take out raw_types = []"
            ]
        );
        // The declaration init writes does not hold it: it is documented in the specification alone
        for stack in known_stacks() {
            assert!(!declaration_text(stack, "none").contains("raw_types"));
        }
    }

    #[test]
    fn validated_types_are_dotted_kinds_of_a_python_project_that_nothing_writes() {
        let declared = |text: &str| Declared::new(parse_declaration(text).unwrap());
        let python = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";
        assert!(
            declared(python)
                .unwrap()
                .declaration
                .validated_types
                .is_none()
        );
        let listed = declared(&format!(
            "{python}validated_types = [\"pydantic.BaseModel\"]\n"
        ))
        .unwrap();
        assert_eq!(
            listed
                .declaration
                .validated_types
                .as_deref()
                .unwrap_or_default(),
            ["pydantic.BaseModel"]
        );
        let found = declared(&format!(
            "{python}validated_types = [\"typing.TypedDict\"]\n"
        ))
        .unwrap_err();
        assert_eq!(
            found,
            [
                ".config/rotproof.toml: validated_types lists \"typing.TypedDict\", which checks nothing when a value is \
              made: name a kind that checks the fields, or take it out"
            ]
        );
        let rust = "stack = \"rust\"\nareas = []\nui_design = \"none\"\nvalidated_types = []\n";
        assert_eq!(
            declared(rust).unwrap_err(),
            [
                ".config/rotproof.toml: validated_types is read in a python project only: take it out"
            ]
        );
        for list in ["[]", "[\"pydantic.BaseModel\"]"] {
            let found = declared(&format!(
                "stack = \"none\"\nareas = []\nvalidated_types = {list}\n"
            ))
            .unwrap_err();
            assert_eq!(
                found,
                [format!(
                    ".config/rotproof.toml: stack = \"none\" has no layers, so it has no port to read and no \
                     validated_types: take out validated_types = {list}"
                )]
            );
        }
        for stack in known_stacks() {
            assert!(!declaration_text(stack, "none").contains("validated_types"));
        }
    }

    #[test]
    fn approved_max_is_a_count_that_nothing_writes() {
        let python = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";
        let max = |text: &str| parse_declaration(text).map(|declaration| declaration.approved_max);
        assert_eq!(max(python), Ok(None));
        assert_eq!(max(&format!("{python}approved_max = 3\n")), Ok(Some(3)));
        assert_eq!(max(&format!("{python}approved_max = 0\n")), Ok(Some(0)));
        // Not a count: a negative number, a string, a fraction
        for value in ["-1", "\"3\"", "1.5"] {
            assert!(
                max(&format!("{python}approved_max = {value}\n")).is_err(),
                "{value}"
            );
        }
        // The declaration init writes does not hold it: it is documented in the specification alone
        for stack in known_stacks() {
            assert!(!declaration_text(stack, "none").contains("approved_max"));
        }
        // No layers, no import to approve: whatever the count, it says nothing, so it fails as todo_link does
        for value in [0, 3] {
            let found = Declared::new(
                parse_declaration(&format!(
                    "stack = \"none\"\nareas = []\napproved_max = {value}\n"
                ))
                .unwrap(),
            )
            .unwrap_err();
            assert_eq!(
                found,
                [format!(
                    ".config/rotproof.toml: stack = \"none\" has no layers, so it has no import to approve and no \
                     approved_max: take out approved_max = {value}"
                )]
            );
        }
    }

    #[test]
    fn allowed_is_a_table_of_lists_that_nothing_writes() {
        let python = "stack = \"python\"\nareas = []\nui_design = \"atomic\"\n";
        let allowed = |text: &str| parse_declaration(text).map(|d| d.dependencies.allowed);
        assert_eq!(allowed(python), Ok(BTreeMap::new()));
        let read = allowed(&format!(
            "{python}[dependencies]\nallowed = {{ domain = [\"pydantic\"], \"presentation.models\" = [\"zustand\"] }}\n"
        ))
        .unwrap();
        assert_eq!(
            read.keys().map(String::as_str).collect::<Vec<_>>(),
            ["domain", "presentation.models"]
        );
        assert_eq!(read["domain"], Allowed::Names(vec!["pydantic".into()]));
        // A unit has its own
        let unit = parse_declaration(&format!(
            "{python}[[unit]]\nname = \"a\"\npath = \"a\"\nallowed = {{ domain = [\"attrs\"] }}\n"
        ))
        .unwrap();
        assert_eq!(
            unit.units[0].allowed["domain"],
            Allowed::Names(vec!["attrs".into()])
        );
        // An unquoted dotted key is a table in a table, and any other shape is read to be refused with its words
        let nested = allowed(&format!(
            "{python}[dependencies]\nallowed = {{ presentation.models = [\"zustand\"] }}\n"
        ))
        .unwrap();
        assert!(
            matches!(&nested["presentation"], Allowed::Table(inner) if inner.contains_key("models"))
        );
        assert!(matches!(
            allowed(&format!(
                "{python}[dependencies]\nallowed = {{ domain = 1 }}\n"
            ))
            .unwrap()["domain"],
            Allowed::Other(_)
        ));
        // Not a table of keys: the declaration cannot be read
        assert!(allowed(&format!("{python}[dependencies]\nallowed = [\"domain\"]\n")).is_err());
        // The declaration init writes does not hold it: a person decides it, and nothing drafts it
        for stack in known_stacks() {
            for ui in uis(stack).unwrap_or_else(|| vec![String::new()]) {
                assert!(
                    !declaration_text(stack, &ui).contains("allowed"),
                    "{stack} {ui}"
                );
            }
        }
    }

    #[test]
    fn a_field_create_adds_is_named_with_the_commands_that_add_it() {
        // After an upgrade the command is init, which sets `files`, and create otherwise: the declaration, which
        // cannot be read without the field, says both
        assert_eq!(
            parse_declaration("stack = \"none\"\n").unwrap_err(),
            "missing field `areas`: run `rotproof init` after an upgrade of Rotproof, `rotproof create` otherwise; \
             either adds it"
        );
        assert_eq!(
            parse_declaration("areas = []\n").unwrap_err(),
            "missing field `stack`"
        );
    }

    #[test]
    fn areas_are_distinct_headings() {
        let good: Vec<String> = ["rotproof", "記録", "Records of billing"]
            .map(String::from)
            .into();
        assert_eq!(area_problems(&good), Vec::<String>::new());
        let bad = [
            vec![""],
            vec!["  "],
            vec![" rotproof"],
            vec!["rotproof "],
            vec!["rotproof", "Rotproof"],
            vec!["rotproof", "rotproof"],
            // A heading is one line, or the rest of the area becomes a heading of its own
            vec!["injected\n# EVIL_AREA"],
            vec!["a\rb"],
        ];
        for areas in bad {
            let areas: Vec<String> = areas.into_iter().map(String::from).collect();
            assert_eq!(area_problems(&areas).len(), 1, "{areas:?}");
        }
    }

    #[test]
    fn a_file_in_a_path_listed_in_unchecked_is_skipped() {
        let declared = Declared::new(
            parse_declaration(
                "stack = \"python\"\nareas = []\nui_design = \"atomic\"\nunchecked = [\"scripts/\", \"gen\"]\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert!(declared.is_unchecked("scripts/run.py"));
        assert!(declared.is_unchecked("gen/a/b.py"));
        assert!(!declared.is_unchecked("generated/a.py"));
        assert!(!declared.is_unchecked("domain/scripts/x.py"));
    }

    #[test]
    fn a_path_in_unchecked_that_holds_or_sits_in_a_layer_skips_nothing() {
        let declared = Declared::new(
            parse_declaration(
                "stack = \"python\"\nareas = []\nui_design = \"atomic\"\nunchecked = [\"domain\", \"ui/atoms/gen/\"]\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert!(!declared.is_unchecked("domain/song.py"));
        assert!(!declared.is_unchecked("ui/atoms/gen/x.py"));
    }

    #[test]
    fn a_path_in_moving_is_not_checked_as_one_in_unchecked_is_and_is_not_the_same_field() {
        let declared = Declared::new(
            parse_declaration(
                "stack = \"python\"\nareas = []\nui_design = \"atomic\"\nunchecked = [\"gen\"]\nmoving = [\"legacy/\", \"old.py\", \"domain\"]\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert!(declared.is_moving("legacy/a/b.py"));
        assert!(declared.is_moving("old.py"));
        assert!(!declared.is_moving("legacy2/a.py"));
        // A layer is read all the same, whatever lists it
        assert!(!declared.is_moving("domain/song.py"));
        // The two fields keep their own paths, and either keeps a file out of every check
        assert!(!declared.is_unchecked("legacy/a.py") && !declared.is_moving("gen/x.py"));
        assert!(declared.is_not_checked("gen/x.py") && declared.is_not_checked("legacy/a.py"));
        assert!(!declared.is_not_checked("domain/song.py"));
        assert_eq!(
            declared.moving().collect::<Vec<_>>(),
            ["legacy", "old.py", "domain"]
        );
    }

    #[test]
    fn a_project_that_declares_no_unit_is_one_implicit_unit() {
        for (stack, ui) in [
            ("python", "atomic"),
            ("typescript", "none"),
            ("rust", "none"),
        ] {
            let declared = Declared::new(
                parse_declaration(&format!(
                    "stack = \"{stack}\"\nareas = []\nui_design = \"{ui}\"\nabsent = []\n"
                ))
                .unwrap(),
            )
            .unwrap();
            let layout = declared.layout.as_ref().unwrap();
            let [unit] = &declared.units[..] else {
                panic!("{stack}: {:?}", declared.units);
            };
            assert_eq!(unit.path, layout.scope);
            assert!(!unit.declared && unit.name.is_empty());
            // The places are those of the unit, and so those of the layout
            assert_eq!(declared.places, unit.places(layout, &table()));
            assert_eq!(declared.places.len(), layout.places(&table()).len());
            assert!(declared.places.iter().all(|p| p.unit == unit.tag()));
            // The entry is the layout's, and the code is looked for where the layout says
            let entries = declared.entries(&table());
            assert_eq!(
                entries.iter().map(|e| &e.path).collect::<Vec<_>>(),
                layout.entry.iter().collect::<Vec<_>>()
            );
            // with the directories of `also_code`: the root package's `src/` in Rust, whose `main.rs` is the entry
            let mut scopes = vec![layout.scope.clone()];
            scopes.extend(layout.also_code.iter().map(|also| also.scope.clone()));
            assert_eq!(declared.scopes(), scopes, "{stack}");
            assert_eq!(stack == "rust", scopes.len() == 2, "{stack}");
        }
        let none =
            Declared::new(parse_declaration("stack = \"none\"\nareas = []\n").unwrap()).unwrap();
        assert!(
            none.units.is_empty() && none.entries(&table()).is_empty() && none.scopes().is_empty()
        );
    }

    #[test]
    fn the_places_of_every_unit_are_kept_apart() {
        let mut declared = Declared::new(
            parse_declaration(
                "stack = \"typescript\"
areas = []
ui_design = \"none\"
",
            )
            .unwrap(),
        )
        .unwrap();
        let layout = declared.layout.clone().unwrap();
        let table = table();
        let one = declared.places.len();
        let mut billing = declared.units[0].clone();
        billing.name = "billing".into();
        billing.path = "packages/billing/src".into();
        billing.root = "packages/billing".into();
        billing.entries = vec!["apps/cli/main.ts".into()];
        let mut inside = billing.clone();
        inside.name = "inside".into();
        inside.path = "src/inside".into();
        inside.root = "src/inside".into();
        inside.entries = Vec::new();
        for unit in [&billing, &inside] {
            declared.places.extend(unit.places(&layout, &table));
        }
        declared.units.extend([billing, inside]);
        assert_eq!(declared.places.len(), 3 * one);
        // The same name in each unit
        let domains: Vec<&Place> = declared
            .places
            .iter()
            .filter(|p| p.name == "domain")
            .collect();
        assert_eq!(domains.len(), 3);
        assert!(!domains[0].is_same(domains[1]) && !domains[1].is_same(domains[2]));
        assert_eq!(domains[1].path, "packages/billing/src/domain");
        // Every unit's entries, and where code is looked for: the root of a unit that the scope holds adds nothing
        let entries = declared.entries(&table);
        assert_eq!(
            entries.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            ["src/main.tsx", "apps/cli/main.ts"]
        );
        assert!(entries[1].unit.app && entries[1].unit.name == "billing");
        assert_eq!(declared.scopes(), ["src", "packages/billing"]);
    }

    /// A declaration of a stack with `ui_design = "none"` and the `[[unit]]` tables `units`, its fields above them.
    fn with_units(stack: &str, units: &str) -> String {
        format!("stack = \"{stack}\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{units}")
    }

    const MONOREPO: &str = "[[unit]]
name = \"core\"
path = \"packages/core/src/core\"
shared = true

[[unit]]
name = \"billing\"
path = \"packages/billing/src/billing\"
root = \"packages/billing\"
absent = [\"application\"]

[[unit]]
name = \"cli\"
path = \"apps/cli/src/cli\"
entry = [\"apps/cli/__main__.py\"]
absent = [\"domain\", \"application\"]
";

    #[test]
    fn declared_units_replace_the_implicit_one_and_their_places_and_entries_flow_through_declared()
    {
        let declared =
            Declared::new(parse_declaration(&with_units("python", MONOREPO)).unwrap()).unwrap();
        let layout = declared.layout.as_ref().unwrap();
        let table = table();
        let names: Vec<&str> = declared.units.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["core", "billing", "cli"]);
        // Every unit's places, a unit's together, each in its own directory and tagged with it
        assert_eq!(declared.places.len(), 3 * layout.places(&table).len());
        for unit in &declared.units {
            let own: Vec<&Place> = declared
                .places
                .iter()
                .filter(|p| p.unit.name == unit.name)
                .collect();
            assert_eq!(own.len(), layout.places(&table).len(), "{}", unit.name);
            assert!(
                own.iter()
                    .all(|p| p.path.starts_with(&format!("{}/", unit.path)))
            );
            assert!(own.iter().all(|p| p.unit == unit.tag()));
        }
        let domains: Vec<&str> = declared
            .places
            .iter()
            .filter(|p| p.name == "domain")
            .map(|p| p.path.as_str())
            .collect();
        assert_eq!(
            domains,
            [
                "packages/core/src/core/domain",
                "packages/billing/src/billing/domain",
                "apps/cli/src/cli/domain"
            ]
        );
        assert!(declared.places.iter().any(|p| p.unit.shared));
        // The entry of the app is the only one: a unit that declares none has none, and no implicit entry is added
        let entries = declared.entries(&table);
        assert_eq!(
            entries.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            ["apps/cli/__main__.py"]
        );
        assert!(entries[0].unit.app && entries[0].unit.name == "cli");
        // Code is looked for in the scope of the layout, which a Python project has at its root
        assert_eq!(declared.scopes(), [""]);
        // What each lacks is its own: the unit that says so lacks it, and the others do not
        let absent = |unit: &str, layer: &str| {
            let place = declared
                .places
                .iter()
                .find(|p| p.unit.name == unit && p.name == layer)
                .unwrap();
            declared.is_absent(place)
        };
        assert!(
            absent("billing", "application")
                && absent("cli", "application")
                && absent("cli", "domain")
        );
        assert!(!absent("core", "application") && !absent("billing", "domain"));
        // A level is as absent as its layer
        let mut declared = declared;
        declared.units[2].absent.push("infrastructure".into());
        let level = declared
            .places
            .iter()
            .find(|p| p.unit.name == "cli" && p.name == "infrastructure.inbound")
            .unwrap();
        assert!(declared.is_absent(level));
    }

    #[test]
    fn what_a_unit_lacks_that_the_ui_leaves_out_is_kept_with_the_unit_that_lists_it() {
        let text = with_units(
            "python",
            "[[unit]]\nname = \"a\"\npath = \"a\"\nabsent = [\"ui\"]\n\n[[unit]]\nname = \"b\"\npath = \"b\"\nabsent = [\"ui\", \"presentation\"]\n",
        );
        let declared = Declared::new(parse_declaration(&text).unwrap()).unwrap();
        let kept: Vec<(&str, &str)> = declared
            .left_out
            .iter()
            .map(|(unit, name)| (unit.as_str(), name.as_str()))
            .collect();
        assert_eq!(kept, [("a", "ui"), ("b", "ui"), ("b", "presentation")]);
    }

    #[test]
    fn units_are_for_a_stack_with_layers_and_the_top_level_absent_is_for_no_unit_of_its_own() {
        let none = "stack = \"none\"\nareas = []\n[[unit]]\nname = \"a\"\npath = \"a\"\n";
        assert_eq!(
            Declared::new(parse_declaration(none).unwrap()).unwrap_err(),
            [
                ".config/rotproof.toml: stack = \"none\" has no layers, so it has no units: take out [[unit]]"
            ]
        );
        // Empty, as `rotproof init` writes it, it names nothing
        let empty = with_units("python", "[[unit]]\nname = \"a\"\npath = \"a\"\n").replace(
            "ui_design = \"none\"\n",
            "ui_design = \"none\"\nabsent = []\n",
        );
        assert!(Declared::new(parse_declaration(&empty).unwrap()).is_ok());
        // Without units it is the one unit's, as it was: the failure is the same line
        let one = "stack = \"python\"\nareas = []\nui_design = \"none\"\nabsent = [\"nowhere\"]\n";
        assert_eq!(
            Declared::new(parse_declaration(one).unwrap()).unwrap_err(),
            [
                ".config/rotproof.toml: absent names \"nowhere\", which the python layout does not have"
            ]
        );
    }

    #[test]
    fn every_level_of_a_layer_in_absent_without_the_layer_is_refused_in_a_unit_and_in_a_project_of_one()
     {
        let refused = |text: String| Declared::new(parse_declaration(&text).unwrap()).unwrap_err();
        let one = |absent: &str| {
            format!(
                "stack = \"python\"
areas = []
ui_design = \"none\"
absent = {absent}
"
            )
        };
        let unit = |absent: &str| {
            with_units(
                "python",
                &format!(
                    "[[unit]]
name = \"app\"
path = \"app\"
absent = {absent}
"
                ),
            )
        };
        let both = r#"["infrastructure.inbound", "infrastructure.outbound"]"#;
        let said = |who: &str| {
            format!(
                "{DECLARATION}: {who} every level of infrastructure in absent, but not infrastructure itself, which holds only its levels: list infrastructure, so that it is not made as a directory with nothing in it"
            )
        };
        assert_eq!(refused(one(both)), [said("absent names")]);
        assert_eq!(refused(unit(both)), [said("unit \"app\" names")]);
        // The layer itself, with or without its levels, a level but not the other, and the layer's own levels of
        // another unit: each reads, and the layer is absent in the first two
        for ok in [
            r#"["infrastructure"]"#,
            r#"["infrastructure", "infrastructure.inbound", "infrastructure.outbound"]"#,
            r#"["infrastructure.inbound"]"#,
            r#"["protocol.inbound", "domain"]"#,
        ] {
            assert!(
                Declared::new(parse_declaration(&one(ok)).unwrap()).is_ok(),
                "{ok}"
            );
            assert!(
                Declared::new(parse_declaration(&unit(ok)).unwrap()).is_ok(),
                "{ok}"
            );
        }
        // A unit is judged by its own absent: another that lists the layer does not excuse it
        let two = with_units(
            "python",
            &format!(
                "[[unit]]
name = \"a\"
path = \"a\"
absent = [\"infrastructure\"]

[[unit]]
name = \"b\"
path = \"b\"
absent = {both}
"
            ),
        );
        let said = refused(two);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("unit \"b\" names every level of infrastructure"));
    }

    #[test]
    fn fields_added_to_a_declaration_with_units_go_above_them() {
        let text = format!("stack = \"python\"\nui_design = \"none\"\n\n{MONOREPO}");
        assert_eq!(lacking(&text), Some(vec!["areas"]));
        let (text, added) = completed(&text, &[("areas", First::List(vec!["a".into()]))]);
        assert_eq!(added, ["areas = [\"a\"]"]);
        let declaration = parse_declaration(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(declaration.areas, ["a"]);
        assert_eq!(declaration.units.len(), 3);
        let (text, added) = with_files(&text, "2.0.0").unwrap();
        assert_eq!(added, ["files = \"2.0.0\"", "declined = []"]);
        let declaration = parse_declaration(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(declaration.files.as_deref(), Some("2.0.0"));
        assert_eq!(declaration.units.len(), 3);
        // A unit is not read by the upgrade, which reads the fields above them
        assert_eq!(fields(&text).unwrap().absent, Vec::<String>::new());
    }

    #[test]
    fn screens_with_both_their_layers_absent_are_no_screens_and_fail() {
        let declared = |absent: &str| {
            Declared::new(
                parse_declaration(&format!(
                    "stack = \"typescript\"\nareas = []\nui_design = \"atomic\"\nabsent = {absent}\n"
                ))
                .unwrap(),
            )
        };
        let why = declared("[\"ui\", \"presentation\"]").unwrap_err();
        assert_eq!(
            why,
            [
                ".config/rotproof.toml: absent lists both ui and presentation, which leaves the project no screens: \
                 declare ui_design = \"none\" and take them out of absent"
            ]
        );
        // Either alone is a project with screens that lacks one of them
        assert!(declared("[\"ui\"]").is_ok());
        assert!(declared("[\"presentation\"]").is_ok());
        assert!(declared("[\"ui.atoms\", \"presentation\"]").is_ok());
        // A unit has no ui_design of its own: one with no screens says so in its absent
        let units = "stack = \"typescript\"\nareas = []\nui_design = \"atomic\"\n\n[[unit]]\nname = \"web\"\n\
                     path = \"apps/web/src\"\n\n[[unit]]\nname = \"api\"\npath = \"apps/api/src\"\n\
                     absent = [\"ui\", \"presentation\"]\n";
        assert!(Declared::new(parse_declaration(units).unwrap()).is_ok());
    }

    /// What reading a declaration of parts, the fields a project of parts keeps at the top first, gives.
    fn parted(parts: &str) -> Result<Declared, Vec<String>> {
        Declared::new(
            parse_declaration(&format!("areas = []\nfiles = \"2.0.0\"\n{parts}"))
                .unwrap_or_else(|e| panic!("{e}\n{parts}")),
        )
    }

    /// A Rust workspace at the root with the React front end of a Tauri app in `ui/`.
    const TAURI: &str = "[[part]]\nroot = \".\"\nstack = \"rust\"\nui_design = \"none\"\n\n\
                         [[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"atomic\"\n";

    fn said(parts: &str) -> Vec<String> {
        parted(parts).unwrap_err()
    }

    #[test]
    fn a_declaration_without_a_part_is_one_view_of_itself_as_it_was() {
        let declared = Declared::new(
            parse_declaration("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        assert!(!declared.is_parted() && declared.has_layers());
        assert!(declared.parts.is_empty() && declared.inner.is_empty() && declared.lists);
        assert_eq!(
            (declared.home.as_str(), declared.part.as_deref()),
            ("", None)
        );
        assert_eq!(declared.views().len(), 1);
        assert!(std::ptr::eq(declared.views()[0], &declared));
        assert_eq!(declared.said_of(), "");
        assert!(declared.part_of("domain/a.py").is_none());
        // The layout is the stack's, with nothing moved
        let layout = declared.layout.as_ref().unwrap();
        assert_eq!(layout.scope, "");
        assert_eq!(declared.units[0].manifest_dir(), "");
        assert!(declared.units[0].at_home());
    }

    #[test]
    fn a_declaration_that_names_neither_a_stack_nor_a_part_fails_as_it_did_with_the_field_it_lacks()
    {
        for text in [
            "areas = []\n",
            "",
            "unchecked = []\n",
            "files = \"2.0.0\"\n",
        ] {
            assert_eq!(
                parse_declaration(text).unwrap_err(),
                "missing field `stack`",
                "{text:?}"
            );
        }
        // The stack is the first field named, as it was when it was required, and an empty one is an unknown one
        assert_eq!(
            parse_declaration("stack = \"\"\nareas = []\n").map(|_| ()),
            Ok(())
        );
        let declared = Declared::new(parse_declaration("stack = \"\"\nareas = []\n").unwrap());
        assert!(declared.unwrap_err()[0].starts_with(".config/rotproof.toml: unknown stack \"\""));
        // A declaration that has a part and no stack at the top is read
        assert!(parse_declaration("areas = []\n[[part]]\nroot = \".\"\n").is_ok());
        // Another error is said before the one for the stack, as serde says the first it meets
        assert!(
            parse_declaration("areas = []\nbogus = 1\n")
                .unwrap_err()
                .starts_with("unknown field `bogus`")
        );
    }

    #[test]
    fn each_part_is_a_project_of_its_stack_that_starts_at_its_root() {
        let declared = parted(TAURI).unwrap();
        assert!(declared.is_parted() && declared.has_layers());
        // The project holds no layer, unit or place of its own: the views of its parts do
        assert!(
            declared.layout.is_none() && declared.units.is_empty() && declared.places.is_empty()
        );
        let [rust, ui] = &declared.views()[..] else {
            panic!("two views")
        };
        assert_eq!(declared.views().len(), 2);
        assert_eq!((rust.home.as_str(), rust.part.as_deref()), ("", Some(".")));
        assert_eq!((ui.home.as_str(), ui.part.as_deref()), ("ui", Some("ui")));
        // The outer part reads nothing inside the inner one, which reads all of its own
        assert_eq!(rust.inner, ["ui"]);
        assert!(ui.inner.is_empty());
        assert!(rust.lists && !ui.lists);
        assert_eq!(rust.declaration.stack, "rust");
        assert_eq!(ui.declaration.stack, "typescript");
        // The layers are where the stack puts them, under the part's root
        let paths = |view: &Declared| -> Vec<String> {
            view.places
                .iter()
                .filter(|p| p.is_layer())
                .map(|p| p.path.clone())
                .collect()
        };
        assert!(paths(rust).contains(&"crates/domain".to_string()));
        assert!(paths(ui).contains(&"ui/src/domain".to_string()));
        assert!(paths(ui).iter().all(|path| path.starts_with("ui/src/")));
        assert_eq!(rust.units[0].entries, ["src/main.rs"]);
        assert_eq!(ui.units[0].entries, ["ui/src/main.tsx"]);
        // What a project reads at its root, a part reads at its own
        assert_eq!(ui.units[0].manifest_dir(), "ui");
        assert_eq!(ui.layout.as_ref().unwrap().scope, "ui/src");
        assert_eq!(rust.layout.as_ref().unwrap().scope, "crates");
        // A file is in the part of the innermost root that holds it, and a finding about it names the part
        assert_eq!(declared.part_of("ui/src/domain/a.ts").unwrap().home, "ui");
        assert_eq!(
            declared.part_of("crates/domain/src/lib.rs").unwrap().home,
            ""
        );
        assert_eq!(
            (rust.said_of(), ui.said_of()),
            ("part .: ".into(), "part ui: ".into())
        );
        // A part is a project that starts at its root: a path is read from there, and one it does not hold as it is
        assert_eq!(ui.in_project("ui/src/domain/a.py"), "src/domain/a.py");
        assert_eq!(ui.in_project("uix/a.py"), "uix/a.py");
        assert_eq!(ui.in_project("ui"), "ui");
        assert_eq!(rust.in_project("ui/src/domain/a.py"), "ui/src/domain/a.py");
        assert_eq!(declared.in_project("ui/a.py"), "ui/a.py");
        // What the declaration keeps at the top is every part's
        assert!(
            ui.declaration.areas.is_empty() && ui.declaration.files.as_deref() == Some("2.0.0")
        );
    }

    #[test]
    fn a_path_is_in_no_part_when_it_lies_in_none_and_holds_none() {
        let declared = parted(
            "[[part]]\nroot = \"apps/web\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"apps/admin\"\nstack = \"python\"\nui_design = \"none\"\n",
        )
        .unwrap();
        let web = &declared.parts[0];
        // Beside the parts, and named alike without being one
        for path in ["scripts", "scripts/run.py", "apps2", "apps/webx", "run.py"] {
            assert!(web.in_no_part(path), "{path}");
        }
        // A directory that holds parts, this one's root, and what lies in either part
        for path in ["apps", "apps/web", "apps/web/domain", "apps/admin/x.py"] {
            assert!(!web.in_no_part(path), "{path}");
        }
        // A part at the root holds every path, and a project of one stack is its own root
        let tauri = parted(TAURI).unwrap();
        assert!(!tauri.parts[1].in_no_part("scripts"));
        let one = Declared::new(
            parse_declaration("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        assert!(!one.in_no_part("scripts"));
    }

    #[test]
    fn a_listed_path_is_one_parts_to_judge_and_every_parts_to_import() {
        // `libs` is held by no part, so it goes to the first, the Python server; `ui/generated` to the front end
        let declared = parted(
            "unchecked = [\"libs\", \"ui/generated\"]\nmoving = [\"old\"]\n\n\
             [[part]]\nroot = \"api\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"atomic\"\n",
        )
        .unwrap();
        let [api, ui] = [&declared.parts[0], &declared.parts[1]];
        assert!(api.is_unchecked("libs/x.ts") && !ui.is_unchecked("libs/x.ts"));
        assert!(!api.is_unchecked("ui/generated/x.ts") && ui.is_unchecked("ui/generated/x.ts"));
        // Each part's import passes into either, wherever it is given
        for part in [api, ui] {
            assert!(part.is_unchecked_anywhere("libs/x.ts"));
            assert!(part.is_unchecked_anywhere("ui/generated/x.ts"));
            assert!(part.is_moving_anywhere("old/x.ts"));
            assert!(!part.is_unchecked_anywhere("other/x.ts"));
        }
        // A project of one stack has its own
        let one = Declared::new(
            parse_declaration(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\nunchecked = [\"libs\"]\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert!(one.is_unchecked_anywhere("libs/x.py") && one.is_unchecked("libs/x.py"));
    }

    #[test]
    fn a_path_is_another_parts_when_the_innermost_part_that_holds_it_is_of_this_stack_and_is_not_this_one()
     {
        let two = |roots: &[(&str, &str)]| {
            let parts: String = roots
                .iter()
                .map(|(root, stack)| {
                    format!(
                        "[[part]]\nroot = \"{root}\"\nstack = \"{stack}\"\nui_design = \"none\"\n\n"
                    )
                })
                .collect();
            parted(&parts).unwrap()
        };
        let said = |declared: &Declared, part: &str, path: &str| {
            declared.views()[declared
                .views()
                .iter()
                .position(|view| view.part.as_deref() == Some(part))
                .unwrap()]
            .elsewhere(path)
            .map(|other| other.said.clone())
        };
        // Side by side: each part's own is its own, the other's is the other's, and what no part holds is nobody's
        let sides = two(&[("apps/web", "typescript"), ("apps/admin", "typescript")]);
        assert_eq!(said(&sides, "apps/web", "apps/web/src/a.ts"), None);
        assert_eq!(
            said(&sides, "apps/web", "apps/admin/src/a.ts").as_deref(),
            Some("apps/admin")
        );
        assert_eq!(said(&sides, "apps/web", "libs/x.ts"), None);
        // Whole names: `apps/web-admin` is in neither
        assert_eq!(said(&sides, "apps/web", "apps/web-admin/x.ts"), None);
        assert_eq!(
            said(&sides, "apps/admin", "apps/web").as_deref(),
            Some("apps/web")
        );
        // Nested: the outer part holds every path, so one outside the inner part is the outer's own, and a path of the
        // inner part is the inner's. Seen from the inner part, the rest of the repository is the outer's
        let nested = two(&[(".", "typescript"), ("ui", "typescript")]);
        assert_eq!(said(&nested, ".", "src/domain/a.ts"), None);
        assert_eq!(said(&nested, ".", "ui/src/a.ts").as_deref(), Some("ui"));
        assert_eq!(said(&nested, "ui", "ui/src/a.ts"), None);
        assert_eq!(said(&nested, "ui", "src/a.ts").as_deref(), Some("."));
        // Code of two stacks does not import each other: the part of another stack holds the path, and it is nobody's
        let tauri = parted(TAURI).unwrap();
        assert_eq!(said(&tauri, ".", "ui/src/a.ts"), None);
        assert_eq!(said(&tauri, "ui", "crates/domain/src/lib.rs"), None);
        // A project of one stack has no other part
        let one = Declared::new(
            parse_declaration("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        assert!(one.elsewhere("domain/a.py").is_none() && one.beside.is_empty());
    }

    #[test]
    fn a_part_that_declares_units_places_each_in_its_own_root() {
        let declared = parted(
            "[[part]]\nroot = \"server\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"core\"\npath = \"server/core\"\nshared = true\n\n\
             [[part.unit]]\nname = \"api\"\npath = \"server/api\"\nentry = [\"server/api/__main__.py\"]\n",
        )
        .unwrap();
        let view = &declared.views()[0];
        let names: Vec<&str> = view.units.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["core", "api"]);
        assert!(
            view.units
                .iter()
                .all(|unit| unit.home == "server" && !unit.at_home())
        );
        assert!(view.places.iter().any(|p| p.path == "server/core/domain"));
        assert_eq!(view.units[1].entries, ["server/api/__main__.py"]);
        // The unit that is the part's own directory is at its root, as one at the root of a project is
        let one = parted(
            "[[part]]\nroot = \"server\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"api\"\npath = \".\"\nroot = \"server\"\n",
        );
        assert!(
            one.is_err(),
            "`.` is the root of the repository, outside the part"
        );
        let one = parted(
            "[[part]]\nroot = \"server\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"api\"\npath = \"server\"\n",
        )
        .unwrap();
        assert!(one.views()[0].units[0].at_home());
    }

    #[test]
    fn the_fields_of_a_part_are_not_held_at_the_top() {
        let top = [
            ("stack", "stack = \"rust\"\n"),
            ("ui_design", "ui_design = \"none\"\n"),
            ("absent", "absent = [\"domain\"]\n"),
            ("raw_html", "raw_html = \"ui/a.tsx\"\n"),
            ("raw_types", "raw_types = [\"serde_json::Value\"]\n"),
            (
                "validated_types",
                "validated_types = [\"pydantic.BaseModel\"]\n",
            ),
            (
                "[dependencies]",
                "[dependencies]\nwithout_import = [\"x\"]\n",
            ),
        ];
        for (name, line) in top {
            let found = said(&format!("{line}\n{TAURI}"));
            assert!(
                found.iter().any(|line| line.contains(&format!(
                    "{name} at the top, and the project declares parts"
                ))),
                "{name}: {found:#?}"
            );
        }
        let found = said(&format!("[[unit]]\nname = \"a\"\npath = \"a\"\n\n{TAURI}"));
        assert!(
            found.iter().any(|line| line
                .contains("[[unit]] at the top, and the project declares parts")
                && line.contains("[[part.unit]]")),
            "{found:#?}"
        );
        // What the top keeps is read
        assert!(
            parted(&format!(
                "unchecked = [\"scripts\"]\nmoving = [\"legacy\"]\ntodo_link = \"number\"\napproved_max = 3\n{TAURI}"
            ))
            .is_ok()
        );
        // A part has no entry of its own
        let text = "areas = []\n[[part]]\nroot = \".\"\nstack = \"python\"\nentry = [\"x.py\"]\n";
        assert!(
            parse_declaration(text)
                .unwrap_err()
                .starts_with("unknown field `entry`")
        );
    }

    #[test]
    fn a_root_is_written_as_unchecked_writes_a_path_and_names_one_part() {
        for root in ["./ui", "/ui", "ui//x", "a/../b", "C:/ui", "", "ui\\x"] {
            let found = said(&format!(
                "[[part]]\nroot = {root:?}\nstack = \"rust\"\nui_design = \"none\"\n"
            ));
            assert_eq!(found.len(), 1, "{root:?}: {found:#?}");
            assert!(
                found[0].starts_with(&format!(".config/rotproof.toml: part has root {root:?}: ")),
                "{root:?}: {found:#?}"
            );
        }
        // A `/` at its end counts for nothing, and `.` is the root: both name a part twice
        let found = said(
            "[[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"ui/\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \".\"\nstack = \"rust\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \".\"\nstack = \"python\"\nui_design = \"none\"\n",
        );
        assert_eq!(
            found,
            [
                ".config/rotproof.toml: two parts have root \"ui\"",
                ".config/rotproof.toml: two parts have root \".\""
            ]
        );
    }

    #[test]
    fn a_part_has_a_stack_with_layers_and_a_ui_that_stack_offers() {
        let part = |lines: &str| format!("[[part]]\nroot = \"x\"\n{lines}");
        assert_eq!(
            said(&part("ui_design = \"none\"\n")),
            [
                ".config/rotproof.toml: part x has no stack: write stack = one of python, typescript, rust"
            ]
        );
        let found = said(&part("stack = \"none\"\n"));
        assert_eq!(found.len(), 1);
        assert!(
            found[0].starts_with(
                ".config/rotproof.toml: part x has stack = \"none\", which has no layers"
            ),
            "{found:#?}"
        );
        assert_eq!(
            said(&part("stack = \"cobol\"\nui_design = \"none\"\n")),
            [
                ".config/rotproof.toml: part x: unknown stack \"cobol\" (known: python, typescript, rust, none)"
            ]
        );
        let found = said(&part("stack = \"rust\"\n"));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with(".config/rotproof.toml: part x: missing field `ui_design`"));
        // Rust offers none, as it does at the top
        let found = said(&part("stack = \"rust\"\nui_design = \"atomic\"\n"));
        assert!(
            found[0].starts_with(
                ".config/rotproof.toml: part x: unknown ui_design \"atomic\" for the rust stack"
            ),
            "{found:#?}"
        );
    }

    #[test]
    fn a_unit_of_a_part_lies_inside_its_root_and_every_reason_a_unit_fails_holds_in_the_part() {
        let part = |units: &str| {
            format!(
                "[[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"none\"\n\n{units}"
            )
        };
        let unit = |lines: &str| format!("[[part.unit]]\nname = \"a\"\n{lines}");
        for (lines, what) in [
            ("path = \"packages/a/src\"\n", "has path \"packages/a/src\""),
            ("path = \"ui/a/src\"\nroot = \".\"\n", "has root \".\""),
            (
                "path = \"ui/a/src\"\nentry = [\"apps/a/main.tsx\"]\n",
                "has entry \"apps/a/main.tsx\"",
            ),
        ] {
            let found = said(&part(&unit(lines)));
            assert!(
                found.iter().any(|line| line.contains(what)
                    && line.contains("outside the root of its part (ui)")
                    && line.starts_with(".config/rotproof.toml: part ui: unit \"a\"")),
                "{lines}: {found:#?}"
            );
        }
        // A unit inside the root is read, and the reasons a unit fails with are the part's, said with its name
        assert!(parted(&part(&unit("path = \"ui/a/src\"\n"))).is_ok());
        let found = said(&part(&format!(
            "{}\n{}",
            unit("path = \"ui/a/src\"\n"),
            unit("path = \"ui/a/src\"\n")
        )));
        assert!(
            found.iter().any(|line| line
                .starts_with(".config/rotproof.toml: part ui: two units are named \"a\"")),
            "{found:#?}"
        );
        let found = said(
            "[[part]]\nroot = \"ui\"\nstack = \"python\"\nui_design = \"none\"\n\n[[part.unit]]\nname = \"b\"\n\
             path = \"ui/billing\"\n",
        );
        assert!(
            found
                .iter()
                .any(|line| line.contains("Python imports a unit as the name of its directory")),
            "{found:#?}"
        );
        // The name of a unit is the repository's: two parts do not name two units alike
        let found = said(
            "[[part]]\nroot = \"a\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"core\"\npath = \"a/core/src\"\n\n\
             [[part]]\nroot = \"b\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"core\"\npath = \"b/core/src\"\n",
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("two units are named \"core\", in the parts a and b"),
            "{found:#?}"
        );
    }

    #[test]
    fn the_checks_of_a_part_that_fails_name_it_and_the_others_still_say_what_they_find() {
        // Both parts fail: both are said, in the order of the declaration
        let found = said(
            "[[part]]\nroot = \"a\"\nstack = \"typescript\"\nui_design = \"none\"\nabsent = [\"nothing\"]\n\n\
             [[part]]\nroot = \"b\"\nstack = \"rust\"\nui_design = \"none\"\nabsent = [\"nothing\"]\n",
        );
        assert_eq!(
            found,
            [
                ".config/rotproof.toml: part a: absent names \"nothing\", which the typescript layout does not have",
                ".config/rotproof.toml: part b: absent names \"nothing\", which the rust layout does not have",
            ]
        );
        // `todo_link` is the repository's, and is said once
        let found = said(&format!("todo_link = \"bogus\"\n{TAURI}"));
        assert_eq!(found.len(), 1, "{found:#?}");
        let declared = parted(&format!("todo_link = \"number\"\n{TAURI}")).unwrap();
        assert!(declared.views().iter().all(|view| view.todo_link.is_some()));
    }

    #[test]
    fn the_declaration_of_a_project_with_parts_needs_no_ui_design_at_the_top() {
        let text = "areas = []\n[[part]]\nroot = \".\"\nstack = \"rust\"\nui_design = \"none\"\n";
        assert_eq!(lacking(text), Some(vec![]));
        assert_eq!(fields(text).unwrap().stack, None);
        let read = fields(text).unwrap();
        assert_eq!(read.parts.len(), 1);
        assert_eq!(read.parts[0].root, ".");
        assert_eq!(read.parts[0].stack.as_deref(), Some("rust"));
        assert_eq!(read.parts[0].ui.as_deref(), Some("none"));
        assert!(fields("stack = \"rust\"\n").unwrap().parts.is_empty());
    }
}
