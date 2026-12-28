//! Rotproof's guide, `.rotproof/AGENTS.md`, and the page beside it with the rules of the layers in full,
//! `.rotproof/layers.md`. The guide's section is cut from the page's text and the table written from
//! `layers/table.toml`, so that none of them can say otherwise than the others.
//!
//! The texts are in `project/rotproof/`, built into the binary. A rule that says something of its own in the section on
//! the layers keeps its text beside it, and gives it for a language (`environment::guide`, `suppressions::guide`): this
//! module puts the section together, and knows no rule but the layers'.
//!
//! The rules: "Upgrading Rotproof" and "The pages Rotproof writes" in SPECIFICATION.md.

use crate::declaration::Declared;
use crate::layers::{
    Language, Layout, NO_UI, RECORDS_ONLY, chosen_ui, fullest_ui, importable, known_stacks, layout,
    listed, table,
};
use crate::markers::TodoLink;
use crate::version::VERSION;

/// Rotproof's guide, from the root
pub const GUIDE: &str = ".rotproof/AGENTS.md";

/// The page that says the rules of the layers in full, from the root
pub const LAYERS: &str = ".rotproof/layers.md";

/// The heading of the rules of the units, on the page and in the guide, before whose they are in a project of parts
const UNITS_HEADING: &str = "The units";

/// Whose the section of the layers is, as its headings say it: nothing in a project that declares no part, and the
/// parts of `stack` in one that does (" of the python parts").
fn whose(stack: Option<&str>) -> String {
    stack.map_or(String::new(), |stack| format!(" of the {stack} parts"))
}

/// The key of `follows` that names the rules of the units on the page on the layers ([`LAYERS`]): its section under
/// their heading, that of the parts of `stack` in a project that declares parts.
pub fn units_key(stack: Option<&str>) -> String {
    let heading = format!("{UNITS_HEADING}{}", whose(stack));
    format!("{LAYERS}::{}", crate::markdown::slug(&heading))
}

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/AGENTS.md.in");
/// What the guide says of the comments of the code, at the end of the rule on a finding, to a project that has code
const COMMENTS_TEXT: &str = include_str!("../../../project/rotproof/comments.md.in");
/// What follows it in a project that declares `todo_link`
const TODO_LINK_TEXT: &str = include_str!("../../../project/rotproof/todo-link.md.in");
const LAYERS_PAGE_TEXT: &str = include_str!("../../../project/rotproof/layers-page.md.in");
/// What the guide says of the page, after the first heading of its section on the layers
const LAYERS_POINTER: &str = include_str!("../../../project/rotproof/layers-pointer.md.in");
const LAYERS_TEXT: &str = include_str!("../../../project/rotproof/layers.md.in");
const UNITS_TEXT: &str = include_str!("../../../project/rotproof/units.md.in");
/// What a project that declares parts is told once, before the section of each stack
const PARTS_TEXT: &str = include_str!("../../../project/rotproof/parts.md.in");
const UI_TEXT: &str = include_str!("../../../project/rotproof/ui.md.in");
/// The views that are templates, after [`UI_TEXT`] in a layout that reads templates
const UI_TEMPLATES_TEXT: &str = include_str!("../../../project/rotproof/ui-templates.md.in");
/// How the direction is read: the imports of a source file, or the dependencies of a crate
const DIRECTION_IMPORTS: &str = include_str!("../../../project/rotproof/direction-imports.md.in");
const DIRECTION_CARGO: &str = include_str!("../../../project/rotproof/direction-cargo.md.in");

/// The guide for the stack named `stack`, with the layers of the UI `ui` when it is named, and of the fullest one the
/// stack offers when it is not, as `rotproof create` writes it for a project that declares units when `units` and for
/// one that declares none when not, and whose `todo_link` is `link`. `Err` when the stack is unknown, or the UI is one
/// `rotproof init` would refuse for it.
pub fn guide_named(
    stack: &str,
    ui: Option<&str>,
    units: bool,
    link: Option<TodoLink>,
) -> Result<String, String> {
    let layout = named_layout(stack, ui)?;
    Ok(guide_with(stack, layout.as_ref(), units, link))
}

/// The page on the layers for the stack named `stack`, with the layers of the UI `ui` as [`guide_named`] has them.
/// `Err` where [`guide_named`] has one, and for a stack of no layers.
pub fn layers_page_named(stack: &str, ui: Option<&str>) -> Result<String, String> {
    named_layout(stack, ui)?
        .map(|layout| layers_page(stack, &layout))
        .ok_or_else(|| format!("stack \"{stack}\" has no layers, so no page on them"))
}

/// The layout of the stack named `stack` with the UI `ui`, or with the fullest the stack offers; `None` for a
/// repository of records only. `Err` when the stack is unknown, or the UI is one `rotproof init` would refuse for it.
fn named_layout(stack: &str, ui: Option<&str>) -> Result<Option<Layout>, String> {
    if !known_stacks().contains(&stack) {
        return Err(format!(
            "unknown stack {stack:?} (known: {})",
            known_stacks().join(", ")
        ));
    }
    let ui = match ui {
        Some(_) => chosen_ui(stack, ui)?,
        None => fullest_ui(stack),
    };
    if stack == RECORDS_ONLY {
        return Ok(None);
    }
    // The stack is known, and the UI is one it offers: chosen_ui or fullest_ui gave it
    let layout = layout(stack, &ui).expect("a known stack has a layout for a UI it offers");
    Ok(Some(layout))
}

/// A stack the code of a project is in: its name, the layout of its first part (of the project, when it declares no
/// part), and whether a part of it (the project) declares units.
struct Stack<'a> {
    name: &'a str,
    layout: Layout,
    units: bool,
}

/// The stacks of the project `declared` that has layers, in the order of its parts; `None` for a project of no part.
fn stacks_of(declared: &Declared) -> Option<Vec<Stack<'_>>> {
    if !declared.is_parted() {
        return None;
    }
    let mut stacks: Vec<Stack> = Vec::new();
    for view in declared.views() {
        let name = view.declaration.stack.as_str();
        let units = !view.declaration.units.is_empty();
        if let Some(seen) = stacks.iter_mut().find(|seen| seen.name == name) {
            seen.units |= units;
            continue;
        }
        let ui = view.declaration.ui.as_deref().unwrap_or(NO_UI);
        if let Some(layout) = layout(name, ui) {
            stacks.push(Stack {
                name,
                layout,
                units,
            });
        }
    }
    Some(stacks)
}

