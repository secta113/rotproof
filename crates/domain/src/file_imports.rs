//! What each file imports, as facts of one file, and the shares of the files of a layer that import another layer, or
//! code that no check reads, which `rotproof sizes` says.
//!
//! The direction check judges an import and forgets it: how many of the files of a layer import another layer is not
//! in its verdicts. These are the facts it passes over, one for each file and what it imports: the place the file sits
//! in, and the place (or the unit's code outside its layers) its import lands in. An import that lands in a path of
//! `unchecked` or `moving` is kept by [`crate::outside`]. They are plain values: the import of a file's own layer is a
//! fact like any other, and [`shares`] is what counts them. In Rust the check reads the manifests and no file, so a
//! file's facts are read from its code, by the names its crate's manifest lets it write ([`of_rust_file`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::declaration::{MOVING, UNCHECKED};
use crate::direction::Landing;
use crate::layers::{Place, layer_of};
use crate::outside::Outside;
use crate::text::line_of;

/// Where a file sits, or where an import lands: a layer of a unit, and the level of it when it sits in one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    /// The unit's name, empty for the implicit unit of a project that declares none
    pub unit: String,
    /// The layer, or the level's layer: `ui` for `ui.pages`. The place of an entry file or of a Python unit's package
    /// file, which is no layer, is named by its path, as the check names it
    pub layer: String,
    /// The name of the level as the table writes it (`ui.pages`), when the place is one
    pub level: Option<String>,
    /// Whether the place is an entry file or a package file, which sit in no layer
    pub entry: bool,
}

impl Site {
    /// The site of `place`, which is a layer or a level when it is one of `places`, the places of the layers that are
    /// there, and an entry file or a package file when it is not.
    pub fn of(place: &Place, places: &[&Place]) -> Site {
        let entry = !places.iter().any(|layer| layer.is_same(place));
        Site::made(place, entry)
    }

    fn made(place: &Place, entry: bool) -> Site {
        Site {
            unit: place.unit.name.clone(),
            layer: place.layer_name().to_string(),
            level: place.parent.as_ref().map(|_| place.name.clone()),
            entry,
        }
    }
}

/// Where an import lands.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// A layer or a level of one
    Place(Site),
    /// The code of a unit that sits in none of its layers
    OutsideLayers {
        /// The unit's name, empty for the implicit unit
        unit: String,
    },
}

impl Target {
    /// Where an import that lands in `to` lands.
    pub fn of(to: Landing) -> Target {
        match to {
            // Where an import lands is a place of the layers, never an entry file
            Landing::Place(place) => Target::Place(Site::made(place, false)),
            Landing::InUnit(unit) => Target::OutsideLayers {
                unit: unit.name.clone(),
            },
        }
    }
}

/// One file importing one place: the file that imports, the place it sits in, and where its import lands. A file that
/// imports the same place twice is one fact. An import of the standard library or of a package, which lands nowhere the
/// check places, and an import of a test, are none.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileImport {
    /// The file that imports, from the root
    pub file: String,
    pub from: Site,
    pub to: Target,
}

impl FileImport {
    /// The fact for the file `file`, which sits in `from`, one of `places` or an entry file, importing what lands in
    /// `to`.
    pub fn of(file: &str, from: &Place, places: &[&Place], to: Landing) -> FileImport {
        FileImport {
            file: file.to_string(),
            from: Site::of(from, places),
            to: Target::of(to),
        }
    }
}

/// What the code of a Rust crate may name of another crate, as the crate's manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateName {
    /// The name the code writes for the dependency: its name in the manifest, with `-` as `_`
    pub name: String,
    /// Where it lands, when it lands where the check places
    pub to: Option<Target>,
    /// The field of the declaration that lists its path, when one does
    pub listed: Option<&'static str>,
}

/// A crate of a layer of a Rust project, with what its code may name of the other crates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crate {
    /// The directory of its manifest, from the root
    pub dir: String,
    pub names: Vec<CrateName>,
}

