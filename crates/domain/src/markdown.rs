//! Markdown read the way GitHub reads it: the text it shows, headings and links. The records link to each other with
//! standard markdown links (OKF 0.2, section 6.1), and a link to a heading uses GitHub's anchor for that heading.
//!
//! The rules: "The records", "The format of a knowledge document", "Comments in the records" and "Links in the
//! records" in SPECIFICATION.md.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use regex::Regex;
use unicode_general_category::{GeneralCategory, get_general_category};

// The target of a link in HTML, which GitHub renders as a link too: in double quotes, or in single quotes
static HREF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bhref\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());

/// The text without the parts GitHub does not render as text: HTML comments and fenced code blocks. Every check that
/// reads the structure of a document (its sections, headings and links) reads this.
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
    let mut hidden = comments(text).into_iter().peekable();
    // A comment that runs past its line: where its first line starts, and the text before it there
    let mut joined: Option<(usize, String)> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        while hidden.next_if(|comment| comment.end <= start).is_some() {}
        if let Some((mark, length)) = fence {
            if fence_length(line, mark).is_some_and(|n| n >= length) && is_fence_end(line, mark) {
                fence = None;
            }
            continue;
        }
        if hidden.peek().is_none_or(|comment| comment.start >= start)
            && let Some(opened) = fence_opening(line)
        {
            fence = Some(opened);
            continue;
        }
        let (from, mut shown) = joined.take().unwrap_or((start, String::new()));
        // The first byte of the line that is not yet shown or passed over
        let mut next = start;
        let mut goes_on = false;
        while let Some(comment) = hidden.peek().filter(|comment| comment.start < at) {
            shown.push_str(&text[next..comment.start.max(next)]);
            goes_on = comment.end > at;
            next = comment.end.min(at);
            if goes_on {
                break;
            }
            hidden.next();
        }
        shown.push_str(&text[next..at]);
        if goes_on {
            joined = Some((from, shown));
        } else {
            each(from, &shown);
        }
    }
}

