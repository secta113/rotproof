//! The requirements of a Python manifest, `pyproject.toml`, as PEP 508 writes them ([`requirements`]): the package each
//! names and the range of versions it asks for. [`version_spec`] is read by the pin of Rotproof too.

use std::cmp::Ordering;

use crate::dependencies::python::normalize;

/// One requirement of a manifest, such as `jinja2>=3,<4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Requirement {
    /// The package, as [`normalize`] gives it
    pub(crate) name: String,
    /// As written, without its marker and spaces around it
    pub(crate) text: String,
    /// What it asks of the version: `None` when it is in a form that cannot be read as one
    range: Option<Range>,
}

impl Requirement {
    /// Whether the range holds a version of the major version of any of `majors`; `None` when it cannot be read.
    pub(crate) fn holds_any(&self, majors: &[u64]) -> Option<bool> {
        let range = self.range.as_ref()?;
        Some(majors.iter().any(|major| range.holds_major(*major)))
    }
}

/// The requirements of a manifest, `pyproject.toml`: `project.dependencies`, each list of
/// `project.optional-dependencies` and each group of `dependency-groups`. `Err` is why the text is no TOML.
pub(crate) fn requirements(text: &str) -> Result<Vec<Requirement>, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| e.message().to_string())?;
    let mut lists: Vec<&toml::value::Array> = Vec::new();
    let project = table.get("project").and_then(toml::Value::as_table);
    if let Some(array) = project
        .and_then(|p| p.get("dependencies"))
        .and_then(toml::Value::as_array)
    {
        lists.push(array);
    }
    for key in [
        ("project", "optional-dependencies"),
        ("dependency-groups", ""),
    ] {
        let group = if key.1.is_empty() {
            table.get(key.0)
        } else {
            project.and_then(|p| p.get(key.1))
        };
        lists.extend(
            group
                .and_then(toml::Value::as_table)
                .into_iter()
                .flat_map(|t| t.values())
                .filter_map(toml::Value::as_array),
        );
    }
    Ok(lists
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .filter_map(requirement)
        .collect())
}

/// A requirement as PEP 508 writes it: a name, extras, a version range, and a marker after `;`.
fn requirement(text: &str) -> Option<Requirement> {
    let written = text.split(';').next().unwrap_or_default().trim();
    let end = written
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(written.len());
    let (name, rest) = written.split_at(end);
    if name.is_empty() {
        return None;
    }
    Some(Requirement {
        name: normalize(name),
        text: written.to_string(),
        range: range_of(version_spec(rest)),
    })
}

/// What a PEP 508 requirement asks of the version, of `rest`, what follows the name in it: without the extras, the
/// parentheses and the marker.
pub(crate) fn version_spec(rest: &str) -> &str {
    let spec = rest.split(';').next().unwrap_or("").trim();
    let spec = match spec.strip_prefix('[') {
        Some(after) => after.split_once(']').map_or("", |(_, spec)| spec).trim(),
        None => spec,
    };
    spec.strip_prefix('(')
        .and_then(|inside| inside.strip_suffix(')'))
        .map_or(spec, str::trim)
}

/// A version as its release segments: `3.1.2` is `[3, 1, 2]`. A suffix (`rc1`, `.post1`, `+local`) is dropped.
type Release = Vec<u64>;

/// The release of a version, and whether it ends in `.*`. `None` when it has no number.
fn release(text: &str) -> Option<(Release, bool)> {
    let text = text.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    // An epoch (`1!`) is dropped, a local version (`+x`) too
    let text = text.split_once('!').map_or(text, |(_, rest)| rest);
    let text = text.split('+').next().unwrap_or_default();
    let mut parts = Vec::new();
    let mut wildcard = false;
    for part in text.split('.') {
        if part == "*" {
            wildcard = true;
            break;
        }
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            break;
        }
        parts.push(digits.parse().ok()?);
        if digits.len() != part.len() {
            break;
        }
    }
    (!parts.is_empty()).then_some((parts, wildcard))
}

/// A version compared as numbers, a missing segment being 0.
fn compare(a: &[u64], b: &[u64]) -> Ordering {
    (0..a.len().max(b.len()))
        .map(|i| {
            a.get(i)
                .copied()
                .unwrap_or(0)
                .cmp(&b.get(i).copied().unwrap_or(0))
        })
        .find(|order| order.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// One end of a range of versions.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Bound {
    version: Release,
    inclusive: bool,
}

/// The versions a requirement asks for, as the interval its clauses leave: `!=` leaves a hole in it that no major
/// version falls into, so it is not read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Range {
    lower: Option<Bound>,
    upper: Option<Bound>,
}

