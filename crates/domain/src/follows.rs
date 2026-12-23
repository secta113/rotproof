//! A knowledge document that follows code: it names what it describes in its frontmatter, each with a hash of it when
//! the document was last reviewed, and `rotproof check` fails when the code changed since.
//!
//! ```yaml
//! follows:
//!   src/api/routes.py: "3e1f0a9c"
//!   src/api/routes.py::create_user: "0b7d21e4"
//!   src/api/routes.py::Router.add: "9a01c3ff"
//!   src/api/: "51c0d2aa"
//!   .config/rotproof.toml::unit: "7c0e4b19"
//!   .rotproof/layers.md::the-units: "4d2a9b07"
//! ```
//!
//! A key is a file, in any stack, a definition in a file of a language Rotproof reads (`::create_user`, or a method
//! after its type's name: `::Router.add`), a table of a `.toml` file (`::unit`, or a table in another: `::a.b`), a
//! section of a `.md` file (`::the-units`, the anchor of its heading), or a directory, for every file under it that
//! Rotproof reads as code. The frontmatter holds no comment (`frontmatter.rs`).
//!
//! - **The review is pinned in the document.** `rotproof follows` writes the new hash of the keys it names into the
//!   frontmatter. That changes the document, so the commit that holds it records the review: no rule of its own, and
//!   nothing in the log.
//! - **A file is the unit in every stack;** the languages Rotproof reads go further: a definition is hashed on its own
//!   source, from its first decorator or attribute to its end, so a change elsewhere in its file does not fail it. A
//!   directory is hashed on the files of those languages under it, whatever the stack of the project.
//! - **A reader gives the outline of a file, and `definitions.rs` reads the key from it.** The readers turn what a
//!   parser gives into [`Definition`](crate::definitions::Definition)s, and [`crate::definitions`] is the one place a
//!   key is matched and its pieces joined, so the hash of a name does not depend on the language it was read in. A
//!   name that is more than one piece in its file (an overload and its implementation, a getter and its setter, the
//!   `impl` blocks of a type) is hashed on all of them, in the order they appear.
//! - **A table of a TOML file is a definition too, and its fields are not the table.** A table is a heading, `[unit]`
//!   or `[[unit]]` (one written as a value, `unit = [{ ... }]`, has none and is not named), and a piece of it is the
//!   table as it is read, not as it is written: its heading, then each of its fields on a line, `key = value`, in the
//!   order of the keys and one form of every value (`canonical`), so a comment, a blank line, the quotes of a string,
//!   how an array is wrapped and the order of the keys leave the hash as it was. A name selects every table whose
//!   heading begins with it (`a` the `[a]` table and the `[a.b]` below it, as a class holds its methods), so an array
//!   of tables is one piece for each `[[unit]]`, hashed on all of them in the order they appear, as an overload is. The
//!   keys above the first heading are in no table: a document that follows `.config/rotproof.toml::unit` fails when a
//!   unit changes, not when `areas` or `files` does. A directory's hash still reads no `.toml` file: [`language_of`]
//!   decides that, and it names none.
//! - **The units of the declaration are hashed on what it says of them, and not on their tables.**
//!   `.config/rotproof.toml::unit`, and `::part.unit` in a project of parts, are hashed on the units the declaration
//!   declares, in the order of their names, with the strings of `absent`, `entry` and each list of `allowed` as sets
//!   ([`units_followed`]). The units, or the parts, moved to other places in the file, or a list written in another
//!   order, are the same declaration, which a hash of the tables as they are written took for a change. Every other
//!   table, of the declaration (`::unit.allowed`, `::part`) or of another file, is hashed on its tables.
//! - **A section of a Markdown file is named by the anchor of its heading,** as a link to it names it
//!   ([`crate::markdown::section`]): from its heading to the next one of its level or above, the sections below it
//!   included, hashed as it is written. A document that restates what Rotproof's guide says follows its section of
//!   `.rotproof/layers.md`, which an upgrade rewrites, so the document fails when that section changes, and not when
//!   another one does.
//! - **What a document follows must exist.** A file, directory, definition, table or section that is gone fails, as a
//!   dangling link does, and so does a directory that holds no code: its hash is that of nothing, which no change there
//!   moves ([`no_code`]), so it would pass forever.
//!
//! The hash is [`content_hash`]: the first 8 hex digits of SHA-256 of the text, with every line ending as `\n`.

use sha2::{Digest, Sha256};

use toml_edit::{Document, Item, Table, Value};

use crate::bundle::{DOCS, KNOWLEDGE};
use crate::declaration::{DECLARATION, parse_declaration, units_followed};
use crate::definitions::{Definition, Kind, Shape, selected};
use crate::frontmatter::yaml_quoted;
use crate::layers::Language;
use crate::markdown::slug;
use crate::text::{line_of, quoted};

/// The hash a key of `follows` is pinned at: the first 8 hex digits of SHA-256 of the text, as `read_text` reads it
/// (every line ending as `\n` and no byte order mark, so a checkout with CRLF has the same hash).
pub fn content_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What a key of `follows` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Followed {
    /// A file, from the root
    File(String),
    /// Every file Rotproof reads as code under a directory ([`language_of`]), from the root, written with a `/` at its
    /// end
    Directory(String),
    /// A definition in a file of a language Rotproof reads: the file, the language it is read as, and the dotted name
    /// (`f`, `Class`, `Class.method`)
    Definition {
        file: String,
        language: Language,
        name: String,
    },
    /// A table of a `.toml` file: the file and the dotted name of the table (`unit`, `workspace.dependencies`)
    Table { file: String, name: String },
    /// A section of a `.md` file: the file and the anchor of its heading, as a link to it writes it (`the-units`)
    Section { file: String, anchor: String },
}

/// The language a file is read as, by its extension in any case (Windows runs `Api.PY` and compiles `LIB.RS`), or
/// `None` for a file Rotproof reads no definitions in.
pub fn language_of(path: &str) -> Option<Language> {
    if path.to_ascii_lowercase().ends_with(".py") {
        Some(Language::Python)
    } else if crate::code::is_source(path) {
        Some(Language::TypeScript)
    } else if crate::rust::is_source(path) {
        Some(Language::Rust)
    } else {
        None
    }
}

