//! What the check says of what a file does by import: the uses of one entry gathered into one finding, with its lines
//! and what to do about it.

use std::collections::{BTreeMap, BTreeSet};

use super::{Cause, Found, groups};
use crate::forbidden::{Forbidden, Rule};
use crate::layers::Language;
use crate::text::line_text;

/// What to do about I/O in a layer of a project in `language`, the first thing a finding says. A screen's model in
/// TypeScript gets what the browser gives (`matchMedia`, `localStorage`, `document.title`) from a hook in `ui.atoms`
/// that its page uses, or through a use case.
fn remedy(layer: &str, language: Language) -> String {
    if layer == "presentation" {
        groups::presentation_remedy("what it needs", language)
    } else {
        "move the I/O into infrastructure.outbound, behind a port in protocol.outbound that the use case is given"
            .to_string()
    }
}

/// What a finding of more than one line says after what it found, with every line in ascending order, the first
/// included: `, on lines 3, 8, 21`. Nothing for one line, which the finding names at its start.
pub(crate) fn on_lines(lines: &[usize]) -> String {
    if lines.len() < 2 {
        return String::new();
    }
    let lines: Vec<String> = lines.iter().map(usize::to_string).collect();
    format!(", on lines {}", lines.join(", "))
}

/// The findings for `found` in the file at `path`, whose text is `source` and whose layer is `layer`, in a project of
/// `language`: **one for each entry, with every line of the file that uses it**, as a [`Forbidden`] of the entry: the
/// key of an approval is the file and the entry, so a file that does one act on 13 lines (`print`) is one finding that
/// says the 13 lines, the source text of the first, and the names used under the entry. It says the line of the first
/// where a finding says one (`file:line:`), and the others after it. What the lines say differently stays apart: a
/// glob or a scheme is what its lines say, whatever else the same line has under the entry, and the lines that use an
/// entry by name are one finding apart from the lines of a glob of it. One that does the act of a group says what to
/// do about the act, with the example of the language.
pub fn findings(
    path: &str,
    source: &str,
    layer: &str,
    language: Language,
    found: &[Found],
) -> Vec<Forbidden> {
    grouped(found)
        .into_iter()
        .map(|((entry, cause), (lines, names))| {
            let line = lines[0];
            let used = if names.is_empty() {
                String::new()
            } else {
                format!(
                    " ({})",
                    names.iter().copied().collect::<Vec<_>>().join(", ")
                )
            };
            let what = what_it_does(cause, entry, &used);
            let first = match cause {
                Cause::Group(group) => group.remedy(layer, language),
                _ => remedy(layer, language),
            };
            let text = line_text(source, line);
            let what = format!("{what}{}", on_lines(&lines));
            Forbidden {
                file: path.to_string(),
                import: entry.to_string(),
                detail: format!("{path}:{line}: {first}: {what}\n{text}"),
                rule: Rule::InnerIo {
                    names: names.iter().map(|name| name.to_string()).collect(),
                },
            }
        })
        .collect()
}

/// What the lines of a file say alike of an entry: the entry and the cause, then the lines and the names used under it.
type Said<'a> = ((&'a str, &'a Cause), (Vec<usize>, BTreeSet<&'a str>));

/// `found` as one [`Said`] for each thing said of an entry, in the order of the first line of each and then of the
/// entry.
fn grouped(found: &[Found]) -> Vec<Said<'_>> {
    let mut lines: BTreeMap<(usize, &str), (BTreeSet<&str>, &Cause)> = BTreeMap::new();
    for one in found {
        let slot = lines
            .entry((one.line, one.entry.as_str()))
            .or_insert_with(|| (BTreeSet::new(), &one.cause));
        if let Some(name) = &one.name {
            slot.0.insert(name);
        }
        // A glob or a scheme is what the finding says, whatever else is on the line under the entry
        if matches!(slot.1, Cause::Used) {
            slot.1 = &one.cause;
        }
    }
    // The lines that say the same of an entry are one finding; the lines come in ascending order
    type Grouped<'a> = BTreeMap<(&'a str, &'a Cause), (Vec<usize>, BTreeSet<&'a str>)>;
    let mut grouped = Grouped::new();
    for ((line, entry), (names, cause)) in lines {
        let slot = grouped.entry((entry, cause)).or_default();
        slot.0.push(line);
        slot.1.extend(names);
    }
    let mut grouped: Vec<_> = grouped.into_iter().collect();
    grouped.sort_by_key(|((entry, _), (lines, _))| (lines[0], *entry));
    grouped
}

