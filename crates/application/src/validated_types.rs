//! The check of what a port of `protocol.inbound` takes, read from the tree: the code of `protocol.inbound` in every
//! unit of a Python project, read by its reader and judged by `domain::validated_types`. A name a file imports is
//! found as the direction check finds a module (`direction::lookup`): the class it lands on in a file of
//! `protocol.inbound`, or a definition of a shared unit's `domain`. What it finds is a [`Forbidden`] of its own rule,
//! kept as an import is: `rotproof approve` approves it, the baseline freezes it, and an approval that matches nothing
//! fails.

use std::io;

use crate::direction::lookup::Lookup;
use crate::tree::{Resolver, is_file, judged_files};
use domain::code::Class;
use domain::declaration::Declared;
use domain::direction::{DOMAIN, Landing, landing_of};
use domain::forbidden::Forbidden;
use domain::layers::{Language, Place};
use domain::paths::join;
use domain::validated_types::{File, Target, Targets, findings, is_judged, names};
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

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
            let unit = read
                .iter()
                .find(|(path, ..)| *path == file)
                .map_or("", |(_, _, place, _)| place.unit.name.as_str());
            let (module, name) = dotted.rsplit_once('.')?;
            let parts: Vec<String> = module.split('.').map(String::from).collect();
            let at = resolver.of(&lookup.find(&file, unit, &parts, false).path);
            let landed = [format!("{at}.py"), join(&at, "__init__.py")]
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
            checked("validated_types = [\"pydantic.BaseModel\"]\n", &files),
            [
                "protocol/inbound/ports.py:parameter plain of Search.run",
                "protocol/inbound/ports.py:parameter kind of Search.run",
                "protocol/inbound/ports.py:parameter limit of Search.run",
            ]
        );
        // With no kind declared, every type of data fails
        assert_eq!(checked("", &files).len(), 5);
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
