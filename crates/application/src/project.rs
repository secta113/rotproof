//! `rotproof guide`: the guide for a stack, named or declared; whether the map in the project's own `AGENTS.md` still
//! lists the layers the declaration has, which `rotproof check` and `rotproof init` say; and whether the project has
//! answered if its agent reads the guide, which `rotproof create` and `rotproof init` ask and `rotproof check` fails
//! on.

use crate::declaration::parsed;
use crate::tree::{exactly, read_exact, read_text};
use domain::declaration::{DECLARATION, Declared, unreadable};
use domain::guide::{guide_named, guide_of, layers_page_named, layers_page_of};
use domain::layers::known_stacks;
use domain::map::stale_map;
use domain::markers::TodoLink;
use domain::pointer;
use protocol::outbound::Tree;

/// The guide `rotproof guide` prints: for `stack` when it is named, with the layers of `ui` when that is named too,
/// otherwise for the stack and the UI the project in `tree` declares, which is the text `rotproof create` writes for
/// it (a declaration with no `ui`, written before there was one, has the fullest the stack offers; one with parts, the
/// guide written for all of them). When `layers`, the page on the layers in its place, which `rotproof create` writes
/// beside the guide. `Err` when the stack is unknown, the UI is one `rotproof init` would refuse for it, no stack is
/// named and the declaration cannot be read, or the page is asked of a stack that has no layers.
pub fn guide_for(
    tree: &dyn Tree,
    stack: Option<&str>,
    ui: Option<&str>,
    layers: bool,
) -> Result<String, String> {
    // Whether the project declares units, and its `todo_link`: a stack named is a project's that declares neither, as
    // `rotproof init` writes it. A `todo_link` of no known value is none here: `rotproof check` names it
    let (stack, ui, units, link) = match stack {
        Some(stack) => (stack.to_string(), ui.map(str::to_string), false, None),
        None => {
            let stacks = known_stacks().join(", ");
            match parsed(tree).map_err(|e| e.to_string())? {
                // A project that declares parts has the guide `rotproof create` writes for all of them
                Some(Ok(declaration)) if !declaration.parts.is_empty() => {
                    return match Declared::new(declaration) {
                        Ok(declared) if layers => layers_page_of(&declared)
                            .ok_or_else(|| "the parts have no layers".to_string()),
                        Ok(declared) => Ok(guide_of(&declared)),
                        Err(found) => Err(format!(
                            "{}; or name a stack with --stack ({stacks})",
                            found.join("\n")
                        )),
                    };
                }
                Some(Ok(declaration)) => (
                    declaration.stack,
                    declaration.ui,
                    !declaration.units.is_empty(),
                    declaration.todo_link.as_deref().and_then(TodoLink::parse),
                ),
                None => {
                    return Err(format!(
                        "no {DECLARATION} here: name a stack with --stack ({stacks})"
                    ));
                }
                Some(Err(why)) => {
                    return Err(format!(
                        "{}; or name a stack with --stack ({stacks})",
                        unreadable(&why)
                    ));
                }
            }
        }
    };
    if layers {
        layers_page_named(&stack, ui.as_deref())
    } else {
        guide_named(&stack, ui.as_deref(), units, link)
    }
}

/// Where the project's own map is, from the root
const AGENTS: &str = "AGENTS.md";

/// What is out of date in the map of the project's `AGENTS.md` against the layers `declared` has (`domain::map`),
/// each as a line to say. Nothing when the file is not there, cannot be read, or has no map: it is the project's.
pub fn map_problems(tree: &dyn Tree, declared: &Declared) -> Vec<String> {
    if declared.layout.is_none() {
        return Vec::new();
    }
    let Some(text) = read_exact(tree, AGENTS) else {
        return Vec::new();
    };
    stale_map(declared, &text)
}

/// Whether the project has not yet answered if its agent reads Rotproof's guide (`domain::pointer`): `None` when it
/// has, else the files of `pointer::FILES` that are at the root, for the question to name. A file that cannot be read
/// is taken as there and naming nothing.
pub fn unanswered(tree: &dyn Tree, declared: &Declared) -> Option<Vec<&'static str>> {
    let mut present = Vec::new();
    let mut texts = Vec::new();
    for file in pointer::FILES {
        if let Ok((path, _)) = exactly(tree, file) {
            present.push(file);
            texts.push(read_text(tree, &path).unwrap_or_default());
        }
    }
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    (!pointer::answered(&texts, &declared.declaration.declined)).then_some(present)
}
