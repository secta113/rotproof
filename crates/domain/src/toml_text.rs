//! Edits of the text of a TOML file that keep what a person wrote around what they change: the comments and the
//! spacing. The approvals file and the baseline have their entries taken out here, so that a comment above an entry is
//! carried the same way in both.

use std::collections::BTreeMap;

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, RawString, Table, Value, value};

/// `new` in place of the value of `item`, with the comment and the spacing around the old value kept.
pub fn replace_value(item: &mut Item, new: impl Into<Value>) {
    let decor = item.as_value().map(|v| v.decor().clone());
    *item = value(new);
    if let (Some(decor), Some(new)) = (decor, item.as_value_mut()) {
        *new.decor_mut() = decor;
    }
}

/// The list `new` in place of the one `item` holds, each value that is in both with the comments it has there: the one
/// beside it, and those above it.
pub(crate) fn replace_list(item: &mut Item, new: Array) {
    let text = |raw: Option<&RawString>| raw.and_then(RawString::as_str).unwrap_or("").to_string();
    let gaps: Vec<(String, String)> = item
        .as_array()
        .into_iter()
        .flat_map(|old| {
            // A comma may stand after what is beside a value, and after the last one none need stand
            let after = |value: &Value| text(value.decor().suffix());
            let before = |value: &Value| text(value.decor().prefix());
            let ends = [String::new()].into_iter().chain(old.iter().map(after));
            let starts = old.iter().map(before).chain([text(Some(old.trailing()))]);
            ends.zip(starts).collect::<Vec<_>>()
        })
        .map(|(end, start)| {
            // What stands before a value is the rest of the line of the one before it, and the lines above
            let gap = end + &start;
            let (beside, above) = gap.split_once('\n').unwrap_or(("", &gap));
            (beside.to_string(), above.to_string())
        })
        .collect();
    if !gaps
        .iter()
        .any(|(beside, above)| beside.contains('#') || above.contains('#'))
    {
        return replace_value(item, new);
    }
    let old: Vec<String> = item
        .as_array()
        .into_iter()
        .flatten()
        .map(|value| value.as_str().unwrap_or_default().to_string())
        .collect();
    let mut list = Array::new();
    let mut beside = gaps[0].0.clone();
    for mut value in new {
        let (above, next) = match old.iter().position(|text| value.as_str() == Some(text)) {
            Some(at) => (gaps[at].1.clone(), gaps[at + 1].0.clone()),
            None => ("    ".to_string(), String::new()),
        };
        value.decor_mut().set_prefix(format!("{beside}\n{above}"));
        value.decor_mut().set_suffix("");
        list.push_formatted(value);
        beside = next;
    }
    list.set_trailing_comma(true);
    list.set_trailing(format!("{beside}\n{}", gaps[gaps.len() - 1].1));
    replace_value(item, list);
}

/// `entry` in the array of tables `array` of `document`: over the first entry that `is` it, value by value, so that the
/// comments in it and above it stay, with any other that is taken out, or at the end when there is none. `Err` when
/// `array` is no array of tables.
pub(crate) fn put_entry(
    document: &mut DocumentMut,
    array: &str,
    mut entry: Table,
    is: impl Fn(&Table) -> bool,
) -> Result<(), String> {
    if document.get(array).is_none() {
        // A file of comments only holds them after its last item: they go before the first entry, where they were
        let mut comments = String::new();
        if document.is_empty() {
            comments = trailing(document);
            document.set_trailing("");
        }
        entry.decor_mut().set_prefix(format!("{comments}\n"));
        let mut entries = ArrayOfTables::new();
        entries.push(entry);
        document.insert(array, Item::ArrayOfTables(entries));
        return Ok(());
    }
    let entries = entries_of(document, array)?;
    let Some(old) = entries.iter_mut().find(|table| is(table)) else {
        entry.decor_mut().set_prefix("\n");
        entries.push(entry);
        return Ok(());
    };
    for (name, item) in entry.iter() {
        match (old.get_mut(name), item.as_value()) {
            (Some(was), Some(new)) if was.as_value().is_some_and(|was| is_same(was, new)) => {}
            (Some(was), Some(Value::Array(new))) => replace_list(was, new.clone()),
            (Some(was), Some(new)) => replace_value(was, new.clone()),
            _ => {
                old.insert(name, item.clone());
            }
        }
    }
    let mut seen = false;
    remove_where(document, array, |table| {
        is(table) && std::mem::replace(&mut seen, true)
    })
}