/// The facts of the Rust file `file`, which sits in `from` and is of a crate whose code may name `names`, from its code
/// alone with its tests blanked (`code`): a file that names a crate as the dependencies check reads it (a path, a name
/// bound with `as`, `extern crate`, a `use` of the crate alone) imports the place the crate lands in, and the code in a
/// path it lists, once each, at the first line that names it. Neither is said by `rotproof check`, which lists the
/// dependency in the manifest.
pub fn of_rust_file(
    file: &str,
    from: &Site,
    code: &str,
    names: &[CrateName],
) -> (Vec<FileImport>, Vec<Outside>) {
    let crates: Vec<&str> = names.iter().map(|named| named.name.as_str()).collect();
    let mut seen = BTreeSet::new();
    let (mut imports, mut outside) = (Vec::new(), Vec::new());
    // In the order of the offset, so the first line that names a crate is the one kept
    for (at, name) in crate::dependencies::rust::names(code, &crates) {
        let Some(named) = names.iter().find(|named| named.name == name) else {
            continue;
        };
        if !seen.insert(named.name.as_str()) {
            continue;
        }
        if let Some(to) = &named.to {
            imports.push(FileImport {
                file: file.to_string(),
                from: from.clone(),
                to: to.clone(),
            });
        }
        if let Some(listed) = named.listed {
            outside.push(Outside {
                file: file.to_string(),
                line: line_of(code, at),
                import: named.name.clone(),
                listed,
                from: from.clone(),
                in_check: false,
            });
        }
    }
    (imports, outside)
}

/// A layer of a unit, as the shares count it: the files of it that a share is of, whether it holds a file at all, and
/// what the table lets it import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// The layer's name: `ui`, never a level of it
    pub name: String,
    /// The paths of its files that `rotproof sizes` counts and that hold a line of code, which are the whole of what a
    /// share is of: a file with no line of code imports nothing, and an empty package file would only lower every share
    pub files: Vec<String>,
    /// Whether the table counts a file for the layer, empty or not: a layer that does is a layer a row can be about
    pub holds_file: bool,
    /// What the layer and its levels may import, as the table writes it: layers, and levels as `<layer>.<level>`
    pub imports: Vec<String>,
}

/// How many of the files of a layer import another layer, or code in `unchecked` or `moving`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    /// The layer whose files are counted
    pub from: String,
    /// A layer, or `unchecked` or `moving`
    pub to: String,
    /// How many of the files of `from` import `to`
    pub importing: usize,
    /// How many files of `from` hold a line of code
    pub of: usize,
}

