//! The text Rotproof writes into a declaration: the comment above each field, the fields `rotproof create` adds and the
//! declaration `rotproof init` writes.

use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use crate::layers::{RECORDS_ONLY, known_stacks, uis};
use crate::units_draft::Drafted;
use crate::version::VERSION;

/// What `areas` is, as the declaration says it above the field.
const AREAS_COMMENT: &str = "# The areas the knowledge documents are grouped by, in this order, such as \"billing\" or \"records\".\n\
                             # Every knowledge document has exactly one of them in tags, and its index groups by them\n";

/// What `ui_design` is, as the declaration says it above the field.
const UI_COMMENT: &str = "# The UI of this project, which picks the layers of its screens: \"none\" for a project with no screens\n\
                          # (a command-line tool, a library, a server), so none is made or checked\n";

/// What `files` is, as the declaration says it above the field.
pub(crate) const FILES_COMMENT: &str = "# The version of Rotproof the project's files are up to. Written by `rotproof init`: after upgrading\n\
                             # Rotproof, run it again, and it updates them\n";

/// What `declined` is, as the declaration says it above the field.
pub(crate) const DECLINED_COMMENT: &str = "# What Rotproof offers that this project declines, by name: an update of the project's files, such as\n\
                                # \"claude-remove-deny-approvals\", or \"guide-pointer\", the line that points the agent at the guide.\n\
                                # `rotproof init` and `rotproof create` say when one needs a person\n";

/// What `[[unit]]` is, as the declaration says it, commented out. It is the last thing in the file, so that a project
/// that uncomments it leaves `files` and `declined` above, in no unit's table. `{path}`, `{root}`, `{cli}`,
/// `{cli_root}` and `{entry}` are where a unit sits in the stack ([`units_comment`]).
const UNITS_COMMENT: &str = "\n\
# Units: parts of the code that each hold the layers (a package of a monorepo, a module of a modular monolith).\n\
# Without [[unit]], the whole project is one unit. With units, absent above must stay empty: each unit says what it\n\
# lacks in its own absent. A unit that is not shared imports no other unit; the composition of an app wires them.\n\
# [[unit]]\n\
# name = \"billing\"\n\
# path = \"{path}\"   # where its layers sit\n\
# shared = true   # any unit may import it\n\
# root = \"{root}\"   # where its manifest is (default: path)\n\
#\n\
# [[unit]]\n\
# name = \"cli\"\n\
# path = \"{cli}\"\n\
# root = \"{cli_root}\"\n\
# entry = [\"{entry}\"]   # an app: its composition wires the units\n";

/// [`UNITS_COMMENT`] for `stack`: where a unit's layers and manifest sit, and its entry, depend on it.
fn units_comment(stack: &str) -> String {
    let (billing, root, cli, entry) = match stack {
        "typescript" => (
            "packages/billing/src",
            "packages/billing",
            "apps/cli/src",
            "apps/cli/src/main.tsx",
        ),
        // The crates of the app sit in a directory of their own, beside the package of its entry file: that package's
        // manifest in the unit's directory would be code outside the layers
        "rust" => (
            "packages/billing",
            "packages/billing",
            "apps/cli/crates",
            "apps/cli/src/main.rs",
        ),
        _ => (
            "packages/billing/src/billing",
            "packages/billing",
            "apps/cli/src/cli",
            "apps/cli/__main__.py",
        ),
    };
    // The app's manifest sits above its layers too, beside its entry file in Python
    UNITS_COMMENT
        .replace("{path}", billing)
        .replace("{root}", root)
        .replace("{cli}", cli)
        .replace("{cli_root}", "apps/cli")
        .replace("{entry}", entry)
}

/// What stands above the units `rotproof init` drafts in a monorepo ([`declaration_with_units`]), in place of
/// [`UNITS_COMMENT`]: the tables are in force, so it says what is left for a person to decide. `{file}` lists the
/// packages.
const DRAFTED_COMMENT: &str = "\n\
# Units: parts of the code that each hold the layers. `rotproof init` drafted one for each package of the workspace\n\
# in {file} that holds code, and they are in force: read them before `rotproof create`.\n\
# - absent above must stay empty: name the layers a unit lacks in an absent of its own\n\
# - shared = true lets any unit import it. A unit that is not shared imports no other unit; the composition of an\n\
#   app, a unit with entry (the files it starts from), wires them\n\
# - a package that is to hold no layers (a configuration, generated code) is no unit: take its table out, and decide\n\
#   whether to list its directory in unchecked above\n";

