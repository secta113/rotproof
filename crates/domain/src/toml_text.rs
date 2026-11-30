//! Edits of the text of a TOML file that keep what a person wrote around what they change: the comments and the
//! spacing. The approvals file and the baseline have their entries taken out here, so that a comment above an entry is
//! carried the same way in both.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Value, value};

/// `new` in place of the value of `item`, with the comment and the spacing around the old value kept.
pub fn replace_value(item: &mut Item, new: impl Into<Value>) {
    let decor = item.as_value().map(|v| v.decor().clone());
    *item = value(new);
    if let (Some(decor), Some(new)) = (decor, item.as_value_mut()) {
        *new.decor_mut() = decor;
    }
}

/// The entries of the array of tables `array` in `document` that `gone` names, each by its `from` and its `import`,
/// taken out. The approvals file and the baseline are edited the same way: a comment above an entry that goes is
/// carried to the next entry, or to the end of the file when none is left.
pub(crate) fn remove_entries(document: &mut DocumentMut, array: &str, gone: &[(&str, &str)]) {
    let Some(Item::ArrayOfTables(kept)) = document.get(array) else {
        return;
    };
    let mut left = ArrayOfTables::new();
    let mut carried = String::new();
    for table in kept.iter() {
        let field = |name: &str| table.get(name).and_then(|item| item.as_str());
        let prefix = table
            .decor()
            .prefix()
            .and_then(|p| p.as_str())
            .unwrap_or("")
            .to_string();
        if gone
            .iter()
            .any(|(from, import)| field("from") == Some(from) && field("import") == Some(import))
        {
            carried.push_str(prefix.trim_end_matches('\n'));
            if !carried.is_empty() {
                carried.push('\n');
            }
            continue;
        }
        let mut table = table.clone();
        if !carried.is_empty() {
            table
                .decor_mut()
                .set_prefix(format!("{carried}{}", prefix.trim_start_matches('\n')));
            carried.clear();
        }
        left.push(table);
    }
    if left.is_empty() {
        document.remove(array);
        let end = trailing(document);
        document.set_trailing(format!("{carried}{end}"));
    } else {
        document.insert(array, Item::ArrayOfTables(left));
        if !carried.is_empty() {
            let end = trailing(document);
            document.set_trailing(format!("{end}{carried}"));
        }
    }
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
}
