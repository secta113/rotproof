//! Which unit and which manifest a file is of, as the declaration says it, whatever order it writes the units in.
//!
//! The declaration says two things of a file, each with one answer: the unit whose `path` holds it (no two units have
//! one path, and of two that hold it the inner one has it), and the manifest it is under (the innermost manifest
//! directory, which units that share a `root` share). A unit's entry file is its own, wherever it sits. A file that no
//! unit's path holds, under a manifest several units share, is of none of them: the declaration does not say which, and
//! no order of the units may say it in its stead.

use crate::paths::inside;
use crate::units::Unit;

/// The unit whose `path` holds `path`, the innermost. A unit at the root of its project holds every path in it.
pub fn holding<'a>(units: &'a [Unit], path: &str) -> Option<&'a Unit> {
    units
        .iter()
        .filter(|unit| inside(path, &unit.path))
        .max_by_key(|unit| unit.path.len())
}

/// The directory of the manifest `path` is under: the innermost of the units' ([`Unit::manifest_dir`]), the root of the
/// project ("") holding every path.
pub fn manifest_dir_of<'a>(units: &'a [Unit], path: &str) -> Option<&'a str> {
    units
        .iter()
        .map(Unit::manifest_dir)
        .filter(|dir| inside(path, dir))
        .max_by_key(|dir| dir.len())
}

/// The units whose manifest is in `dir`: one package, however many units declare its directory their `root`.
pub fn sharing<'a>(units: &'a [Unit], dir: &str) -> Vec<&'a Unit> {
    units
        .iter()
        .filter(|unit| unit.manifest_dir() == dir)
        .collect()
}

/// The unit the file at `path` is of: the one that declares it its entry file (no two units declare one, and the unit
/// that holds an entry is the one that declares it), else the one that holds it ([`holding`]), else the one unit of the
/// manifest it is under. `None` for a file of no unit's path whose manifest is no unit's, or one that units share.
pub fn owner<'a>(units: &'a [Unit], path: &str) -> Option<&'a Unit> {
    units
        .iter()
        .find(|unit| unit.entries.iter().any(|entry| entry == path))
        .or_else(|| holding(units, path))
        .or_else(|| match sharing(units, manifest_dir_of(units, path)?)[..] {
            [one] => Some(one),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::{Declared, parse_declaration};

    /// The units of a Python project that declares `tables`.
    fn read(tables: &str) -> Vec<Unit> {
        let text = format!(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{tables}"
        );
        let declaration = parse_declaration(&text).unwrap_or_else(|e| panic!("{e}:\n{text}"));
        Declared::new(declaration)
            .unwrap_or_else(|found| panic!("{found:#?}"))
            .units
    }

    /// Two units that share the root of the project, one inside the other, and units with a root of their own, in the
    /// order `names` gives.
    fn owned(names: &[&str]) -> Vec<Unit> {
        let table = |name: &str| {
            let (path, root) = match name {
                "fkg" => ("src/fkg".to_string(), ".".to_string()),
                "core" => ("src/fkg/core".to_string(), ".".to_string()),
                _ => (
                    format!("packages/{name}/src/{name}"),
                    format!("packages/{name}"),
                ),
            };
            format!("[[unit]]\nname = \"{name}\"\npath = \"{path}\"\nroot = \"{root}\"\n")
        };
        let tables: Vec<String> = names.iter().map(|name| table(name)).collect();
        read(&tables.join("\n"))
    }

    #[test]
    fn a_file_is_of_the_unit_whose_path_holds_it_else_of_the_one_unit_of_its_manifest() {
        let name = |unit: Option<&Unit>| unit.map(|unit| unit.name.clone());
        for names in [["fkg", "core", "billing"], ["billing", "core", "fkg"]] {
            let units = owned(&names);
            let of = |path: &str| name(owner(&units, path));
            assert_eq!(
                name(holding(&units, "src/fkg/core/domain/a.py")),
                Some("core".into())
            );
            assert_eq!(of("src/fkg/core/domain/a.py"), Some("core".into()));
            assert_eq!(of("src/fkg/stray.py"), Some("fkg".into()));
            // Under the manifest of billing alone, outside its path
            assert_eq!(holding(&units, "packages/billing/tests/t.py"), None);
            assert_eq!(
                manifest_dir_of(&units, "packages/billing/tests/t.py"),
                Some("packages/billing")
            );
            assert_eq!(of("packages/billing/tests/t.py"), Some("billing".into()));
            // Under the manifest fkg and core share: of neither, whichever comes first
            assert_eq!(manifest_dir_of(&units, "tests/t.py"), Some(""));
            let shared: Vec<&str> = sharing(&units, "")
                .iter()
                .map(|unit| unit.name.as_str())
                .collect();
            assert!(shared.len() == 2 && shared.contains(&"fkg") && shared.contains(&"core"));
            assert_eq!(of("tests/t.py"), None);
        }
    }

    #[test]
    fn an_entry_file_is_of_the_unit_that_declares_it_wherever_it_sits() {
        let fkg = "[[unit]]\nname = \"fkg\"\npath = \"src/fkg\"\nroot = \".\"\n";
        let cli =
            "[[unit]]\nname = \"cli\"\npath = \"apps/cli\"\nroot = \".\"\nentry = [\"main.py\"]\n";
        for tables in [format!("{fkg}\n{cli}"), format!("{cli}\n{fkg}")] {
            let units = read(&tables);
            assert_eq!(
                owner(&units, "main.py").map(|unit| unit.name.as_str()),
                Some("cli")
            );
            // Beside it, under the manifest both units share
            assert_eq!(owner(&units, "other.py"), None);
        }
    }

    #[test]
    fn a_file_outside_every_manifest_is_of_no_unit_and_the_implicit_unit_holds_every_file() {
        let units = owned(&["billing", "shipping"]);
        assert_eq!(manifest_dir_of(&units, "tools/x.py"), None);
        assert_eq!(owner(&units, "tools/x.py"), None);
        let implicit = read("");
        assert_eq!(owner(&implicit, "tools/x.py"), Some(&implicit[0]));
        assert_eq!(manifest_dir_of(&implicit, "tools/x.py"), Some(""));
    }
}
