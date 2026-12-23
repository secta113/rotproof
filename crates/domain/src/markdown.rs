//! Markdown read the way GitHub reads it: the text it shows, headings and links. The records link to each other with
//! standard markdown links (OKF 0.2, section 6.1), and a link to a heading uses GitHub's anchor for that heading.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use regex::Regex;
use unicode_general_category::{GeneralCategory, get_general_category};

// The target of a link in HTML, which GitHub renders as a link too: in double quotes, or in single quotes
static HREF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bhref\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());

/// The text without the parts GitHub does not render as text: HTML comments and fenced code blocks. Every check that
/// reads the structure of a document (its sections, headings and links) reads this, so a heading or a link that a
/// reader of the page cannot see counts for nothing.
///
/// Read as GFM reads them. A fence is a line of 3 or more backticks or tildes, indented by up to 3 spaces; a backtick
/// fence has no backtick after it on the line, or the line is inline code. It is closed by a line of the same
/// character, at least as long, indented by up to 3 spaces, and an unclosed fence runs to the end. A comment runs from
/// `<!--` to the next `-->`, across lines, and the text around it stays; inside a fence, `<!--` is code.
pub fn visible(text: &str) -> String {
    let mut out = String::new();
    shown_lines(text, |_, line| out.push_str(line));
    out
}

/// Each line of `text` that [`visible`] keeps, in order, given to `each` with the byte of `text` its line starts at: a
/// line that a comment ends on is joined to the text before the comment, and starts where the comment's first line
/// does. A line inside a fence or a comment is given to no one. The line keeps its line break.
fn shown_lines(text: &str, mut each: impl FnMut(usize, &str)) {
    let mut fence: Option<(char, usize)> = None;
    // Inside a comment: where its first line starts, and the text before it there, which the text after its end joins
    let mut comment: Option<(usize, String)> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        if let Some((mark, length)) = fence {
            if fence_length(line, mark).is_some_and(|n| n >= length) && is_fence_end(line, mark) {
                fence = None;
            }
            continue;
        }
        let mut rest = line;
        let (from, mut shown) = match comment.take() {
            Some((from, before)) => match rest.find("-->") {
                Some(end) => {
                    rest = &rest[end + 3..];
                    (from, before)
                }
                None => {
                    comment = Some((from, before));
                    continue;
                }
            },
            None => {
                if let Some(opened) = fence_opening(line) {
                    fence = Some(opened);
                    continue;
                }
                (start, String::new())
            }
        };
        let mut open = false;
        while let Some(start) = rest.find("<!--") {
            shown.push_str(&rest[..start]);
            match rest[start + 4..].find("-->") {
                Some(end) => rest = &rest[start + 4 + end + 3..],
                None => {
                    open = true;
                    rest = "";
                    break;
                }
            }
        }
        shown.push_str(rest);
        if open {
            comment = Some((from, shown));
        } else {
            each(from, &shown);
        }
    }
}

/// The run of `mark` that starts a line, after up to 3 spaces: its length, when it is long enough for a fence.
fn fence_length(line: &str, mark: char) -> Option<usize> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let length = line[indent..].chars().take_while(|&c| c == mark).count();
    (indent <= 3 && length >= 3).then_some(length)
}

/// The fence a line opens: its character and its length.
fn fence_opening(line: &str) -> Option<(char, usize)> {
    ['`', '~'].into_iter().find_map(|mark| {
        let length = fence_length(line, mark)?;
        // The marks are ASCII, so the run's length in characters is its length in bytes
        let info = &line.trim_start_matches(' ')[length..];
        (mark == '~' || !info.contains('`')).then_some((mark, length))
    })
}

/// Whether a line that starts with a run of `mark` has nothing after the run, as a closing fence has.
fn is_fence_end(line: &str, mark: char) -> bool {
    line.trim_start_matches(' ')
        .trim_start_matches(mark)
        .trim()
        .is_empty()
}

/// Letters, numbers and marks: the Unicode categories GitHub keeps in an anchor.
fn is_letter_number_or_mark(c: char) -> bool {
    use GeneralCategory::*;
    matches!(
        get_general_category(c),
        UppercaseLetter
            | LowercaseLetter
            | TitlecaseLetter
            | ModifierLetter
            | OtherLetter
            | DecimalNumber
            | LetterNumber
            | OtherNumber
            | NonspacingMark
            | SpacingMark
            | EnclosingMark
    )
}

