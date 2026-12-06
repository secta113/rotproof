//! The project's declaration, `.config/rotproof.toml`: what it says and how it is read.
//!
//! - **The declaration is the project's.** Rotproof reads it, and writes into it only what a project lacks (a field of
//!   [`ADDED`], `files`, `declined`), each under a comment that says what the field is, and never changes a value the
//!   project wrote.
//! - **A declaration is read in two steps.** [`Declaration`] is what the file says; [`Declared`] is the declaration
//!   together with the layout it names, which fails with every reason the two do not fit.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::declaration_text::ADDED;
use crate::inner_io::Allowlist;
use crate::layers::{Layout, NO_UI, Place, RECORDS_ONLY, Table, known_stacks, layout, table, uis};
use crate::markers::TodoLink;
use crate::paths::within;
use crate::units::{self, Unit};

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
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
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
    /// `rotproof init` or `rotproof create`: absent, only the raw types of the language fail
    #[serde(default)]
    pub raw_types: Vec<String>,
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
    /// the manifest lists them: a person's decision, which no command writes (`inner_io/allowed.rs`). Python and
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
    toml::from_str(text).map_err(|e| {
        let why = e.message().to_string();
        // A field an older Rotproof wrote under another name: the upgrade renames it
        if why.starts_with("unknown field `ui`,") {
            return format!("{why}: {RENAMED_UI}");
        }
        // A field a newer Rotproof requires: the upgrade is not to look the field up
        match ADDED
            .iter()
            .find(|f| why == format!("missing field `{}`", f.name))
        {
            Some(_) => missing_field(&why),
            None => why,
        }
    })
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
}

impl Declared {
    pub fn new(declaration: Declaration) -> Result<Self, Vec<String>> {
        if declaration.stack == RECORDS_ONLY {
            return Self::records_only(declaration);
        }
        let layout = named_layout(&declaration)?;
        let table = table();
        let mut found = Vec::new();
        let units = if declaration.units.is_empty() {
            vec![Unit::implicit(&layout, &declaration.absent)]
        } else {
            if !declaration.absent.is_empty() {
                found.push(format!(
                    "{DECLARATION}: absent lists {:?}, and the project declares units: name what each unit lacks in its own absent, and take this one out",
                    declaration.absent
                ));
            }
            let (units, problems) =
                units::declared(&declaration.stack, &layout, &table, &declaration.units);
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
            &declaration.raw_types,
        ));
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
            declaration,
            layout: Some(layout),
            units,
            places,
            left_out,
            todo_link,
            allowed,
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
        if !declaration.raw_types.is_empty() {
            found.push(format!(
                "{DECLARATION}: stack = \"none\" has no layers, so it has no code to read and no raw_types: take out raw_types = {:?}",
                declaration.raw_types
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
            declaration,
            layout: None,
            units: Vec::new(),
            places: Vec::new(),
            left_out: Vec::new(),
            todo_link: None,
            allowed: Allowlist::default(),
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

    /// The directories, from the root, where code is looked for: the layout's `scope`, then the root of each unit that
    /// is not inside one before it, so a file is read once.
    pub fn scopes(&self) -> Vec<String> {
        let Some(layout) = &self.layout else {
            return Vec::new();
        };
        let mut scopes = vec![layout.scope.clone()];
        for unit in &self.units {
            if !scopes
                .iter()
                .any(|scope| scope.is_empty() || within(&unit.root, scope))
            {
                scopes.push(unit.root.clone());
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
        assert!(declared(python).unwrap().declaration.raw_types.is_empty());
        let listed = declared(&format!(
            "{python}raw_types = [\"pydantic.JsonValue\", \"typing_extensions.Any\"]\n"
        ))
        .unwrap();
        assert_eq!(
            listed.declaration.raw_types,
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
        // The declaration init writes does not hold it: it is documented in the specification alone
        for stack in known_stacks() {
            assert!(!declaration_text(stack, "none").contains("raw_types"));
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
            assert_eq!(declared.scopes(), std::slice::from_ref(&layout.scope));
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
}