/// Whether `part` can be one name of a key after `::` in a file of `language`: letters, digits and `_`, not starting
/// with a digit, and `$` as a letter in TypeScript and JavaScript. The readers name a definition only by such a part,
/// so a key can always be written for what they find.
pub fn is_name(language: Language, part: &str) -> bool {
    let dollar = language == Language::TypeScript;
    let letter = |c: char| c.is_alphabetic() || c == '_' || (dollar && c == '$');
    part.chars().next().is_some_and(letter)
        && part.chars().all(|c| letter(c) || c.is_alphanumeric())
}

/// Whether `path` is a TOML file, by its extension in any case.
fn is_toml(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".toml")
}

/// Whether `path` is a Markdown file, by its extension in any case.
fn is_markdown(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".md")
}

/// Whether `name` can be the anchor of a heading after `::` in a `.md` file: what a link to the heading writes after
/// `#`, which GitHub makes from the heading's text ([`slug`]), so it is one already, and `-1`, `-2`, ... for a heading
/// repeated in its file are anchors too.
fn is_anchor(name: &str) -> bool {
    !name.is_empty() && slug(name) == name
}

/// Whether `part` can be one name of a table after `::` in a `.toml` file: a bare key of a heading, which is letters,
/// digits, `-` and `_`. A quoted key (`[a."b.c"]`) is named by no key, so a name never splits on a dot inside one.
fn is_table_name(part: &str) -> bool {
    !part.is_empty()
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// What the key `key` of `follows` names, or why it names nothing Rotproof can follow.
pub fn followed(key: &str) -> Result<Followed, String> {
    let (path, name) = match key.split_once("::") {
        Some((path, name)) => (path, Some(name)),
        None => (key, None),
    };
    let bare = path.strip_suffix('/').unwrap_or(path);
    if bare.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || bare
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(format!(
            "{key:?} is not a path from the root, written with / (src/api/routes.py)"
        ));
    }
    match name {
        None if path.ends_with('/') => Ok(Followed::Directory(bare.to_string())),
        None => Ok(Followed::File(path.to_string())),
        Some(name) if is_toml(path) => {
            if !name.split('.').all(is_table_name) {
                return Err(format!(
                    "{key:?} names no table after ::, which is a name, or names joined by dots (workspace.dependencies), \
                     each written as in a heading without quotes: letters, digits, - and _"
                ));
            }
            Ok(Followed::Table {
                file: path.to_string(),
                name: name.to_string(),
            })
        }
        Some(name) if is_markdown(path) => {
            if !is_anchor(name) {
                return Err(format!(
                    "{key:?} names no heading after ::, which is named as a link to it is, after its # \
                     (README.md::install-it for ## Install it): lower case, a - for each space, and no punctuation"
                ));
            }
            Ok(Followed::Section {
                file: path.to_string(),
                anchor: name.to_string(),
            })
        }
        Some(name) => {
            let Some(language) = language_of(path) else {
                return Err(format!(
                    "{key:?} names a definition outside the files whose definitions are read: .py, .rs, and \
                     TypeScript and JavaScript source, a table in a .toml file, and a heading in a .md file"
                ));
            };
            if !name.split('.').all(|part| is_name(language, part)) {
                return Err(format!(
                    "{key:?} names no definition after ::, which is a name, or names joined by dots (Class.method)"
                ));
            }
            Ok(Followed::Definition {
                file: path.to_string(),
                language,
                name: name.to_string(),
            })
        }
    }
}

/// One heading of a TOML text: the names of the table it opens, the byte it starts at, and the table as it is hashed.
struct Heading {
    path: Vec<String>,
    start: usize,
    text: String,
}

/// Where each heading of the TOML text `source` is, in the order it appears: the names of the table it opens (`unit`
/// for `[[unit]]`, `a` and `b` for `[a.b]`), the byte its heading starts at, and the table written in a form that
/// does not depend on how it was written ([`canonical`]). A table made by a dotted key (`a.b = 1`), or only implied by
/// a heading below it, is implicit and has no heading of its own (its span is not one).
fn headings(source: &str) -> Result<Vec<Heading>, String> {
    fn collect(table: &Table, path: &mut Vec<String>, found: &mut Vec<Heading>) {
        for (key, item) in table {
            path.push(key.to_string());
            let (opened, array): (Vec<&Table>, bool) = match item {
                Item::Table(inner) => (vec![inner], false),
                Item::ArrayOfTables(array) => (array.iter().collect(), true),
                _ => (Vec::new(), false),
            };
            for inner in opened {
                if let (Some(span), false) = (inner.span(), inner.is_implicit()) {
                    found.push(Heading {
                        path: path.clone(),
                        start: span.start,
                        text: canonical(path, array, inner),
                    });
                }
                collect(inner, path, found);
            }
            path.pop();
        }
    }
    let document = Document::parse(source).map_err(|e| {
        let line = e.span().map_or(1, |span| line_of(source, span.start));
        format!("line {line}: {}", e.message())
    })?;
    let mut found = Vec::new();
    collect(document.as_table(), &mut Vec::new(), &mut found);
    found.sort_by_key(|heading| heading.start);
    Ok(found)
}

/// A table as it is hashed: its heading (`[unit]`, or `[[unit]]` for an element of an array of tables), then each of
/// its own fields on a line, `key = value`, in the byte order of the keys, with what a dotted key makes written out
/// in full (`a.b = 1`). The values are written in one form: strings in double quotes with `\`, `"` and control
/// characters escaped, arrays and inline tables on a line, an inline table's keys in order. Comments, blank lines,
/// indentation, the quotes a key or string was written in and the order of the keys are not in it, so a change that
/// leaves every key with the value it had (a comment, a reflow, `'x'` for `"x"`, `[ "a" ]` for `["a"]`) leaves the
/// hash. A value written as another one is another value, even where a reader of the file takes both for the same
/// (`a = "x"` and `a = ["x"]`). The tables below it are their own headings.
fn canonical(path: &[String], array: bool, table: &Table) -> String {
    let name: Vec<String> = path.iter().map(|key| canonical_key(key)).collect();
    let name = name.join(".");
    let mut text = if array {
        format!("[[{name}]]")
    } else {
        format!("[{name}]")
    };
    let mut fields = Vec::new();
    own_fields(table, &mut Vec::new(), &mut fields);
    fields.sort();
    for field in fields {
        text.push('\n');
        text.push_str(&field);
    }
    text
}

