//! The pin of Rotproof: a project names the version of Rotproof it is checked by, and `rotproof check` fails when the
//! Rotproof that runs is another. A binary installed by hand, or an older one left on the `PATH`, checks a project by
//! rules it did not pin; the check makes Rotproof look at its own installation, which a page that asks a person to
//! watch for it cannot.
//!
//! - **What is a pin:** the three forms Rotproof itself writes, or tells the project to write.
//!   - A dependency named `rotproof` in the manifest at the root and at the root of each unit: the `pyproject.toml` of
//!     a Python project and the `package.json` of a TypeScript one, in any table of dependencies (a runtime, optional
//!     or development one; the tables of uv, PDM and Poetry too).
//!   - `ROTPROOF_VERSION` in the workflow `.github/workflows/ci.yml`, in every project that has the file, whatever its
//!     stack: the workflow is the project's, and it may install Rotproof from the GitHub Release. Found by its line: no
//!     YAML is read, and a workflow the project wrote again without the key is not followed.
//!
//!   A lock file is read by none of them: the tools refuse a lock that does not agree with the manifest themselves.
//!   A project with no pin at all passes: a binary installed by hand is a way to run Rotproof, and Rotproof's own
//!   repository pins nothing.
//! - **A pin is one exact version.** A range (`>=2`, `~=2.0`, `^2.0.0`, `~2.0.0`, `*`, `==2.*`), a tag (`latest`), a
//!   URL, a path or a source (`git`) is no version, and fails, as the guide already asks for the exact one. Which text
//!   is exact depends on the manifest: in a PEP 508 string `==X` and `===X` (what follows the name may hold extras,
//!   parentheses and a marker); in a table of Poetry's a bare `X`, `=X` and `==X`, which poetry-core's constraint
//!   parser reads as the one version; in `package.json` `X` and `=X` as npm's `semver` reads them, with a `v` before
//!   the version and build metadata (`+...`), which npm leaves out of a comparison; in the workflow the version as
//!   SemVer writes it, with nothing around it but quotes and a comment.
//! - **Versions are compared as versions, never as text:** a Python pin is PEP 440's (`2.0.0rc3`, and every spelling
//!   that normalizes to it: [`crate::version::pep440`]), the others SemVer (`2.0.0-rc.3`), ordered by
//!   [`crate::version`]. Which way a pin differs says what to do: a Rotproof newer than its pin is raised in the pin,
//!   and one older than the pin is not the one the project pins, so the project's own is run.
//! - **No import:** a pin is neither approved nor frozen by the baseline.

use crate::dependencies::{Listing, Requirement};
use crate::project::{RELEASE_PIN, WORKFLOW};
use crate::version::{Pep440, Version, pep440, pep440_spelling, version};

/// The heading a finding is printed under.
pub const HEADING: &str = "the project pins the Rotproof that runs (the dependency named rotproof in pyproject.toml \
                           or package.json and ROTPROOF_VERSION in .github/workflows/ci.yml name one exact version, \
                           this Rotproof's)";

/// The name of the dependency that is Rotproof, in a manifest.
pub const NAME: &str = "rotproof";

/// What a pin says, as its file writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// What a dependency named `rotproof` asks of the version
    Dependency(Requirement),
    /// The value of [`RELEASE_PIN`] in the workflow
    Release(String),
}

/// A pin, and where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The file, from the root
    pub file: String,
    /// The line, from 1, 0 when none is known
    pub line: usize,
    pub written: Written,
}

/// The pins in what the manifest `file` lists: each dependency named [`NAME`], in any table of dependencies.
pub fn in_listing(file: &str, listing: &Listing) -> Vec<Pin> {
    listing
        .deps
        .iter()
        .filter(|dep| dep.name == NAME)
        .map(|dep| Pin {
            file: file.to_string(),
            line: dep.line,
            written: Written::Dependency(dep.requirement.clone()),
        })
        .collect()
}

