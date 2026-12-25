//! What a `protocol.inbound` import of its own unit's `domain` is judged by: the outline of a landing file, what each
//! file defines, and what a Rust `domain` crate defines.
//!
//! The rule: "The vocabularies a port imports" in SPECIFICATION.md.

use std::collections::BTreeMap;
use std::io;

use crate::tree::{program_files, read_text};
use domain::definitions::Definition;
use domain::direction::Landing;
use domain::layers::{Language, Layout, Place};
use domain::modules::crate_module;
use domain::rust::{Source, code, without_tests};
use domain::vocabulary::{Crate, Defined, applies};
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// The outline of the code file at `path`, as the reader of `language` gives it, for the rule that lets a
/// `protocol.inbound` import the vocabularies of its own unit's `domain` by name. `None` when the file cannot be
/// read as text or parsed: the layers' own walk says so for every file it reads, so no finding is made twice, and
/// the import it lands in is judged as before, forbidden. An error is a file that could not be read at all.
pub fn outline_of(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    language: Language,
    path: &str,
) -> io::Result<Option<Vec<Definition>>> {
    let source = match read_text(tree, path) {
        Ok(source) => source,
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return Ok(None),
        Err(e) => return Err(io::Error::new(e.kind(), format!("{path}: {e}"))),
    };
    Ok(parsers.outline(language, &source, path).ok())
}

/// What the files that `protocol.inbound` imports from the `domain` of its own unit define, each file read once for
/// a run: `defined` for a Python or a TypeScript file, read by its path from the root.
pub struct Landings<'p> {
    tree: &'p dyn Tree,
    parsers: &'p dyn Parsers,
    language: Language,
    known: BTreeMap<String, Option<Defined>>,
}

impl<'p> Landings<'p> {
    pub fn new(tree: &'p dyn Tree, parsers: &'p dyn Parsers, language: Language) -> Self {
        Landings {
            tree,
            parsers,
            language,
            known: BTreeMap::new(),
        }
    }

    /// The names the file at `path` defines, for `domain::vocabulary::judged`. `None` when the file cannot be read
    /// ([`outline_of`]): the import is then judged by the table, which forbids it.
    pub fn defined(&mut self, path: &str) -> io::Result<Option<&Defined>> {
        if !self.known.contains_key(path) {
            let defined = outline_of(self.tree, self.parsers, self.language, path)?
                .map(|outline| Defined::new(&outline));
            self.known.insert(path.to_string(), defined);
        }
        Ok(self.known[path].as_ref())
    }

    /// The names an import by `from` that lands in `to` takes, and what the file it lands in defines, when it is a
    /// `protocol.inbound` importing the `domain` of its own unit: `at` gives that file and the names the import takes,
    /// from the place of the `domain`. `None` when the table judges the import: it is another kind, `at` gives no file,
    /// or the file cannot be read ([`outline_of`]).
    pub fn named(
        &mut self,
        from: &Place,
        to: Landing,
        at: impl FnOnce(&Place) -> Option<(String, Vec<String>)>,
    ) -> io::Result<Option<(Vec<String>, &Defined)>> {
        let Landing::Place(place) = to else {
            return Ok(None);
        };
        if !applies(from, place) {
            return Ok(None);
        }
        let Some((file, taken)) = at(place) else {
            return Ok(None);
        };
        Ok(self.defined(&file)?.map(|defined| (taken, defined)))
    }
}