/// Whether two values are one string, or lists of the same strings, however they are laid out.
fn is_same(one: &Value, other: &Value) -> bool {
    match (one.as_array(), other.as_array()) {
        (Some(one), Some(other)) => {
            one.len() == other.len()
                && one
                    .iter()
                    .zip(other)
                    .all(|(a, b)| a.as_str().is_some() && a.as_str() == b.as_str())
        }
        _ => one.as_str().is_some() && one.as_str() == other.as_str(),
    }
}

/// The array of tables `array` of `document`, or that it is written another way (`array = [{ .. }]`), in which nothing
/// here writes.
pub(crate) fn entries_of<'d>(
    document: &'d mut DocumentMut,
    array: &str,
) -> Result<&'d mut ArrayOfTables, String> {
    document
        .get_mut(array)
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| {
            format!(
                "{array} is not a list of entries: write each as a table of its own, [[{array}]]"
            )
        })
}

/// The entries of the array of tables `array` in `document` that `gone` names, each by its `from` and its `import`,
/// taken out, as [`remove_where`] does.
pub(crate) fn remove_entries(
    document: &mut DocumentMut,
    array: &str,
    gone: &[(&str, &str)],
) -> Result<(), String> {
    remove_where(document, array, |table| {
        let field = |name: &str| table.get(name).and_then(|item| item.as_str());
        gone.iter()
            .any(|(from, import)| field("from") == Some(from) && field("import") == Some(import))
    })
}

/// The entries of the array of tables `array` in `document` that are `gone` taken out. The approvals file and the
/// baseline are edited the same way: a comment above an entry that goes is carried to the next table of the file, of
/// whatever array, or to the end of the file when none is left. `Err` when `array` is there and no array of tables.
pub(crate) fn remove_where(
    document: &mut DocumentMut,
    array: &str,
    mut gone: impl FnMut(&Table) -> bool,
) -> Result<(), String> {
    if document.get(array).is_none() {
        return Ok(());
    }
    // Each entry that goes, by where it is among the tables of the file, with the comment above it
    let mut removed: Vec<(Option<isize>, String)> = Vec::new();
    let entries = entries_of(document, array)?;
    entries.retain(|table| {
        let goes = gone(table);
        if goes {
            removed.push((table.position(), prefix(table)));
        }
        !goes
    });
    let emptied = entries.is_empty();
    if emptied {
        document.remove(array);
    }
    let left: Vec<isize> = tables(document)
        .iter()
        .filter_map(|table| table.position())
        .collect();
    let mut carried: BTreeMap<Option<isize>, String> = BTreeMap::new();
    for (at, comment) in removed {
        let next = left.iter().copied().filter(|&table| Some(table) > at).min();
        let above = carried.entry(next).or_default();
        above.push_str(comment.trim_end_matches('\n'));
        if !above.is_empty() {
            above.push('\n');
        }
    }
    for table in tables(document) {
        if let Some(above) = table.position().and_then(|at| carried.remove(&Some(at)))
            && !above.is_empty()
        {
            let own = prefix(table);
            table
                .decor_mut()
                .set_prefix(format!("{above}{}", own.trim_start_matches('\n')));
        }
    }
    if let Some(above) = carried.remove(&None).filter(|above| !above.is_empty()) {
        let end = trailing(document);
        document.set_trailing(if emptied {
            format!("{above}{end}")
        } else {
            format!("{end}{above}")
        });
    }
    Ok(())
}

/// Every table of `document`, those of its arrays too.
fn tables(document: &mut DocumentMut) -> Vec<&mut Table> {
    document
        .iter_mut()
        .flat_map(|(_, item)| match item {
            Item::Table(table) => vec![table],
            Item::ArrayOfTables(entries) => entries.iter_mut().collect(),
            Item::None | Item::Value(_) => Vec::new(),
        })
        .collect()
}

/// What stands above `table`: comments and blank lines.
fn prefix(table: &Table) -> String {
    let prefix = table.decor().prefix().and_then(|prefix| prefix.as_str());
    prefix.unwrap_or("").to_string()
}