impl Range {
    fn at_least(&mut self, version: Release, inclusive: bool) {
        let tighter =
            self.lower
                .as_ref()
                .is_none_or(|lower| match compare(&version, &lower.version) {
                    Ordering::Greater => true,
                    Ordering::Equal => !inclusive && lower.inclusive,
                    Ordering::Less => false,
                });
        if tighter {
            self.lower = Some(Bound { version, inclusive });
        }
    }

    fn at_most(&mut self, version: Release, inclusive: bool) {
        let tighter =
            self.upper
                .as_ref()
                .is_none_or(|upper| match compare(&version, &upper.version) {
                    Ordering::Less => true,
                    Ordering::Equal => !inclusive && upper.inclusive,
                    Ordering::Greater => false,
                });
        if tighter {
            self.upper = Some(Bound { version, inclusive });
        }
    }

    /// Whether the range holds a version that begins with `major`: it meets `[major, major + 1)`.
    fn holds_major(&self, major: u64) -> bool {
        let mut meets = self.clone();
        meets.at_least(vec![major], true);
        meets.at_most(vec![major + 1], false);
        match (&meets.lower, &meets.upper) {
            (Some(lower), Some(upper)) => match compare(&lower.version, &upper.version) {
                Ordering::Less => true,
                Ordering::Equal => lower.inclusive && upper.inclusive,
                Ordering::Greater => false,
            },
            _ => true,
        }
    }
}

/// The range a list of clauses (`>=3,<4`) leaves, or `None` when one cannot be read: an operator Rotproof does not
/// know (`===`), a version with no number, a wildcard where it has no meaning, or a requirement of a URL (`@`).
fn range_of(clauses: &str) -> Option<Range> {
    let mut range = Range::default();
    if clauses.trim().is_empty() {
        return Some(range);
    }
    for clause in clauses.split(',') {
        let clause = clause.trim();
        let at = clause.find(|c: char| !matches!(c, '<' | '>' | '=' | '!' | '~'))?;
        let (operator, version) = clause.split_at(at);
        let (version, wildcard) = release(version)?;
        match (operator, wildcard) {
            (">=", false) => range.at_least(version, true),
            (">", false) => range.at_least(version, false),
            ("<=", false) => range.at_most(version, true),
            ("<", false) => range.at_most(version, false),
            ("==", false) => {
                range.at_least(version.clone(), true);
                range.at_most(version, true);
            }
            ("==", true) => {
                let mut next = version.clone();
                *next.last_mut()? += 1;
                range.at_least(version, true);
                range.at_most(next, false);
            }
            ("!=", _) => {}
            ("~=", false) if version.len() >= 2 => {
                let mut next = version[..version.len() - 1].to_vec();
                *next.last_mut()? += 1;
                range.at_least(version, true);
                range.at_most(next, false);
            }
            _ => return None,
        }
    }
    Some(range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_holds_a_major_version_when_one_of_its_versions_begins_with_it() {
        let holds = |clauses: &str, major: u64| range_of(clauses).unwrap().holds_major(major);
        for (clauses, major, holds_it) in [
            ("", 3, true),
            (">=3", 3, true),
            (">=4", 3, false),
            (">3", 3, true),
            (">3.9", 3, true),
            (">=3,<4", 3, true),
            ("<4", 3, true),
            ("<3", 3, false),
            ("<=3", 3, true),
            ("<3.0.1", 3, true),
            ("<=2.11", 3, false),
            ("==3.1.2", 3, true),
            ("==3.1.*", 3, true),
            ("==3.*", 3, true),
            ("==4.0", 3, false),
            ("==4.*", 3, false),
            ("~=3.1", 3, true),
            ("~=3.1", 4, false),
            ("~=2.1", 3, false),
            ("~=3.1.2", 3, true),
            (">=3.1,!=3.2", 3, true),
            (">=5.2,<6", 5, true),
            (">=5.2,<6", 6, false),
            (">=5.2,<7", 6, true),
            (">= 3.0.0rc1", 3, true),
        ] {
            assert_eq!(holds(clauses, major), holds_it, "{clauses:?} and {major}");
        }
        for clauses in ["===3", ">=x", "==3.*,>=2.*", "~=3", ">=3.*"] {
            assert_eq!(range_of(clauses), None, "{clauses}");
        }
    }

    #[test]
    fn a_requirement_is_read_by_its_name_extras_range_and_marker() {
        let name = |text: &str| requirement(text).map(|r| (r.name, r.text));
        assert_eq!(
            name("Jinja2_Extra[i18n] (>=3) ; python_version > '3.8'"),
            Some(("jinja2-extra".into(), "Jinja2_Extra[i18n] (>=3)".into()))
        );
        assert_eq!(name("  "), None);
        assert_eq!(normalize("Flask.Cors__x"), "flask-cors-x");
    }
}