/// The fields of `table` that are values, or made by a dotted key, each as `key = value` with the dotted keys of
/// `above` before its own.
fn own_fields(table: &Table, above: &mut Vec<String>, found: &mut Vec<String>) {
    for (key, item) in table {
        above.push(canonical_key(key));
        match item {
            Item::Value(value) => {
                found.push(format!("{} = {}", above.join("."), canonical_value(value)))
            }
            // A table below is a heading; one made by a dotted key is a field of this one
            Item::Table(inner) if inner.is_dotted() => own_fields(inner, above, found),
            _ => {}
        }
        above.pop();
    }
}

/// A key as it is written when it is bare (letters, digits, `-` and `_`), else in double quotes.
fn canonical_key(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        key.to_string()
    } else {
        quoted(key)
    }
}

/// A value in one form, whatever its quotes, spacing and comments were.
fn canonical_value(value: &Value) -> String {
    match value {
        Value::String(text) => quoted(text.value()),
        Value::Integer(number) => number.value().to_string(),
        Value::Float(number) => format!("{:?}", number.value()),
        Value::Boolean(flag) => flag.value().to_string(),
        Value::Datetime(date) => date.value().to_string(),
        Value::Array(array) => {
            let items: Vec<String> = array.iter().map(canonical_value).collect();
            format!("[{}]", items.join(", "))
        }
        Value::InlineTable(table) => {
            let mut fields: Vec<String> = table
                .iter()
                .map(|(key, value)| format!("{} = {}", canonical_key(key), canonical_value(value)))
                .collect();
            fields.sort();
            format!("{{{}}}", fields.join(", "))
        }
    }
}

/// The text the key `file::name` of a table is hashed on, where `source` is the text of `file`: `None` when it has no
/// table of that name, and `Err` with the whole message when it cannot be read. The units of the declaration
/// (`.config/rotproof.toml::unit`, and `::part.unit` in a project of parts) are hashed on what the declaration says of
/// them ([`units_followed`]), so a document that follows them is not failed by moving them to other places in the file;
/// every other table on its tables as they are read ([`toml_table_text`]).
pub fn table_text(file: &str, source: &str, name: &str) -> Result<Option<String>, String> {
    let in_parts = match name {
        "unit" => false,
        "part.unit" => true,
        _ => return toml_table_text(file, source, name),
    };
    if file != DECLARATION {
        return toml_table_text(file, source, name);
    }
    let declaration = parse_declaration(source).map_err(|why| {
        format!(
            "{file} cannot be read as the declaration, so the units it declares cannot be: {why}"
        )
    })?;
    Ok(units_followed(&declaration, in_parts))
}

/// The text of the table `name` (`unit`, `workspace.dependencies`) of the TOML text `source` of `file`, as every table
/// but the units of the declaration is hashed: `None` when it has no table of that name, and `Err` (with the line and
/// why) when `source` is not TOML. Each heading is a [`Definition`] of its own names, and of each name above it, over
/// the text of the table written as [`canonical`] gives it, so [`selected`] reads a table as it reads any definition.
/// Rotproof hashed the units of the declaration so too before 2.0.0-rc.5, which is how `rotproof init` knows a pin
/// of them as it was then.
pub fn toml_table_text(file: &str, source: &str, name: &str) -> Result<Option<String>, String> {
    let headings = headings(source).map_err(|why| {
        format!("{file} cannot be parsed as TOML, so its tables cannot be read: {why}")
    })?;
    let mut written = String::new();
    let mut outline = Vec::new();
    for heading in &headings {
        let (start, end) = (written.len(), written.len() + heading.text.len());
        written.push_str(&heading.text);
        written.push('\n');
        for depth in 1..=heading.path.len() {
            outline.push(Definition {
                names: heading.path[..depth].to_vec(),
                start,
                end,
                kind: Kind::Other,
                shape: Shape::Plain,
            });
        }
    }
    Ok(selected(&written, &outline, name))
}

/// The hash of a directory: of its code files, each as its path from the root and its text, in the order of their
/// paths. A file added, removed, renamed or changed changes it.
pub fn directory_hash(files: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = files.iter().collect();
    sorted.sort();
    let joined: String = sorted
        .iter()
        .map(|(path, text)| format!("{path}\0{text}\0"))
        .collect();
    content_hash(&joined)
}

/// Why the directory `dir`, which holds no file Rotproof reads as code, cannot be followed: its hash would be that of
/// nothing, the same whatever it holds, so the document would pass whatever changed there.
pub fn no_code(dir: &str) -> String {
    format!(
        "{dir}/ holds no file Rotproof reads as code (.py, .rs, TypeScript or JavaScript) outside what git ignores \
         and names that start with a dot, so no change to it would ever be seen: follow each of its files instead \
         ({dir}/<file>), which is followed in any language"
    )
}

/// The finding for a document `doc` that follows `key`, pinned at `pinned`, which is now `now` (`None` when it is
/// gone). `None` when it is unchanged.
pub fn drifted(doc: &str, key: &str, pinned: &str, now: Option<&str>) -> Option<String> {
    match now {
        None => Some(format!(
            "knowledge/{doc} follows {key}, which is not there: follow what replaced it, or drop it from follows"
        )),
        Some(now) if now == pinned => None,
        Some(_) => Some(format!(
            "knowledge/{doc} follows {key}, which changed since the document was last reviewed: review the \
             document against it, then run `rotproof follows knowledge/{doc} {key}`"
        )),
    }
}