/// What a finding says it found: `entry`, for `cause`, with `used`, the names used under it, as they are printed.
fn what_it_does(cause: &Cause, entry: &str, used: &str) -> String {
    match cause {
        Cause::Used if entry.starts_with("pathlib.") => format!(
            "uses `{entry}`{used}, which does I/O: a path as a value is `PurePath` (`isinstance(x, PurePath)` \
             narrows a `Path` too), and `Path` written in a type position alone is not judged"
        ),
        Cause::Used => format!("uses `{entry}`{used}, which does I/O"),
        Cause::Glob(of) => format!(
            "a glob of `{of}`, which brings in names that do I/O: the names it brings in cannot be read, so name \
             them (and a name of the table is I/O as well)"
        ),
        Cause::Scheme(specifier) => format!(
            "imports `{specifier}`: a scheme other than node: names what cannot be judged, so it fails in an \
             inner layer"
        ),
        Cause::Group(group) => {
            format!(
                "{}{used}, which does I/O (entry `{}`)",
                group.act(),
                group.key()
            )
        }
        Cause::Module => format!(
            "uses the module `{entry}` as a value (an assignment, an argument, `getattr`): what is done through \
             it cannot be read, so use a name of it directly"
        ),
        Cause::Star(module) => format!(
            "a star import of `{module}`, which brings in names that do I/O: the names it brings in cannot be \
             read, so name them"
        ),
        Cause::Unread(what) => format!(
            "uses `{what}`: what it runs or imports cannot be read, so it fails in an inner layer"
        ),
        Cause::Method => format!(
            "calls `.{entry}(...)`, a method of a path that does I/O: a method is judged by its name on any \
             receiver, as the type of what it is called on cannot be read"
        ),
        Cause::Extern => {
            "declares an `extern` block: the functions of another language it brings in cannot be \
                          read, so it fails in an inner layer"
                .to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::How;
    use crate::inner_io::tests::typescript_use;
    use crate::inner_io::{Group, in_typescript};

    #[test]
    fn a_screens_model_in_typescript_is_told_of_the_hook_and_the_other_layers_are_not() {
        let found = in_typescript(
            &[],
            &[typescript_use(1, "localStorage.getItem", How::Value)],
            &BTreeSet::new(),
        );
        let said = |layer: &str| {
            findings(
                "src/x.ts",
                "const a = localStorage.getItem('k');\n",
                layer,
                Language::TypeScript,
                &found,
            )[0]
            .detail
            .clone()
        };
        assert!(
            said("presentation").contains(
                "it gets what it needs from its page, through a hook in `ui.atoms`, or through a use case of \
                 protocol.inbound it is given: uses `localStorage` (localStorage.getItem), which does I/O"
            ),
            "{}",
            said("presentation")
        );
        assert!(
            said("domain").contains("move the I/O into infrastructure.outbound, behind a port"),
            "{}",
            said("domain")
        );
        // Python has no hook
        assert!(
            !remedy("presentation", Language::Python).contains("hook"),
            "no hook in Python"
        );
    }

    fn found(line: usize, entry: &str, name: Option<&str>, cause: Cause) -> Found {
        Found {
            line,
            entry: entry.into(),
            name: name.map(String::from),
            cause,
        }
    }

    #[test]
    fn a_finding_says_what_to_do_first_by_layer_and_names_what_is_used() {
        let source = "import shutil\nshutil.copyfile(a, b)\nshutil.rmtree(c)\n";
        let found = [
            found(1, "shutil", None, Cause::Used),
            found(2, "shutil", Some("copyfile"), Cause::Used),
            found(3, "shutil", Some("rmtree"), Cause::Used),
            found(3, "shutil", Some("rmtree"), Cause::Used),
        ];
        // One finding of the entry for the file, with the lines of all three
        let one = findings("domain/a.py", source, "domain", Language::Python, &found);
        assert_eq!(one.len(), 1);
        assert_eq!(
            one[0].detail,
            "domain/a.py:1: move the I/O into infrastructure.outbound, behind a port in protocol.outbound that the use \
             case is given: uses `shutil` (copyfile, rmtree), which does I/O, on lines 1, 2, 3\nimport shutil"
        );
        assert_eq!(one[0].file, "domain/a.py");
        assert_eq!(one[0].import, "shutil");
        assert_eq!(
            one[0].rule,
            Rule::InnerIo {
                names: vec!["copyfile".into(), "rmtree".into()]
            }
        );
        // A line alone says its line and no more
        let alone = findings(
            "domain/a.py",
            source,
            "domain",
            Language::Python,
            &found[1..2],
        );
        assert_eq!(
            alone[0].detail,
            "domain/a.py:2: move the I/O into infrastructure.outbound, behind a port in protocol.outbound that the use \
             case is given: uses `shutil` (copyfile), which does I/O\nshutil.copyfile(a, b)"
        );
        let model = super::findings(
            "ui/m.ts",
            source,
            "presentation",
            Language::TypeScript,
            &found[..1],
        );
        assert!(
            model[0].detail.starts_with(
                "ui/m.ts:1: a screen's model does no I/O: it gets what it needs from its page"
            ),
            "{}",
            model[0].detail
        );
        for layer in ["protocol", "application"] {
            let said = super::findings("x.py", source, layer, Language::Python, &found[..1]);
            assert!(
                said[0]
                    .detail
                    .contains(": move the I/O into infrastructure.outbound"),
                "{layer}"
            );
        }
    }

    #[test]
    fn the_lines_of_one_entry_are_one_finding_and_two_entries_are_two() {
        let source =
            "print('a')\nx = time.time()\nprint('b')\ny = time.time()\nprint('c')\nimport shutil\n";
        let terminal = |line| Found {
            line,
            entry: "terminal".into(),
            name: Some("print".into()),
            cause: Cause::Group(Group::Terminal),
        };
        let clock = |line| Found {
            line,
            entry: "clock".into(),
            name: Some("time.time".into()),
            cause: Cause::Group(Group::Clock),
        };
        let all = [
            clock(4),
            terminal(5),
            found(6, "shutil", None, Cause::Used),
            terminal(1),
            clock(2),
            terminal(3),
        ];
        let said = findings("domain/a.py", source, "domain", Language::Python, &all);
        // In the order of the first line of each, whatever the order of `found`
        let entries: Vec<&str> = said.iter().map(|one| one.import.as_str()).collect();
        assert_eq!(entries, ["terminal", "clock", "shutil"]);
        assert!(
            said[0].detail.starts_with("domain/a.py:1: ")
                && said[0].detail.ends_with(
                    "uses the terminal or opens a file (print), which does I/O (entry `terminal`), on lines 1, 3, 5\nprint('a')"
                ),
            "{}",
            said[0].detail
        );
        // The source text is the first line's, and the names are those of every line
        assert!(
            said[1].detail.ends_with(
                "reads the clock (time.time), which does I/O (entry `clock`), on lines 2, 4\nx = time.time()"
            ),
            "{}",
            said[1].detail
        );
        assert!(!said[2].detail.contains("on lines"), "{}", said[2].detail);
        assert_eq!(
            said[0].rule,
            Rule::InnerIo {
                names: vec!["print".into()]
            }
        );
        // What the lines say differently is not one finding: a glob of an entry and a use of it by name
        let said = findings(
            "a.rs",
            "use std::fs::*;\nfn a() { std::fs::read(\"a\"); }\nfn b() { std::fs::read(\"b\"); }\n",
            "domain",
            Language::Rust,
            &[
                found(1, "std::fs", None, Cause::Glob("std::fs".into())),
                found(2, "std::fs", Some("read"), Cause::Used),
                found(3, "std::fs", Some("read"), Cause::Used),
            ],
        );
        assert_eq!(said.len(), 2);
        assert!(
            said[0].detail.contains("a glob of `std::fs`") && !said[0].detail.contains("on lines")
        );
        assert!(
            said[1].detail.contains("on lines 2, 3"),
            "{}",
            said[1].detail
        );
        assert!(said.iter().all(|one| one.import == "std::fs"));
    }

    #[test]
    fn a_glob_and_a_scheme_are_said_as_what_they_are() {
        let source = "use std::fs::*;\nimport x from 'bun:sqlite';\n";
        let said = findings(
            "a.rs",
            source,
            "domain",
            Language::Rust,
            &[
                found(1, "std::fs", None, Cause::Glob("std::fs".into())),
                found(2, "bun:", Some("x"), Cause::Scheme("bun:sqlite".into())),
            ],
        );
        assert!(
            said[0].detail.contains("a glob of `std::fs`")
                && said[0].detail.contains("cannot be read")
        );
        assert!(
            said[1]
                .detail
                .contains("imports `bun:sqlite`: a scheme other than node:")
        );
        assert_eq!(said[1].import, "bun:");
    }
}