/// The pins in the text of the workflow: each line that starts, past its indentation, with the key [`RELEASE_PIN`]
/// and a colon. A comment is no line of the key, and a value may be quoted and followed by a comment.
pub fn in_workflow(text: &str) -> Vec<Pin> {
    text.lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let value = line
                .trim_start()
                .strip_prefix(RELEASE_PIN)?
                .strip_prefix(':')?;
            Some(Pin {
                file: WORKFLOW.to_string(),
                line: at + 1,
                written: Written::Release(yaml_value(value)),
            })
        })
        .collect()
}

/// The value of a plain or quoted YAML scalar on one line: what is inside the quotes, or what stands before a comment.
fn yaml_value(text: &str) -> String {
    let text = text.trim();
    for quote in ['"', '\''] {
        if let Some(inside) = text.strip_prefix(quote) {
            return inside.split(quote).next().unwrap_or("").to_string();
        }
    }
    text.split(" #").next().unwrap_or("").trim().to_string()
}

/// What a pin is once it is read.
enum Reading {
    /// One exact version, as the file writes it, and the version it is (none for a version of PEP 440's that no
    /// version of Rotproof is)
    Exact {
        written: String,
        version: Option<Version>,
    },
    /// Not one exact version: how the file writes it, for a message
    Loose { written: String },
}

/// Whether the version the file writes is exact, and which.
fn read(pin: &Pin) -> Reading {
    match &pin.written {
        Written::Release(text) => match version(text.trim()) {
            Some(read) => exact(text.trim(), Some(read)),
            None => loose(format!("`{RELEASE_PIN}: {text}`")),
        },
        Written::Dependency(Requirement::Pep508(rest)) => pep508(rest),
        Written::Dependency(Requirement::Poetry(text)) => poetry(text),
        Written::Dependency(Requirement::Npm(text)) => npm(text),
        Written::Dependency(Requirement::Source(what)) => loose(match what.as_str() {
            "git" | "path" | "url" => format!("a {what} source"),
            other => other.to_string(),
        }),
        Written::Dependency(Requirement::Unread) => {
            loose("a requirement Rotproof did not read".to_string())
        }
    }
}

fn exact(written: &str, version: Option<Version>) -> Reading {
    Reading::Exact {
        written: written.to_string(),
        version,
    }
}

fn loose(written: String) -> Reading {
    Reading::Loose { written }
}

/// The version a PEP 440 text names, as an exact pin: `Exact` for a version, `Loose` for what is none (a range with a
/// wildcard, a comma, an operator).
fn python(text: &str, shown: String) -> Reading {
    match pep440(text) {
        Some(Pep440::Semver(version)) => exact(text, Some(version)),
        Some(Pep440::Other) => exact(text, None),
        None => loose(shown),
    }
}

/// What follows the name in a PEP 508 string, which is exact when one `==` or `===` names a version: after the extras,
/// the parentheses and before the marker.
fn pep508(rest: &str) -> Reading {
    let shown = format!("`{NAME}{}`", rest.trim_end());
    let spec = rest.split(';').next().unwrap_or("").trim();
    let spec = match spec.strip_prefix('[') {
        Some(after) => after.split_once(']').map_or("", |(_, spec)| spec).trim(),
        None => spec,
    };
    let spec = spec
        .strip_prefix('(')
        .and_then(|inside| inside.strip_suffix(')'))
        .map_or(spec, str::trim);
    match spec.strip_prefix("===").or_else(|| spec.strip_prefix("==")) {
        Some(version) => python(version.trim(), shown),
        None => loose(shown),
    }
}

/// A constraint of Poetry's: a bare version, which poetry-core reads as that version alone, or one with `=` or `==`.
/// `^`, `~`, `>`, `<`, `!`, `*`, a comma and `||` are not.
fn poetry(text: &str) -> Reading {
    let shown = format!("`{NAME} = \"{}\"`", text.trim());
    let text = text.trim();
    let version = text
        .strip_prefix("==")
        .or_else(|| text.strip_prefix('='))
        .unwrap_or(text);
    python(version.trim(), shown)
}

/// The string of a dependency of npm's, which is exact when `semver` reads it as one version: `X` and `=X`, with `v`
/// before the version, and the build metadata after it left out.
fn npm(text: &str) -> Reading {
    let shown = format!("`\"{NAME}\": \"{}\"`", text.trim());
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim_start();
    let text = text.strip_prefix('v').unwrap_or(text);
    let text = text.split('+').next().unwrap_or("");
    match version(text) {
        Some(read) => exact(text, Some(read)),
        None => loose(shown),
    }
}