/// The guide of the project `declared`: the text `rotproof create` writes and `rotproof check` compares.
pub fn guide_of(declared: &Declared) -> String {
    match stacks_of(declared) {
        None => guide_with(
            &declared.declaration.stack,
            declared.layout.as_ref(),
            !declared.declaration.units.is_empty(),
            declared.todo_link,
        ),
        Some(stacks) => {
            let full = parted_layers(&stacks, |stack| stack.units);
            filled(GUIDE_TEXT, &said_stacks(&stacks))
                .replace("{kept}", KEPT)
                .replace("{layers}", &headlines(&full))
                .replace("{comments}", &comments(declared.todo_link))
        }
    }
}

/// The page on the layers of the project `declared`, which `rotproof create` writes beside the guide and `rotproof
/// check` compares; `None` for a repository of records only, which has no layers.
pub fn layers_page_of(declared: &Declared) -> Option<String> {
    match stacks_of(declared) {
        None => declared
            .layout
            .as_ref()
            .map(|layout| layers_page(&declared.declaration.stack, layout)),
        Some(stacks) => Some(
            filled(LAYERS_PAGE_TEXT, &said_stacks(&stacks))
                .replace("{layers}", &parted_layers(&stacks, |_| true)),
        ),
    }
}

/// The page on the layers of a project of `stack`, whose layout is `layout`.
pub fn layers_page(stack: &str, layout: &Layout) -> String {
    filled(LAYERS_PAGE_TEXT, &format!("stack \"{stack}\""))
        .replace("{layers}", &layers_section(layout, "", true))
}

/// `text` with the version and the stacks `said` filled in.
fn filled(text: &str, said: &str) -> String {
    text.replace("{version}", VERSION).replace("{stacks}", said)
}

/// The stacks of the parts, as the first line of the guide names them.
fn said_stacks(stacks: &[Stack]) -> String {
    let names: Vec<String> = stacks
        .iter()
        .map(|stack| format!("\"{}\"", stack.name))
        .collect();
    match names.split_last() {
        Some((last, first)) if !first.is_empty() => {
            format!("stacks {} and {last}", first.join(", "))
        }
        _ => format!("stack {}", names.join(", ")),
    }
}

/// What is said of the layers of a project that declares parts of the stacks `stacks` (one or more): what a part is,
/// then one section for each stack, with the rules of the units where `units` says so.
fn parted_layers(stacks: &[Stack], units: impl Fn(&Stack) -> bool) -> String {
    let sections: String = stacks
        .iter()
        .map(|stack| layers_section(&stack.layout, &whose(Some(stack.name)), units(stack)))
        .collect();
    format!("{PARTS_TEXT}{sections}")
}

/// What the guide of a project with layers says it keeps.
const KEPT: &str = "Rotproof keeps two things in this project: the layers (where code lives and what it may import) and the\n\
                    records in `docs/`.";

/// The guide for a project of `stack`, whose layout is `layout` (`None` for a repository of records only), with the
/// rules of the units when `units`, and no `todo_link`.
pub fn guide(stack: &str, layout: Option<&Layout>, units: bool) -> String {
    guide_with(stack, layout, units, None)
}

/// [`guide`] for a project whose declaration has the `todo_link` `link`.
fn guide_with(stack: &str, layout: Option<&Layout>, units: bool, link: Option<TodoLink>) -> String {
    let (kept, layers, comments) = match layout {
        None => (
            format!(
                "Rotproof keeps the records in `docs/` in this project. It has no layers: its stack is \"{stack}\"."
            ),
            String::new(),
            String::new(),
        ),
        Some(layout) => (
            KEPT.to_string(),
            headlines(&layers_section(layout, "", units)),
            comments(link),
        ),
    };
    filled(GUIDE_TEXT, &format!("stack \"{stack}\""))
        .replace("{kept}", &kept)
        .replace("{layers}", &layers)
        .replace("{comments}", &comments)
}

/// What the guide says of the comments of the code to a project that has code: what `rotproof check` fails on, and the
/// form that may stay when the declaration has the `todo_link` `link`.
fn comments(link: Option<TodoLink>) -> String {
    let form = link.map_or_else(String::new, |link| {
        TODO_LINK_TEXT
            .replace("{example}", link.example())
            .replace("{reference}", link.reference_name())
    });
    format!("{COMMENTS_TEXT}{form}")
}

/// The guide's text of the layers `full`, which the page says in full: its headings and tables as they are, and of each
/// rule, a list item that starts with a sentence in bold, that sentence alone; after the first heading, where the rest
/// is. `full` holds nothing else at the top level, as the texts in `project/rotproof/` are written; what is indented
/// under an item is the item's.
fn headlines(full: &str) -> String {
    let mut text = String::new();
    let mut pointed = false;
    let mut lines = full.lines();
    while let Some(line) = lines.next() {
        if line.starts_with('#') {
            text.push_str(&format!("\n{line}\n\n"));
            if !pointed {
                text.push_str(LAYERS_POINTER);
                text.push('\n');
                pointed = true;
            }
        } else if line.starts_with('|') {
            if !text.ends_with("|\n") && !text.ends_with("\n\n") {
                text.push('\n');
            }
            text.push_str(&format!("{line}\n"));
        } else if let Some(rest) = line.strip_prefix("- **") {
            if text.ends_with("|\n") {
                text.push('\n');
            }
            // The sentence in bold may run over the lines that follow
            let mut item = String::from("- **");
            let mut rest = rest.to_string();
            loop {
                if let Some(end) = rest.find("**") {
                    item.push_str(&rest[..end + 2]);
                    break;
                }
                item.push_str(&rest);
                match lines.next() {
                    Some(next) => rest = format!("\n{next}"),
                    None => break,
                }
            }
            text.push_str(&format!("{item}\n"));
        }
    }
    text
}