/// The units of `drafted` as the declaration holds them, under [`DRAFTED_COMMENT`], and in a comment what no unit was
/// drafted for. `file` is the one that lists the packages.
fn units_text(file: &str, drafted: &Drafted) -> String {
    let quoted = |text: &str| Value::from(text).to_string();
    let mut text = DRAFTED_COMMENT.replace("{file}", file);
    for (i, unit) in drafted.units.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(&format!(
            "[[unit]]\nname = {}\npath = {}   # where its layers sit\n",
            quoted(&unit.name),
            quoted(&unit.path)
        ));
        if let Some(root) = &unit.root {
            text.push_str(&format!(
                "root = {}   # where its manifest is\n",
                quoted(root)
            ));
        }
        let entries = unit.entry.to_vec();
        if !entries.is_empty() {
            let entries: Array = entries.iter().map(String::as_str).collect();
            text.push_str(&format!("entry = {entries}\n"));
        }
    }
    if !drafted.left.is_empty() {
        text.push_str("\n# No unit was drafted for:\n");
        for (dir, why) in &drafted.left {
            // A name of the file system may hold a line break, which would end the comment
            let line = format!("{dir}: {why}").replace(char::is_control, " ");
            text.push_str(&format!("# - {line}\n"));
        }
    }
    text
}

/// A field the declaration requires that `rotproof create` adds when it is missing, so a declaration written by an
/// older Rotproof fails only until the upgrade runs `rotproof init` (or `rotproof create`), never on its shape.
pub struct Added {
    pub name: &'static str,
    /// What it is, as `rotproof init` writes it above the field
    pub comment: &'static str,
    /// Where the first value came from, and what to do with it, written under the comment
    pub first_value: &'static str,
    /// Required only with a stack that has layers: a repository of records only never gets it
    pub layers_only: bool,
}

/// Every field `rotproof create` adds. Each has a rule for its first value in `create.rs`.
pub const ADDED: [Added; 2] = [
    Added {
        name: "areas",
        comment: AREAS_COMMENT,
        first_value: "# Added by `rotproof create` with the tags the records use, sorted by name: put them in the order\n\
                      # the index files should show them\n",
        layers_only: false,
    },
    Added {
        name: "ui_design",
        comment: UI_COMMENT,
        first_value: "# Added by `rotproof create`: the UI whose layers the tree held, or \"none\" when it held none\n",
        layers_only: true,
    },
];

/// The names of the fields of [`ADDED`] the declaration `text` lacks, in that order. `None` when it is not TOML: then
/// its own error stands.
pub fn lacking(text: &str) -> Option<Vec<&'static str>> {
    let document = text.parse::<DocumentMut>().ok()?;
    // A declaration with parts has each part's `ui_design` in the part, and none at the top
    let records_only = document.get("stack").and_then(Item::as_str) == Some(RECORDS_ONLY)
        || document.contains_key("part");
    Some(
        ADDED
            .iter()
            .filter(|field| !(field.layers_only && records_only))
            .map(|field| field.name)
            .filter(|name| !document.contains_key(name))
            .collect(),
    )
}

/// The first value of a field `rotproof create` adds: a list (`areas`) or a name (`ui`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum First {
    List(Vec<String>),
    Name(String),
}

/// The declaration `text` with each field of `values` (a name of [`ADDED`], and its first value) added under its
/// comment, and the fields added as `name = value`. The comments and the values already there are kept, and the
/// lines end with `\n`, as `text` was read: the caller writes it as the project wrote the file
/// ([`Written`](crate::tree::Written)).
pub fn completed(text: &str, values: &[(&str, First)]) -> (String, Vec<String>) {
    let mut document = text
        .parse::<DocumentMut>()
        .expect("lacking read it as TOML");
    let mut added = Vec::new();
    for (name, value) in values {
        let field = ADDED
            .iter()
            .find(|field| field.name == *name)
            .unwrap_or_else(|| panic!("{name} is a field of ADDED"));
        let value = match value {
            First::List(items) => {
                let mut array = Array::new();
                array.extend(items.iter().map(String::as_str));
                Value::Array(array)
            }
            First::Name(name) => Value::from(name.as_str()),
        };
        added.push(add_field(
            &mut document,
            field.name,
            Item::Value(value),
            &format!("{}{}", field.comment, field.first_value),
        ));
    }
    (document.to_string(), added)
}