/// GitHub's anchor for a heading: lowercase, keep letters, digits, marks, `-`, `_` and spaces, then spaces to `-`.
///
/// Characters outside those classes (punctuation and symbols, full-width ones included) are dropped. Each space
/// becomes one hyphen, so two spaces give two hyphens.
///
/// The categories come from the Unicode version of `unicode-general-category`, newer than the 15.0 of Python 3.12: the
/// 5057 code points assigned after 15.0 are kept here and dropped by the Python checks (measured 2026-10-02). Every
/// other code point gives the same anchor in both.
pub fn slug(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|&c| matches!(c, ' ' | '-' | '_') || is_letter_number_or_mark(c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The level and the text of a heading, when the line is one, read as GFM reads it: up to 3 spaces, 1 to 6 `#`, then
/// a space or a tab before the text. A closing run of `#` after a space is not part of the text. Every check that looks
/// for a heading (the sections of a document, the dates of the log, the anchors) reads it here.
pub fn heading(line: &str) -> Option<(usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[indent..];
    let level = rest.len() - rest.trim_start_matches('#').len();
    let rest = &rest[level..];
    if indent > 3
        || !(1..=6).contains(&level)
        || !(rest.is_empty() || rest.starts_with([' ', '\t']))
    {
        return None;
    }
    let text = rest.trim_matches([' ', '\t']);
    let open = text.trim_end_matches('#');
    let text = if open.is_empty() || open.ends_with([' ', '\t']) {
        open.trim_end_matches([' ', '\t'])
    } else {
        text
    };
    Some((level, text))
}

/// Every heading anchor in a markdown text. A repeated heading gets `-1`, `-2`, ... as on GitHub.
pub fn anchors(text: &str) -> HashSet<String> {
    headings(text)
        .into_iter()
        .filter_map(|(_, _, anchor)| anchor)
        .collect()
}

/// Each heading a reader of the page sees in a markdown text, in order: the byte its line starts at, its level, and
/// its anchor, which a heading with no text lacks. A repeated heading gets `-1`, `-2`, ... as on GitHub.
fn headings(text: &str) -> Vec<(usize, usize, Option<String>)> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut found = Vec::new();
    shown_lines(text, |at, line| {
        let line = line.strip_suffix('\n').unwrap_or(line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some((level, heading)) = heading(line) else {
            return;
        };
        if heading.is_empty() {
            found.push((at, level, None));
            return;
        }
        let base = slug(heading);
        let count = seen.entry(base.clone()).or_insert(0);
        let anchor = if *count == 0 {
            base.clone()
        } else {
            format!("{base}-{count}")
        };
        *count += 1;
        found.push((at, level, Some(anchor)));
    });
    found
}

/// The section of a markdown text under the heading a link names with `#anchor`: from the line of the heading to the
/// next heading of its level or above (a heading with no text too), or to the end, without the white space at its end.
/// A section holds the sections below it, as a class holds its methods. `None` when no heading has that anchor. The
/// headings are the ones [`anchors`] reads, so a line in a fenced code block or a comment starts no section and ends
/// none, and the section is the text as it is written, its code blocks and comments included.
pub fn section<'a>(text: &'a str, anchor: &str) -> Option<&'a str> {
    let found = headings(text);
    let at = found
        .iter()
        .position(|(_, _, a)| a.as_deref() == Some(anchor))?;
    let (start, level, _) = found[at];
    let end = found[at + 1..]
        .iter()
        .find(|(_, l, _)| *l <= level)
        .map_or(text.len(), |(byte, _, _)| *byte);
    Some(text[start..end].trim_end())
}

/// `(text, target)` for every link a reader of the rendered page can follow, in order: inline and reference links,
/// images, and `href` in HTML. Read by a CommonMark parser, so a title (`[a](b.md "title")`), a target in angle
/// brackets (`<a b.md>`), parentheses in a target (`b(1).md`) and escaped brackets in the text read as GitHub reads
/// them. Inline code in the text keeps its backticks.
///
/// A reference link is read when its definition is in `text`. One defined elsewhere in the document is not seen.
pub fn links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Links whose text is still being read. An image may sit inside a link
    let mut open: Vec<(String, String)> = Vec::new();
    // Whether the HTML read so far has opened a comment and not closed it: a comment may run over several lines of an
    // HTML block, each an event of its own
    let mut in_comment = false;
    for event in Parser::new(text) {
        match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                open.push((String::new(), dest_url.into_string()));
            }
            Event::End(TagEnd::Link | TagEnd::Image) => out.extend(open.pop()),
            Event::Text(shown) => {
                // A comment opened in an HTML block that a blank line ended is closed in the text after it, as the
                // browser reads the page
                if in_comment && shown.contains(COMMENT_END) {
                    in_comment = false;
                }
                if let Some((text, _)) = open.last_mut() {
                    text.push_str(&shown);
                }
            }
            Event::Code(code) => {
                if let Some((text, _)) = open.last_mut() {
                    text.push_str(&format!("`{code}`"));
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((text, _)) = open.last_mut() {
                    text.push(' ');
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => out.extend(
                HREF.captures_iter(&outside_comments(&html, &mut in_comment))
                    .filter_map(|caps| caps.get(1).or(caps.get(2)))
                    .map(|target| (String::new(), target.as_str().to_string())),
            ),
            _ => {}
        }
    }
    out
}

