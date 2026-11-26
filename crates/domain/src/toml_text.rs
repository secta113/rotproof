//! Edits of the text of a TOML file that keep what a person wrote around what they change: the comments and the
//! spacing.

use toml_edit::{Item, Value, value};

/// `new` in place of the value of `item`, with the comment and the spacing around the old value kept.
pub fn replace_value(item: &mut Item, new: impl Into<Value>) {
    let decor = item.as_value().map(|v| v.decor().clone());
    *item = value(new);
    if let (Some(decor), Some(new)) = (decor, item.as_value_mut()) {
        *new.decor_mut() = decor;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toml_edit::DocumentMut;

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