/// The shares of the layers of the unit `unit`, from the facts of its files.
///
/// A layer with a file that holds a line of code has a row for every other layer that holds a file, empty or not, and
/// that the table lets it import, though no file does (an inner layer nobody imports is a fact), and for every other
/// layer a file of it imports, though the table does not (the verdict is not asked); then a row for each of the fields
/// in `listed` (`unchecked`, `moving`) that a file of it imports code in, and none for one nobody does. The rows come
/// in the order of `layers`, and, for one layer, of `layers` again, with `unchecked` and `moving` last.
///
/// A file is counted by its path, and only when it is one of the layer's `files`, so that a count never exceeds the
/// files of the layer and a file the layer does not count for a share counts for nothing. An entry file or a package
/// file is no layer, an import that lands in another unit or in a unit's code outside its layers is no row, and a
/// layer's import of itself is none either.
pub fn shares(
    unit: &str,
    layers: &[Layer],
    listed: &[&str],
    imports: &[FileImport],
    outside: &[Outside],
) -> Vec<Share> {
    let here = |site: &Site| site.unit == unit && !site.entry;
    // The files that import a layer, by the layer they sit in, and the files that import what is listed
    let mut by_layers: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    for fact in imports.iter().filter(|fact| here(&fact.from)) {
        if let Target::Place(to) = &fact.to
            && here(to)
        {
            by_layers
                .entry((fact.from.layer.as_str(), to.layer.as_str()))
                .or_default()
                .insert(fact.file.as_str());
        }
    }
    let mut by_field: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    for fact in outside.iter().filter(|fact| here(&fact.from)) {
        by_field
            .entry((fact.from.layer.as_str(), fact.listed))
            .or_default()
            .insert(fact.file.as_str());
    }
    let counted = |found: Option<&BTreeSet<&str>>, files: &BTreeSet<&str>| {
        found.map_or(0, |found| found.intersection(files).count())
    };
    let mut rows = Vec::new();
    for from in layers.iter().filter(|layer| !layer.files.is_empty()) {
        let files: BTreeSet<&str> = from.files.iter().map(String::as_str).collect();
        let of = files.len();
        for to in layers
            .iter()
            .filter(|to| to.name != from.name && to.holds_file)
        {
            let pair = (from.name.as_str(), to.name.as_str());
            let importing = counted(by_layers.get(&pair), &files);
            let allowed = from.imports.iter().any(|name| layer_of(name) == to.name);
            if allowed || importing > 0 {
                rows.push(Share {
                    from: from.name.clone(),
                    to: to.name.clone(),
                    importing,
                    of,
                });
            }
        }
        for field in [UNCHECKED, MOVING] {
            let importing = counted(by_field.get(&(from.name.as_str(), field)), &files);
            if listed.contains(&field) && importing > 0 {
                rows.push(Share {
                    from: from.name.clone(),
                    to: field.to_string(),
                    importing,
                    of,
                });
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::{Declared, parse_declaration};
    use crate::layers::{UnitTag, table};
    use crate::units::Unit;

    fn declared(rest: &str) -> Declared {
        Declared::new(
            parse_declaration(&format!(
                "stack = \"python\"\nareas = []\nui_design = \"atomic\"\n{rest}"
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

    #[test]
    fn a_layer_is_a_site_with_no_level_and_a_level_is_one_with_its_layer() {
        let declared = declared("");
        let layers: Vec<&Place> = declared.places.iter().collect();
        let layer = Site::of(&place(&declared, "domain"), &layers);
        assert_eq!(
            layer,
            Site {
                unit: String::new(),
                layer: "domain".to_string(),
                level: None,
                entry: false
            }
        );
        let level = Site::of(&place(&declared, "protocol.inbound"), &layers);
        assert_eq!(level.layer, "protocol");
        assert_eq!(level.level.as_deref(), Some("protocol.inbound"));
    }

    #[test]
    fn a_site_names_the_unit_and_an_entry_file_is_named_by_its_path() {
        let declared = declared("");
        let unit = UnitTag {
            name: "billing".to_string(),
            shared: false,
            app: true,
        };
        let layout = declared.layout.clone().unwrap();
        let entry = layout.entry_at(&table(), "billing/__main__.py", &unit);
        let layers: Vec<&Place> = declared.places.iter().collect();
        assert_eq!(
            Site::of(&entry, &layers),
            Site {
                unit: "billing".to_string(),
                layer: "billing/__main__.py".to_string(),
                level: None,
                entry: true
            }
        );
    }

    #[test]
    fn an_import_lands_in_a_place_or_in_the_code_of_a_unit_outside_its_layers() {
        let declared = declared("");
        let domain = place(&declared, "domain");
        let unit = Unit {
            name: "core".to_string(),
            path: "core".to_string(),
            root: "core".to_string(),
            home: String::new(),
            shared: true,
            entries: Vec::new(),
            absent: Vec::new(),
            declared: true,
        };
        let from = place(&declared, "application");
        let layers: Vec<&Place> = declared.places.iter().collect();
        assert_eq!(
            FileImport::of("application/a.py", &from, &layers, Landing::Place(&domain)).to,
            Target::Place(Site::of(&domain, &layers))
        );
        assert_eq!(
            FileImport::of("application/a.py", &from, &layers, Landing::InUnit(&unit)).to,
            Target::OutsideLayers {
                unit: "core".to_string()
            }
        );
    }

    #[test]
    fn a_rust_file_imports_each_crate_it_names_once_at_the_first_line_and_none_is_said_by_the_check()
     {
        let from = site("", "application", None);
        let names = [
            CrateName {
                name: "domain".to_string(),
                to: Some(lands("", "domain", None)),
                listed: None,
            },
            CrateName {
                name: "legacy_io".to_string(),
                to: Some(Target::OutsideLayers {
                    unit: String::new(),
                }),
                listed: Some(MOVING),
            },
        ];
        let code = "use domain::A;\nfn f() {\n    legacy_io::g();\n    legacy_io::h();\n    other::x();\n}\n";
        let (imports, outside) = of_rust_file("a.rs", &from, code, &names);
        let to: Vec<&Target> = imports.iter().map(|fact| &fact.to).collect();
        assert_eq!(
            to,
            [&names[0].to.clone().unwrap(), &names[1].to.clone().unwrap()]
        );
        let said: Vec<(usize, &str, &str, bool)> = outside
            .iter()
            .map(|fact| (fact.line, fact.import.as_str(), fact.listed, fact.in_check))
            .collect();
        assert_eq!(said, [(3, "legacy_io", MOVING, false)]);
    }

    fn site(unit: &str, layer: &str, level: Option<&str>) -> Site {
        Site {
            unit: unit.to_string(),
            layer: layer.to_string(),
            level: level.map(str::to_string),
            entry: false,
        }
    }

    fn layer(name: &str, files: &[&str], imports: &[&str]) -> Layer {
        Layer {
            name: name.to_string(),
            holds_file: !files.is_empty(),
            files: files.iter().map(|f| f.to_string()).collect(),
            imports: imports.iter().map(|i| i.to_string()).collect(),
        }
    }

    fn import(file: &str, from: Site, to: Target) -> FileImport {
        FileImport {
            file: file.to_string(),
            from,
            to,
        }
    }

    fn lands(unit: &str, layer: &str, level: Option<&str>) -> Target {
        Target::Place(site(unit, layer, level))
    }

    /// The rows as `from -> to: importing of of`.
    fn said(rows: &[Share]) -> Vec<String> {
        rows.iter()
            .map(|row| {
                format!(
                    "{} -> {}: {} of {}",
                    row.from, row.to, row.importing, row.of
                )
            })
            .collect()
    }

    fn layers() -> Vec<Layer> {
        vec![
            layer("domain", &["domain/a.py", "domain/b.py"], &[]),
            layer(
                "application",
                &["application/a.py", "application/b.py", "application/c.py"],
                &["protocol", "domain"],
            ),
            layer("protocol", &["protocol/inbound/p.py"], &["domain"]),
            layer("ui", &[], &["presentation.models", "protocol.inbound"]),
        ]
    }

    #[test]
    fn a_file_is_counted_once_for_a_pair_of_layers_and_a_level_is_counted_in_its_layer() {
        let facts = [
            import(
                "application/a.py",
                site("", "application", None),
                lands("", "domain", None),
            ),
            import(
                "application/a.py",
                site("", "application", None),
                lands("", "domain", None),
            ),
            import(
                "application/a.py",
                site("", "application", None),
                lands("", "protocol", Some("protocol.inbound")),
            ),
            import(
                "application/b.py",
                site("", "application", None),
                lands("", "protocol", None),
            ),
        ];
        let rows = shares("", &layers(), &[], &facts, &[]);
        assert_eq!(
            said(&rows),
            [
                // The table lets domain import nothing: no row
                "application -> domain: 1 of 3",
                "application -> protocol: 2 of 3",
                "protocol -> domain: 0 of 1",
            ]
        );
    }

    #[test]
    fn a_layer_is_not_a_row_for_itself_and_a_layer_with_no_file_is_no_row_either_way() {
        let facts = [
            import(
                "application/a.py",
                site("", "application", None),
                lands("", "application", None),
            ),
            // `ui` holds no file, so it is no row though the file imports it and the table forbids it
            import(
                "application/b.py",
                site("", "application", None),
                lands("", "ui", None),
            ),
        ];
        let rows = shares("", &layers(), &[], &facts, &[]);
        assert_eq!(
            said(&rows),
            [
                "application -> domain: 0 of 3",
                "application -> protocol: 0 of 3",
                "protocol -> domain: 0 of 1"
            ]
        );
    }

    #[test]
    fn a_layer_that_holds_a_file_with_no_code_is_the_first_of_no_row_and_is_still_the_second_of_one()
     {
        // `domain` holds an empty file, `protocol` an empty one beside one with code that imports it
        let mut layers = layers();
        layers[0].files.clear();
        layers[2].files = vec!["protocol/inbound/p.py".to_string()];
        let facts = [import(
            "protocol/inbound/p.py",
            site("", "protocol", Some("protocol.inbound")),
            lands("", "domain", None),
        )];
        let rows = shares("", &layers, &[], &facts, &[]);
        assert_eq!(
            said(&rows),
            [
                "application -> domain: 0 of 3",
                "application -> protocol: 0 of 3",
                "protocol -> domain: 1 of 1"
            ]
        );
        // The layer with no file at all, as `ui` is here, is the second of no row
        assert!(said(&rows).iter().all(|row| !row.contains("ui")));
    }

    #[test]
    fn a_pair_the_table_forbids_is_a_row_once_a_file_imports_it() {
        let facts = [import(
            "domain/a.py",
            site("", "domain", None),
            lands("", "application", None),
        )];
        let rows = shares("", &layers(), &[], &facts, &[]);
        assert_eq!(said(&rows)[0], "domain -> application: 1 of 2");
    }

    #[test]
    fn only_the_files_of_the_layer_are_counted_so_a_count_never_passes_the_files() {
        // A test file the direction check read and `rotproof sizes` does not count, a file of another layer and of an
        // entry file, and a file of the layer that is no file of it
        let mut entry = site("", "application", None);
        entry.entry = true;
        let facts = [
            import(
                "application/a.py",
                site("", "application", None),
                lands("", "domain", None),
            ),
            import(
                "application/test_x.py",
                site("", "application", None),
                lands("", "domain", None),
            ),
            import(
                "domain/a.py",
                site("", "application", None),
                lands("", "domain", None),
            ),
            import("application/c.py", entry, lands("", "domain", None)),
        ];
        let rows = shares("", &layers(), &[], &facts, &[]);
        assert_eq!(said(&rows)[0], "application -> domain: 1 of 3");
    }

    #[test]
    fn imports_of_another_unit_or_of_the_code_outside_the_layers_are_no_row() {
        let facts = [
            import(
                "application/a.py",
                site("", "application", None),
                lands("core", "domain", None),
            ),
            import(
                "application/b.py",
                site("", "application", None),
                Target::OutsideLayers {
                    unit: String::new(),
                },
            ),
            // The other unit's file is no file of this unit's layer
            import(
                "application/c.py",
                site("app", "application", None),
                lands("app", "domain", None),
            ),
        ];
        let rows = shares("", &layers(), &[], &facts, &[]);
        assert_eq!(said(&rows)[0], "application -> domain: 0 of 3");
    }

    #[test]
    fn unchecked_and_moving_are_a_row_for_a_layer_a_file_of_which_imports_them_and_when_listed() {
        let outside = |file: &str, line: usize, layer: &str, listed: &'static str| Outside {
            file: file.to_string(),
            line,
            import: "legacy.helper".to_string(),
            listed,
            from: site("", layer, None),
            in_check: layer != "infrastructure",
        };
        let facts = [
            outside("application/a.py", 1, "application", MOVING),
            outside("application/b.py", 1, "application", UNCHECKED),
            outside("application/c.py", 1, "application", UNCHECKED),
            // A file that imports a listed path twice is counted once
            outside("application/c.py", 2, "application", UNCHECKED),
            outside("domain/a.py", 1, "domain", MOVING),
            // Not a file of the layer
            outside("elsewhere/a.py", 1, "protocol", MOVING),
        ];
        let rows = shares("", &layers(), &[MOVING, UNCHECKED], &[], &facts);
        assert_eq!(
            said(&rows),
            [
                "domain -> moving: 1 of 2",
                "application -> domain: 0 of 3",
                "application -> protocol: 0 of 3",
                "application -> unchecked: 2 of 3",
                "application -> moving: 1 of 3",
                "protocol -> domain: 0 of 1",
            ]
        );
        // A field the declaration lists no path in has no row, whatever the facts
        let rows = shares("", &layers(), &[UNCHECKED], &[], &facts);
        assert!(said(&rows).iter().all(|row| !row.contains("moving")));
    }
}
