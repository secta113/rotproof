//! What an upgrade reads from a declaration and sets in it: its few fields, `files` and `declined`, and `ui` renamed.
//!
//! - **An upgrade reads less.** [`fields`] reads only what an upgrade needs, from a declaration written by an older
//!   Rotproof that may lack a field the running one requires.

use toml_edit::{Array, DocumentMut, Item};

use crate::declaration::DECLARATION;
use crate::declaration_text::{DECLINED_COMMENT, FILES_COMMENT, add_field};
use crate::toml_text::replace_value;

/// The declaration `text` with its field `ui` renamed `ui_design`, its value and the comments above and beside it kept,
/// as a declaration written before 2.0.0-rc.2 names it; `None` when there is no such field, or the declaration names
/// `ui_design` already (then the two are the project's to merge, and the check says the field it does not know). Only
/// a line of the top table is read, above the first table header, where the field is.
pub fn renamed_ui(text: &str) -> Option<String> {
    let document = text.parse::<DocumentMut>().ok()?;
    if !document.contains_key("ui") || document.contains_key("ui_design") {
        return None;
    }
    let mut out = String::with_capacity(text.len() + 7);
    let mut renamed = false;
    let mut in_tables = false;
    for line in text.split_inclusive('\n') {
        let rest = line.trim_start();
        in_tables |= rest.starts_with('[');
        let key = rest
            .strip_prefix("ui")
            .filter(|after| after.trim_start().starts_with('='));
        if !renamed && !in_tables && key.is_some() {
            let indent = &line[..line.len() - rest.len()];
            out.push_str(indent);
            out.push_str("ui_design");
            out.push_str(&rest[2..]);
            renamed = true;
        } else {
            out.push_str(line);
        }
    }
    let read = out.parse::<DocumentMut>().ok()?;
    (renamed && read.contains_key("ui_design") && !read.contains_key("ui")).then_some(out)
}

/// What an upgrade reads from a declaration, before the rest of it is checked: a declaration written by an older
/// Rotproof may lack a field the running one requires, which the upgrade adds.
#[derive(Debug, PartialEq, Eq)]
pub struct Fields {
    pub stack: Option<String>,
    pub ui: Option<String>,
    pub absent: Vec<String>,
    /// `None` when the declaration has no `files`
    pub files: Option<String>,
    pub declined: Vec<String>,
    /// Whether the declaration has a `[[unit]]` table
    pub units: bool,
    /// Whether the `absent` of a `[[unit]]` table names anything
    pub unit_absent: bool,
    /// The `[[part]]` tables of the declaration, which hold their own `stack`, `ui_design`, `absent` and units; none in
    /// a project of one stack
    pub parts: Vec<PartFields>,
}

/// What an upgrade reads from a `[[part]]` table: what it needs to say, of the part as of a project of its stack, what
/// a person moves. A field that is not what it should be reads as if it were not there: the declaration is checked in
/// full when the project's files are made.
#[derive(Debug, PartialEq, Eq)]
pub struct PartFields {
    /// Where the part starts, as the declaration writes it (`.` for the root of the repository)
    pub root: String,
    pub stack: Option<String>,
    pub ui: Option<String>,
    pub absent: Vec<String>,
    /// Whether the part has a `[[part.unit]]` table
    pub units: bool,
    /// Whether the `absent` of a `[[part.unit]]` table names anything
    pub unit_absent: bool,
}

