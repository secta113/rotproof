//! The map of its layers that a project may keep in its `AGENTS.md`: [`stale_map`] says what that map has gone behind
//! on.
//!
//! The rule: "The map in `AGENTS.md`" in SPECIFICATION.md.

use crate::declaration::{DECLARATION, Declared};

/// What `rotproof check` says, as a warning, when the map is out of date
pub const MAP_HEADING: &str =
    "the map in AGENTS.md lists the layers .config/rotproof.toml declares";

/// How many findings of a stale map are listed before the rest is counted
const LISTED: usize = 6;

/// What the map of the project's `AGENTS.md`, `agents` being its text, has gone behind on against the layers of
/// `declared`, one line each: nothing when it has no map.
pub fn stale_map(declared: &Declared, agents: &str) -> Vec<String> {
    let mut lines = agents
        .lines()
        .skip_while(|line| line.trim_end() != "## Map");
    if lines.next().is_none() {
        return Vec::new();
    }
    let rows: Vec<&str> = lines
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(path, _)| path.trim_end_matches('/'))
        .collect();
    if rows.is_empty() {
        return Vec::new();
    }
    let named = declared.units.iter().any(|unit| unit.declared);
    let whose = |place: &crate::layers::Place| match place.unit.name.as_str() {
        name if named && !name.is_empty() => {
            format!("the layer {} of the unit {name}", place.name)
        }
        _ => format!("the layer {}", place.name),
    };
    let mut found = Vec::new();
    for place in declared.places.iter().filter(|p| p.is_layer()) {
        let listed = rows.contains(&place.path.as_str());
        if declared.is_absent(place) {
            if listed {
                found.push(format!(
                    "AGENTS.md has a row in its map for {}/, {}, which {DECLARATION} declares absent: take the row out",
                    place.path,
                    whose(place)
                ));
            }
        } else if !listed {
            found.push(format!(
                "AGENTS.md has no row in its map for {}/, {}: add it, or declare the layer absent in {DECLARATION}",
                place.path,
                whose(place)
            ));
        }
    }
    if found.len() > LISTED {
        let more = found.len() - LISTED;
        found.truncate(LISTED);
        found.push(format!("and {more} more"));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The declaration of a Python project of two units: `core` (shared, with only `domain`) and `cli` (an app, with
    /// `infrastructure.inbound` and `composition`, and `protocol` when `protocol` says so).
    fn two_units(cli_absent: &str) -> Declared {
        let text = format!(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\n\
             [[unit]]\nname = \"core\"\npath = \"packages/core/src/core\"\nshared = true\n\
             absent = [\"composition\", \"infrastructure\", \"application\", \"protocol\"]\n\
             [[unit]]\nname = \"cli\"\npath = \"apps/cli/src/cli\"\nentry = [\"apps/cli/src/cli/__main__.py\"]\n\
             absent = [{cli_absent}]\n"
        );
        Declared::new(crate::declaration::parse_declaration(&text).unwrap()).unwrap()
    }

    /// A map as a project might keep it in its `AGENTS.md`: a row for each layer `declared` has present, with words of
    /// the project's own.
    fn kept_map(declared: &Declared) -> String {
        let rows: String = declared
            .places
            .iter()
            .filter(|p| p.is_layer() && !declared.is_absent(p))
            .map(|place| format!("| `{}/` | What {} holds here |\n", place.path, place.name))
            .collect();
        format!(
            "# AGENTS.md\n\n## Map\n\n| Path | Content |\n|---|---|\n{rows}\n## Rules\n\n- Mine.\n"
        )
    }

    #[test]
    fn a_map_is_stale_for_a_layer_with_no_row_and_a_row_of_a_layer_declared_absent() {
        let absent = "\"domain\", \"application\", \"protocol\", \"infrastructure.outbound\"";
        let declared = two_units(absent);
        let written = kept_map(&declared);
        assert_eq!(stale_map(&declared, &written), Vec::<String>::new());
        // The words are the project's: what a person rewrote in a row is never judged
        let rewritten = written.replace("What domain holds here", "Mine, the rules");
        assert_ne!(rewritten, written);
        assert_eq!(stale_map(&declared, &rewritten), Vec::<String>::new());
        // `protocol` declared absent when the map was made, and made after
        let later = two_units("\"domain\", \"application\", \"infrastructure.outbound\"");
        assert_eq!(
            stale_map(&later, &written),
            [
                "AGENTS.md has no row in its map for apps/cli/src/cli/protocol/, the layer protocol of the unit cli: add it, or declare the layer absent in .config/rotproof.toml"
            ]
        );
        // The other way: the row stays after the layer is declared absent
        assert_eq!(
            stale_map(&declared, &kept_map(&later)),
            [
                "AGENTS.md has a row in its map for apps/cli/src/cli/protocol/, the layer protocol of the unit cli, which .config/rotproof.toml declares absent: take the row out"
            ]
        );
        // No map, no judgement: the file is the project's
        assert!(stale_map(&declared, "# Mine\n\nNo table here.\n").is_empty());
        assert!(
            stale_map(
                &declared,
                "## Map\n\nIn prose.\n\n## Rules\n\n| `core/` | x |\n"
            )
            .is_empty()
        );
        // Only the table under `## Map` is read
        let elsewhere = written.replace("## Map", "## Layers");
        assert!(stale_map(&later, &elsewhere).is_empty());
    }

    #[test]
    fn a_map_that_is_far_behind_lists_the_first_rows_and_counts_the_rest() {
        // Each unit has `domain` alone, so it lacks one row
        let behind = |count: usize| {
            let units: String = (0..count)
                .map(|n| {
                    format!(
                        "[[unit]]\nname = \"u{n}\"\npath = \"packages/u{n}/src/u{n}\"\n\
                         absent = [\"composition\", \"infrastructure\", \"application\", \"protocol\"]\n"
                    )
                })
                .collect();
            let declared = Declared::new(
                crate::declaration::parse_declaration(&format!(
                    "stack = \"python\"
areas = []
ui_design = \"none\"
{units}"
                ))
                .unwrap(),
            )
            .unwrap();
            stale_map(
                &declared,
                "## Map\n\n| Path | Content |\n|---|---|\n| `docs/` | Records |\n",
            )
        };
        for (count, rest) in [
            (6, vec![]),
            (7, vec!["and 1 more"]),
            (8, vec!["and 2 more"]),
        ] {
            let found = behind(count);
            for (n, line) in found[..6].iter().enumerate() {
                assert!(
                    line.contains(&format!(" packages/u{n}/src/u{n}/domain/,")),
                    "{line}"
                );
            }
            assert_eq!(found[6..], rest, "{count}");
        }
    }
}