/// The section on the layers: the rules, the table of where each layer lives in this stack and what it may import, and
/// what each rule of the code says in this stack's language, with the rules of the units when `with_units`. `which`
/// says whose it is in the heading, for the guide that holds one section for each stack.
fn layers_section(layout: &Layout, which: &str, with_units: bool) -> String {
    let direction = match layout.language {
        Language::Python | Language::TypeScript => DIRECTION_IMPORTS,
        Language::Rust => DIRECTION_CARGO,
    };
    let rules = [
        crate::inner_io::guide(layout.language),
        crate::environment::guide(layout.language),
        crate::suppressions::guide(layout.language).to_string(),
        crate::safety::guide(layout.language).to_string(),
        crate::raw_html::guide(layout.language).to_string(),
        crate::raw_types::guide(layout.language),
        crate::validated_types::guide(layout.language).to_string(),
        crate::copies::guide().to_string(),
        crate::dependencies::guide(layout.language).to_string(),
    ]
    .concat();
    let units = if with_units {
        units(layout, which)
    } else {
        String::new()
    };
    LAYERS_TEXT
        .replace("{which}", which)
        .replace("{entry}\n", entry_rule(layout.language))
        .replace("{direction}\n", direction)
        .replace("{units}", &units)
        .replace("{rules}", &rules)
        .replace("{not_layers}", &not_layers(layout))
        .replace("{table}", &rows(layout))
        .replace("{ui}", &ui(layout))
        .replace("{vocabulary}\n", crate::vocabulary::guide(layout.language))
}

/// The rules of the units, which a project that declares `[[unit]]` is held to: the same in every stack but for where
/// a unit sits and how one unit names another's layer, which are said in the stack's language. The guide is the same
/// for every project of a stack, so no unit of the project is named. They are the last of the section of the layers,
/// under a heading of their own, with `which` after it as after the section's, so that their section ends where the
/// section of the layers does and a knowledge document follows them alone ([`units_key`]).
fn units(layout: &Layout, which: &str) -> String {
    let (at, names) = match layout.language {
        Language::Python => (
            "Put the layers in `packages/<unit>/src/<unit>` in a monorepo, or in `<unit>` at the root in a modular\n  \
             monolith. Python imports a unit as the name of its directory, so the directory is named as the unit is,\n  \
             and no two units have a directory of one name, nor one named as a module of Python's standard library\n  \
             (`queue`, `string`).",
            "Write `billing.protocol.inbound`, not `billing`. Python finds a bare `domain` from where the program\n  \
             starts, which is the layer of the root and not the unit's own: a unit imports its own layers as\n  \
             `billing.domain`, or relatively.",
        ),
        Language::TypeScript => (
            "Put the layers in `packages/<unit>/src` in a monorepo, with the unit's `package.json` in\n  \
             `packages/<unit>`, which is its `root`.",
            "Write `@acme/billing/protocol/inbound`, not `@acme/billing`, the name its `package.json` gives, and\n  \
             export the layers there.",
        ),
        Language::Rust => (
            "Put the layers in `packages/<unit>` or `crates/<unit>`, each layer a crate in it. A crate's name starts\n  \
             with its unit's (`billing_domain`, `billing_protocol`), so that cargo takes the crates of two units for\n  \
             what they are.",
            "A crate depends on the crate of the layer it imports, and that is a layer of the unit.",
        ),
    };
    // What the top of a unit may hold besides its entry files is the layout's `unit_files`
    let own = match layout.unit_files.as_slice() {
        [] => String::new(),
        files => format!(
            " and its own {}, which imports no layer",
            files
                .iter()
                .map(|file| format!("`{file}`"))
                .collect::<Vec<_>>()
                .join(" and ")
        ),
    };
    // A blank line after the rule before it, which ends with its line
    let text = UNITS_TEXT
        .replace("{heading}", UNITS_HEADING)
        .replace("{which}", which)
        .replace("{where}", at)
        .replace("{names}", names)
        .replace("{own}", &own)
        .replace("{manifest}", &layout.manifest);
    format!("\n{text}")
}

/// The rule that no code imports an entry file, a bullet of its own, so that `init` tells of it as a rule added and a
/// finding names its lines. None for Rust (SPECIFICATION.md, "Imports of an entry file").
fn entry_rule(language: Language) -> &'static str {
    match language {
        Language::Python => {
            "- **No code imports an entry file.** It starts the program through `composition`, so what imports it \
             reaches every\n  layer.\n"
        }
        Language::TypeScript => {
            "- **No code imports an entry file.** It starts the program through `composition`, so what imports it \
             reaches every\n  layer. `composition`, `infrastructure` and `ui` may still start one as a worker \
             (`?worker`, `?sharedworker`) or take\n  its URL (`?url`), which takes nothing of what is in it.\n"
        }
        Language::Rust => "",
    }
}

/// The table of the layers: each place of the layout, where it lives and what it may import, and the entry file.
fn rows(layout: &Layout) -> String {
    let mut rows = vec![
        "| Layer | Where | May import |".to_string(),
        "|---|---|---|".to_string(),
    ];
    let places = layout.places(&table());
    for place in &places {
        let importable = importable(place);
        let has_levels = places.iter().any(|p| p.is_level_of(place));
        let imports = if has_levels {
            "Nothing: it holds only its levels".to_string()
        } else if importable.is_empty() {
            "No other layer".to_string()
        } else {
            capitalized(&importable)
        };
        rows.push(format!(
            "| `{}` | `{}/` | {imports} |",
            place.name, place.path
        ));
    }
    if let Some(entry) = layout.entry(&table()) {
        rows.push(format!(
            "| The entry file, no layer | `{}` | {} |",
            entry.path,
            listed(&entry.imports)
        ));
    }
    format!("{}\n", rows.join("\n"))
}

/// `text` with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(chars)
        .collect()
}

/// The paths of the layout that are no layer, and the names that make a file a test, each on a line of their own in the
/// list item; nothing when there are none.
fn not_layers(layout: &Layout) -> String {
    let mut text = String::new();
    if !layout.not_layers.is_empty() {
        // Paths from the root, as `unchecked` writes them
        text.push_str(&format!(
            "\n  {} {}, and may hold code: a test imports any layer, and no code that is not a test imports one.",
            listed(&layout.not_layers),
            if layout.not_layers.len() == 1 {
                "is not a layer"
            } else {
                "are not layers"
            }
        ));
    }
    if let Some(tests) = &layout.tests {
        let names: Vec<String> = tests.names.iter().map(|n| format!("`{n}`")).collect();
        let directories: Vec<String> = tests
            .directories
            .iter()
            .map(|d| format!("`{d}/`"))
            .collect();
        text.push_str(&format!(
            "\n  A source file named {}, and any file in {}, is a test: the names Vitest and Jest take by\n  default, \
             and the only way Rotproof tells a test, since a test sits beside the code it tests. A test is no\n  code \
             of a layer: it imports any layer, uses the packages of `devDependencies`, reads the environment and\n  \
             sits in any directory of `src/`, and `rotproof check` prints how many files it read as tests\n  \
             (`tests:`). No code that is not a test imports one: move what both need out of the test into a layer.",
            names.join(" or "),
            directories.join(" or ")
        ));
    }
    text
}