/// How to write the pin of `pin` as the version `running` (SemVer), for the way out of a finding.
fn exact_form(pin: &Pin, running: &str) -> String {
    let python = pep440_spelling(running);
    let python = format!("`{NAME}=={python}` (`\"=={python}\"` in a table of Poetry's)");
    let npm = format!("`\"{NAME}\": \"{running}\"` (`npm install -D -E {NAME}@{running}`)");
    match &pin.written {
        Written::Release(_) => format!("`{RELEASE_PIN}: \"{running}\"`"),
        Written::Dependency(Requirement::Npm(_)) => npm,
        Written::Dependency(Requirement::Source(_)) if pin.file.ends_with("package.json") => npm,
        Written::Dependency(_) => python,
    }
}

/// The finding for each pin that is not the exact version `running` (SemVer, the version of Rotproof that runs).
pub fn problems(pins: &[Pin], running: &str) -> Vec<String> {
    let current = version(running).expect("Rotproof's own version reads");
    pins.iter()
        .filter_map(|pin| {
            let at = if pin.line == 0 {
                pin.file.clone()
            } else {
                format!("{}:{}", pin.file, pin.line)
            };
            let way = exact_form(pin, running);
            match read(pin) {
                Reading::Loose { written } => Some(format!(
                    "{at}: pins {NAME} as {written}, which is not one exact version: pin the version this Rotproof \
                     is ({running}) as {way}, as the guide asks"
                )),
                Reading::Exact {
                    version: Some(pinned),
                    ..
                } if pinned == current => None,
                Reading::Exact {
                    written,
                    version: Some(pinned),
                } if pinned < current => Some(format!(
                    "{at}: pins {NAME} {written}, and this Rotproof is {running}, which is newer than the pin: raise \
                     the pin to {way} in a commit of its own, install it, run `rotproof init`, then `rotproof \
                     check`"
                )),
                Reading::Exact {
                    written,
                    version: Some(_),
                } => Some(format!(
                    "{at}: pins {NAME} {written}, and this Rotproof is {running}, which is older than the pin: run \
                     the Rotproof the project pins (`uv run rotproof`, `npx rotproof`, the one its CI installs), as \
                     an older one on the PATH may be what ran"
                )),
                Reading::Exact {
                    written,
                    version: None,
                } => Some(format!(
                    "{at}: pins {NAME} {written}, a version Rotproof does not release, and this Rotproof is \
                     {running}: pin {way}, or run the Rotproof the project pins (`uv run rotproof`, `npx rotproof`, \
                     the one its CI installs)"
                )),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dependencies::{Dep, Kind};

    const RUNNING: &str = "2.0.0-rc.3";

    fn dependency(requirement: Requirement) -> Pin {
        Pin {
            file: "pyproject.toml".to_string(),
            line: 12,
            written: Written::Dependency(requirement),
        }
    }

    fn said(pin: &Pin) -> Vec<String> {
        problems(std::slice::from_ref(pin), RUNNING)
    }

    fn pep508(rest: &str) -> Pin {
        dependency(Requirement::Pep508(rest.to_string()))
    }

    fn poetry(text: &str) -> Pin {
        dependency(Requirement::Poetry(text.to_string()))
    }

    fn npm(text: &str) -> Pin {
        Pin {
            file: "package.json".to_string(),
            line: 7,
            written: Written::Dependency(Requirement::Npm(text.to_string())),
        }
    }

    fn release(text: &str) -> Pin {
        Pin {
            file: WORKFLOW.to_string(),
            line: 16,
            written: Written::Release(text.to_string()),
        }
    }

    #[test]
    fn the_exact_version_that_runs_passes_in_every_form_each_manifest_writes_it() {
        for pin in [
            // PEP 508, and every spelling PEP 440 normalizes to the version
            pep508("==2.0.0rc3"),
            pep508("===2.0.0rc3"),
            pep508(" == 2.0.0rc3 "),
            pep508("==2.0.0-rc.3"),
            pep508("==2.0.0.RC3"),
            pep508("==v2.0.0_rc_3"),
            pep508("==2.0.0.0rc3"),
            pep508("[extra]==2.0.0rc3"),
            pep508("(==2.0.0rc3)"),
            pep508("==2.0.0rc3 ; python_version >= \"3.10\""),
            // Poetry's: a bare version is the one version
            poetry("2.0.0rc3"),
            poetry("=2.0.0rc3"),
            poetry("==2.0.0rc3"),
            poetry(" 2.0.0-rc.3 "),
            // npm's
            npm("2.0.0-rc.3"),
            npm("=2.0.0-rc.3"),
            npm("v2.0.0-rc.3"),
            npm("2.0.0-rc.3+build.5"),
            // the Release's
            release("2.0.0-rc.3"),
        ] {
            assert_eq!(said(&pin), Vec::<String>::new(), "{pin:?}");
        }
    }

    #[test]
    fn a_range_a_tag_a_url_a_path_or_a_source_is_not_one_exact_version() {
        for pin in [
            pep508(""),
            pep508(">=2"),
            pep508("~=2.0"),
            pep508(">=2.0.0rc3,<3"),
            pep508("==2.*"),
            pep508("==2.0.0rc3,!=2.0.0rc4"),
            pep508("!=2.0.0rc3"),
            pep508("[extra]"),
            pep508(" @ https://example.com/rotproof-2.0.0rc3.whl"),
            pep508("<=2.0.0rc3"),
            poetry("^2.0.0rc3"),
            poetry("~2.0.0"),
            poetry("*"),
            poetry(">=2.0.0rc3,<3"),
            poetry("2.0.0rc3 || 2.0.0rc4"),
            poetry("2.*"),
            poetry(""),
            dependency(Requirement::Source("git".to_string())),
            dependency(Requirement::Source("a list of requirements".to_string())),
            npm("^2.0.0-rc.3"),
            npm("~2.0.0"),
            npm("*"),
            npm("latest"),
            npm("x"),
            npm("2"),
            npm("2.0"),
            npm("2.0.x"),
            npm(">=2.0.0-rc.3"),
            npm("file:../rotproof"),
            npm("workspace:*"),
            npm("npm:rotproof@2.0.0-rc.3"),
            npm("github:owner/rotproof#v2.0.0-rc.3"),
            release("latest"),
            release("v2.0.0-rc.3"),
            release("2.0"),
            release(""),
            release("${{ vars.ROTPROOF }}"),
        ] {
            let found = said(&pin);
            assert_eq!(found.len(), 1, "{pin:?}: {found:?}");
            assert!(
                found[0].contains(
                    "which is not one exact version: pin the version this Rotproof is (2.0.0-rc.3)"
                ),
                "{pin:?}: {found:?}"
            );
        }
    }

    #[test]
    fn a_loose_pin_says_how_it_is_written_and_how_to_write_the_exact_one_in_its_file() {
        let found = said(&pep508(">=2"));
        assert_eq!(
            found,
            [
                "pyproject.toml:12: pins rotproof as `rotproof>=2`, which is not one exact version: pin the version \
              this Rotproof is (2.0.0-rc.3) as `rotproof==2.0.0rc3` (`\"==2.0.0rc3\"` in a table of Poetry's), as \
              the guide asks"
            ]
        );
        let found = said(&poetry("^2.0"));
        assert!(found[0].contains("as `rotproof = \"^2.0\"`"), "{found:?}");
        let found = said(&npm("^2.0.0"));
        assert_eq!(
            found,
            [
                "package.json:7: pins rotproof as `\"rotproof\": \"^2.0.0\"`, which is not one exact version: pin the \
              version this Rotproof is (2.0.0-rc.3) as `\"rotproof\": \"2.0.0-rc.3\"` (`npm install -D -E \
              rotproof@2.0.0-rc.3`), as the guide asks"
            ]
        );
        let found = said(&release("latest"));
        assert_eq!(
            found,
            [
                ".github/workflows/ci.yml:16: pins rotproof as `ROTPROOF_VERSION: latest`, which is not one exact \
              version: pin the version this Rotproof is (2.0.0-rc.3) as `ROTPROOF_VERSION: \"2.0.0-rc.3\"`, as \
              the guide asks"
            ]
        );
        // A source in package.json is written there as npm writes it
        let found = said(&Pin {
            written: Written::Dependency(Requirement::Source(
                "a value that is no string".to_string(),
            )),
            ..npm("")
        });
        assert!(
            found[0].contains("as a value that is no string"),
            "{found:?}"
        );
        assert!(found[0].contains("npm install -D -E"), "{found:?}");
        let found = said(&dependency(Requirement::Source("url".to_string())));
        assert!(found[0].contains("as a url source"), "{found:?}");
        assert!(found[0].contains("rotproof==2.0.0rc3"), "{found:?}");
    }

    #[test]
    fn a_pin_of_an_older_version_says_to_raise_it_and_one_of_a_newer_to_run_the_pinned_rotproof() {
        let older = said(&pep508("==2.0.0rc2"));
        assert_eq!(
            older,
            [
                "pyproject.toml:12: pins rotproof 2.0.0rc2, and this Rotproof is 2.0.0-rc.3, which is newer than the \
              pin: raise the pin to `rotproof==2.0.0rc3` (`\"==2.0.0rc3\"` in a table of Poetry's) in a commit of \
              its own, install it, run `rotproof init`, then `rotproof check`"
            ]
        );
        let newer = said(&pep508("==2.0.0rc4"));
        assert_eq!(
            newer,
            [
                "pyproject.toml:12: pins rotproof 2.0.0rc4, and this Rotproof is 2.0.0-rc.3, which is older than the \
              pin: run the Rotproof the project pins (`uv run rotproof`, `npx rotproof`, the one its CI installs), \
              as an older one on the PATH may be what ran"
            ]
        );
        // The same by the version, in the other manifests: the release before and after, and the pre-release of
        // the release that runs
        assert!(
            said(&npm("2.0.0-rc.2"))[0].contains("raise the pin to `\"rotproof\": \"2.0.0-rc.3\"`")
        );
        assert!(said(&npm("2.0.0-rc.10"))[0].contains("which is older"));
        assert!(said(&npm("2.0.0"))[0].contains("which is older"));
        assert!(said(&npm("1.9.9"))[0].contains("which is newer"));
        assert!(said(&release("2.0.0-rc.2"))[0].contains("`ROTPROOF_VERSION: \"2.0.0-rc.3\"`"));
        assert!(said(&poetry("2.0.0rc4"))[0].contains("which is older"));
    }

    #[test]
    fn versions_are_compared_as_versions_not_as_text() {
        // As text rc10 comes before rc3, and 2.0.0-rc.3 is another string than 2.0.0rc3
        assert!(said(&pep508("==2.0.0rc10"))[0].contains("which is older"));
        assert!(said(&pep508("==2.0.0rc2"))[0].contains("which is newer"));
        // Ordered with the releases: a release is above its own pre-releases
        assert!(said(&pep508("==2.0.0"))[0].contains("which is older"));
        assert!(said(&pep508("==2.0"))[0].contains("which is older"));
        assert!(said(&pep508("==2.0.0a1"))[0].contains("which is newer"));
        assert!(said(&pep508("==2.0.0b9"))[0].contains("which is newer"));
        assert!(said(&pep508("==1.99"))[0].contains("which is newer"));
        // One Rotproof, whatever it is pinned as
        assert_eq!(
            problems(&[pep508("==2.0.0rc3"), npm("2.0.0-rc.3")], RUNNING),
            Vec::<String>::new()
        );
        assert_eq!(
            problems(&[pep508("==2.0.0")], "2.0.0"),
            Vec::<String>::new()
        );
        assert!(problems(&[pep508("==2.0.0rc3")], "2.0.0")[0].contains("`rotproof==2.0.0`"));
    }

    #[test]
    fn a_version_of_python_that_no_rotproof_is_is_exact_and_names_both_ways_out() {
        for text in [
            "==2.0.0.post1",
            "==2.0.0rc3.dev1",
            "==2.0.0rc3+local",
            "==1!2.0.0rc3",
            "==2.0.0.1",
        ] {
            let found = said(&pep508(text));
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            assert!(
                found[0].contains("a version Rotproof does not release, and this Rotproof is 2.0.0-rc.3: pin `rotproof==2.0.0rc3`"),
                "{text}: {found:?}"
            );
            assert!(
                found[0].contains("or run the Rotproof the project pins"),
                "{found:?}"
            );
        }
    }

    #[test]
    fn the_pins_of_a_manifest_are_the_dependencies_named_rotproof_in_every_table() {
        let dep = |name: &str, kind: Kind, group: &str, rest: &str| Dep {
            name: name.to_string(),
            shown: name.to_string(),
            line: 3,
            kind,
            group: group.to_string(),
            requirement: Requirement::Pep508(rest.to_string()),
        };
        let listing = Listing {
            name: None,
            deps: vec![
                dep("rotproof", Kind::Development, "dev", "==2.0.0rc3"),
                dep("rotproof", Kind::Runtime, "", ">=2"),
                dep("rotproof", Kind::Optional, "extra", "==2.0.0rc3"),
                dep("rotproof-extra", Kind::Runtime, "", "==1"),
                dep("ruff", Kind::Development, "dev", "==0.1"),
            ],
        };
        let pins = in_listing("app/pyproject.toml", &listing);
        assert_eq!(pins.len(), 3);
        assert!(
            pins.iter()
                .all(|pin| pin.file == "app/pyproject.toml" && pin.line == 3)
        );
        assert_eq!(problems(&pins, RUNNING).len(), 1);
        assert!(in_listing("pyproject.toml", &Listing::default()).is_empty());
    }

    #[test]
    fn the_pin_of_the_workflow_is_the_key_on_a_line_of_its_own_with_its_value_read_as_yaml_reads_it()
     {
        let text = "\
env:
  # ROTPROOF_VERSION: \"1.0.0\"
  ROTPROOF_VERSION: \"2.0.0-rc.2\"
  OTHER: ROTPROOF_VERSION: x
steps:
  - run: echo ROTPROOF_VERSION: 3
    ROTPROOF_VERSION: 2.0.0-rc.3
    ROTPROOF_VERSION: '2.0.0-rc.4' # the fourth
    ROTPROOF_VERSION:   2.0.0-rc.5   # the fifth
    ROTPROOF_VERSION_OTHER: 1
";
        let pins = in_workflow(text);
        let found: Vec<(usize, &Written)> =
            pins.iter().map(|pin| (pin.line, &pin.written)).collect();
        let release = |text: &str| Written::Release(text.to_string());
        assert_eq!(
            found,
            [
                (3, &release("2.0.0-rc.2")),
                (7, &release("2.0.0-rc.3")),
                (8, &release("2.0.0-rc.4")),
                (9, &release("2.0.0-rc.5")),
            ]
        );
        assert!(
            pins.iter()
                .all(|pin| pin.file == ".github/workflows/ci.yml")
        );
        // Not the one that runs: three findings, and the one that is it passes
        assert_eq!(problems(&pins, "2.0.0-rc.3").len(), 3);
        assert!(in_workflow("name: CI\njobs: {}\n").is_empty());
        assert!(in_workflow("").is_empty());
    }

    #[test]
    fn the_workflow_rotproof_writes_has_the_key_the_scan_reads() {
        let template = include_str!("../../../project/release/ci.yml.in");
        let pins = in_workflow(&template.replace("{version}", RUNNING));
        assert_eq!(pins.len(), 1, "{pins:?}");
        assert_eq!(pins[0].written, Written::Release(RUNNING.to_string()));
        assert!(problems(&pins, RUNNING).is_empty());
    }

    #[test]
    fn a_pin_with_no_line_names_its_file_alone() {
        let found = problems(
            &[Pin {
                line: 0,
                ..pep508("==2.0.0rc2")
            }],
            RUNNING,
        );
        assert!(
            found[0].starts_with("pyproject.toml: pins rotproof 2.0.0rc2"),
            "{found:?}"
        );
    }
}