/// The declaration with each of `packages` added to what `allowed` under `[dependencies]` lists for `key` (a layer or a
/// level, `protocol.inbound`), and what was added, said as `allowed for <key>: <package>`: in the table of the part
/// whose `root` is `part`, or at the top for `None`. `[dependencies]`, `allowed` and the key are made when they are not
/// there; a package listed already is not added again; the comments and the other values are kept. `None` when the
/// text is not TOML, or names no such part: then the declaration's own error stands.
pub fn with_allowed(
    text: &str,
    part: Option<&str>,
    key: &str,
    packages: &[String],
) -> Option<(String, Vec<String>)> {
    let mut document = text.parse::<DocumentMut>().ok()?;
    let table = match part {
        None => document.as_table_mut(),
        Some(root) => document
            .get_mut("part")?
            .as_array_of_tables_mut()?
            .iter_mut()
            .find(|table| table.get("root").and_then(Item::as_str) == Some(root))?,
    };
    let dependencies = table
        .entry("dependencies")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()?;
    let allowed = dependencies
        .entry("allowed")
        .or_insert(Item::Value(Value::InlineTable(InlineTable::new())))
        .as_table_like_mut()?;
    let listed = allowed
        .entry(key)
        .or_insert(Item::Value(Value::Array(Array::new())))
        .as_array_mut()?;
    let mut added = Vec::new();
    for package in packages {
        if !listed
            .iter()
            .any(|name| name.as_str() == Some(package.as_str()))
        {
            listed.push(package.as_str());
            added.push(format!("allowed for {key}: {package}"));
        }
    }
    Some((document.to_string(), added))
}

/// Add the field `name` with `value` to `document`, after a blank line and under `comment`, and say what was added as
/// `name = value`. One place writes a field under its comment, so the three fields Rotproof adds look alike.
pub(crate) fn add_field(
    document: &mut DocumentMut,
    name: &str,
    value: Item,
    comment: &str,
) -> String {
    document.insert(name, value);
    document
        .key_mut(name)
        .expect("inserted just before")
        .leaf_decor_mut()
        .set_prefix(format!("\n{comment}"));
    format!("{name} = {}", document[name])
}

/// The declaration `rotproof init` writes for a stack and, with layers, its UI: every field with what it means, so the
/// project edits it rather than looking it up, and an example of units in a comment.
pub fn declaration_text(stack: &str, ui: &str) -> String {
    let units = if stack == RECORDS_ONLY {
        String::new()
    } else {
        units_comment(stack)
    };
    fields_text(stack, ui) + &units
}

/// [`declaration_text`] for a monorepo: with the units `drafted` from the workspace that `file` lists, in force, in
/// place of the example.
pub fn declaration_with_units(stack: &str, ui: &str, file: &str, drafted: &Drafted) -> String {
    fields_text(stack, ui) + &units_text(file, drafted)
}