/// What the Rust crate of `domain` defines, module by module (`domain::vocabulary::Crate`), read from its program
/// files, each as the module it is. `None` when a file cannot be read as text or parsed: every import into the crate
/// is then judged by the table, and the Rust walk, which reads the file too, says why. An error is a file that could
/// not be read at all.
pub fn domain_crate(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    layout: &Layout,
    place: &Place,
) -> io::Result<Option<Crate>> {
    let src = format!("{}/src/", place.path);
    let mut walk = Vec::new();
    let mut programs = Vec::new();
    let read = program_files(tree, layout, place, "definitions", &mut walk)?;
    if !walk.is_empty() {
        return Ok(None);
    }
    for (path, source) in read {
        // A build script or an example sits beside the crate's modules and is none of them
        let Some(rel) = path.strip_prefix(&src) else {
            continue;
        };
        let program = without_tests(&code(&source));
        match parsers.outline(Language::Rust, &program, &path) {
            Ok(outline) => programs.push((crate_module(rel), program, outline, path)),
            Err(_) => return Ok(None),
        }
    }
    let files: Vec<Source> = programs
        .iter()
        .map(|(module, code, outline, path)| Source {
            path,
            module,
            code,
            outline,
        })
        .collect();
    Ok(Some(Crate::new(&files)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::layers::table;
    use infrastructure::outbound::readers::Readers;
    use protocol::outbound::Writer;

    #[test]
    fn a_python_or_typescript_landing_file_is_read_once_and_gives_what_it_defines() {
        let tree = Fake::new(&[
            (
                "core/domain/song.py",
                "from enum import Enum\n\nclass Dir(Enum):\n    UP = 1\n\nclass Song:\n    pass\n",
            ),
            (
                "web/domain/dir.ts",
                "export const Dir = [\"up\", \"down\"] as const;\nexport type Dir = (typeof Dir)[number];\n\
                 export enum Mode { A }\nexport interface Song { id: number }\n",
            ),
        ]);
        let mut python = Landings::new(&tree, &Readers, Language::Python);
        let defined = python.defined("core/domain/song.py").unwrap().unwrap();
        assert_eq!(defined.vocabularies(), ["Dir"]);
        let mut typescript = Landings::new(&tree, &Readers, Language::TypeScript);
        let defined = typescript.defined("web/domain/dir.ts").unwrap().unwrap();
        assert_eq!(defined.vocabularies(), ["Dir"]);
        // A second ask is answered from what was read, even when the file has changed since
        tree.write("web/domain/dir.ts", "").unwrap();
        let again = typescript.defined("web/domain/dir.ts").unwrap().unwrap();
        assert_eq!(again.vocabularies(), ["Dir"]);
    }

    #[test]
    fn a_landing_file_that_cannot_be_parsed_is_none_and_one_that_is_missing_an_error() {
        let tree = Fake::new(&[("web/domain/broken.ts", "export const = ;;; {\n")]);
        let mut typescript = Landings::new(&tree, &Readers, Language::TypeScript);
        assert!(
            typescript
                .defined("web/domain/broken.ts")
                .unwrap()
                .is_none()
        );
        // A file that is not there is an error, not a file that fails the import silently
        assert!(typescript.defined("web/domain/missing.ts").is_err());
    }

    #[test]
    fn the_crate_of_a_domain_is_read_from_its_program_files_without_what_is_under_cfg_test() {
        let table = table();
        let layout = domain::layers::layout("rust", "none").unwrap();
        let places = layout.places_in(&table, "crates", &domain::layers::UnitTag::default());
        let place = places.iter().find(|p| p.name == "domain").unwrap();
        let song = || vec!["song".to_string()];
        // Each block reaches `Dir` from where it stands, so any of them that is read takes the enum out
        let module = "mod tests {\n    use super::*;\n    impl Dir { fn f(&self) {} }\n}\n";
        let outside = "impl crate::song::Dir { fn g(&self) {} }\n";
        let tested =
            format!("pub enum Dir {{ Up }}\n#[cfg(test)]\n{module}#[cfg(test)]\nmod fake;\n");
        let tree = Fake::new(&[
            ("crates/domain/src/lib.rs", "pub mod song;\n"),
            ("crates/domain/src/song.rs", &tested),
            ("crates/domain/src/song/fake.rs", outside),
            ("crates/domain/tests/x.rs", outside),
            ("crates/domain/build.rs", outside),
        ]);
        // The impl blocks of the test modules, of `tests/` and of a build script are none of the program's
        let krate = domain_crate(&tree, &Readers, &layout, place)
            .unwrap()
            .unwrap();
        assert_eq!(krate.module(&song()).unwrap().vocabularies(), ["Dir"]);
        assert!(krate.module(&[]).unwrap().vocabularies().is_empty());
        // The same module without the attribute is the program's
        let plain = format!("pub enum Dir {{ Up }}\n{module}");
        let tree = Fake::new(&[
            ("crates/domain/src/lib.rs", "pub mod song;\n"),
            ("crates/domain/src/song.rs", &plain),
        ]);
        let krate = domain_crate(&tree, &Readers, &layout, place)
            .unwrap()
            .unwrap();
        assert!(krate.module(&song()).unwrap().vocabularies().is_empty());
        // A block in another file of the crate counts, by the path it is written with
        let tree = Fake::new(&[
            ("crates/domain/src/lib.rs", "pub mod song;\npub mod rank;\n"),
            ("crates/domain/src/song.rs", "pub enum Dir { Up }\n"),
            (
                "crates/domain/src/rank/mod.rs",
                "impl crate::song::Dir { pub fn flip(&self) {} }\n",
            ),
        ]);
        let krate = domain_crate(&tree, &Readers, &layout, place)
            .unwrap()
            .unwrap();
        assert!(krate.module(&song()).unwrap().vocabularies().is_empty());
        // A file that is not UTF-8 may hold a block, so the crate is not read, and the table judges every import
        let tree = Fake::new(&[
            ("crates/domain/src/lib.rs", "pub mod song;\npub mod rank;\n"),
            ("crates/domain/src/song.rs", "pub enum Dir { Up }\n"),
            ("crates/domain/src/rank.rs", ""),
        ]);
        tree.not_text("crates/domain/src/rank.rs");
        assert!(
            domain_crate(&tree, &Readers, &layout, place)
                .unwrap()
                .is_none()
        );
    }
}