/// The file name in `docs/knowledge/` of the document `arg` names: as `rotproof check` and the log name it
/// (`knowledge/api.md`), or from the root (`docs/knowledge/api.md`, also with `\`, as a Windows shell completes it).
/// `Err` when it names no document of `docs/knowledge/`, such as a key passed first.
pub fn document_name(arg: &str) -> Result<String, String> {
    let path = arg.replace('\\', "/");
    path.strip_prefix(&format!("{DOCS}/"))
        .unwrap_or(&path)
        .strip_prefix(&format!("{KNOWLEDGE}/"))
        .filter(|name| name.ends_with(".md") && name.len() > 3 && !name.contains('/'))
        .map(str::to_string)
        .ok_or_else(|| {
            format!(
                "{arg:?} is not a document of docs/knowledge/: rotproof follows takes the document first, then the \
                 keys (rotproof follows knowledge/api.md src/api.py)"
            )
        })
}

/// The line after the frontmatter of `lines`, which ends at the second `---`, as the frontmatter is read in the check
/// (`frontmatter.rs`): a `---` on a line of its own, with no trailing character.
fn frontmatter_end(lines: &[String]) -> Result<usize, String> {
    lines
        .iter()
        .skip(1)
        .position(|line| line == "---")
        .map(|i| i + 1)
        .filter(|_| lines.first().map(String::as_str) == Some("---"))
        .ok_or_else(|| "no frontmatter".to_string())
}

/// The key `key` as a YAML key: as it is, unless YAML would read it otherwise, then in double quotes.
pub(crate) fn yaml_key(key: &str) -> String {
    let plain = key
        .chars()
        .next()
        .is_some_and(|c| !c.is_whitespace() && !"-?:,[]{}#&*!|>'\"%@`".contains(c))
        && !key.contains(": ")
        && !key.contains(" #")
        && !key.ends_with([':', ' ']);
    if plain {
        key.to_string()
    } else {
        yaml_quoted(key)
    }
}

/// The knowledge document `text` with each of `added` (a key of `follows`, its hash) added at the end of `follows`,
/// the field made at the end of the frontmatter when there is none, and everything else as it was. A hash is quoted,
/// as YAML reads `12345678` as a number and `1e100000` as a float. `Err` when `follows` is not one key per line, for a
/// person to edit. `text` is taken as the check reads it: every line ending `\n` and no byte order mark
/// (`tree::with_lf`), which `tree::Written` puts back when the document is written.
pub fn added(text: &str, added: &[(&str, &str)]) -> Result<String, String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let end = frontmatter_end(&lines)?;
    let field = (1..end).find(|&i| lines[i].starts_with("follows:"));
    let (at, indent) = match field {
        Some(i) => {
            if !lines[i]["follows:".len()..].trim().is_empty() {
                return Err("follows is not one key per line: edit follows by hand".into());
            }
            let block = (i + 1..end)
                .take_while(|&j| lines[j].starts_with([' ', '\t']))
                .count();
            let indent = match block {
                0 => "  ".to_string(),
                _ => {
                    let first = &lines[i + 1];
                    first[..first.len() - first.trim_start().len()].to_string()
                }
            };
            (i + 1 + block, indent)
        }
        None => {
            lines.insert(end, "follows:".to_string());
            (end + 1, "  ".to_string())
        }
    };
    for (n, (key, hash)) in added.iter().enumerate() {
        lines.insert(at + n, format!("{indent}{}: \"{hash}\"", yaml_key(key)));
    }
    Ok(lines.join("\n"))
}

