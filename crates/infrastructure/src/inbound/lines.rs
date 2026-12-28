//! The lines `rotproof check` prints of the report besides its findings: the lists it keeps apart, and the warnings.
//! The lists are the comments tied to an issue (whose heading and lines a CI step reads: the specification says it),
//! the code that is moving, the imports of it and of `unchecked` by the inner layers, how the references between
//! templates were read and how many files were read as tests; the warnings are grouped under their headings.
//!
//! The rules: "Work put off that an issue tracks" and "The code that is moving" in SPECIFICATION.md.

use protocol::inbound::{LinkedTodo, Moving, MovingFile, Templates, TestFiles, Warning};

use super::counted;

/// What `check` prints for `linked`: the heading with the count, then a line for each. Nothing when there are none. A
/// CI step reads these lines, so their form is kept (the specification says it).
pub(super) fn linked_lines(linked: &[LinkedTodo]) -> Vec<String> {
    if linked.is_empty() {
        return Vec::new();
    }
    let places: Vec<String> = linked
        .iter()
        .map(|todo| format!("{}:{}", todo.path, todo.line))
        .collect();
    let width = places
        .iter()
        .map(|place| place.chars().count())
        .max()
        .unwrap_or_default();
    let mut lines = vec![format!("linked TODO ({})", linked.len())];
    lines.extend(
        places
            .iter()
            .zip(linked)
            .map(|(place, todo)| format!("  {place:<width$}  {}", todo.reference)),
    );
    lines
}

/// What `check` prints of the imports from an inner layer into a path of `unchecked` or `moving`: the heading with the
/// count, then a line for each, indented by two spaces. Nothing when there are none. Nothing fails for them.
pub(super) fn outside_lines(outside: &[String]) -> Vec<String> {
    if outside.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!(
        "inner layers read code outside the layers (not judged) ({}):",
        outside.len()
    )];
    lines.extend(outside.iter().map(|line| format!("  {line}")));
    lines
}

/// What `check` prints of how the references between templates were read: one line that says the languages and
/// versions, then a line for each unit that is not read as every one of them, and why. Nothing fails for them.
pub(super) fn template_lines(templates: &Templates) -> Vec<String> {
    let mut lines = vec![format!(
        "templates: references are read as the template languages {}",
        templates.read_as
    )];
    lines.extend(
        templates
            .not_judged
            .iter()
            .map(|line| format!("templates: {line}")),
    );
    lines
}

/// What `check` prints of the files it read as tests: how many, and by which names. Nothing fails for it.
pub(super) fn test_line(tests: &TestFiles) -> String {
    let count = counted(tests.count, "file read as a test", "files read as tests");
    format!("tests: {count} ({})", tests.patterns.join(", "))
}

/// What `check` prints for the code that is moving: how much there is and that none of it is checked, then the files
/// to move next, each group on a line of its own, and how many more wait for no other file.
pub(super) fn moving_lines(moving: &Moving, declaration: &str) -> Vec<String> {
    let total = moving.total;
    if total == 0 {
        return vec![format!(
            "moving: no code is left in the paths `moving` lists in {declaration}: take them out"
        )];
    }
    let count = counted(total, "file is", "files are");
    let head = format!("moving: {count} not in a layer yet, and none is checked");
    if !moving.ordered {
        return vec![format!(
            "{head}. Rotproof does not read what a Rust file imports, so it names none to move first"
        )];
    }
    let mut lines = vec![format!(
        "{head}. Move these next (they import no other file still moving), each with the layers it could go in:"
    )];
    for group in &moving.next {
        match group.as_slice() {
            [file] => lines.push(format!("  {}", moving_file(file))),
            files => {
                let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
                lines.push(format!(
                    "  {} import each other, so move them together:",
                    paths.join(", ")
                ));
                lines.extend(
                    files
                        .iter()
                        .map(|file| format!("    {}", moving_file(file))),
                );
            }
        }
    }
    if moving.more > 0 {
        lines.push(format!(
            "  and {} more that import no other file still moving",
            moving.more
        ));
    }
    lines
}

/// A file to move with the layers it could go in: every one, or those named, or none.
fn moving_file(file: &MovingFile) -> String {
    let layers = match &file.candidates {
        _ if file.barred.is_some() => {
            let why = file.barred.as_deref().unwrap_or_default();
            format!("no layer passes the direction check: {why}")
        }
        None => "any layer".to_string(),
        Some(places) if places.is_empty() => {
            "no layer passes the direction check and the check of the I/O of the inner layers, for what it imports, \
             what it does and what imports it"
                .to_string()
        }
        Some(places) => places.join(", "),
    };
    format!("{}: {layers}", file.path)
}

/// The details of each kind of warning, under its heading, in the order the headings first come.
pub(super) fn warnings(all: &[Warning]) -> Vec<(&str, Vec<&str>)> {
    let mut kinds: Vec<(&str, Vec<&str>)> = Vec::new();
    for warning in all {
        match kinds
            .iter_mut()
            .find(|(heading, _)| *heading == warning.check)
        {
            Some((_, details)) => details.push(&warning.detail),
            None => kinds.push((&warning.check, vec![&warning.detail])),
        }
    }
    kinds
}
