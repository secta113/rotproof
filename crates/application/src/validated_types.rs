//! The check of what a port of `protocol.inbound` takes, read from the tree: the code of `protocol.inbound` in every
//! unit of a Python project, read by its reader and judged by `domain::validated_types`. A name a file imports is
//! found as the direction check finds a module (`direction::lookup`): the class it lands on in a file of
//! `protocol.inbound`, or a definition of a shared unit's `domain`. What it finds is a [`Forbidden`] of its own rule,
//! kept as an import is: `rotproof approve` approves it, the baseline freezes it, and an approval that matches nothing
//! fails.
//!
//! A kind `validated_types` names from a package needs that package allowed for `protocol.inbound`, or a port could
//! take no type of it without the I/O of the inner layers failing. The check names a package that is not
//! ([`unallowed`]), and `rotproof create` writes it into `allowed` ([`allow`]): one decision, written by the person
//! once and by Rotproof where the other rule reads it, never allowed unseen.

use std::io;

use crate::direction::lookup::{By, Lookup};
use crate::tree::{Resolver, is_file, judged_files, per_view, read_written};
use domain::code::{Class, python_module_files};
use domain::declaration::{DECLARATION, Declared};
use domain::declaration_text::with_allowed;
use domain::dependencies::python::distribution_of;
use domain::direction::{DOMAIN, Landing, landing_of};
use domain::forbidden::Forbidden;
use domain::layers::{Language, Place};
use domain::paths::join;
use domain::python_stdlib::is_standard_library;
use domain::validated_types::{
    File, LEVEL, Target, Targets, findings, is_judged, names, not_allowed,
};
use protocol::outbound::Parsers;
use protocol::outbound::{Tree, Writer};

/// What the check cannot read is named as, in the finding of a file that is no UTF-8.
const WHAT: &str = "validated types";

/// What the check found.
#[derive(Debug, Default)]
pub struct ValidatedTypes {
    /// A parameter of a port that takes a type of no kind that checks, to be approved or frozen
    pub forbidden: Vec<Forbidden>,
    /// A file that is not UTF-8, which cannot be read
    pub problems: Vec<String>,
}

/// Every parameter of a port of `protocol.inbound` in the project of `declared` that takes a type of no kind
/// `validated_types` names. Nothing for a project that is not Python. An error is a directory that could not be
/// walked, or a manifest that could not be read.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<ValidatedTypes> {
    let mut found = ValidatedTypes::default();
    let Some(layout) = &declared.layout else {
        // A repository of records only has no code to read
        return Ok(found);
    };
    if layout.language != Language::Python {
        return Ok(found);
    }
    for (kind, package) in unallowed(tree, parsers, declared)? {
        found
            .problems
            .push(not_allowed(&kind, &package, declared.part.as_deref()));
    }
    let levels = declared
        .places
        .iter()
        .filter(|p| !declared.is_absent(p) && is_judged(p));
    let read: Vec<(String, String, &Place, Vec<Class>)> =
        judged_files(tree, layout, levels, &[], WHAT, &mut found.problems)?
            .into_iter()
            .map(|(path, source, place)| {
                let classes = parsers
                    .python(&source, declared.in_project(&path))
                    .typing
                    .classes;
                (path, source, place, classes)
            })
            .collect();
    if read.is_empty() {
        return Ok(found);
    }
    let lookup = Lookup::read(tree, parsers, declared, layout)?;
    let resolver = Resolver::new(tree);
    let places: Vec<&Place> = declared.places.iter().collect();
    let files: Vec<File> = read
        .iter()
        .map(|(path, source, _, classes)| File {
            path,
            source,
            classes,
        })
        .collect();
    // Each name a file imports, found as the module it is taken from is found by the direction check: the file it
    // lands in, and the class of that file it names
    let targets: Targets = names(&files)
        .into_iter()
        .filter_map(|(file, dotted)| {
            let (module, name) = dotted.rsplit_once('.')?;
            let parts: Vec<String> = module.split('.').map(String::from).collect();
            let at = resolver.of(&lookup.find(&file, &parts, false).path);
            let landed = python_module_files(&at)
                .into_iter()
                .find(|path| is_file(tree, path))?;
            let target = match landing_of(&landed, &places, &declared.units)? {
                Landing::Place(place) if is_judged(place) => Target::Class {
                    file: landed,
                    name: name.to_string(),
                },
                Landing::Place(place) if place.name == DOMAIN && place.unit.shared => {
                    Target::Shared
                }
                _ => return None,
            };
            Some(((file, dotted), target))
        })
        .collect();
    let declared_kinds = declared
        .declaration
        .validated_types
        .as_deref()
        .unwrap_or_default();
    found.forbidden = findings(&files, declared_kinds, &targets);
    Ok(found)
}