/// The knowledge document `text` with each pin in `pins` (a key of `follows`, its hash as written, the hash to write)
/// set to its new hash, and everything else as it was: only the hash on the key's line in the frontmatter changes,
/// quoted as it was. `Err` when a key is not on one line of the frontmatter with its hash, for a person to edit. `text`
/// is taken as the check reads it: every line ending `\n` and no byte order mark (`tree::with_lf`).
pub fn repinned(text: &str, pins: &[(&str, &str, &str)]) -> Result<String, String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let end = frontmatter_end(&lines)?;
    for (key, old, new) in pins {
        let mut found = 0;
        for line in &mut lines[1..end] {
            let trimmed = line.trim_start();
            let Some(rest) = [
                format!("{key}:"),
                format!("\"{key}\":"),
                format!("'{key}':"),
            ]
            .iter()
            .find_map(|head| trimmed.strip_prefix(head.as_str())) else {
                continue;
            };
            // A comment after the value is YAML's, not the value's
            let value = rest
                .split(" #")
                .next()
                .unwrap_or_default()
                .trim()
                .trim_matches(['"', '\'']);
            if value == *old {
                *line = line.replacen(old, new, 1);
                found += 1;
            }
        }
        if found != 1 {
            return Err(format!(
                "{key} is not on one line of the frontmatter with its hash {old}: edit follows by hand"
            ));
        }
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_the_first_8_hex_digits_of_sha_256() {
        // printf 'abc' | sha256sum
        assert_eq!(content_hash("abc"), "ba7816bf");
        assert_eq!(content_hash("line\n"), "c73b73af");
    }

    #[test]
    fn a_pin_changes_only_its_hash() {
        let text = "---\ntype: Knowledge\nfollows:\n  src/a.py: \"00000000\"\n  'src/b.py::f': 11111111  # ours\n\
                    ---\n\n# Body\n\nsrc/a.py: 00000000\n";
        let pinned = repinned(
            text,
            &[
                ("src/a.py", "00000000", "aaaaaaaa"),
                ("src/b.py::f", "11111111", "bbbbbbbb"),
            ],
        )
        .unwrap();
        assert_eq!(
            pinned,
            text.replacen("\"00000000\"", "\"aaaaaaaa\"", 1)
                .replace("11111111", "bbbbbbbb")
        );
        // The body is not the frontmatter
        assert!(pinned.ends_with("src/a.py: 00000000\n"));
        assert!(repinned(text, &[("src/c.py", "00000000", "cccccccc")]).is_err());
        assert!(repinned(text, &[("src/a.py", "99999999", "cccccccc")]).is_err());
        assert!(repinned("no frontmatter", &[]).is_err());
    }

    #[test]
    fn a_key_is_added_at_the_end_of_follows_with_its_hash_quoted() {
        let text = "---\ntype: Knowledge\nfollows:\n    src/a.py: \"00000000\"\nstatus: stable\n---\n\n# Body\n";
        assert_eq!(
            added(text, &[("src/b.py::f", "12345678"), ("src/c/", "1e100000")]).unwrap(),
            "---\ntype: Knowledge\nfollows:\n    src/a.py: \"00000000\"\n    src/b.py::f: \"12345678\"\n    \
             src/c/: \"1e100000\"\nstatus: stable\n---\n\n# Body\n"
        );
        // Without follows, the field is made at the end of the frontmatter
        let bare = "---\ntype: Knowledge\nstatus: stable\n---\n\n# Body\n";
        assert_eq!(
            added(bare, &[("src/a.py", "aaaaaaaa")]).unwrap(),
            "---\ntype: Knowledge\nstatus: stable\nfollows:\n  src/a.py: \"aaaaaaaa\"\n---\n\n# Body\n"
        );
        // A key YAML would read otherwise is quoted
        assert!(
            added(bare, &[("my api.py", "aaaaaaaa"), ("@x.py", "bbbbbbbb")])
                .unwrap()
                .contains("  my api.py: \"aaaaaaaa\"\n  \"@x.py\": \"bbbbbbbb\"\n")
        );
        assert!(added("---\nfollows: {}\n---\n", &[("a.py", "aaaaaaaa")]).is_err());
        assert!(added("no frontmatter", &[]).is_err());
    }

    #[test]
    fn a_document_is_named_as_the_check_names_it_or_from_the_root() {
        for arg in [
            "knowledge/api.md",
            "docs/knowledge/api.md",
            "docs\\knowledge\\api.md",
        ] {
            assert_eq!(document_name(arg), Ok("api.md".to_string()), "{arg}");
        }
        for bad in [
            "src/api.py",
            "api.md",
            "knowledge/.md",
            "knowledge/a/b.md",
            "docs/work/a.md",
            "knowledge/api.txt",
        ] {
            assert!(document_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_key_names_a_file_a_directory_or_a_definition() {
        assert_eq!(
            followed("src/api.py"),
            Ok(Followed::File("src/api.py".into()))
        );
        assert_eq!(
            followed("src/main.rs"),
            Ok(Followed::File("src/main.rs".into()))
        );
        assert_eq!(
            followed("src/api/"),
            Ok(Followed::Directory("src/api".into()))
        );
        // The language is the file's, by its extension in any case, and the names are the same form in each
        for (key, language) in [
            ("src/api.py::Router.add", Language::Python),
            ("src/Api.PY::Router.add", Language::Python),
            ("src/api.ts::Router.add", Language::TypeScript),
            ("src/api.TSX::Router.add", Language::TypeScript),
            ("src/api.mjs::Router.add", Language::TypeScript),
            ("src/api.rs::Router.add", Language::Rust),
            ("src/API.RS::Router.add", Language::Rust),
        ] {
            let (file, _) = key.split_once("::").unwrap();
            assert_eq!(
                followed(key),
                Ok(Followed::Definition {
                    file: file.into(),
                    language,
                    name: "Router.add".into()
                }),
                "{key}"
            );
        }
        // `$` is a letter of TypeScript and JavaScript names only
        assert!(followed("src/api.ts::$el.$on").is_ok());
        assert!(followed("src/api.py::$el").is_err());
        assert!(followed("src/api.rs::$el").is_err());
        // A raw identifier is named without its `r#`, which is no part of a name
        assert!(followed("src/api.rs::match").is_ok());
        assert!(followed("src/api.rs::Table.fn").is_ok());
        assert!(followed("src/api.rs::r#match").is_err());
        for bad in [
            "",
            "/src/api.py",
            "src\\api.py",
            "src/../api.py",
            "./api.py",
            "src//api.py",
            "/",
            "src/api::f",
            "src/::f",
            "src/api.py/::f",
            "src/api.py::",
            "src/api.py::f()",
            "src/api.py::1f",
            "src/api.py::a..b",
            "src/api.rs::a::b",
            "src/api.ts::#private",
        ] {
            assert!(followed(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_key_names_a_table_of_a_toml_file() {
        for (key, file, name) in [
            (
                ".config/rotproof.toml::unit",
                ".config/rotproof.toml",
                "unit",
            ),
            (
                "Cargo.TOML::workspace.dependencies",
                "Cargo.TOML",
                "workspace.dependencies",
            ),
            ("x/a.toml::my-table_2.k", "x/a.toml", "my-table_2.k"),
        ] {
            assert_eq!(
                followed(key),
                Ok(Followed::Table {
                    file: file.into(),
                    name: name.into()
                }),
                "{key}"
            );
        }
        // The file alone is a file, as before
        assert_eq!(followed("a.toml"), Ok(Followed::File("a.toml".into())));
        for bad in [
            "a.toml::",
            "a.toml::a..b",
            "a.toml::.a",
            "a.toml::a.",
            "a.toml::\"a.b\"",
            "a.toml::a b",
            "a.toml::a()",
            "a.toml/::a",
        ] {
            assert!(followed(bad).is_err(), "{bad:?}");
        }
        // A table is named in a .toml file alone
        let why = followed("a.json::unit").unwrap_err();
        assert!(why.contains("a table in a .toml file"), "{why}");
    }

    #[test]
    fn a_key_names_a_section_of_a_markdown_file_by_the_anchor_of_its_heading() {
        for (key, file, anchor) in [
            (
                ".rotproof/layers.md::the-units",
                ".rotproof/layers.md",
                "the-units",
            ),
            ("README.MD::install", "README.MD", "install"),
            // A heading repeated in its file, as a link names it
            ("a.md::the-units-1", "a.md", "the-units-1"),
            ("a.md::f", "a.md", "f"),
            ("a.md::日本語の見出し", "a.md", "日本語の見出し"),
            ("a.md::a_b--c", "a.md", "a_b--c"),
        ] {
            assert_eq!(
                followed(key),
                Ok(Followed::Section {
                    file: file.into(),
                    anchor: anchor.into()
                }),
                "{key}"
            );
        }
        // The file alone is a file, as before
        assert_eq!(followed("a.md"), Ok(Followed::File("a.md".into())));
        // No anchor a link could write: upper case, a space, punctuation, nothing
        for bad in [
            "a.md::",
            "a.md::The-units",
            "a.md::the units",
            "a.md::the.units",
            "a.md::#the-units",
            "a.md::a::b",
            "a.md/::a",
        ] {
            assert!(followed(bad).is_err(), "{bad:?}");
        }
        let why = followed("a.md::The-units").unwrap_err();
        assert!(why.contains("names no heading after ::"), "{why}");
        // A heading is named in a .md file alone
        let why = followed("a.txt::install").unwrap_err();
        assert!(why.contains("a heading in a .md file"), "{why}");
    }

    const CONFIG: &str = "stack = \"python\"\nareas = [\"a\", \"b\"]\nfiles = \"2.0.0\"\n\n# The first\n\
                          [[unit]]\nname = \"x\"\nareas = [\n  [\"not a heading\"],\n]\n\n[[unit]]\nname = \"y\"\n\n\
                          [other]\nk = 1\n\n[unit.sub]\nz = 1\n";

    #[test]
    fn a_table_is_hashed_on_its_headings_and_the_fields_above_them_are_no_table() {
        let text = |source: &str, name: &str| toml_table_text("a.toml", source, name).unwrap();
        // Every piece of an array of tables, and the table below one, in the order they appear
        assert_eq!(
            text(CONFIG, "unit").as_deref(),
            Some(
                "[[unit]]\nareas = [[\"not a heading\"]]\nname = \"x\"\n[[unit]]\nname = \"y\"\n[unit.sub]\nz = 1"
            )
        );
        assert_eq!(text(CONFIG, "other").as_deref(), Some("[other]\nk = 1"));
        assert_eq!(
            text(CONFIG, "unit.sub").as_deref(),
            Some("[unit.sub]\nz = 1")
        );
        // A field, a table that is not there, and a name only half of which is
        for name in [
            "areas",
            "files",
            "name",
            "units",
            "unit.x",
            "unit.sub.z",
            "other.k",
        ] {
            assert_eq!(text(CONFIG, name), None, "{name}");
        }

        // What is above the first heading, and what is in another table, is not the table
        let areas = CONFIG
            .replace("[\"a\", \"b\"]", "[\"a\"]")
            .replace("2.0.0", "2.0.1");
        assert_eq!(text(&areas, "unit"), text(CONFIG, "unit"));
        assert_eq!(text(&areas, "other"), text(CONFIG, "other"));
        // A field, a value or a unit added in the table is
        for changed in [
            CONFIG.replace("name = \"y\"", "name = \"z\""),
            CONFIG.replace("name = \"y\"\n", "name = \"y\"\nareas = []\n"),
            CONFIG.replace("z = 1", "z = 2"),
            CONFIG.replace("[\"not a heading\"]", "[\"not a heading\", \"or\"]"),
            format!("{CONFIG}\n[[unit]]\nname = \"w\"\n"),
        ] {
            assert_ne!(text(&changed, "unit"), text(CONFIG, "unit"), "{changed}");
            assert_eq!(text(&changed, "other"), text(CONFIG, "other"), "{changed}");
        }
        // The blank lines between tables are no part of one
        assert_eq!(
            text(&CONFIG.replace("\n\n", "\n\n\n\n"), "unit"),
            text(CONFIG, "unit")
        );
    }

    #[test]
    fn a_table_is_hashed_on_what_it_says_and_not_on_how_it_is_written() {
        let text = |source: &str| toml_table_text("a.toml", source, "unit").unwrap();
        let said = "[[unit]]\nname = \"x\"\nentry = [\"a\", \"b\"]\nshared = true\n";
        // Comments, blank lines, indentation, the spacing and the quotes of a string, the way an array is wrapped, the
        // order of the keys and a key written in quotes
        for same in [
            "[[unit]] # the first\n# about it\nname = \"x\" # a name\nentry = [\"a\", \"b\"]\nshared = true\n",
            "[[unit]]\n\n  name   =   'x'\n\n  entry = [\n    \"a\",   # one\n    'b',\n  ]\n  shared = true\n\n\n",
            "[[unit]]\nshared = true\n\"entry\" = [ \"a\" , \"b\" ]\n'name' = \"x\"\n",
            "[[unit]]\nname = \"\\u0078\"\nentry = [\"a\", \"b\"]\nshared = true",
            "[[unit]]\nname = \"x\"\nentry = [\"a\", \"b\"]\nshared = true\n\n[other]\nk = 1\n",
        ] {
            assert_eq!(text(same), text(said), "{same:?}");
        }
        // A value written another way is another value, and so is a table written as another kind
        for other in [
            "[[unit]]\nname = \"x\"\nentry = \"a\"\nshared = true\n",
            "[[unit]]\nname = \"x\"\nentry = [\"b\", \"a\"]\nshared = true\n",
            "[[unit]]\nname = \"x\"\nentry = [\"a\", \"b\"]\nshared = false\n",
            "[[unit]]\nname = \"X\"\nentry = [\"a\", \"b\"]\nshared = true\n",
            "[unit]\nname = \"x\"\nentry = [\"a\", \"b\"]\nshared = true\n",
            "[[unit]]\nname = \"x\"\nentry = [\"a\", \"b\"]\nshared = true\nroot = \"\"\n",
        ] {
            assert_ne!(text(other), text(said), "{other:?}");
        }
        // What it is written as: keys in order, dotted keys in full, inline tables on a line, strings escaped
        assert_eq!(
            text("[[unit]]\nz = { b = 1, a = 2.5 }\na.c = \"q\\\"\\\\\"\nb = 2026-11-15\nn = -3\nu = \"\\t\\u0001é\"\n")
                .as_deref(),
            Some(
                "[[unit]]\na.c = \"q\\\"\\\\\"\nb = 2026-11-15\nn = -3\nu = \"\\t\\u0001é\"\nz = {a = 2.5, b = 1}"
            )
        );
    }

    #[test]
    fn a_table_inside_another_is_named_by_its_dots_and_an_implied_one_is_there() {
        let source = "[a.b]\nx = 1\n[a.b.c]\ny = 1\n\n[a.d]\nz = 1\n";
        let text = |name: &str| toml_table_text("a.toml", source, name).unwrap();
        // `a` has no heading of its own, and holds both of its tables
        assert_eq!(
            text("a").as_deref(),
            Some("[a.b]\nx = 1\n[a.b.c]\ny = 1\n[a.d]\nz = 1")
        );
        assert_eq!(text("a.b").as_deref(), Some("[a.b]\nx = 1\n[a.b.c]\ny = 1"));
        assert_eq!(text("a.b.c").as_deref(), Some("[a.b.c]\ny = 1"));
        assert_eq!(text("a.d").as_deref(), Some("[a.d]\nz = 1"));
        assert_eq!(text("b"), None);
        // `[a]` after `[a.b]` is the same table `a`, and each of its headings a piece
        assert_eq!(
            toml_table_text("a.toml", "[a.b]\nx = 1\n[a]\ny = 1\n", "a")
                .unwrap()
                .as_deref(),
            Some("[a.b]\nx = 1\n[a]\ny = 1")
        );
        // A quoted key is one name, which no key can write: it is not cut at its dot
        assert_eq!(
            toml_table_text("a.toml", "[a.\"b.c\"]\nx = 1\n", "a.b").unwrap(),
            None
        );
        assert_eq!(
            toml_table_text("a.toml", "[a.\"b.c\"]\nx = 1\n", "a")
                .unwrap()
                .as_deref(),
            Some("[a.\"b.c\"]\nx = 1")
        );
    }

    #[test]
    fn a_table_with_no_heading_is_not_named_and_a_file_that_is_no_toml_is_an_error() {
        // A value that holds tables, and a table made by a dotted key, have no heading to start a piece at
        for source in [
            "unit = [{ name = \"x\" }]\n",
            "unit = { name = \"x\" }\n",
            "[a]\nunit.name = \"x\"\n",
            "",
            "# nothing\n",
        ] {
            assert_eq!(
                toml_table_text("a.toml", source, "unit").unwrap(),
                None,
                "{source:?}"
            );
            assert_eq!(
                toml_table_text("a.toml", source, "a.unit").unwrap(),
                None,
                "{source:?}"
            );
        }
        let why = toml_table_text("a.toml", "a = 1\n[[unit]\nname = 1\n", "unit").unwrap_err();
        assert!(
            why.starts_with(
                "a.toml cannot be parsed as TOML, so its tables cannot be read: line 2: "
            ),
            "{why}"
        );
    }

    /// A declaration of two units, each field written once, which the tests below write in other ways.
    const UNITS: &str = "stack = \"python\"\nareas = [\"a\"]\nui_design = \"none\"\n\n\
                         [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\nabsent = [\"infrastructure\", \"domain\"]\n\n\
                         [[unit]]\nname = \"app\"\npath = \"app\"\nentry = [\"app/main.py\", \"app/cli.py\"]\n\n\
                         [unit.allowed]\ndomain = [\"pydantic\", \"attrs\"]\n";

    #[test]
    fn the_units_of_the_declaration_are_hashed_on_what_it_says_of_them() {
        let units = |source: &str| table_text(DECLARATION, source, "unit").unwrap();
        // In the order of their names, every field said, the lists as sets and a root as the path it defaults to
        assert_eq!(
            units(UNITS).as_deref(),
            Some(
                "[[unit]]\nname = \"app\"\npath = \"app\"\nroot = \"app\"\nshared = false\n\
                 entry = [\"app/cli.py\", \"app/main.py\"]\nabsent = []\nallowed.\"domain\" = [\"attrs\", \"pydantic\"]\n\
                 [[unit]]\nname = \"core\"\npath = \"core\"\nroot = \"core\"\nshared = true\nentry = []\n\
                 absent = [\"domain\", \"infrastructure\"]"
            )
        );
        let core = "[[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\nabsent = [\"infrastructure\", \"domain\"]\n";
        let app = "[[unit]]\nname = \"app\"\npath = \"app\"\nentry = [\"app/main.py\", \"app/cli.py\"]\n\n\
                   [unit.allowed]\ndomain = [\"pydantic\", \"attrs\"]\n";
        let top = "stack = \"python\"\nareas = [\"a\"]\nui_design = \"none\"\n\n";
        // The units in the other order, each list in another, `allowed` written inline or with dotted keys, a field
        // written with the value it has when it is left out, a path with a `/` at its end, and what is no unit
        for same in [
            format!("{top}{app}\n{core}"),
            UNITS.replace(
                "[\"infrastructure\", \"domain\"]",
                "[\"domain\", \"infrastructure\"]",
            ),
            UNITS.replace(
                "[\"app/main.py\", \"app/cli.py\"]",
                "[\"app/cli.py\", \"app/main.py\"]",
            ),
            UNITS.replace(
                "\n[unit.allowed]\ndomain = [\"pydantic\", \"attrs\"]\n",
                "allowed = { domain = [\"attrs\", \"pydantic\"] }\n",
            ),
            UNITS.replace(
                "\n[unit.allowed]\ndomain = [\"pydantic\", \"attrs\"]\n",
                "allowed.domain = [\"attrs\", \"pydantic\"]\n",
            ),
            UNITS.replace(
                "path = \"app\"\n",
                "path = \"app\"\nshared = false\nroot = \"app/\"\n",
            ),
            UNITS.replace(
                "path = \"core\"\n",
                "path = \"core/\"\nentry = []\nallowed = {}\n",
            ),
            UNITS.replace("areas = [\"a\"]", "areas = [\"a\", \"b\"]"),
            format!(
                "{top}unit = [{{ name = \"app\", path = \"app\", entry = [\"app/main.py\", \"app/cli.py\"], allowed = \
                 {{ domain = [\"pydantic\", \"attrs\"] }} }}, {{ name = \"core\", path = \"core\", shared = true, \
                 absent = [\"domain\", \"infrastructure\"] }}]\n"
            ),
        ] {
            assert_eq!(units(&same), units(UNITS), "{same}");
        }
        // Anything a unit says differently, and a unit more
        for other in [
            UNITS.replace("name = \"app\"", "name = \"cli\""),
            UNITS.replace("path = \"app\"", "path = \"apps\""),
            UNITS.replace("path = \"core\"\n", "path = \"core\"\nroot = \".\"\n"),
            UNITS.replace("shared = true\n", ""),
            UNITS.replace("[\"app/main.py\", \"app/cli.py\"]", "[\"app/main.py\"]"),
            UNITS.replace("[\"infrastructure\", \"domain\"]", "[\"domain\"]"),
            UNITS.replace("[\"pydantic\", \"attrs\"]", "[\"pydantic\"]"),
            UNITS.replace(
                "domain = [\"pydantic\"",
                "\"presentation.models\" = [\"pydantic\"",
            ),
            format!("{UNITS}\n[[unit]]\nname = \"web\"\npath = \"web\"\n"),
        ] {
            assert_ne!(units(&other), units(UNITS), "{other}");
        }
        // One path written as a string is not the array of it, as the declaration refuses it for the array
        assert_ne!(
            units(&UNITS.replace("[\"app/main.py\", \"app/cli.py\"]", "\"app/main.py\"")),
            units(&UNITS.replace("[\"app/main.py\", \"app/cli.py\"]", "[\"app/main.py\"]"))
        );
        // A table of the units below them, a table of another file, and a project of parts are hashed on their tables
        let moved = format!("{top}{app}\n{core}");
        let tables = |file: &str, source: &str, name: &str| table_text(file, source, name).unwrap();
        assert_eq!(
            tables(DECLARATION, UNITS, "unit.allowed"),
            toml_table_text(DECLARATION, UNITS, "unit.allowed").unwrap()
        );
        assert_ne!(
            tables("a.toml", &moved, "unit"),
            tables("a.toml", UNITS, "unit")
        );
        assert_eq!(tables(DECLARATION, UNITS, "part.unit"), None);
        assert_eq!(units(top), None);
        // A declaration that cannot be read says so, and a file that is no TOML as before
        let why = table_text(DECLARATION, &format!("what = 1\n{UNITS}"), "unit").unwrap_err();
        assert!(
            why.starts_with(".config/rotproof.toml cannot be read as the declaration, so the units it declares cannot be: "),
            "{why}"
        );
    }

    #[test]
    fn the_units_of_the_parts_are_hashed_on_what_they_say_and_on_the_part_they_are_of() {
        let parts = |source: &str| table_text(DECLARATION, source, "part.unit").unwrap();
        let python = "[[part]]\nroot = \".\"\nstack = \"python\"\nui_design = \"none\"\n\n\
                      [[part.unit]]\nname = \"core\"\npath = \"core\"\n\n";
        let web = "[[part]]\nroot = \"web\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
                   [[part.unit]]\nname = \"web\"\npath = \"web/src\"\nroot = \"web\"\n\n";
        let top = "areas = [\"a\"]\n\n";
        let declared = format!("{top}{python}{web}");
        assert_eq!(
            parts(&declared).as_deref(),
            Some(
                "[[part.unit]]\nname = \"core\"\npart = \"\"\npath = \"core\"\nroot = \"core\"\nshared = false\n\
                 entry = []\nabsent = []\n\
                 [[part.unit]]\nname = \"web\"\npart = \"web\"\npath = \"web/src\"\nroot = \"web\"\nshared = false\n\
                 entry = []\nabsent = []"
            )
        );
        // The parts in the other order are the same units; a unit declared in another part is another
        assert_eq!(parts(&format!("{top}{web}{python}")), parts(&declared));
        let moved = format!(
            "{top}{}{}",
            python.replace("\n[[part.unit]]\nname = \"core\"\npath = \"core\"\n", ""),
            web.replace(
                "root = \"web\"\n\n",
                "root = \"web\"\n\n[[part.unit]]\nname = \"core\"\npath = \"core\"\n\n"
            ),
        );
        assert_ne!(parts(&moved), parts(&declared), "{moved}");
        // The key of the units of a project of one stack names none in a project of parts
        assert_eq!(table_text(DECLARATION, &declared, "unit").unwrap(), None);
    }

    #[test]
    fn a_directory_changes_with_any_of_its_files() {
        let one = vec![("a/x.py".to_string(), "x = 1\n".to_string())];
        let mut two = one.clone();
        two.push(("a/y.py".into(), "y = 1\n".into()));
        let renamed = vec![("a/z.py".to_string(), "x = 1\n".to_string())];
        assert_ne!(directory_hash(&one), directory_hash(&two));
        assert_ne!(directory_hash(&one), directory_hash(&renamed));
        // The order the files were read in does not count
        let reversed: Vec<(String, String)> = two.iter().rev().cloned().collect();
        assert_eq!(directory_hash(&two), directory_hash(&reversed));
    }

    #[test]
    fn a_change_or_a_gone_target_is_said_with_what_to_write() {
        assert_eq!(
            drifted("api.md", "a.py", "00000000", Some("00000000")),
            None
        );
        let changed = drifted("api.md", "a.py", "00000000", Some("12345678")).unwrap();
        assert!(
            changed.contains("then run `rotproof follows knowledge/api.md a.py`"),
            "{changed}"
        );
        let gone = drifted("api.md", "a.py::f", "00000000", None).unwrap();
        assert!(gone.contains("which is not there"), "{gone}");
    }
}
