//! The units of a new declaration, drafted from the workspace of a monorepo: the file that lists the packages and the
//! files of the project read from the tree, and judged by `domain::workspace` and `domain::units_draft`.
//!
//! The rule: "The units `rotproof init` drafts" in SPECIFICATION.md.

use crate::tree::{is_file, read_text};
use domain::layers::{layout, table};
use domain::units_draft::{Drafted, drafted as draft};
use domain::workspace::{Members, files};
use protocol::inbound::FromWorkspace;
use protocol::outbound::Tree;

/// The units drafted for a declaration of `stack` and `ui`, in the project named `project`, and what to say of them:
/// `None` when the project has no workspace, or the stack has none that is read. A file that cannot be read gives no
/// unit, and `unread` says why. `Err` when the project's files cannot be listed.
pub(super) fn drafted(
    tree: &dyn Tree,
    stack: &str,
    ui: &str,
    project: &str,
) -> Result<Option<(Drafted, FromWorkspace)>, String> {
    let Some(layout) = layout(stack, ui) else {
        return Ok(None);
    };
    let Some(file) = files(layout.language)
        .iter()
        .copied()
        .find(|file| is_file(tree, file))
    else {
        return Ok(None);
    };
    let read = read_text(tree, file)
        .map_err(|e| e.to_string())
        .and_then(|text| Members::read(file, &text));
    let members = match read {
        Ok(None) => return Ok(None),
        Ok(Some(members)) => members,
        Err(why) => return Ok(Some(unread(file, why))),
    };
    let all = tree.files("").map_err(|e| e.to_string())?;
    let dirs = match members.dirs(&all, &layout.manifest) {
        Ok(dirs) => dirs,
        Err(why) => return Ok(Some(unread(file, why))),
    };
    let drafted = draft(stack, &layout, &table(), project, &dirs, &all);
    let from = FromWorkspace {
        file,
        units: drafted.units.iter().map(|unit| unit.name.clone()).collect(),
        left: drafted.left.clone(),
        unread: None,
    };
    Ok(Some((drafted, from)))
}

/// What is said of a workspace whose `file` cannot be read.
fn unread(file: &'static str, why: String) -> (Drafted, FromWorkspace) {
    let from = FromWorkspace {
        file,
        units: Vec::new(),
        left: Vec::new(),
        unread: Some(why),
    };
    (Drafted::default(), from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;

    fn names(files: &[(&str, &str)], stack: &str) -> Option<(Vec<String>, FromWorkspace)> {
        let (drafted, from) = drafted(&Fake::new(files), stack, "none", "acme").unwrap()?;
        Some((drafted.units.into_iter().map(|u| u.name).collect(), from))
    }

    #[test]
    fn pnpm_reads_its_own_file_and_not_package_json() {
        let npm = (
            "package.json",
            "{ \"workspaces\": [\"packages/*\", \"apps/*\"] }",
        );
        let files = [
            npm,
            ("apps/web/package.json", "{}"),
            ("apps/web/src/x.ts", ""),
            ("packages/a/package.json", "{}"),
            ("packages/a/src/x.ts", ""),
        ];
        let (units, from) = names(&files, "typescript").unwrap();
        assert_eq!((units, from.file), (vec!["web".into(), "a".into()], npm.0));
        let mut both = files.to_vec();
        both.push(("pnpm-workspace.yaml", "packages:\n  - packages/*\n"));
        let (units, from) = names(&both, "typescript").unwrap();
        assert_eq!(units, ["a"]);
        assert_eq!(from.file, "pnpm-workspace.yaml");
        // Settings alone: the root is the only package, whatever package.json lists
        both.pop();
        both.push(("pnpm-workspace.yaml", "catalog: {}\n"));
        assert_eq!(names(&both, "typescript"), None);
    }

    #[test]
    fn a_project_with_no_workspace_or_of_another_stack_drafts_nothing_and_says_nothing() {
        let cargo = ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
        let files = [
            cargo,
            ("package.json", "{ \"name\": \"x\" }"),
            ("crates/util/Cargo.toml", "[package]\nname = \"util\"\n"),
            ("crates/util/src/lib.rs", ""),
        ];
        for stack in ["python", "typescript", "rust", "none"] {
            assert_eq!(names(&files, stack), None, "{stack}");
        }
    }

    #[test]
    fn a_workspace_that_cannot_be_read_or_has_no_code_drafts_nothing_and_says_why() {
        let (units, from) = names(&[("package.json", "{")], "typescript").unwrap();
        assert!(units.is_empty() && from.unread.is_some());
        let odd = [("package.json", "{ \"workspaces\": [\"packages/[a\"] }")];
        let (_, from) = names(&odd, "typescript").unwrap();
        assert!(from.unread.unwrap().contains("packages/[a"));
        let tree = Fake::new(&[("pyproject.toml", "")]);
        tree.not_text("pyproject.toml");
        let (_, from) = drafted(&tree, "python", "none", "acme").unwrap().unwrap();
        assert!(from.unread.is_some());
        let bare = [
            ("package.json", "{ \"workspaces\": [\"packages/*\"] }"),
            ("packages/a/package.json", "{}"),
        ];
        let (units, from) = names(&bare, "typescript").unwrap();
        assert!(units.is_empty() && from.unread.is_none());
        assert_eq!(from.left.len(), 1);
    }
}