/// The rules of the screens, when the layout has `ui`: atomic design, and where a view may not go.
fn ui(layout: &Layout) -> String {
    let has = |name: &String| !layout.leaves_out(name);
    let mut ui = if layout.leaves_out("ui") {
        String::new()
    } else {
        UI_TEXT.to_string()
    };
    if let Some(templates) = layout
        .templates
        .as_ref()
        .filter(|_| !layout.leaves_out("ui"))
    {
        let extensions: Vec<String> = templates
            .extensions
            .iter()
            .map(|e| format!("`.{e}`"))
            .collect();
        ui.push_str(
            &UI_TEMPLATES_TEXT
                .replace("{extensions}", &extensions.join(", "))
                .replace("{read_as}", &crate::templates::read_as(templates)),
        );
    }
    let no_view = layout.no_view.as_ref().filter(|n| n.layers.iter().any(has));
    if let Some(no_view) = no_view {
        let names: Vec<String> = no_view.layers.iter().filter(|n| has(n)).cloned().collect();
        let files: Vec<String> = no_view
            .extensions
            .iter()
            .map(|e| format!("`.{e}`"))
            .collect();
        ui.push_str(&format!(
            "- **{} holds no view, and `rotproof check` fails on a {} file there.** Rotproof tells a view by the \
             extension alone, so a view written without JSX (`createElement` in a `.ts` file) passes: do not write \
             one. To fix a finding, {}.\n",
            listed(&names),
            files.join(" or "),
            no_view.goes
        ));
    }
    ui
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::{NO_UI, STACKS, uis};
    use crate::running;

    #[test]
    fn that_no_code_imports_an_entry_file_is_a_rule_of_its_own_in_python_and_typescript_alone() {
        const RULE: &str = "- **No code imports an entry file.**";
        for (stack, _) in crate::layers::STACKS {
            for ui in crate::layers::uis(stack).unwrap() {
                let layout = crate::layers::layout(stack, &ui).unwrap();
                for text in [
                    guide(stack, Some(&layout), true),
                    layers_page(stack, &layout),
                ] {
                    let said = text.lines().filter(|line| line.starts_with(RULE)).count();
                    assert_eq!(said, usize::from(*stack != *"rust"), "{stack}");
                    // Nor anywhere else, so that the page of Rust, which has its own, says nothing of it
                    assert_eq!(
                        text.matches("imports an entry file").count(),
                        said,
                        "{stack}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_stack_has_a_guide_with_every_placeholder_filled() {
        let mut guides: Vec<String> = STACKS
            .iter()
            .flat_map(|(stack, _)| {
                uis(stack).unwrap().into_iter().flat_map(move |ui| {
                    let layout = layout(stack, &ui).unwrap();
                    [
                        guide(stack, Some(&layout), true),
                        layers_page(stack, &layout),
                    ]
                })
            })
            .collect();
        guides.push(guide(RECORDS_ONLY, None, false));
        let parts = parted_with_units(&[
            ("py", "python", "atomic", true),
            ("ts", "typescript", "atomic", true),
            ("rs", "rust", "none", true),
        ]);
        guides.push(guide_of(&parts));
        guides.push(layers_page_of(&parts).unwrap());
        // What stands in a template for a value: a lowercase name in braces, which no filled text holds
        let placeholder = regex::Regex::new(r"\{[a-z_]+\}").unwrap();
        for text in &guides {
            let left: Vec<&str> = placeholder
                .find_iter(text)
                .map(|found| found.as_str())
                .collect();
            assert!(left.is_empty(), "{left:?} left in:\n{text}");
            assert!(text.contains(env!("CARGO_PKG_VERSION")));
        }
    }

    #[test]
    fn a_named_stack_gets_the_guide_of_the_ui_named_or_of_the_fullest_and_the_ui_is_judged_as_init_does()
     {
        let of = |ui: &str| guide("typescript", layout("typescript", ui).as_ref(), false);
        assert_eq!(
            guide_named("typescript", Some("none"), false, None),
            Ok(of("none"))
        );
        assert_eq!(
            guide_named("typescript", Some("atomic"), false, None),
            Ok(of("atomic"))
        );
        assert_eq!(
            guide_named("typescript", None, false, None),
            Ok(of("atomic"))
        );
        assert_ne!(of("none"), of("atomic"));
        assert_eq!(
            guide_named("rust", Some("none"), false, None),
            guide_named("rust", None, false, None)
        );
        assert_eq!(
            guide_named("none", None, false, None),
            Ok(guide(RECORDS_ONLY, None, false))
        );
        // The checks of `rotproof init --ui-design`, in its words
        for (stack, ui) in [("typescript", "x"), ("python", ""), ("rust", "atomic")] {
            let said = guide_named(stack, Some(ui), false, None).unwrap_err();
            assert!(said.starts_with("unknown UI"), "{stack} {ui}: {said}");
        }
        assert!(
            guide_named("none", Some("none"), false, None)
                .unwrap_err()
                .contains("has no layers")
        );
        assert!(
            guide_named("cobol", Some("none"), false, None)
                .unwrap_err()
                .starts_with("unknown stack")
        );
    }

    #[test]
    fn the_direction_the_environment_and_the_comments_for_a_checker_are_said_in_the_language_of_the_stack()
     {
        let text = |stack: &str| layers_page(stack, &layout(stack, NO_UI).unwrap());
        let (python, typescript, rust) = (text("python"), text("typescript"), text("rust"));
        assert!(python.contains("`os.environ`") && python.contains("# type: ignore"));
        assert!(typescript.contains("`process.env`") && typescript.contains("@ts-ignore"));
        // Rust's compiler has no comment that switches it off
        assert!(rust.contains("`std::env::var`") && !rust.contains("switch the type checker off"));
        for (page, direction, other) in [
            (python, DIRECTION_IMPORTS, DIRECTION_CARGO),
            (typescript, DIRECTION_IMPORTS, DIRECTION_CARGO),
            (rust, DIRECTION_CARGO, DIRECTION_IMPORTS),
        ] {
            assert!(page.contains(direction) && !page.contains(other), "{page}");
        }
    }

    #[test]
    fn the_guide_says_where_a_view_is_not_allowed_only_in_the_stack_that_checks_it() {
        let said = "`presentation` holds no view, and `rotproof check` fails on a `.tsx` or `.jsx` file there";
        let ts = |ui: &str| layers_page("typescript", &layout("typescript", ui).unwrap());
        assert!(ts("atomic").contains(said));
        assert!(ts("atomic").contains("move the component into src/ui"));
        assert!(!ts(NO_UI).contains("holds no view"));
        assert!(
            !layers_page("python", &layout("python", "atomic").unwrap()).contains("holds no view")
        );
        assert!(!layers_page("rust", &layout("rust", NO_UI).unwrap()).contains("holds no view"));
        // The guide says the sentence in bold, and not how to fix a finding
        assert!(
            guide_named("typescript", None, false, None)
                .unwrap()
                .contains(said)
        );
        assert!(
            !guide_named("typescript", None, false, None)
                .unwrap()
                .contains("move the component")
        );
    }

    #[test]
    fn the_guide_of_a_stack_with_layers_says_the_protocol_layer_writes_no_raw_type_in_its_language()
    {
        let said = "The `protocol` layer and its levels write no raw type.";
        for (stack, counts) in [
            ("python", "`typing.Any` and `object`"),
            ("typescript", "the type `any`"),
            ("rust", "`std::any::Any`"),
        ] {
            let page = layers_page(stack, &layout(stack, &fullest_ui(stack)).unwrap());
            assert!(page.contains(said) && page.contains(counts), "{stack}");
            assert!(
                guide_named(stack, None, false, None)
                    .unwrap()
                    .contains(said),
                "{stack}"
            );
        }
        // A repository of records only has no layer to judge
        assert!(
            !guide_named("none", None, false, None)
                .unwrap()
                .contains("raw type")
        );
    }

    #[test]
    fn the_table_lists_every_place_of_the_layout() {
        let every = STACKS.iter().flat_map(|(stack, _)| {
            uis(stack)
                .unwrap()
                .into_iter()
                .map(move |ui| (*stack, layout(stack, &ui).unwrap()))
        });
        for (stack, layout) in every {
            let text = guide(stack, Some(&layout), false);
            let page = layers_page(stack, &layout);
            let places = layout.places(&table());
            assert!(!places.is_empty());
            for place in places {
                let row = format!("| `{}` | `{}/` |", place.name, place.path);
                assert!(text.contains(&row), "{stack}: no row {row}");
                assert!(page.contains(&row), "{stack}: no row {row} on the page");
            }
            assert_eq!(
                page.contains("atomic design"),
                !layout.leaves_out("ui"),
                "{stack}: the rule on ui goes with the layer"
            );
        }
    }

    /// The project of the parts `parts` (each `root stack ui_design`), as the declaration writes them.
    fn parted(parts: &[(&str, &str, &str)]) -> Declared {
        let tables: String = parts
            .iter()
            .map(|(root, stack, ui)| {
                format!("[[part]]\nroot = \"{root}\"\nstack = \"{stack}\"\nui_design = \"{ui}\"\n")
            })
            .collect();
        let declaration = crate::declaration::parse_declaration(&format!("areas = []\n{tables}"));
        Declared::new(declaration.unwrap()).unwrap()
    }

    #[test]
    fn the_guide_of_parts_of_one_stack_says_the_parts_once_and_has_one_section_of_the_stack() {
        for (stack, ui) in [
            ("python", "none"),
            ("typescript", "atomic"),
            ("rust", "none"),
        ] {
            let of_stack = layers_page(stack, &layout(stack, ui).unwrap());
            let section = format!("## The layers of the {stack} parts");
            for parts in [
                vec![(".", stack, ui)],
                vec![("apps/a", stack, ui)],
                vec![("a", stack, ui), ("b", stack, ui)],
            ] {
                let declared = parted(&parts);
                let text = guide_of(&declared);
                let page = layers_page_of(&declared).unwrap();
                // The parts are said once, the layers of the stack once, and nothing differs with the roots
                for once in [
                    "## The parts",
                    section.as_str(),
                    "## The records",
                    "## Running Rotproof",
                ] {
                    assert_eq!(text.matches(once).count(), 1, "{stack} {parts:?}: {once}");
                }
                for once in ["## The parts", section.as_str()] {
                    assert_eq!(page.matches(once).count(), 1, "{stack} {parts:?}: {once}");
                }
                assert!(text.contains(&format!("(Rotproof {VERSION}, stack \"{stack}\")")));
                assert!(page.contains(&format!("(Rotproof {VERSION}, stack \"{stack}\")")));
                assert!(page.contains("every path in them is from the root of the part"));
                // What the section says is what the page of the stack says of the layers, the rules of the units under
                // a heading that says whose they are too
                let layers = &of_stack[of_stack.find("## The layers").unwrap()..];
                let units = format!("### The units of the {stack} parts");
                assert!(
                    page.contains(&layers.replacen("## The layers", &section, 1).replacen(
                        "### The units",
                        &units,
                        1
                    )),
                    "{stack} {parts:?}"
                );
                assert_eq!(page.matches(&units).count(), 1, "{stack} {parts:?}");
            }
        }
        // A project of no part: the guide and the page of its own stack
        let one = Declared::new(
            crate::declaration::parse_declaration(
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
            )
            .unwrap(),
        )
        .unwrap();
        let rust = layout("rust", NO_UI).unwrap();
        assert_eq!(guide_of(&one), guide("rust", Some(&rust), false));
        assert_eq!(layers_page_of(&one), Some(layers_page("rust", &rust)));
    }

    #[test]
    fn the_guide_of_parts_of_several_stacks_says_the_parts_once_and_the_layers_of_each_stack_in_order()
     {
        let declared = parted(&[
            ("api", "python", "none"),
            ("ui", "typescript", "atomic"),
            ("tools", "python", "atomic"),
        ]);
        for text in [guide_of(&declared), layers_page_of(&declared).unwrap()] {
            // Each stack once, with the layers of its first part, in the order of the parts
            let python = text.find("## The layers of the python parts").unwrap();
            let typescript = text.find("## The layers of the typescript parts").unwrap();
            assert!(text.find("## The parts").unwrap() < python && python < typescript);
            assert_eq!(text.matches("## The layers of the python parts").count(), 1);
            assert!(text.contains("stacks \"python\" and \"typescript\""));
            // The UI is the first part's: none for Python (so no atoms there), and the fullest for TypeScript
            assert!(!text[python..typescript].contains("| `ui.atoms` |"));
            assert!(text[typescript..].contains("| `ui.atoms` |"));
        }
        assert_eq!(guide_of(&declared).matches("## The records").count(), 1);
    }

    #[test]
    fn the_guide_says_the_rules_of_the_units_only_to_a_project_that_declares_units_and_the_page_to_every_one()
     {
        let said = "declares them as units";
        let declared = |units: &str| {
            let text = format!("stack = \"rust\"\nareas = []\nui_design = \"none\"\n{units}");
            Declared::new(crate::declaration::parse_declaration(&text).unwrap()).unwrap()
        };
        let one = declared("");
        let two = declared(
            "[[unit]]\nname = \"a\"\npath = \"crates/a\"\n[[unit]]\nname = \"b\"\npath = \"crates/b\"\n",
        );
        assert!(!guide_of(&one).contains(said));
        assert!(guide_of(&two).contains(said));
        assert_eq!(layers_page_of(&one), layers_page_of(&two));
        assert!(layers_page_of(&one).unwrap().contains(said));
        // In a project of parts, by the parts of each stack
        let parts = |units: &str| {
            let text = format!(
                "areas = []\n[[part]]\nroot = \"api\"\nstack = \"python\"\nui_design = \"none\"\n\
                 [[part]]\nroot = \"web\"\nstack = \"typescript\"\nui_design = \"none\"\n{units}"
            );
            guide_of(&Declared::new(crate::declaration::parse_declaration(&text).unwrap()).unwrap())
        };
        assert!(!parts("").contains(said));
        let with = parts(
            "[[part.unit]]\nname = \"a\"\npath = \"web/packages/a/src\"\nroot = \"web/packages/a\"\n",
        );
        let typescript = with.find("## The layers of the typescript parts").unwrap();
        assert!(!with[..typescript].contains(said) && with[typescript..].contains(said));
    }

    #[test]
    fn the_guide_says_each_rule_of_the_layers_in_its_sentence_in_bold_and_sends_to_the_page() {
        for stack in known_stacks().iter().filter(|s| **s != RECORDS_ONLY) {
            let layout = layout(stack, &fullest_ui(stack)).unwrap();
            let text = guide(stack, Some(&layout), true);
            let page = layers_page(stack, &layout);
            assert!(
                text.contains(&format!("in full in `{LAYERS}`"))
                    && text.contains("read the lines of that page it names")
                    && text.contains("and read that rule alone"),
                "{stack}"
            );
            // Every sentence in bold that starts a rule on the page is in the guide, and nothing of the page past it
            let bold: Vec<&str> = page
                .split("\n- **")
                .skip(1)
                .map(|item| &item[..item.find("**").unwrap()])
                .collect();
            assert!(bold.len() > 10, "{stack}");
            for sentence in bold {
                assert!(text.contains(sentence), "{stack}: {sentence}");
            }
            let layers =
                &text[text.find("## The layers").unwrap()..text.find("## The records").unwrap()];
            assert!(!layers.contains("rotproof approve --prune"), "{stack}");
            assert!(!layers.contains("```"), "{stack}");
        }
    }

    #[test]
    fn the_table_says_what_each_place_may_import_as_its_documentation_does() {
        let layout = layout("python", "atomic").unwrap();
        let text = guide("python", Some(&layout), false);
        for row in [
            "| `ui` | `ui/` | Nothing: it holds only its levels |",
            "| `ui.pages` | `ui/pages/` | The levels below it, and `presentation.models`, `presentation.display` and \
             `protocol.inbound` |",
            "| `ui.organisms` | `ui/organisms/` | The levels below it, and `presentation.display` |",
            "| `ui.molecules` | `ui/molecules/` | The levels below it |",
            "| `ui.atoms` | `ui/atoms/` | No other layer |",
            "| `presentation` | `presentation/` | Nothing: it holds only its levels |",
            "| `presentation.models` | `presentation/models/` | The levels below it, and `protocol.inbound` |",
            "| `presentation.display` | `presentation/display/` | No other layer |",
            "| `infrastructure` | `infrastructure/` | Nothing: it holds only its levels |",
            "| `infrastructure.inbound` | `infrastructure/inbound/` | `protocol.inbound` |",
            "| `protocol.outbound` | `protocol/outbound/` | `domain` |",
            "| `domain` | `domain/` | No other layer |",
            "| The entry file, no layer | `__main__.py` | `composition` |",
        ] {
            assert!(text.contains(row), "no row {row}:\n{text}");
        }
    }

    #[test]
    fn the_guide_of_a_stack_with_layers_says_what_a_unit_is_and_a_repository_of_records_only_does_not()
     {
        let section = "declares them as units: one `[[unit]]` in `.config/rotproof.toml` for each";
        // The guide is of the stack alone, the same for every project in it, so no unit of the project is named
        for (stack, ui, where_it_sits, names) in [
            (
                "python",
                "atomic",
                "`packages/<unit>/src/<unit>`",
                "`billing.protocol.inbound`",
            ),
            (
                "typescript",
                "none",
                "`packages/<unit>/src`",
                "`@acme/billing/protocol/inbound`",
            ),
            (
                "rust",
                "none",
                "`packages/<unit>` or `crates/<unit>`",
                "`billing_domain`",
            ),
        ] {
            let text = layers_page(stack, &layout(stack, ui).unwrap());
            // The text is wrapped
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(text.contains(section), "{stack}");
            assert!(
                text.contains(where_it_sits) && text.contains(names),
                "{stack}"
            );
            for rule in [
                "no other unit unless it is shared",
                "never in a cycle",
                "`application` never imports another unit's",
                "never the unit as a whole",
            ] {
                assert!(
                    text.to_lowercase().contains(&rule.to_lowercase()),
                    "{stack}: {rule}"
                );
            }
            // The other stacks' words stay with theirs
            for other in [
                "billing.protocol.inbound",
                "@acme/billing",
                "billing_domain",
            ] {
                assert_eq!(
                    text.contains(other),
                    names.contains(other),
                    "{stack}: {other}"
                );
            }
        }
        assert!(!guide(RECORDS_ONLY, None, false).contains("[[unit]]"));
        // The ui makes no difference to the section, from its heading to its end
        for stack in ["python", "typescript"] {
            let unit_section = |ui: &str| {
                let page = layers_page(stack, &layout(stack, ui).unwrap());
                followed_section(&page, &units_key(None))
                    .unwrap()
                    .to_string()
            };
            assert_eq!(unit_section("atomic"), unit_section(NO_UI), "{stack}");
        }
    }

    #[test]
    fn every_guide_sends_to_the_page_on_running_rotproof_that_is_written() {
        let mut guides: Vec<String> = known_stacks()
            .iter()
            .filter(|stack| **stack != RECORDS_ONLY)
            .map(|stack| guide(stack, layout(stack, &fullest_ui(stack)).as_ref(), true))
            .collect();
        guides.push(guide(RECORDS_ONLY, None, false));
        for text in guides {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let says = format!("Read `{}`", running::PATH);
            assert!(text.contains(&says), "{says}");
            assert!(!text.contains("skill"));
            // How to upgrade, and when to run which command, are the page's
            for theirs in ["commit of its own", "rotproof follows knowledge/<slug>.md"] {
                assert!(running::RUNNING.contains(theirs), "{theirs}");
                assert!(!text.contains(theirs), "{theirs}: {text}");
            }
        }
    }

    #[test]
    fn a_vocabulary_is_written_once_in_domain_and_re_exported_with_what_one_is_in_the_stack() {
        let said = [
            ("python", "`from domain.song import Kind`"),
            (
                "typescript",
                "`export { KINDS, type Kind } from \"../../domain/song\";`",
            ),
            ("rust", "`domain::song::Kind`"),
        ];
        for stack in known_stacks().iter().filter(|s| **s != RECORDS_ONLY) {
            let text = layers_page(stack, &layout(stack, &fullest_ui(stack)).unwrap());
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            for rule in [
                "is written once, in the unit's own `domain`, and `protocol.inbound` re-exports it",
                "never write a list of their own",
                "a function of `domain` that takes the kind",
                "A record is never imported so",
            ] {
                assert!(text.contains(rule), "{stack}: {rule}");
            }
            let (_, import) = said.iter().find(|(s, _)| s == stack).unwrap();
            assert!(text.contains(import), "{stack}: {import}");
            // Each stack says its own language alone
            for (other, import) in said.iter().filter(|(s, _)| s != stack) {
                assert!(!text.contains(import), "{stack} says {other}");
            }
        }
        assert!(!guide(RECORDS_ONLY, None, false).contains("vocabulary"));
    }

    #[test]
    fn a_repository_of_records_only_has_no_section_on_layers() {
        let text = guide(RECORDS_ONLY, None, false);
        assert!(!text.contains("## The layers"));
        assert!(text.contains("## The records"));
    }

    #[test]
    fn the_guide_says_what_fails_in_a_comment_only_where_comments_are_read_and_todo_link_only_where_declared()
     {
        let fails = "`rotproof check` fails on `TODO`, `FIXME`, `XXX`, `HACK` and `NOTE`";
        let of = |declaration: &str| {
            let declaration = crate::declaration::parse_declaration(declaration).unwrap();
            guide_of(&Declared::new(declaration).unwrap())
        };
        // No comment is read in a repository of records only, so nothing fails there
        let none = of("stack = \"none\"\nareas = []\n");
        assert!(none.contains("**A finding is never left in a comment.**"));
        assert!(!none.contains("`TODO`") && !none.contains("todo_link"));
        for start in [
            "areas = []\nstack = \"rust\"\nui_design = \"none\"\n{link}",
            "areas = []\n{link}[[part]]\nroot = \"a\"\nstack = \"rust\"\nui_design = \"none\"\n",
        ] {
            let plain = of(&start.replace("{link}", ""));
            assert!(plain.contains(fails));
            // The key is a person's to declare, so a project without it is not told of it
            assert!(!plain.contains("todo_link"), "{plain}");
            for (value, form) in [
                ("number", "`TODO(#123): what is left`"),
                ("key", "`TODO(ABC-123): what is left`"),
            ] {
                let linked = of(&start.replace("{link}", &format!("todo_link = \"{value}\"\n")));
                assert!(linked.contains(fails) && linked.contains(form));
                assert!(linked.contains(&format!("Write only the {value} of an issue")));
                assert!(linked.contains("never change `todo_link`"));
            }
        }
    }

    /// The most bytes the guide of a project of one stack may hold, with every UI, with units or none, and with a
    /// `todo_link` or none. An agent loads it into every session. This bound, and the two of the other guides, are the
    /// largest when they were set plus about 10%, to stop the guide growing.
    const GUIDE_MAX: usize = 9 * 1024 + 512;
    /// The most bytes the guide of a repository of records only may hold: little but the rules of the records, which
    /// every other guide says too.
    const RECORDS_GUIDE_MAX: usize = 3 * 1024 + 768;
    /// The most bytes the guide's section on the layers of one stack may hold.
    const SECTION_MAX: usize = 5 * 1024;
    /// The most bytes the guide of a project of parts may hold, in every combination of the three stacks.
    const PARTS_GUIDE_MAX: usize = 18 * 1024 + 512;
    /// The most bytes the page on the layers may hold: it is read only when needed, so this stops it growing.
    const PAGE_MAX: usize = 40 * 1024;
    /// The most bytes the page on running Rotproof may hold, read only when needed as the page on the layers is.
    const RUNNING_MAX: usize = 13 * 1024;
    /// The most bytes the rules of `docs/knowledge/` may hold, read only when a document is written.
    const RULES_MAX: usize = 9 * 1024 + 512;

    /// `text` within `max` bytes, or what is over, said for `what`.
    fn within(what: &str, text: &str, max: usize) -> Result<(), String> {
        match text.len() {
            len if len <= max => Ok(()),
            len => Err(format!(
                "{what} is {len} bytes, {} over the most it may hold, {max}",
                len - max
            )),
        }
    }

    #[test]
    fn the_guide_and_the_page_on_the_layers_stay_within_their_size_in_every_stack_ui_and_units() {
        let mut over = Vec::new();
        let none = guide(RECORDS_ONLY, None, false);
        over.extend(within("the guide of none", &none, RECORDS_GUIDE_MAX).err());
        for (stack, _) in STACKS {
            for ui in uis(stack).unwrap() {
                let layout = layout(stack, &ui).unwrap();
                for units in [false, true] {
                    for link in [None, Some(TodoLink::Number), Some(TodoLink::Key)] {
                        let text = guide_with(stack, Some(&layout), units, link);
                        let what = format!(
                            "the guide of {stack}, ui {ui}, units {units}, todo_link {link:?}"
                        );
                        over.extend(within(&what, &text, GUIDE_MAX).err());
                    }
                    let section = headlines(&layers_section(&layout, "", units));
                    let what =
                        format!("the section on the layers of {stack}, ui {ui}, units {units}");
                    over.extend(within(&what, &section, SECTION_MAX).err());
                }
                let what = format!("the page on the layers of {stack}, ui {ui}");
                over.extend(within(&what, &layers_page(stack, &layout), PAGE_MAX).err());
            }
        }
        assert!(over.is_empty(), "{}", over.join("\n"));
    }

    /// The project whose parts are `parts` (each `root stack ui_design`, and whether the part declares a unit), with a
    /// `todo_link`, whose form the guide says then.
    fn parted_with_units(parts: &[(&str, &str, &str, bool)]) -> Declared {
        let tables: String = parts
            .iter()
            .map(|(root, stack, ui, units)| {
                let unit =
                    format!("[[part.unit]]\nname = \"{root}core\"\npath = \"{root}/{root}core\"\n");
                format!(
                    "[[part]]\nroot = \"{root}\"\nstack = \"{stack}\"\nui_design = \"{ui}\"\n{}",
                    if *units { unit } else { String::new() }
                )
            })
            .collect();
        let declaration = crate::declaration::parse_declaration(&format!(
            "areas = []\ntodo_link = \"number\"\n{tables}"
        ));
        Declared::new(declaration.unwrap()).unwrap()
    }

    /// The section of `text` that the key `key` of `follows` names.
    fn followed_section<'a>(text: &'a str, key: &str) -> Option<&'a str> {
        let (file, anchor) = key.split_once("::").unwrap();
        assert_eq!(file, LAYERS);
        crate::markdown::section(text, anchor)
    }

    #[test]
    fn the_rules_of_the_units_are_the_last_section_of_the_layers_and_a_key_names_them_alone() {
        for (stack, ui) in [
            ("python", "none"),
            ("typescript", "atomic"),
            ("rust", "none"),
        ] {
            let layout = layout(stack, ui).unwrap();
            let page = layers_page(stack, &layout);
            let units = followed_section(&page, &units_key(None)).unwrap();
            // Every rule of the units, and no other: they end the page
            assert!(
                units.starts_with("### The units\n\n- **A project that holds"),
                "{stack}"
            );
            assert!(
                units.contains(
                    "- **An entry file imports the `composition` of its own unit alone.**"
                )
            );
            assert!(page.trim_end().ends_with(units), "{stack}");
            for other in [
                "- **The inner layers do no I/O.**",
                "- **Only `infrastructure` reads or writes the environment variables.**",
            ] {
                assert!(
                    page.contains(other) && !units.contains(other),
                    "{stack}: {other}"
                );
            }
            // The guide has the heading where it has the rules, for a project that declares units alone
            assert!(guide(stack, Some(&layout), true).contains("\n### The units\n\n- **A project"));
            assert!(!guide(stack, Some(&layout), false).contains("### The units"));
        }
        // Parts of two stacks: the units of each under a heading of their own, which ends where the section of the
        // stack does
        let declared = parted_with_units(&[
            ("py", "python", "none", true),
            ("ts", "typescript", "atomic", false),
        ]);
        let page = layers_page_of(&declared).unwrap();
        assert_eq!(
            units_key(Some("python")),
            ".rotproof/layers.md::the-units-of-the-python-parts"
        );
        for stack in ["python", "typescript"] {
            let units = followed_section(&page, &units_key(Some(stack))).unwrap();
            assert!(
                units.starts_with(&format!("### The units of the {stack} parts\n")),
                "{stack}"
            );
            assert!(!units.contains("## The layers of"), "{stack}");
        }
        assert_eq!(followed_section(&page, &units_key(None)), None);
        // The guide says the units of the stack whose parts declare them
        let text = guide_of(&declared);
        assert!(text.contains("\n### The units of the python parts\n"));
        assert!(!text.contains("### The units of the typescript parts"));
    }

    #[test]
    fn the_guide_of_parts_in_all_three_stacks_stays_within_its_size_in_every_ui_and_units() {
        let mut over = Vec::new();
        for python_ui in uis("python").unwrap() {
            for typescript_ui in uis("typescript").unwrap() {
                for rust_ui in uis("rust").unwrap() {
                    for flags in 0..8 {
                        let (python, typescript, rust) =
                            (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
                        let declared = parted_with_units(&[
                            ("py", "python", &python_ui, python),
                            ("ts", "typescript", &typescript_ui, typescript),
                            ("rs", "rust", &rust_ui, rust),
                        ]);
                        let text = guide_of(&declared);
                        let what = format!(
                            "the guide of parts in python (ui {python_ui}, units {python}), typescript \
                             (ui {typescript_ui}, units {typescript}) and rust (ui {rust_ui}, units {rust})"
                        );
                        over.extend(within(&what, &text, PARTS_GUIDE_MAX).err());
                    }
                }
            }
        }
        assert!(over.is_empty(), "{}", over.join("\n"));
    }

    #[test]
    fn the_pages_on_running_rotproof_and_on_knowledge_stay_within_their_size() {
        assert_eq!(within(running::PATH, running::RUNNING, RUNNING_MAX), Ok(()));
        let rules = crate::bundle::KNOWLEDGE_RULES;
        assert_eq!(within("docs/knowledge/rules.md", rules, RULES_MAX), Ok(()));
    }

    #[test]
    fn a_text_over_its_size_is_said_with_how_many_bytes_it_is_over() {
        assert_eq!(within("x", "abc", 3), Ok(()));
        assert_eq!(
            within("the guide", "abcd", 3),
            Err("the guide is 4 bytes, 1 over the most it may hold, 3".to_string())
        );
    }
}