/// The fields of the declaration `text` an upgrade needs, or why they cannot be read.
pub fn fields(text: &str) -> Result<Fields, String> {
    let document = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("{DECLARATION}: {}", e.message()))?;
    let string = |name: &str| -> Result<Option<String>, String> {
        match document.get(name) {
            None => Ok(None),
            Some(item) => item
                .as_str()
                .map(|s| Some(s.to_string()))
                .ok_or_else(|| format!("{DECLARATION}: {name} is not a string")),
        }
    };
    let names = |name: &str| -> Result<Vec<String>, String> {
        match document.get(name) {
            None => Ok(Vec::new()),
            Some(item) => item
                .as_array()
                .and_then(|array| {
                    array
                        .iter()
                        .map(|v| v.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| format!("{DECLARATION}: {name} is not a list of names")),
        }
    };
    Ok(Fields {
        stack: string("stack")?,
        ui: string("ui_design")?,
        absent: names("absent")?,
        files: string("files")?,
        declined: names("declined")?,
        units: document.get("unit").is_some(),
        unit_absent: unit_absent(document.get("unit")),
        parts: parts_of(&document),
    })
}

/// Whether the `absent` of one of the tables of `units` names anything.
fn unit_absent(units: Option<&Item>) -> bool {
    units
        .and_then(Item::as_array_of_tables)
        .is_some_and(|tables| {
            tables.iter().any(|table| {
                table
                    .get("absent")
                    .and_then(Item::as_array)
                    .is_some_and(|names| !names.is_empty())
            })
        })
}

/// The `[[part]]` tables of the declaration.
fn parts_of(document: &DocumentMut) -> Vec<PartFields> {
    let Some(tables) = document
        .get("part")
        .and_then(|part| part.as_array_of_tables())
    else {
        return Vec::new();
    };
    tables
        .iter()
        .map(|table| {
            let string = |name: &str| {
                table
                    .get(name)
                    .and_then(|item| item.as_str())
                    .map(str::to_string)
            };
            PartFields {
                root: string("root").unwrap_or_else(|| ".".to_string()),
                stack: string("stack"),
                ui: string("ui_design"),
                absent: table
                    .get("absent")
                    .and_then(|item| item.as_array())
                    .map(|array| {
                        array
                            .iter()
                            .filter_map(|v| v.as_str())
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
                units: table.get("unit").is_some(),
                unit_absent: unit_absent(table.get("unit")),
            }
        })
        .collect()
}

/// The declaration `text` with `files` set to `running`, and `declined` added when it lacks one, each under its
/// comment, and the fields added as `name = value`, as `rotproof create` names those it adds. Every other comment and
/// value is kept, and the lines end with `\n`, as `text` was read: the caller writes it as the project wrote the file
/// ([`Written`](crate::tree::Written)).
pub fn with_files(text: &str, running: &str) -> Result<(String, Vec<String>), String> {
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("{DECLARATION}: {}", e.message()))?;
    let mut added = Vec::new();
    match document.get_mut("files") {
        // The value changes, its comment and place stay
        Some(item) => replace_value(item, running),
        None => added.push(add_field(
            &mut document,
            "files",
            toml_edit::value(running),
            FILES_COMMENT,
        )),
    }
    if !document.contains_key("declined") {
        added.push(add_field(
            &mut document,
            "declined",
            toml_edit::value(Array::new()),
            DECLINED_COMMENT,
        ));
    }
    Ok((document.to_string(), added))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::{RENAMED_UI, parse_declaration};

    #[test]
    fn setting_files_names_every_field_it_adds() {
        let (text, added) = with_files("stack = \"none\"\n", "0.5.0").unwrap();
        assert_eq!(added, ["files = \"0.5.0\"", "declined = []"]);
        let read = fields(&text).unwrap();
        assert_eq!(read.files.as_deref(), Some("0.5.0"));
        // files set, not added: only declined is added
        let (text, added) = with_files("files = \"0.4.0\" # kept\n", "0.5.0").unwrap();
        assert_eq!(added, ["declined = []"]);
        assert!(text.starts_with("files = \"0.5.0\" # kept\n"), "{text:?}");
        // Both there: nothing added
        let (_, added) = with_files(&text, "0.5.0").unwrap();
        assert!(added.is_empty(), "{added:?}");
    }

    #[test]
    fn the_field_ui_is_renamed_where_it_stands_and_nowhere_else() {
        let older = "stack = \"python\"\nareas = []\n# The UI\n  ui   = \"atomic\" # ours\nfiles = \"2.0.0-rc.1\"\n";
        let renamed = renamed_ui(older).unwrap();
        assert_eq!(
            renamed,
            "stack = \"python\"\nareas = []\n# The UI\n  ui_design   = \"atomic\" # ours\nfiles = \"2.0.0-rc.1\"\n"
        );
        assert_eq!(
            parse_declaration(&renamed).unwrap().ui.as_deref(),
            Some("atomic")
        );
        // Read as it was, it says what renames it
        assert!(parse_declaration(older).unwrap_err().ends_with(RENAMED_UI));
        // Nothing to rename: no ui, both names (the project's to merge), a table's key alone
        assert_eq!(
            renamed_ui("stack = \"python\"\nareas = []\nui_design = \"none\"\n"),
            None
        );
        assert_eq!(
            renamed_ui("stack = \"python\"\nui = \"none\"\nui_design = \"none\"\n"),
            None
        );
        assert_eq!(
            renamed_ui("stack = \"python\"\n[[unit]]\nname = \"a\"\nui = \"none\"\n"),
            None
        );
        // The field is renamed past a key that only starts so, and the keys of the tables below it stay as they are
        assert_eq!(
            renamed_ui(
                "stack = \"python\"\nuix = 1\nui = \"none\"\n[dependencies.imports]\nui = \"react\"\n\
                 [[unit]]\nui = \"a\"\n"
            )
            .as_deref(),
            Some(
                "stack = \"python\"\nuix = 1\nui_design = \"none\"\n[dependencies.imports]\nui = \"react\"\n\
                 [[unit]]\nui = \"a\"\n"
            )
        );
    }
}