/// What ends an HTML comment.
const COMMENT_END: &str = "-->";

/// The parts of `html` that are in no HTML comment, which a reader of the page does not see. `in_comment` says whether
/// a comment was open before `html`, and is left saying whether one is open after it. A comment runs from `<!--` to
/// the next `-->` after it, as [`visible`] reads one; this reads only what the parser gave as HTML, so a `<!--` in
/// inline code opens none.
fn outside_comments(html: &str, in_comment: &mut bool) -> String {
    let mut out = String::new();
    let mut rest = html;
    loop {
        if *in_comment {
            let Some(end) = rest.find(COMMENT_END) else {
                return out;
            };
            rest = &rest[end + COMMENT_END.len()..];
            *in_comment = false;
        } else {
            let Some(start) = rest.find("<!--") else {
                out.push_str(rest);
                return out;
            };
            out.push_str(&rest[..start]);
            rest = &rest[start + "<!--".len()..];
            *in_comment = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// heading -> the anchor GitHub gave it. Each value was read from a page that GitHub rendered, so a change to
    /// `slug` that drifts from GitHub fails here instead of breaking links silently.
    const SEEN_ON_GITHUB: &[(&str, &str)] = &[
        // A README, measured against GitHub's rendering on 2026-10-01. Its first heading, a repository's name, is
        // replaced by one of the same shape (lower case and one hyphen), which was not rendered itself
        ("release-notes", "release-notes"),
        ("始め方", "始め方"),
        ("雛形の改善を取り込む", "雛形の改善を取り込む"),
        (
            "中身（写した先の根になるもの）",
            "中身写した先の根になるもの",
        ),
        // A log, measured against GitHub's rendering on 2026-10-02: a slash, an ideographic comma and spaces
        (
            "配る中身を template/ に下ろし、copier で写す",
            "配る中身を-template-に下ろしcopier-で写す",
        ),
        (
            "雛形を作り、グローバルの既定を実体にした",
            "雛形を作りグローバルの既定を実体にした",
        ),
    ];

    #[test]
    fn anchors_match_github() {
        for (heading, anchor) in SEEN_ON_GITHUB {
            assert_eq!(slug(heading), *anchor, "{heading}");
        }
    }

    #[test]
    fn repeated_and_hidden_headings() {
        // GFM lets a fence be indented by up to 3 spaces, and the closing fence by its own amount
        let text = "# Same\n\n## Same\n\n<!--\n## Hidden\n-->\n\n```\n## Code\n```\n\n   ```\n## Indented\n ```\n";
        let expected: HashSet<String> = ["same", "same-1"].map(String::from).into();
        assert_eq!(anchors(text), expected);
    }

    /// GFM's headings: indented by up to 3 spaces, and without the closing run of `#` some write after the text
    #[test]
    fn headings_as_gfm_reads_them() {
        let text = " # One space\n   ## Three spaces\n    # Four spaces is code\n## Closed ##\n#No space\n";
        let expected: HashSet<String> = ["one-space", "three-spaces", "closed"]
            .map(String::from)
            .into();
        assert_eq!(anchors(text), expected);
    }

    /// What GFM hides, and what only looks hidden. Every heading named "Hidden" must give no anchor.
    #[test]
    fn hidden_as_gfm_hides() {
        let text = "\
# Shown

~~~
# Hidden: a tilde fence
~~~

````
```
# Hidden: a shorter fence does not close a longer one
```
````

~~~
```
# Hidden: a fence of the other character does not close it
~~~

``` not a fence, inline code ```

# Shown after inline code

```
<!--
```

# Shown after a comment opener inside code

Text <!-- one line --> and text <!--
# Hidden: a comment that starts mid-line
--> text

# Shown after a comment

```
# Hidden: an unclosed fence runs to the end
";
        let expected: HashSet<String> = [
            "shown",
            "shown-after-inline-code",
            "shown-after-a-comment-opener-inside-code",
            "shown-after-a-comment",
        ]
        .map(String::from)
        .into();
        assert_eq!(anchors(text), expected);
        assert_eq!(visible("a <!-- b --> c\n<!--\nd\n-->\ne\n"), "a  c\n\ne\n");
    }

    #[test]
    fn a_section_runs_from_its_heading_to_the_next_of_its_level_or_above() {
        let text = "\
# Page

## The layers

- A rule.

### The units

- A rule of the units.

```
## Code, which ends no section
```

<!--
## Hidden, which ends none either
-->

## The records

- A rule of the records.

## The layers

- Again.
";
        // From the heading to the next of its level or above, the sections below it held, and no white space at the end
        assert_eq!(
            section(text, "the-layers"),
            Some(
                "## The layers\n\n- A rule.\n\n### The units\n\n- A rule of the units.\n\n```\n## Code, which ends no \
                 section\n```\n\n<!--\n## Hidden, which ends none either\n-->"
            )
        );
        assert_eq!(
            section(text, "the-units").map(|s| s.lines().last()),
            Some(Some("-->"))
        );
        // A heading repeated is named as a link names it, and the last section runs to the end
        assert_eq!(
            section(text, "the-layers-1"),
            Some("## The layers\n\n- Again.")
        );
        // The page holds every section
        assert_eq!(section(text, "page"), Some(text.trim_end()));
        // A heading in code or a comment is none, and one that is not there neither
        for none in [
            "code-which-ends-no-section",
            "hidden-which-ends-none-either",
            "the-rules",
        ] {
            assert_eq!(section(text, none), None, "{none}");
        }
        // A heading with no text ends a section, and is named by no anchor
        assert_eq!(section("# A\n\nx\n#\ny\n", "a"), Some("# A\n\nx"));
    }

    #[test]
    fn links_are_found_in_order() {
        let text = "[a](/x.md#y)、[`b`](../c.py) and [d](https://example.com)";
        let pairs = [
            ("a", "/x.md#y"),
            ("`b`", "../c.py"),
            ("d", "https://example.com"),
        ];
        let expected: Vec<(String, String)> = pairs
            .iter()
            .map(|(t, l)| (t.to_string(), l.to_string()))
            .collect();
        assert_eq!(links(text), expected);
    }

    #[test]
    fn an_href_inside_an_html_comment_is_no_link() {
        let text = concat!(
            "<!-- <a href=\"block.md\">old</a> -->\n\n",
            "Inline <!-- <a href=\"inline.md\">x</a> --> comment.\n\n",
            "<!--\n<a href=\"lines.md\">over lines</a>\n\n<a href=\"after-blank.md\">x</a>\n-->\n\n",
            "<!-- [markdown](in-comment.md) -->\n\n",
            // What is beside a comment, before it or after it, is read
            "<a href=\"before.md\">a</a> <!-- <a href=\"two.md\">b</a> --> <a href=\"after.md\">c</a>\n\n",
            "<div>\n<!-- <a href=\"in-div.md\">x</a> --> <a href=\"div.md\">y</a>\n</div>\n\n",
            // A comment that is closed at once holds nothing, and what follows it is read
            "<!----> <a href=\"closed.md\">z</a>\n",
        );
        let targets: Vec<String> = links(text).into_iter().map(|(_, target)| target).collect();
        assert_eq!(targets, ["before.md", "after.md", "div.md", "closed.md"]);
    }

    #[test]
    fn every_form_a_reader_can_follow_is_read() {
        let text = concat!(
            "[double](a.md \"title\") [single](b.md 'title') [paren](c.md (title))\n",
            "[angle](<d e.md>) [nested](f(1).md) ![image](g.png)\n",
            "[full][ref] [collapsed][] [collapsed]\n",
            "<a href=\"h.md\">html</a> <a HREF='i.md'>single</a> <https://example.com>\n",
            r"[Evil \](fake.md) \[hacked](j.md)",
            "\n\n[ref]: k.md\n[collapsed]: l.md\n",
        );
        let targets: Vec<String> = links(text).into_iter().map(|(_, target)| target).collect();
        assert_eq!(
            targets,
            [
                "a.md",
                "b.md",
                "c.md",
                "d e.md",
                "f(1).md",
                "g.png",
                "k.md",
                "l.md",
                "l.md",
                "h.md",
                "i.md",
                "https://example.com",
                "j.md"
            ]
        );
        // The escaped brackets stay in the text of the one link
        assert_eq!(links(text).last().unwrap().0, "Evil ](fake.md) [hacked");
    }

    #[test]
    fn what_a_reader_cannot_follow_is_not_a_link() {
        let text = "`[code](a.md)`\n\n```\n[fenced](b.md)\n```\n\n<!-- [comment](c.md) -->\n\n\\[escaped](d.md)\n";
        assert_eq!(links(text), Vec::<(String, String)>::new());
    }
}
