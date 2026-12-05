//! What each file imports, as facts of one file, for the shares `rotproof sizes` says of how much of a layer's code
//! reaches another layer, or code that no check reads.
//!
//! The direction check judges an import and forgets it: how many of the files of a layer import another layer is not
//! in its verdicts. These are the facts it passes over, one for each file and what it imports: the place the file sits
//! in, and the place (or the unit's code outside its layers) its import lands in, or the field of the declaration that
//! lists the path it lands in. They are plain values: what to count of them, and how, is for the one who asks. The
//! import of a file's own layer is a fact like any other.

use crate::declaration::Declared;
use crate::direction::Landing;
use crate::layers::Place;
use crate::outside::listed_in;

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
}

impl Site {
    /// The site of a place.
    pub fn of(place: &Place) -> Site {
        Site {
            unit: place.unit.name.clone(),
            layer: place.layer_name().to_string(),
            level: place.parent.as_ref().map(|_| place.name.clone()),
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
            Landing::Place(place) => Target::Place(Site::of(place)),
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
    /// The fact for the file `file`, which sits in `from`, importing what lands in `to`.
    pub fn of(file: &str, from: &Place, to: Landing) -> FileImport {
        FileImport {
            file: file.to_string(),
            from: Site::of(from),
            to: Target::of(to),
        }
    }
}

/// One file importing code in a path of `unchecked` or of `moving`, whatever layer the file is in: the check of the
/// inner layers lists only the four it judges (`outside`), and a share of a layer wants every layer. A file that
/// imports code of both is two facts, and one that imports a path twice is one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileOutside {
    /// The file that imports, from the root
    pub file: String,
    pub from: Site,
    /// The field of the declaration that lists the path it lands in
    pub listed: &'static str,
}

impl FileOutside {
    /// The fact for the file `file`, which sits in `from`, importing a module that may be any of the paths `lands`,
    /// when one is in a path of `unchecked` or `moving` (`unchecked` when both are).
    pub fn of(
        declared: &Declared,
        file: &str,
        from: &Place,
        lands: &[String],
    ) -> Option<FileOutside> {
        Some(FileOutside {
            file: file.to_string(),
            from: Site::of(from),
            listed: listed_in(declared, lands)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::parse_declaration;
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
        let layer = Site::of(&place(&declared, "domain"));
        assert_eq!(
            layer,
            Site {
                unit: String::new(),
                layer: "domain".to_string(),
                level: None
            }
        );
        let level = Site::of(&place(&declared, "protocol.inbound"));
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
        assert_eq!(
            Site::of(&entry),
            Site {
                unit: "billing".to_string(),
                layer: "billing/__main__.py".to_string(),
                level: None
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
            shared: true,
            entries: Vec::new(),
            absent: Vec::new(),
            declared: true,
        };
        let from = place(&declared, "application");
        assert_eq!(
            FileImport::of("application/a.py", &from, Landing::Place(&domain)).to,
            Target::Place(Site::of(&domain))
        );
        assert_eq!(
            FileImport::of("application/a.py", &from, Landing::InUnit(&unit)).to,
            Target::OutsideLayers {
                unit: "core".to_string()
            }
        );
    }

    #[test]
    fn a_file_of_any_layer_importing_a_listed_path_is_a_fact_of_the_field_that_lists_it() {
        let declared = declared("unchecked = [\"scripts\"]\nmoving = [\"legacy\"]\n");
        let of = |from: &str, lands: &[&str]| {
            let lands: Vec<String> = lands.iter().map(|path| path.to_string()).collect();
            FileOutside::of(&declared, "x.py", &place(&declared, from), &lands).map(|f| f.listed)
        };
        assert_eq!(
            of("infrastructure.outbound", &["legacy/h.py"]),
            Some("moving")
        );
        assert_eq!(of("ui.pages", &["scripts/h.py"]), Some("unchecked"));
        assert_eq!(of("domain", &["other/h.py"]), None);
    }
}