/// Every field of a new declaration above its units, each under what it means.
fn fields_text(stack: &str, ui: &str) -> String {
    let head = "# What Rotproof keeps in this project. Edit it, then run `rotproof create` to make what is missing.\n\
                # `rotproof check` fails when the tree and this file differ, either way.\n";
    let stacks = known_stacks().join(" | ");
    let areas = format!("{AREAS_COMMENT}areas = []\n");
    let upgrades =
        format!("\n{FILES_COMMENT}files = \"{VERSION}\"\n\n{DECLINED_COMMENT}declined = []\n");
    if stack == RECORDS_ONLY {
        return format!(
            "{head}\n# {stacks}. \"none\": records only (docs/), no layers to make or check\n\
             stack = \"{stack}\"\n\n{areas}{upgrades}"
        );
    }
    let offered = uis(stack).unwrap_or_default().join(" | ");
    format!(
        "{head}\n# {stacks}\nstack = \"{stack}\"\n\n{areas}\n{UI_COMMENT}# {offered}\nui_design = \"{ui}\"\n\n\
         # Layers this project does not have, such as \"ui.templates\". Delete the directory too\n\
         absent = []\n\n\
         # Paths outside the layers that Rotproof does not look into, such as \"scripts\" (helper scripts, generated\n\
         # or vendored code). A path that holds a layer, or does not exist, fails\n\
         unchecked = []\n\n\
         # Paths of the project's own code that is not in a layer yet, such as \"legacy\". Rotproof does not check it\n\
         # and sets no date; `rotproof check` counts it and says what to move first. A path that holds a layer, or\n\
         # does not exist, fails\n\
         moving = []\n{upgrades}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::{Allowed, Declaration, Declared, parse_declaration};

    #[test]
    fn a_package_is_added_to_allowed_for_a_key_once_with_the_rest_kept() {
        let pydantic = vec!["pydantic".to_string()];
        let inbound = |text: &str| -> Vec<String> {
            match &parse_declaration(text).unwrap().dependencies.allowed["protocol.inbound"] {
                Allowed::Names(names) => names.clone(),
                other => panic!("{other:?}"),
            }
        };
        // No [dependencies]: made, below what is there
        let bare = "# ours\nstack = \"python\"\nareas = []\n";
        let (text, said) = with_allowed(bare, None, "protocol.inbound", &pydantic).unwrap();
        assert_eq!(said, ["allowed for protocol.inbound: pydantic"]);
        assert!(text.starts_with(bare), "{text}");
        assert_eq!(inbound(&text), ["pydantic"]);
        // An allowed of other keys: the key added beside them, a comment kept
        let listed = "stack = \"python\"\nareas = []\n\n[dependencies]\n# why\nallowed = { domain = [\"attrs\"] }\n";
        let (text, _) = with_allowed(listed, None, "protocol.inbound", &pydantic).unwrap();
        assert!(text.contains("# why\n"), "{text}");
        assert!(text.contains("domain = [\"attrs\"]"), "{text}");
        assert_eq!(inbound(&text), ["pydantic"]);
        // Listed already: nothing added
        let (again, said) = with_allowed(&text, None, "protocol.inbound", &pydantic).unwrap();
        assert!(said.is_empty());
        assert_eq!(again, text);
        // A part's own table, found by its root; another root is none
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
                      [[part]]\nroot = \"api\"\nstack = \"python\"\nui_design = \"none\"\n";
        let (text, said) =
            with_allowed(parted, Some("api"), "protocol.inbound", &pydantic).unwrap();
        assert_eq!(said.len(), 1);
        let declaration = parse_declaration(&text).unwrap();
        assert!(declaration.parts[0].dependencies.allowed.is_empty());
        assert!(matches!(
            &declaration.parts[1].dependencies.allowed["protocol.inbound"],
            Allowed::Names(names) if names == &pydantic
        ));
        assert!(with_allowed(parted, Some("web"), "protocol.inbound", &pydantic).is_none());
        assert!(with_allowed("not = = toml", None, "protocol.inbound", &pydantic).is_none());
    }

    #[test]
    fn the_declaration_init_writes_reads_back() {
        for stack in known_stacks() {
            for ui in uis(stack).unwrap_or_else(|| vec![String::new()]) {
                let declaration: Declaration = parse_declaration(&declaration_text(stack, &ui))
                    .unwrap_or_else(|e| panic!("{stack}: {e}"));
                assert_eq!(declaration.stack, stack);
                assert_eq!(declaration.ui, (!ui.is_empty()).then_some(ui.clone()));
                assert!(Declared::new(declaration).is_ok(), "{stack} {ui}");
            }
        }
    }

    #[test]
    fn the_units_drafted_read_back_as_they_were_drafted_with_what_was_left_out_in_a_comment() {
        use crate::declaration::{Entries, UnitDeclaration};
        let unit = |name: &str, path: &str, root: Option<&str>, entry: &[&str]| UnitDeclaration {
            name: name.to_string(),
            path: path.to_string(),
            shared: false,
            entry: Entries::Many(entry.iter().map(|e| e.to_string()).collect()),
            root: root.map(String::from),
            absent: Vec::new(),
            allowed: Default::default(),
        };
        let drafted = Drafted {
            units: vec![
                unit(
                    "web",
                    "apps/web/src",
                    Some("apps/web"),
                    &["apps/web/src/main.tsx"],
                ),
                unit("odd", "packages/a \"b\" \u{306e}", None, &[]),
            ],
            left: vec![("packages/x\ny".to_string(), "holds no code".to_string())],
        };
        let text = declaration_with_units("typescript", "none", "package.json", &drafted);
        let declaration = parse_declaration(&text).unwrap();
        let read: Vec<_> = declaration
            .units
            .iter()
            .map(|u| (&u.name, &u.path, &u.root, u.entry.to_vec()))
            .collect();
        let was: Vec<_> = drafted
            .units
            .iter()
            .map(|u| (&u.name, &u.path, &u.root, u.entry.to_vec()))
            .collect();
        assert_eq!(read, was);
        assert!(Declared::new(declaration).is_ok());
        assert!(
            text.contains("workspace\n# in package.json that holds code"),
            "{text}"
        );
        assert!(text.ends_with("\n# No unit was drafted for:\n# - packages/x y: holds no code\n"));
        // The example is for a project with no workspace, and the fields above are the same
        assert!(!text.contains("# [[unit]]"), "{text}");
        let plain = declaration_text("typescript", "none");
        let fields = plain.split("\n# Units: ").next().unwrap();
        assert!(text.starts_with(fields));
    }

    #[test]
    fn a_lacking_field_is_added_under_its_comment_and_the_rest_is_kept() {
        let old = "# The project's own note\nstack = \"none\"\n";
        assert_eq!(lacking(old), Some(vec!["areas"]));
        assert_eq!(lacking("stack = \"none\"\nareas = []\n"), Some(Vec::new()));
        assert_eq!(lacking("stack = "), None);
        let tags = vec!["billing".to_string(), "ops".to_string()];
        let (text, added) = completed(old, &[("areas", First::List(tags))]);
        assert_eq!(added, ["areas = [\"billing\", \"ops\"]"]);
        assert!(text.starts_with(old), "{text}");
        assert!(text.contains(&format!("\n{AREAS_COMMENT}")), "{text}");
        assert_eq!(parse_declaration(&text).unwrap().areas, ["billing", "ops"]);
        // ui only with layers
        let python = "stack = \"python\"\nareas = []\n";
        assert_eq!(lacking(python), Some(vec!["ui_design"]));
        let (text, added) = completed(python, &[("ui_design", First::Name("none".into()))]);
        assert_eq!(added, ["ui_design = \"none\""]);
        assert!(text.contains(&format!("\n{UI_COMMENT}")), "{text}");
        assert_eq!(
            parse_declaration(&text).unwrap().ui.as_deref(),
            Some("none")
        );
    }

    #[test]
    fn the_declaration_init_writes_reads_back_with_its_example_of_units_taken_out_of_the_comment() {
        for stack in known_stacks().into_iter().filter(|s| *s != RECORDS_ONLY) {
            let text = declaration_text(stack, "none");
            // Last in the file: what is added to the end of the file by hand goes to the last unit, which is no mistake
            // of Rotproof's, but the upgrade's `files` and `declined` are above it
            let at = text.find("# Units:").unwrap();
            assert!(text.find("files = ").unwrap() < at && text.find("declined = ").unwrap() < at);
            // The example is comments alone, so the declaration is as without it
            assert!(
                parse_declaration(&text).unwrap().units.is_empty(),
                "{stack}"
            );
            // Taken out of the comment, the example is two units that read
            let example: String = text[at..]
                .lines()
                .skip(3)
                .map(|line| format!("{}\n", line.strip_prefix("# ").unwrap_or("")))
                .collect();
            let uncommented = format!("{}{example}", &text[..at]);
            let declared = Declared::new(
                parse_declaration(&uncommented)
                    .unwrap_or_else(|e| panic!("{stack}: {e}\n{uncommented}")),
            )
            .unwrap_or_else(|e| panic!("{stack}: {e:?}\n{uncommented}"));
            let [billing, cli] = &declared.units[..] else {
                panic!("{stack}: {:?}", declared.units);
            };
            assert!(billing.shared && !cli.shared, "{stack}");
            assert_eq!(cli.entries.len(), 1, "{stack}");
            assert_eq!(billing.root, "packages/billing", "{stack}");
        }
        // A repository of records only has no units to say
        assert!(!declaration_text(RECORDS_ONLY, "").contains("[[unit]]"));
    }
}