/// The kinds `validated_types` names in the project of `declared` (a part, or the project) whose package the code of
/// `protocol.inbound` is not allowed to import, each with the package as the inner layers compare its name: the module
/// of the kind found as the direction check finds a module, from a place of `protocol.inbound` that does not allow the
/// package, in no directory of the project, and mapped to its distribution as the dependencies check maps an import
/// (`imports` under `[dependencies]`). Each place is asked, not one for all: a unit finds its own package by its name,
/// which is a package to another unit. A kind of the project's own code, or of the standard library, is of no package.
/// Each package once, with the first kind of it. Nothing for a project that is not Python, that names no kind, or that
/// has no `protocol.inbound`.
pub fn unallowed(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<Vec<(String, String)>> {
    let (Some(layout), Some(kinds)) = (&declared.layout, &declared.declaration.validated_types)
    else {
        return Ok(Vec::new());
    };
    let inbound: Vec<&Place> = declared
        .places
        .iter()
        .filter(|p| !declared.is_absent(p) && is_judged(p))
        .collect();
    if inbound.is_empty() || layout.language != Language::Python || kinds.is_empty() {
        return Ok(Vec::new());
    }
    let lookup = Lookup::read(tree, parsers, declared, layout)?;
    let mut found: Vec<(String, String)> = Vec::new();
    for kind in kinds {
        let Some((module, _)) = kind.rsplit_once('.') else {
            continue;
        };
        let parts: Vec<String> = module.split('.').map(String::from).collect();
        if is_standard_library(&parts[0]) {
            continue;
        }
        let package = distribution_of(&parts, &declared.declaration.dependencies.imports).0;
        // Found from each place, as a file of it imports the kind: what one unit finds in the project (its own package,
        // by its name) may be a package to another
        let denied = inbound.iter().any(|place| {
            lookup
                .find(&join(&place.path, "__init__.py"), &parts, false)
                .by
                == By::Nowhere
                && !declared
                    .allowed
                    .allows(&place.unit.name, &place.name, &package)
        });
        if denied && !found.iter().any(|(_, listed)| *listed == package) {
            found.push((kind.clone(), package));
        }
    }
    Ok(found)
}

/// Write into the declaration, in `allowed` under `[dependencies]` (a part's own, for a part), the package of each
/// kind `validated_types` names that `protocol.inbound` is not allowed to import ([`unallowed`]), and say each in
/// `added`: what `rotproof create`, and the refresh of an upgrade, do after the rest. Nothing when the declaration
/// cannot be read, or allows them all: the command has said why it cannot be read.
pub fn allow(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    out: &dyn Writer,
    added: &mut Vec<String>,
) -> Result<(), String> {
    let Ok(declared) = crate::declaration::declared(tree).map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let mut wanted: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for (view, missing) in per_view(tree, &declared, |tree, view| unallowed(tree, parsers, view))
        .map_err(|e| e.to_string())?
    {
        if !missing.is_empty() {
            let packages = missing.into_iter().map(|(_, package)| package).collect();
            wanted.push((view.part.clone(), packages));
        }
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let (mut text, was) =
        read_written(tree, DECLARATION).map_err(|e| format!("{DECLARATION}: {e}"))?;
    let mut said = Vec::new();
    for (part, packages) in wanted {
        let Some((edited, more)) = with_allowed(&text, part.as_deref(), LEVEL, &packages) else {
            return Ok(());
        };
        text = edited;
        said.extend(more);
    }
    out.write(DECLARATION, &was.restore(&text))
        .map_err(|e| format!("{DECLARATION}: {e}"))?;
    added.extend(said);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use infrastructure::outbound::readers::Readers;

    /// What the check finds in a Python project whose declaration ends with `more`, and that holds `files`, as
    /// `file:key` for each finding.
    fn checked(more: &str, files: &[(&str, &str)]) -> Vec<String> {
        let declaration = format!("stack = \"python\"\nareas = []\nui_design = \"none\"\n{more}");
        let mut all = vec![(".config/rotproof.toml", declaration.as_str())];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let declared = crate::structure::problems(&tree)
            .unwrap()
            .declared
            .expect("the declaration is read");
        let found = problems(&tree, &Readers, &declared).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        found
            .forbidden
            .iter()
            .map(|f| {
                assert_eq!(f.rule, domain::forbidden::Rule::ValidatedType);
                format!("{}:{}", f.file, f.import)
            })
            .collect()
    }

    const REQUESTS: &str = "\
from pydantic import BaseModel
class Base(BaseModel):
    pass
class Req(Base):
    q: str
class Plain:
    q: str
";

    const PORTS: &str = "\
from typing import Protocol, Callable
from .requests import Req, Plain
from protocol.inbound import requests
from domain.kinds import Kind
class Search(Protocol):
    def run(self, req: Req, other: requests.Req, plain: Plain, kind: Kind, limit: int | None, say: Callable[[str], None]) -> list[str]: ...
";

    #[test]
    fn a_port_takes_types_of_a_declared_kind_found_across_files_and_nothing_else() {
        let files = [
            ("protocol/inbound/requests.py", REQUESTS),
            ("protocol/inbound/ports.py", PORTS),
            (
                "domain/kinds.py",
                "from enum import Enum\nclass Kind(Enum):\n    A = 1\n",
            ),
        ];
        assert_eq!(
            checked(
                "validated_types = [\"pydantic.BaseModel\"]\n\n[dependencies]\nallowed = { protocol = [\"pydantic\"] }\n",
                &files
            ),
            [
                "protocol/inbound/ports.py:parameter plain of Search.run",
                "protocol/inbound/ports.py:parameter kind of Search.run",
                "protocol/inbound/ports.py:parameter limit of Search.run",
            ]
        );
        // With no kind declared, every type of data fails
        assert_eq!(checked("", &files).len(), 5);
    }

    /// What the check says of the declaration of a Python project whose declaration ends with `more` and holds `files`,
    /// and what `allow` adds to it then, with the declaration it writes.
    fn allowed(more: &str, files: &[(&str, &str)]) -> (Vec<String>, Vec<String>, String) {
        let declaration = format!("stack = \"python\"\nareas = []\nui_design = \"none\"\n{more}");
        let mut all = vec![(".config/rotproof.toml", declaration.as_str())];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let declared = crate::structure::problems(&tree)
            .unwrap()
            .declared
            .expect("the declaration is read");
        let said = problems(&tree, &Readers, &declared).unwrap().problems;
        let mut added = Vec::new();
        allow(&tree, &Readers, &tree, &mut added).unwrap();
        (said, added, tree.read(".config/rotproof.toml").unwrap())
    }

    #[test]
    fn the_package_of_a_kind_is_named_until_create_allows_it_for_protocol_inbound() {
        let files = [("protocol/inbound/requests.py", REQUESTS)];
        let (said, added, written) =
            allowed("validated_types = [\"pydantic.BaseModel\"]\n", &files);
        assert_eq!(
            said,
            [
                ".config/rotproof.toml: validated_types names pydantic.BaseModel, of the package pydantic, which \
              protocol.inbound is not allowed to import: run `rotproof create`, which adds pydantic for \
              protocol.inbound to allowed under [dependencies]"
            ]
        );
        assert_eq!(added, ["allowed for protocol.inbound: pydantic"]);
        assert!(
            written
                .ends_with("[dependencies]\nallowed = { \"protocol.inbound\" = [\"pydantic\"] }\n"),
            "{written}"
        );
        // Allowed already, for the layer or the level: nothing said and nothing added
        for key in ["protocol", "\"protocol.inbound\""] {
            let more = format!(
                "validated_types = [\"pydantic.BaseModel\"]\n\n[dependencies]\nallowed = {{ {key} = [\"pydantic\"] }}\n"
            );
            let (said, added, _) = allowed(&more, &files);
            assert!(
                said.is_empty() && added.is_empty(),
                "{key}: {said:?} {added:?}"
            );
        }
        // A kind of the project's own code, or of the standard library, is of no package
        let own = [("protocol/inbound/base.py", "class Validated:\n    pass\n")];
        for kind in ["protocol.inbound.base.Validated", "decimal.Decimal"] {
            let (said, added, _) = allowed(&format!("validated_types = [\"{kind}\"]\n"), &own);
            assert!(
                said.is_empty() && added.is_empty(),
                "{kind}: {said:?} {added:?}"
            );
        }
        // No kind named: nothing to allow
        let (said, added, _) = allowed("", &files);
        assert!(said.is_empty() && added.is_empty());
    }

    #[test]
    fn a_kind_is_found_from_the_protocol_inbound_of_every_unit_whatever_order_declares_them() {
        // `kit` is billing's own package, which billing finds by its name and shop does not: a package to shop
        let unit = |name: &str| {
            format!(
                "[[unit]]\nname = \"{name}\"\npath = \"packages/{name}/src/{name}\"\nroot = \"packages/{name}\"\n"
            )
        };
        let files = [
            (
                "packages/billing/pyproject.toml",
                "[project]\nname = \"kit\"\n",
            ),
            (
                "packages/shop/pyproject.toml",
                "[project]\nname = \"shop\"\n",
            ),
            (
                "packages/billing/src/billing/protocol/inbound/__init__.py",
                "",
            ),
            ("packages/shop/src/shop/protocol/inbound/__init__.py", ""),
        ];
        for (first, second) in [("billing", "shop"), ("shop", "billing")] {
            let more = format!(
                "validated_types = [\"kit.types.Validated\"]\n\n{}\n{}",
                unit(first),
                unit(second)
            );
            let (said, _, _) = allowed(&more, &files);
            assert!(
                said.len() == 1 && said[0].contains("of the package kit"),
                "{first} first: {said:?}"
            );
        }
    }

    #[test]
    fn only_protocol_inbound_is_judged() {
        let port = "from typing import Protocol\nclass P(Protocol):\n    def f(self, x: int) -> None: ...\n";
        let files = [
            ("protocol/outbound/a.py", port),
            ("application/b.py", port),
            ("infrastructure/inbound/c.py", port),
            ("tests/test_d.py", port),
            ("protocol/inbound/e.py", port),
        ];
        assert_eq!(
            checked("", &files),
            ["protocol/inbound/e.py:parameter x of P.f"]
        );
    }
}
