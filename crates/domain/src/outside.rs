//! What the layers read of the code outside the layers that no check reads, and what of it the inner layers read.
//!
//! The direction check lets a layer import the code of its own unit that sits in no layer, which is where a path in
//! `unchecked` or `moving` is: the code there is not judged, and neither is what an import of it brings in. The check
//! of the I/O of the inner layers judges the file that imports it and not the file it imports, so I/O hidden in a
//! helper in such a path is seen by no check. `rotproof check` lists every such import on every run, apart from the
//! findings, and fails nothing for it: the list says where to look, and the helper is moved into a layer, or out of
//! the inner layers' reach, by a person.
//!
//! The imports are kept from the code of every layer and entry file, as `rotproof sizes` counts how many files of each
//! layer make one; `rotproof check` lists only those from the code of the four layers the I/O check judges (`domain`,
//! `protocol`, `application`, `presentation` and their levels). A path in `unchecked` or `moving` that holds or sits in
//! a layer switches nothing off and is not one.

use crate::declaration::{Declared, MOVING, UNCHECKED};
use crate::file_imports::Site;
use crate::inner_io::is_judged;
use crate::layers::Place;

/// One import from the code of a layer or an entry file into a path of `unchecked` or `moving`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Outside {
    /// The file that imports, from the root
    pub file: String,
    pub line: usize,
    /// What it imports as the direction check names it: a Python dotted name, a TypeScript specifier, the name of a
    /// crate's dependency
    pub import: String,
    /// The field of the declaration that lists the path it lands in
    pub listed: &'static str,
    /// Where the file that imports sits
    pub from: Site,
    /// Whether `rotproof check` lists it: an import from one of the four layers the I/O check judges, where it is
    /// written. In Rust that is the dependency in the manifest; the files of the crate that name it are kept for the
    /// shares alone
    pub in_check: bool,
}

impl Outside {
    /// The line printed for it: `domain/x.py:3 imports legacy.io_helper, in a path of moving`.
    pub fn said(&self) -> String {
        format!(
            "{}:{} imports {}, in a path of {}",
            self.file, self.line, self.import, self.listed
        )
    }
}

/// The lines `rotproof check` prints of `all`: the imports from the code of the inner layers, where they are written,
/// in the order of `all`.
pub fn said_in_check(all: &[Outside]) -> Vec<String> {
    all.iter()
        .filter(|outside| outside.in_check)
        .map(Outside::said)
        .collect()
}

/// Whether the declaration lists a path in `unchecked` or `moving` at all: if it does not, no import lands in one.
pub fn lists(declared: &Declared) -> bool {
    !(declared.declaration.unchecked.is_empty() && declared.declaration.moving.is_empty())
}

/// The field of the declaration that lists the path an import lands in, `unchecked` before `moving` when it lands in
/// both: `lands` is every path the import may be of, and it lands in the field that lists any of them.
pub fn listed_in(declared: &Declared, lands: &[String]) -> Option<&'static str> {
    if lands.iter().any(|path| declared.is_unchecked(path)) {
        Some(UNCHECKED)
    } else if lands.iter().any(|path| declared.is_moving(path)) {
        Some(MOVING)
    } else {
        None
    }
}

/// The import of `import` by `file` on `line`, from the place `from`, one of `places` or an entry file, when it lands
/// in a path of `unchecked` or `moving`, which `rotproof check` lists when `from` is an inner layer. `lands` is every
/// path the import may be of (a Python module is `legacy/io_helper.py` or `legacy/io_helper/__init__.py`).
pub fn outside(
    declared: &Declared,
    from: &Place,
    places: &[&Place],
    file: &str,
    line: usize,
    import: &str,
    lands: &[String],
) -> Option<Outside> {
    Some(Outside {
        file: file.to_string(),
        line,
        import: import.to_string(),
        listed: listed_in(declared, lands)?,
        from: Site::of(from, places),
        in_check: is_judged(from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::parse_declaration;

    fn declared(rest: &str) -> Declared {
        Declared::new(
            parse_declaration(&format!(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\n{rest}"
            ))
            .unwrap(),
        )
        .unwrap()
    }

    fn place(declared: &Declared, name: &str) -> Place {
        declared
            .places
            .iter()
            .find(|place| place.name == name)
            .unwrap()
            .clone()
    }

    fn found(declared: &Declared, from: &str, lands: &[&str]) -> Option<Outside> {
        let lands: Vec<String> = lands.iter().map(|path| path.to_string()).collect();
        let places: Vec<&Place> = declared.places.iter().collect();
        outside(
            declared,
            &place(declared, from),
            &places,
            "x.py",
            3,
            "legacy.helper",
            &lands,
        )
    }

    /// What `rotproof check` says of it: nothing when it is not found or not from an inner layer.
    fn said(declared: &Declared, from: &str, lands: &[&str]) -> Option<String> {
        let found: Vec<Outside> = found(declared, from, lands).into_iter().collect();
        said_in_check(&found).pop()
    }

    #[test]
    fn an_inner_layer_importing_a_path_of_unchecked_or_moving_is_named_with_the_field_that_lists_it()
     {
        let declared = declared("unchecked = [\"scripts\"]\nmoving = [\"legacy\"]\n");
        assert_eq!(
            said(
                &declared,
                "domain",
                &["legacy/helper.py", "legacy/helper/__init__.py"]
            ),
            Some("x.py:3 imports legacy.helper, in a path of moving".to_string())
        );
        assert_eq!(
            said(&declared, "application", &["scripts/helper.py"]),
            Some("x.py:3 imports legacy.helper, in a path of unchecked".to_string())
        );
        // A file named alone is a path as well
        let declared = self::declared("moving = [\"legacy/helper.py\"]\n");
        assert!(said(&declared, "domain", &["legacy/helper.py"]).is_some());
    }

    #[test]
    fn what_another_layer_imports_is_kept_and_not_named_and_a_path_not_listed_is_neither() {
        let declared = declared("unchecked = [\"scripts\"]\nmoving = [\"legacy\"]\n");
        // `infrastructure` and `composition` are free to read it, and `rotproof sizes` counts what they read
        for from in ["infrastructure.outbound", "composition"] {
            let kept = found(&declared, from, &["legacy/helper.py"]).unwrap();
            assert_eq!((kept.listed, kept.in_check), (MOVING, false), "{from}");
            assert_eq!(said(&declared, from, &["legacy/helper.py"]), None);
        }
        let kept = found(&declared, "infrastructure.outbound", &["scripts/h.py"]).unwrap();
        assert_eq!(kept.from.layer, "infrastructure");
        assert_eq!(kept.listed, UNCHECKED);
        // A path that is listed in neither
        assert!(found(&declared, "domain", &["other/helper.py"]).is_none());
    }

    #[test]
    fn a_declaration_that_lists_no_path_finds_nothing() {
        let none = declared("");
        assert!(!lists(&none));
        assert!(found(&none, "domain", &["legacy/helper.py"]).is_none());
        assert!(lists(&declared("moving = [\"legacy\"]\n")));
    }
}