/// The text of a page as the parser reads it: a byte order mark is no part of it, and before a `<!--` would keep the
/// parser from reading a comment.
fn page(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The byte ranges of `text` that are in an HTML comment, in order. One that nothing closes runs to the end.
fn comments(text: &str) -> Vec<Range<usize>> {
    // Every run reads the records, so a text that can hold no comment is not parsed for one
    if !text.contains(COMMENT_START) {
        return Vec::new();
    }
    let page = page(text);
    let skipped = text.len() - page.len();
    let mut raw = RawHtml::default();
    // Where a comment starts and where it ends, in turn
    let mut edges = Vec::new();
    for (event, range) in Parser::new(page).into_offset_iter() {
        let start = skipped + range.start;
        match event {
            Event::Start(Tag::HtmlBlock) => raw.markup = Markup::None,
            Event::Html(_) | Event::InlineHtml(_) => {
                let inline = matches!(event, Event::InlineHtml(_));
                raw.read(&page[range], inline, |edge| edges.push(start + edge));
            }
            _ => {}
        }
    }
    edges
        .chunks(2)
        .map(|pair| pair[0]..pair.get(1).copied().unwrap_or(text.len()))
        .collect()
}

/// Whether `text` holds an HTML comment, closed or not.
pub fn holds_comment(text: &str) -> bool {
    !comments(text).is_empty()
}

/// What starts an HTML comment.
const COMMENT_START: &str = "<!--";

/// The byte of `text` after the first end of a comment in it: `-->`, and `--!>`, which a browser takes for one.
fn after_comment(text: &str) -> Option<usize> {
    (0..text.len()).find_map(|at| {
        let rest = &text.as_bytes()[at..];
        ["-->", "--!>"]
            .into_iter()
            .find(|end| rest.starts_with(end.as_bytes()))
            .map(|end| at + end.len())
    })
}

/// The raw HTML of a page, read piece by piece as the parser gives it: where its comments start and end. What Markdown
/// reads as anything else is no part of it, so a `-->` there closes no comment.
#[derive(Default)]
struct RawHtml {
    /// Inside a comment, which what lies between two pieces does not end
    comment: bool,
    /// What else is open at the end of a line of an HTML block
    markup: Markup,
}

/// What of an HTML block, other than a comment, may run over its lines and hold a `<!--` that opens none.
#[derive(Default)]
enum Markup {
    #[default]
    None,
    /// A tag: the quote its attribute value is in, and whether a value starts next, after `=`
    Tag { quote: Option<char>, value: bool },
    /// What a browser reads up to the next `>`: CDATA, a processing instruction, a declaration
    Bogus,
}

impl RawHtml {
    /// Read `html`, a line of an HTML block, or with `inline` one tag, comment or the like inside a paragraph. `edge`
    /// is given, in turn, each byte of `html` where a comment starts and each byte after one ends.
    fn read(&mut self, html: &str, inline: bool, mut edge: impl FnMut(usize)) {
        // Inside a paragraph the parser gives each whole, so that only a comment can open one: a `<!--` in the value of
        // an attribute is none, and a quote's `>` on a line of the tag would end it early here
        if inline && !self.comment && !html.starts_with(COMMENT_START) {
            return;
        }
        let mut at = 0;
        while at < html.len() {
            let rest = &html[at..];
            if self.comment {
                let Some(end) = after_comment(rest) else {
                    return;
                };
                at += end;
                self.comment = false;
                edge(at);
                continue;
            }
            match &mut self.markup {
                Markup::None => {
                    let Some(open) = rest.find('<') else {
                        return;
                    };
                    at += open;
                    at += self.open(&html[at..], || edge(at));
                }
                Markup::Bogus => {
                    let Some(end) = rest.find('>') else {
                        return;
                    };
                    at += end + 1;
                    self.markup = Markup::None;
                }
                Markup::Tag { quote, value } => {
                    let Some(c) = rest.chars().next() else {
                        return;
                    };
                    at += c.len_utf8();
                    match (*quote, c) {
                        (Some(open), _) if c == open => *quote = None,
                        (Some(_), _) => {}
                        (None, '>') => self.markup = Markup::None,
                        (None, '"' | '\'') if *value => (*quote, *value) = (Some(c), false),
                        (None, '=') => *value = true,
                        (None, _) if !c.is_whitespace() => *value = false,
                        (None, _) => {}
                    }
                }
            }
        }
    }

    /// Read what `rest`, which starts with `<`, opens, and give how many of its bytes that takes. `comment` is called
    /// when it is a comment.
    fn open(&mut self, rest: &str, comment: impl FnOnce()) -> usize {
        let letter_at = |at: usize| rest.as_bytes().get(at).is_some_and(u8::is_ascii_alphabetic);
        let tag = Markup::Tag {
            quote: None,
            value: false,
        };
        if rest.starts_with(COMMENT_START) {
            self.comment = true;
            comment();
            // `<!-->` and `<!--->` are whole comments, whose `-->` takes the dashes of the opener. A `--!>` takes none
            if rest.starts_with("<!-->") || rest.starts_with("<!--->") {
                2
            } else {
                COMMENT_START.len()
            }
        } else if rest.starts_with("</") && letter_at(2) {
            self.markup = tag;
            2
        } else if rest.starts_with("<!") || rest.starts_with("<?") || rest.starts_with("</") {
            self.markup = Markup::Bogus;
            2
        } else {
            if letter_at(1) {
                self.markup = tag;
            }
            1
        }
    }

    /// The parts of `html` that are in no comment, read as [`RawHtml::read`] reads it.
    fn shown(&mut self, html: &str, inline: bool) -> String {
        let mut out = String::new();
        // Where the part that is shown now starts, `None` inside a comment
        let mut from = (!self.comment).then_some(0);
        self.read(html, inline, |edge| match from.take() {
            Some(start) => out.push_str(&html[start..edge]),
            None => from = Some(edge),
        });
        if let Some(start) = from {
            out.push_str(&html[start..]);
        }
        out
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

/// GitHub's anchor for the text of a heading, before a repeated one is numbered.
pub fn slug(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|&c| matches!(c, ' ' | '-' | '_') || is_letter_number_or_mark(c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The level and the text of the heading `line` is, without a closing run of `#`, or `None` when it is none. Every
/// check that looks for a heading (the sections of a document, the dates of the log, the anchors) reads it here.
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

/// The section of `text` under the heading whose anchor is `anchor`, as a slice of `text` as it is written, or `None`
/// when no heading has that anchor. The headings are the ones [`anchors`] reads.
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

/// `(text, target)` for every link of `text` that a reader of the rendered page can follow, in order, an `href` in
/// HTML among them with no text. Inline code in the text of a link keeps its backticks.
///
/// A reference link is read when its definition is in `text`. One defined elsewhere in the document is not seen.
pub fn links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Links whose text is still being read, each with whether it starts in a comment. An image may sit inside a link
    let mut open: Vec<(bool, String, String)> = Vec::new();
    let mut raw = RawHtml::default();
    for event in Parser::new(page(text)) {
        match event {
            Event::Start(Tag::HtmlBlock) => raw.markup = Markup::None,
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                open.push((raw.comment, String::new(), dest_url.into_string()));
            }
            Event::End(TagEnd::Link | TagEnd::Image) => out.extend(
                open.pop()
                    .filter(|(hidden, ..)| !hidden)
                    .map(|(_, text, target)| (text, target)),
            ),
            Event::Text(shown) => {
                if let Some((_, text, _)) = open.last_mut() {
                    text.push_str(&shown);
                }
            }
            Event::Code(code) => {
                if let Some((_, text, _)) = open.last_mut() {
                    text.push_str(&format!("`{code}`"));
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, text, _)) = open.last_mut() {
                    text.push(' ');
                }
            }
            Event::Html(ref html) | Event::InlineHtml(ref html) => {
                let inline = matches!(event, Event::InlineHtml(_));
                out.extend(
                    HREF.captures_iter(&raw.shown(html, inline))
                        .filter_map(|caps| caps.get(1).or(caps.get(2)))
                        .map(|target| (String::new(), target.as_str().to_string())),
                );
            }
            _ => {}
        }
    }
    out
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
# Read: a comment not closed in its paragraph opens none
--> text

<!-- a comment that starts its line
# Hidden: inside it
--> text

# Shown after a comment

```
# Hidden: an unclosed fence runs to the end
";
        let expected: HashSet<String> = [
            "shown",
            "shown-after-inline-code",
            "shown-after-a-comment-opener-inside-code",
            "read-a-comment-not-closed-in-its-paragraph-opens-none",
            "shown-after-a-comment",
        ]
        .map(String::from)
        .into();
        assert_eq!(anchors(text), expected);
        assert_eq!(visible("a <!-- b --> c\n<!--\nd\n-->\ne\n"), "a  c\n\ne\n");
        // A comment that ends on a line may be followed by one that opens there and ends on a later one
        assert_eq!(visible("a <!--\nb --> c <!--\nd --> e\n"), "a  c  e\n");
    }

    /// Ways of writing `<!--` above, or around, a heading, each with what GitHub's renderer showed on 2026-12-29: the
    /// heading below the form, and the one inside it where it has one. A parser update that drifts from GitHub fails
    /// here
    const COMMENTS_SEEN_ON_GITHUB: &[(&str, &str)] = &[
        ("text", "read"),
        ("a <!-- b --> c", "read"),
        ("<!--\n\n## inner day\n\n-->", "read, inside hidden"),
        ("<!-- open", "hidden"),
        ("`<!--` opens a comment", "read"),
        ("`<!-- x` opens a comment", "read"),
        ("``<!--`` opens a comment", "read"),
        ("`` ` <!-- `` holds a backtick", "read"),
        ("`<!-- x -->` is a comment", "read"),
        ("`<!--` opens and `-->` closes", "read"),
        ("one `code\n<!-- two` three", "hidden"),
        ("* **x**\n  * `<!--` opens a comment", "read"),
        ("| a |\n|---|\n| `<!--` |", "read"),
        ("**`<!--`** opens a comment", "read"),
        ("[`<!--`](https://example.com)", "read"),
        ("### `<!--`", "read"),
        ("text\n\n    <!-- code", "read"),
        ("```\n<!--\n```", "read"),
        ("* x\n\n  ```\n  <!--\n  ```", "read"),
        ("one ` two <!-- three", "read"),
        ("`a` <!-- b", "read"),
        ("one ` two <!-- `` three", "read"),
        ("\\`<!--\\` x", "read"),
        ("text <!-- open", "read"),
        (
            "text <!-- open\n\n## inner day\n\n--> x",
            "read, inside read",
        ),
        ("text <!-- open\nand --> x", "read"),
        ("<!-- a `-->` b", "read"),
        ("<!-- a ` b --> `<!--` c", "hidden"),
        (
            "<div>\n<!-- open\n\n## inner day\n\n-->\n</div>",
            "hidden, inside hidden",
        ),
        ("<div>\n<!-- open\n\ntext\n</div>", "hidden"),
        ("<details>\n<!-- open\n\n</details>", "hidden"),
        ("* <!-- open", "hidden"),
        (
            "* <!-- open\n\n## inner day\n\n-->",
            "hidden, inside hidden",
        ),
        ("* x\n\n  <!-- open", "hidden"),
        ("* <!-- a --> b", "read"),
        ("> <!-- open", "hidden"),
        (
            "> <!-- open\n\n## inner day\n\n-->",
            "hidden, inside hidden",
        ),
        ("* a\n  * b\n    * <!-- open", "hidden"),
        ("* **x**: <!-- open", "read"),
        ("| a |\n|---|\n| <!-- open |", "read"),
        ("| a |\n|---|\n| <!-- b --> |", "read"),
        ("<!--> x", "read"),
        ("<!---> x", "read"),
        ("x <!-- a -- b --> y", "read"),
        ("x <!--> y", "read"),
        ("x <a title=\"<!--\">y</a>", "read"),
        ("<div title=\"<!--\">\ny\n</div>", "read"),
        ("<pre>\n<!-- open\n</pre>", "hidden"),
        ("<script>\n<!-- open\n</script>", "hidden"),
        ("<![CDATA[ <!-- ]]>", "read"),
        ("<?x <!-- ?>", "read"),
        ("### a <!-- b --> c", "read"),
        ("### a <!-- b", "read"),
        ("[x](https://example.com \"<!--\")", "read"),
        ("[x]: https://example.com \"<!--\"\n\n[x]", "read"),
        ("![<!--](https://example.com/a.png)", "read"),
        ("<https://example.com/<!-->", "read"),
        ("text\n    <!-- open", "read"),
        ("   <!-- open", "hidden"),
        ("\t<!-- open", "read"),
        ("<!-- a\n--> ## inner day", "read, inside hidden"),
        ("<!-- a -->\n## inner day", "read, inside read"),
        ("<!-- a --> b <!-- c", "hidden"),
        ("x <!-- a --> b <!-- c", "read"),
        (
            "<!--\n```\n-->\n\n## inner day\n\n```",
            "hidden, inside read",
        ),
        ("* a\n  * b\n\n    ```\n    <!-- open\n    ```", "read"),
        ("``` <!--\nx\n```", "read"),
        ("x[^1]\n\n[^1]: <!-- open", "read"),
        ("$`<!--`$", "read"),
        ("&lt;!-- open", "read"),
        ("\\<!-- open", "read"),
        ("<!-- `a --> b` c", "read"),
        ("one ` two\n\nthree <!-- four ` five", "read"),
        ("* <!----!>", "read"),
        ("* <!---!>", "hidden"),
        ("* <!--!>", "hidden"),
        ("* <!-- note --!>", "read"),
        ("* <!-- a --!> b --> c", "read"),
        ("* <!-- a ---!>", "read"),
        ("* <!-- a -- !>", "hidden"),
        ("> <!-- note --!>", "read"),
        ("<div>\n<!-- a --!>\n</div>", "read"),
        ("x <!-- a --!> b --> c", "read"),
    ];

    #[test]
    fn a_comment_hides_what_it_hides_on_github() {
        // The one form read otherwise: what follows the end of a comment on its line is raw HTML, which is read as
        // Markdown here, so it is a heading where GitHub shows text
        const HEADING_IN_RAW_HTML: &str = "<!-- a\n--> ## inner day";
        for (form, github) in COMMENTS_SEEN_ON_GITHUB {
            let text = format!("## 2026-12-25\n\n{form}\n\n## not a day\n\n");
            let found = anchors(&text);
            let seen = |anchor: &str| {
                if found.contains(anchor) {
                    "read"
                } else {
                    "hidden"
                }
            };
            let mut shown = seen("not-a-day").to_string();
            if form.contains("inner day") {
                shown = format!("{shown}, inside {}", seen("inner-day"));
            }
            let expected = if *form == HEADING_IN_RAW_HTML {
                "read, inside read"
            } else {
                github
            };
            assert_eq!(shown, expected, "{form:?}");
        }
    }

    #[test]
    fn what_is_shown_around_a_comment_keeps_its_bytes_and_line_breaks() {
        for (text, shown) in [
            // Characters of more than one byte beside a comment, CRLF, and no line break at the end
            (
                "あ<!-- い -->う\r\n<!--\r\nえ\r\n-->お\r\nか <!-- き -->く",
                "あう\r\nお\r\nか く",
            ),
            // A byte order mark is no part of the page, so the comment after it starts the line
            ("\u{feff}<!--\n# H\n\n-->\n# S\n", "\u{feff}\n# S\n"),
            // What stands before a comment that nothing closes is shown, and nothing after it
            ("a\n<div>\nb <!-- c\nd\n", "a\n<div>\nb "),
            ("a\n\n<!-- b\n\nc\n", "a\n\n"),
            // A fence as raw HTML holds it opens a comment there
            ("<div>\n```\n<!--\n```\n\nx\n-->\n", "<div>\n"),
            // Each end whole, and the first one there is
            ("x <!-- a --!> b --> c\n", "x  b --> c\n"),
            ("<!-- a --> b <!-- c -->\n", " b \n"),
        ] {
            assert_eq!(visible(text), shown, "{text:?}");
        }
    }

    #[test]
    fn a_section_below_a_comment_starts_at_its_own_heading() {
        let text = "# あ\r\n\r\n<!--\r\n# x\r\n-->い <!-- う -->\r\n\r\n# B\r\nb\r\n<!-- c\r\n-->\r\n# D\r\n";
        assert_eq!(section(text, "b"), Some("# B\r\nb\r\n<!-- c\r\n-->"));
        assert_eq!(section(text, "d"), Some("# D"));
        // A heading on the line a comment ends on starts where the comment's first line does
        let joined = "# A\n\nx\n\n<!-- a\n--> # B\ny\n";
        assert_eq!(section(joined, "a"), Some("# A\n\nx"));
        assert_eq!(section(joined, "b"), Some("<!-- a\n--> # B\ny"));
    }

    #[test]
    fn a_tag_in_a_paragraph_closes_a_comment_a_block_left_open() {
        let text = "<div>\n<!-- a\n\nx <a title=\"-->\">y</a>\n\n## h\n";
        assert_eq!(anchors(text), HashSet::from(["h".to_string()]));
    }

    #[test]
    fn a_tag_that_a_block_leaves_open_holds_no_opener_of_a_later_block() {
        // The text between is rendered as tags, whose `>` ends the one left open
        assert_eq!(anchors("<div\n\ntext\n\n<!--\n\n## h\n"), HashSet::new());
        assert_eq!(
            links("<div\n\ntext\n\n<!-- <a href=\"x.md\">x</a> -->\n"),
            []
        );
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
    fn a_comment_of_the_links_is_the_comment_of_the_page() {
        let text = concat!(
            // None of these opens a comment
            "`<!--` [code](code.md)\n\n",
            "text <!-- [paragraph](paragraph.md)\n\n",
            "<a title=\"<!--\">x</a> [attribute](attribute.md)\n\n",
            // One that a block leaves open hides until raw HTML closes it, which no text does
            "<div>\n<!-- open\n\n[hidden](hidden.md) <b>x</b> <https://example.com>\n\n",
            "--> [also hidden](also.md)\n\n",
            "<!-- end --> <a href=\"after-end.md\">a</a>\n\n",
            "[after](after.md)\n\n",
            // Inside a paragraph, an inline comment closes one too
            "* <!-- open\n\ntext <!-- x --> [closed](closed.md)\n\n",
            // A tag over lines of a quote, with the `<!--` in the value of its attribute
            "> text <a\n> title=\"<!--\">y</a> [quoted](quoted.md)\n",
        );
        let targets: Vec<String> = links(text).into_iter().map(|(_, target)| target).collect();
        assert_eq!(
            targets,
            [
                "code.md",
                "paragraph.md",
                "attribute.md",
                "after-end.md",
                "after.md",
                "closed.md",
                "quoted.md"
            ]
        );
        assert_eq!(
            anchors("> text <a\n> title=\"<!--\">y</a>\n\n# H\n").len(),
            1
        );
        // A byte order mark keeps no comment from being one
        assert_eq!(links("\u{feff}<!--\n\n[x](x.md)\n-->\n"), []);
    }

    #[test]
    fn what_a_block_of_raw_html_holds_opens_a_comment_as_a_browser_reads_it() {
        for (html, hidden) in [
            // In the value of an attribute, over lines too
            ("<div\ntitle=\"<!--\">\n", false),
            ("<div title='a>b <!--'>\n", false),
            ("<div data-x = \"<!--\">\n", false),
            // A quote that starts no value is a character of the tag, which its `>` ends
            ("<div a'>\n<!--\n", true),
            ("<div a=b\"> <!--\n", true),
            // What a browser reads up to the next `>`
            ("<!DOCTYPE <!-- >\n", false),
            ("<div>\n</ <!-- >\n", false),
            ("<![CDATA[ <!-- ]]>\n", false),
            ("<?x <!-- ?>\n", false),
            // An end tag has attributes too
            ("<div>\n</b title=\"> <!--\">\n", false),
            // A `<` that starts nothing
            ("<div>\na < b <!--\n", true),
            ("<div>\n</b> <!--\n", true),
        ] {
            assert_eq!(holds_comment(html), hidden, "{html:?}");
        }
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