/// What `document` holds after its last item: comments and blank lines.
pub(crate) fn trailing(document: &DocumentMut) -> String {
    document.trailing().as_str().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_replaced_and_its_comment_and_spacing_stay() {
        let mut document = "# above\nfiles =   \"1.0.0\" # beside\nother = 1\n"
            .parse::<DocumentMut>()
            .unwrap();
        replace_value(&mut document["files"], "2.0.0");
        replace_value(&mut document["other"], 2_i64);
        assert_eq!(
            document.to_string(),
            "# above\nfiles =   \"2.0.0\" # beside\nother = 2\n"
        );
    }

    #[test]
    fn a_list_is_written_again_with_the_comments_of_the_values_that_stay() {
        let text = "units = [ # who has it\n  # the carrier's\n  \"mail\", # by weight\n  \"orders\", # by price\n  \
                    # the last\n] # beside\n";
        let with = |units: &[&str]| {
            let mut document = text.parse::<DocumentMut>().unwrap();
            replace_list(&mut document["units"], units.iter().copied().collect());
            document.to_string()
        };
        assert_eq!(with(&["mail", "orders"]), text);
        assert_eq!(
            with(&["orders"]),
            "units = [ # who has it\n  \"orders\", # by price\n  # the last\n] # beside\n"
        );
        assert_eq!(
            with(&["invoice", "mail"]),
            "units = [ # who has it\n    \"invoice\",\n  # the carrier's\n  \"mail\", # by weight\n  # the last\n] \
             # beside\n"
        );
        // No comma need stand after the last value, and one may stand after a comment
        let text =
            "units = [\n  \"mail\" # by weight\n  , \"orders\" # by price\n  # the last\n]\n";
        for units in [&["orders"][..], &["invoice", "mail", "orders"]] {
            let mut document = text.parse::<DocumentMut>().unwrap();
            replace_list(&mut document["units"], units.iter().copied().collect());
            let written = document.to_string();
            assert!(
                written.contains("\"orders\", # by price\n  # the last\n]"),
                "{written}"
            );
            assert_eq!(
                written.contains("\"mail\", # by weight\n"),
                units.len() == 3,
                "{written}"
            );
            let list = written.parse::<DocumentMut>().unwrap();
            assert_eq!(list["units"].as_array().unwrap().len(), units.len());
        }
        // With no comment in it, it is written as it is given
        let mut document = "units = [\n  \"mail\",\n]\n"
            .parse::<DocumentMut>()
            .unwrap();
        replace_list(&mut document["units"], ["orders"].into_iter().collect());
        assert_eq!(document.to_string(), "units = [\"orders\"]\n");
    }

    #[test]
    fn a_comment_above_an_entry_that_goes_goes_to_the_next_table_of_any_array() {
        let text = "# the file\n\n[[one]]\nn = \"a\"\n\n# of b\n[[two]]\nn = \"b\"\n\n# of c\n[[one]]\nn = \"c\"\n\n\
                    # of d\n[[two]]\nn = \"d\"\n# the end\n";
        let without = |array: &str, names: &[&str]| {
            let mut document = text.parse::<DocumentMut>().unwrap();
            let named = |table: &Table| table.get("n").and_then(|n| n.as_str().map(String::from));
            remove_where(&mut document, array, |table| {
                named(table).is_some_and(|n| names.contains(&n.as_str()))
            })
            .unwrap();
            document.to_string()
        };
        assert_eq!(
            without("one", &["a", "c"]),
            "# the file\n# of b\n[[two]]\nn = \"b\"\n\n# of c\n# of d\n[[two]]\nn = \"d\"\n# the end\n"
        );
        // With no table after it, to the end
        assert!(without("two", &["d"]).ends_with("n = \"c\"\n# the end\n\n# of d\n"));
    }

    #[test]
    fn an_array_written_in_one_value_is_not_edited_and_says_so() {
        let mut document = "one = [{ n = \"a\" }]\n".parse::<DocumentMut>().unwrap();
        for said in [
            remove_where(&mut document, "one", |_| true),
            put_entry(&mut document, "one", Table::new(), |_| true),
        ] {
            assert!(
                said.unwrap_err()
                    .contains("each as a table of its own, [[one]]")
            );
        }
        assert!(remove_where(&mut document, "two", |_| true).is_ok());
    }
}
