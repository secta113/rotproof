//! What the readers of a `Cargo.toml` and of a `pyproject.toml` do the same way with toml_edit: the parse error as a
//! line and what the parser says, a value that is a table in any of the forms TOML writes one in, and the line a key
//! is written on.

use toml_edit::{Document, Item, TableLike};

use domain::text::line_of;

/// `source` parsed, or `Err` with the line of the first error and what the parser says.
pub fn parse(source: &str) -> Result<Document<&str>, (usize, String)> {
    Document::parse(source).map_err(|e| {
        (
            line_of(source, e.span().map_or(0, |span| span.start)),
            e.message().trim().to_string(),
        )
    })
}

/// `item` as a table, whether it is written as `[name]`, as `name = { .. }` or with dotted keys.
pub fn table(item: Option<&Item>) -> Option<&dyn TableLike> {
    item.and_then(Item::as_table_like)
}

/// The line, in `source`, of the key `name` of `table`, whose value is `item`: the line of the value when the key has
/// no place of its own.
pub fn key_line(source: &str, table: &dyn TableLike, name: &str, item: &Item) -> usize {
    let at = table
        .get_key_value(name)
        .and_then(|(key, _)| key.span())
        .or_else(|| item.span())
        .map_or(0, |span| span.start);
    line_of(source, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parse_error_is_a_line_and_a_message() {
        let (line, why) = parse("a = 1\nb = = 2\n").unwrap_err();
        assert_eq!(line, 2);
        assert!(!why.is_empty() && why == why.trim());
    }

    #[test]
    fn a_key_is_on_its_own_line() {
        let source = "[dependencies]\n\nserde = \"1\"\n";
        let document = parse(source).unwrap();
        let deps = table(document.as_table().get("dependencies")).unwrap();
        let item = deps.get("serde").unwrap();
        assert_eq!(key_line(source, deps, "serde", item), 3);
    }
}
