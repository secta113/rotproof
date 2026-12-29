//! The log: the rules of its structure and of its days that `rotproof check` runs on its text, and the entry that
//! `rotproof log` puts into it. Every rule is on text: the day is read from the clock by whoever calls, and the file is
//! read and written by `application`.
//!
//! The rules: "The records" and "The log and its days" in SPECIFICATION.md.

use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;

use crate::markdown::{heading, holds_comment, visible};
use crate::schema::{Time, calendar_day, is_written_as_day};

// `owner/repo#n`, as the guide writes the issue of a task
static ISSUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#[0-9]+$").unwrap());
// A bullet list item, indented by up to 3 spaces as GFM allows
static LIST_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}[*+-](?:[ \t]|$)").unwrap());

/// The latest day it is anywhere at `now`, the day in UTC+14, which a day of the records is checked against.
pub fn latest_day(now: Time) -> NaiveDate {
    (now.naive_utc() + chrono::Duration::hours(14)).date()
}

/// A line for each date heading of the log `text` whose day has not come anywhere at `now` ([`latest_day`]).
pub fn log_days_to_come(text: &str, now: Time) -> Vec<String> {
    let today = latest_day(now);
    let shown = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    visible(text)
        .lines()
        .filter_map(day_of)
        .filter(|day| *day > today)
        .map(|day| {
            format!(
                "log.md: ## {day}, a day that has not come anywhere yet (now {shown}): write the entry under the day \
                 it was written, read from the clock"
            )
        })
        .collect()
}

/// What breaks the structure of the log `text`, in reading order.
///
/// Anything visible that is not the title, a date heading or part of an entry is judged as an entry, so that a log
/// with no date to check does not pass for that.
pub fn log_problems(text: &str) -> Vec<String> {
    let shown = visible(text);
    let mut found = Vec::new();
    let mut last: Option<NaiveDate> = None;
    let dates = shown
        .lines()
        .filter_map(heading)
        .filter(|(level, _)| *level == 2);
    for (_, heading) in dates {
        let Some(day) = date_of(heading) else {
            found.push(format!("not a YYYY-MM-DD date heading: ## {heading}"));
            continue;
        };
        if let Some(previous) = last
            && day >= previous
        {
            found.push(format!(
                "not newest first: ## {heading} comes after ## {previous}"
            ));
        }
        last = Some(day);
    }
    let mut lines = shown
        .lines()
        .filter(|line| !line.trim().is_empty())
        .peekable();
    // The title: a first-level heading on the first line, unless it is a date (an entry one level up)
    lines.next_if(|line| {
        heading(line).is_some_and(|(level, title)| level == 1 && !is_written_as_day(title))
    });
    let (mut in_group, mut in_item) = (false, false);
    for line in lines {
        if let Some((level, _)) = heading(line) {
            in_item = false;
            if level == 2 {
                in_group = true;
            } else {
                found.push(format!(
                    "a heading other than ## YYYY-MM-DD in the log (entries are list items): {}",
                    line.trim()
                ));
            }
        } else if LIST_ITEM.is_match(line) {
            in_item = true;
            if !in_group {
                found.push(format!(
                    "an entry outside a ## YYYY-MM-DD group in the log: {}",
                    line.trim()
                ));
            }
        } else if !(in_item && line.starts_with([' ', '\t'])) {
            found.push(format!(
                "not a list entry under a date in the log: {}",
                line.trim()
            ));
        }
    }
    found
}

/// What one task left behind, as `rotproof log` is given it.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub title: &'a str,
    /// The task's issue, `owner/repo#n`, when it has one
    pub issue: Option<&'a str>,
    /// What went wrong, the cause and the workaround: at least one, and `None` when nothing did
    pub problems: &'a [String],
    /// What to do differently next time, and where it was recorded if it became a rule: at least one
    pub lessons: &'a [String],
}

/// `text` as the one line a field of an entry is, its parts trimmed. `Err` when nothing is left; `what` names the
/// field in the message.
pub fn one_line(what: &str, text: &str) -> Result<String, String> {
    let line = text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.is_empty() {
        return Err(format!(
            "{what} is empty: say what it is, or None when there was nothing to say"
        ));
    }
    Ok(line)
}

/// Put `line`, which holds a value of the field `what`, at the end of the entry `lines`. `Err` when the value opens an
/// HTML comment there, read as the log is read: the same `<!--` is text after a label and a comment where it starts a
/// list item.
fn push(lines: &mut Vec<String>, what: &str, line: String) -> Result<(), String> {
    lines.push(line);
    if holds_comment(&lines.join("\n")) {
        return Err(format!(
            "{what} holds `<!--` where it opens an HTML comment, which no reader of the log sees, and which hides the \
             rest of the log when nothing closes it: write it, and any HTML before it, in backticks, so that it is read \
             as code"
        ));
    }
    Ok(())
}

/// The lines of `entry` as the log holds it, or why a field of it cannot be written.
pub fn entry(entry: &Entry) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let title = format!("* **{}**", one_line("--title", entry.title)?);
    push(&mut lines, "--title", title)?;
    if let Some(issue) = entry.issue {
        let issue = issue.trim();
        if !ISSUE.is_match(issue) {
            return Err(format!(
                "--issue {issue:?} is not owner/repo#n (acme/app#12): the log names an issue so that it can be \
                 searched for"
            ));
        }
        lines.push(format!("  * **Issue**: {issue}"));
    }
    for (label, flag, values) in [
        ("Problems", "--problem", entry.problems),
        ("Lessons", "--lesson", entry.lessons),
    ] {
        let values: Vec<String> = values
            .iter()
            .map(|value| one_line(flag, value))
            .collect::<Result<_, _>>()?;
        match values.as_slice() {
            [] => {
                return Err(format!(
                    "{flag} is needed at least once: write None when there was nothing to say, so that a field left \
                     out is told from one with nothing in it"
                ));
            }
            [only] => push(&mut lines, flag, format!("  * **{label}**: {only}"))?,
            many => {
                lines.push(format!("  * **{label}**:"));
                for value in many {
                    push(&mut lines, flag, format!("    * {value}"))?;
                }
            }
        }
    }
    Ok(lines)
}

/// The day the title of a heading is, when it is written `YYYY-MM-DD` and is a day of the calendar.
fn date_of(title: &str) -> Option<NaiveDate> {
    calendar_day(title)
}

/// The day a line of the log is the heading of, when it is `## YYYY-MM-DD`.
fn day_of(line: &str) -> Option<NaiveDate> {
    match heading(line) {
        Some((2, title)) => date_of(title),
        _ => None,
    }
}

/// The log `text` (as `rotproof check` reads it: every line ending `\n`) with `entry` put in under the heading of
/// `day`, which is made when there is none. `Err`, with nothing to write, when no place for the entry can be told, or
/// the result would break a rule the log kept.
pub fn inserted(text: &str, day: NaiveDate, entry: &[String]) -> Result<String, String> {
    let body = text.trim_end_matches('\n');
    let lines: Vec<&str> = if body.is_empty() {
        Vec::new()
    } else {
        body.split('\n').collect()
    };
    let days: Vec<(usize, NaiveDate)> = lines
        .iter()
        .enumerate()
        .filter_map(|(at, line)| day_of(line).map(|found| (at, found)))
        .collect();
    let shown = visible(text).lines().filter_map(day_of).count();
    if shown != days.len() {
        return Err(
            "a date heading of the log sits in an HTML comment or a code block (a comment left open in a list item, a \
             quote or a <div> runs on past it: look above for its <!--), so where the entry goes cannot be told: take it \
             out of there, or write the entry by hand"
                .into(),
        );
    }
    let new: Vec<&str> = entry.iter().map(String::as_str).collect();
    let mut out: Vec<&str> = Vec::new();
    let heading_of_day = format!("## {day}");
    if let Some(&(at, _)) = days.iter().find(|(_, found)| *found == day) {
        // Under the heading of the day, before the entries that are there
        let rest: Vec<&str> = lines[at + 1..]
            .iter()
            .copied()
            .skip_while(|line| line.trim().is_empty())
            .collect();
        out.extend(&lines[..=at]);
        out.push("");
        out.extend(&new);
        if !rest.is_empty() {
            out.push("");
        }
        out.extend(rest);
    } else {
        // A new heading, where the days stay newest first
        let at = days
            .iter()
            .find(|(_, found)| *found < day)
            .map_or(lines.len(), |(at, _)| *at);
        let mut head = &lines[..at];
        while let Some((last, above)) = head.split_last() {
            if !last.trim().is_empty() {
                break;
            }
            head = above;
        }
        out.extend(head);
        if !head.is_empty() {
            out.push("");
        }
        out.push(&heading_of_day);
        out.push("");
        out.extend(&new);
        if at < lines.len() {
            out.push("");
            out.extend(&lines[at..]);
        }
    }
    let written = format!("{}\n", out.join("\n"));
    let before = log_problems(text);
    let broken: Vec<String> = log_problems(&written)
        .into_iter()
        .filter(|problem| !before.contains(problem))
        .collect();
    if !broken.is_empty() {
        return Err(format!(
            "the entry would break the log, so nothing is written: {}",
            broken.join("; ")
        ));
    }
    let first = entry.first().map_or("", String::as_str);
    if !visible(&written).lines().any(|line| line == first) {
        return Err(
            "the entry would sit where a reader does not see it (in an HTML comment or a code block of the log), so \
             nothing is written"
                .into(),
        );
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, TimeZone};

    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn the_latest_day_is_the_day_in_utc_plus_14() {
        let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
        // 08:00 in Tokyo is 23:00 of the day before in UTC, and already the same day in UTC+14
        let morning = tokyo.with_ymd_and_hms(2026, 10, 28, 8, 0, 0).unwrap();
        assert_eq!(
            latest_day(morning),
            NaiveDate::from_ymd_opt(2026, 10, 28).unwrap()
        );
        let evening = tokyo.with_ymd_and_hms(2026, 10, 28, 19, 0, 0).unwrap();
        assert_eq!(
            latest_day(evening),
            NaiveDate::from_ymd_opt(2026, 10, 29).unwrap()
        );
    }

    #[test]
    fn a_log_day_that_has_not_come_is_named() {
        let log = "# Log\n\n## 2026-10-29\n\n* **B**\n\n## 2026-10-28\n\n* **A**\n\n<!--\n## 2026-12-01\n-->\n\n### 2026-12-02\n";
        let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
        // 2026-10-29 comes in UTC+14 at 10:00 UTC on 10-28, 19:00 in Tokyo. A heading in a comment, or at another
        // level, is no date of the log
        let found = log_days_to_come(
            log,
            tokyo.with_ymd_and_hms(2026, 10, 28, 18, 59, 59).unwrap(),
        );
        assert_eq!(
            found,
            [
                "log.md: ## 2026-10-29, a day that has not come anywhere yet (now 2026-10-28T18:59:59+09:00): write \
              the entry under the day it was written, read from the clock"
            ]
        );
        let come = log_days_to_come(log, tokyo.with_ymd_and_hms(2026, 10, 28, 19, 0, 0).unwrap());
        assert_eq!(come, Vec::<String>::new());
    }

    #[test]
    fn the_log_structure_is_checked() {
        let good = [
            (
                "entries",
                "# Log\n\n<!--\n## YYYY-MM-DD\n-->\n\n## 2026-10-02\n\n* **b**\n  * **Branch**: main\n    wrapped\n\n## 2026-10-01\n\n- a\n\n  more of a\n\n```\n## x\n```\n",
            ),
            // A new repository has no entries yet: the title and the format guide, or nothing at all
            (
                "only the title and the guide",
                "# Log\n\n<!--\n### <Task name>\n-->\n",
            ),
            ("empty", ""),
            // GitHub shows these as the same heading
            (
                "a date heading with spaces around it",
                "  ## 2026-10-02 \n\n## 2026-10-01 ##\n",
            ),
            ("an indented title", " # Log\n"),
        ];
        for (name, text) in good {
            assert_eq!(log_problems(text), Vec::<String>::new(), "{name}");
        }
        let bad = [
            ("task on the date line", "## 2026-10-01 a task\n"),
            ("not a real date", "## 2026-13-01\n"),
            ("oldest first", "## 2026-10-01\n\n## 2026-10-02\n"),
            ("same date twice", "## 2026-10-01\n\n## 2026-10-01\n"),
            ("digits of another script", "## ２０２６-10-01\n"),
            // The floor: text under the title means entries, and entries sit under a date
            ("text without a date", "# Log\n\nNo headings, just text.\n"),
            ("dates one level up", "# Log\n\n# 2026-10-02\n\n* a\n"),
            // OKF 0.2 (section 9): entries are a flat list under the dates, not sections
            (
                "a task heading",
                "## 2026-10-02\n\n### a task\n\n- **Branch**: main\n",
            ),
            (
                "a paragraph under a date",
                "## 2026-10-02\n\nDid something.\n",
            ),
            (
                "an entry before the first date",
                "# Log\n\n* early\n\n## 2026-10-02\n\n* a\n",
            ),
            ("dates one level down", "# Log\n\n### 2026-10-02\n"),
            ("a date for the title", "# 2026-10-02\n"),
            // GFM lets a heading be indented by up to 3 spaces
            (
                "an indented date heading out of order",
                "## 2026-10-01\n\n  ## 2026-10-02\n",
            ),
            (
                "an indented heading that is not a date",
                "## 2026-10-02\n\n   ## not a date\n",
            ),
        ];
        let passed: Vec<&str> = bad
            .iter()
            .filter(|(_, text)| log_problems(text).is_empty())
            .map(|(name, _)| *name)
            .collect();
        assert!(passed.is_empty(), "passed: {passed:?}");
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn lines(title: &str) -> Vec<String> {
        strings(&[
            &format!("* **{title}**"),
            "  * **Problems**: None",
            "  * **Lessons**: L",
        ])
    }

    fn of(issue: Option<&str>, problems: &[&str], lessons: &[&str]) -> Result<Vec<String>, String> {
        entry(&Entry {
            title: "Task",
            issue,
            problems: &strings(problems),
            lessons: &strings(lessons),
        })
    }

    #[test]
    fn an_entry_has_the_fields_the_guide_gives_and_a_list_for_a_field_given_twice() {
        assert_eq!(
            of(Some("acme/app#12"), &["P"], &["L"]).unwrap(),
            [
                "* **Task**",
                "  * **Issue**: acme/app#12",
                "  * **Problems**: P",
                "  * **Lessons**: L"
            ]
        );
        assert_eq!(
            of(None, &["None"], &["a", "b"]).unwrap(),
            [
                "* **Task**",
                "  * **Problems**: None",
                "  * **Lessons**:",
                "    * a",
                "    * b"
            ]
        );
    }

    #[test]
    fn what_cannot_be_an_entry_is_refused_with_the_flag_to_change() {
        for (issue, problems, lessons, says) in [
            (None, vec![], vec!["L"], "--problem is needed"),
            (None, vec!["P"], vec![], "--lesson is needed"),
            (None, vec![""], vec!["L"], "--problem is empty"),
            (None, vec!["P"], vec!["  \n "], "--lesson is empty"),
            (
                None,
                vec!["a <!-- b --> c"],
                vec!["L"],
                "--problem holds `<!--`",
            ),
            (
                None,
                vec!["<!---> c <!-- d -->"],
                vec!["L"],
                "--problem holds `<!--`",
            ),
            // A value of several starts a list item, where `<!--` opens a comment with nothing to close it
            (
                None,
                vec!["P", "<!-- x"],
                vec!["L"],
                "--problem holds `<!--`",
            ),
            (
                None,
                vec!["P"],
                vec!["<pre><!-- x", "L"],
                "--lesson holds `<!--`",
            ),
            (
                None,
                vec!["P"],
                vec!["<div><!-- x", "L"],
                "--lesson holds `<!--`",
            ),
            (Some("12"), vec!["P"], vec!["L"], "--issue"),
            (Some("#12"), vec!["P"], vec!["L"], "--issue"),
            (Some("a/b#x"), vec!["P"], vec!["L"], "--issue"),
            (Some("a b/c#1"), vec!["P"], vec!["L"], "--issue"),
            (
                Some("https://github.com/a/b/issues/1"),
                vec!["P"],
                vec!["L"],
                "--issue",
            ),
        ] {
            let why = of(issue, &problems, &lessons).unwrap_err();
            assert!(why.contains(says), "{issue:?} {problems:?}: {why}");
        }
        let why = entry(&Entry {
            title: " ",
            issue: None,
            problems: &strings(&["P"]),
            lessons: &strings(&["L"]),
        })
        .unwrap_err();
        assert!(why.contains("--title is empty"), "{why}");
    }

    #[test]
    fn a_comment_in_a_title_is_refused_with_its_flag() {
        let why = entry(&Entry {
            title: "a <!-- b --> c",
            issue: None,
            problems: &strings(&["P"]),
            lessons: &strings(&["L"]),
        })
        .unwrap_err();
        assert!(why.starts_with("--title holds `<!--`"), "{why}");
    }

    #[test]
    fn what_opens_no_comment_where_it_stands_is_written_and_hides_nothing() {
        for (problems, lessons) in [
            // Text after a label, where nothing closes it in the paragraph
            (vec!["a <!-- b"], vec!["<!-- x"]),
            (vec!["`<!--` hid the log"], vec!["`<!-- x -->`"]),
            // Code where a value starts a list item, as the message says to write it
            (
                vec!["P", "`<!-- x`"],
                vec!["a `<!-- b -->` c", "`<div><!-- x`"],
            ),
            (
                vec!["P", "<a title=\"<!--\">x</a>"],
                vec!["a <!-- b", "&lt;!-- x"],
            ),
            // What closes nothing, after what would open
            (vec!["a <!-- b", "c --> d"], vec!["L"]),
        ] {
            let lines = of(None, &problems, &lessons).unwrap();
            let written = inserted(LOG, day("2026-11-16"), &lines).unwrap();
            assert_eq!(log_problems(&written), Vec::<String>::new(), "{written}");
            assert_eq!(visible(&written), written, "{written}");
        }
        // The title is in bold, so `<!--` does not start its item
        let entry = entry(&Entry {
            title: "<!-- x",
            issue: None,
            problems: &strings(&["P"]),
            lessons: &strings(&["L"]),
        });
        assert!(entry.is_ok(), "{entry:?}");
    }

    #[test]
    fn a_line_break_in_a_field_becomes_one_space() {
        assert_eq!(one_line("x", "a\nb").unwrap(), "a b");
        assert_eq!(one_line("x", "a  \r\n  b\n\nc ").unwrap(), "a b c");
        assert_eq!(one_line("x", "  inner  space ").unwrap(), "inner  space");
        // Never a second line of the entry, which would read as a list item or a heading of its own
        let entry = of(None, &["a\n## 2099-01-01\n* x"], &["L"]).unwrap();
        assert_eq!(entry[1], "  * **Problems**: a ## 2099-01-01 * x");
    }

    const LOG: &str = "# Log\n\n## 2026-11-15\n\n* **Old**\n  * **Problems**: None\n  * **Lessons**: L\n\n## 2026-11-10\n\n\
                       * **Older**\n  * **Problems**: None\n  * **Lessons**: L\n";

    #[test]
    fn the_entry_goes_to_the_top_of_the_days_entries_when_the_heading_is_there() {
        let written = inserted(LOG, day("2026-11-15"), &lines("New")).unwrap();
        assert_eq!(
            written,
            "# Log\n\n## 2026-11-15\n\n* **New**\n  * **Problems**: None\n  * **Lessons**: L\n\n* **Old**\n  * \
             **Problems**: None\n  * **Lessons**: L\n\n## 2026-11-10\n\n* **Older**\n  * **Problems**: None\n  * \
             **Lessons**: L\n"
        );
        assert!(log_problems(&written).is_empty());
    }

    #[test]
    fn the_heading_is_made_in_its_place_when_the_day_has_none() {
        // Newest first: above the older day, below a day that is later
        let at_top = inserted(LOG, day("2026-11-16"), &lines("New")).unwrap();
        assert!(
            at_top.starts_with("# Log\n\n## 2026-11-16\n\n* **New**\n  * **Problems**: None\n  * **Lessons**: L\n\n## 2026-11-15\n"),
            "{at_top}"
        );
        let between = inserted(LOG, day("2026-11-12"), &lines("New")).unwrap();
        let (above, below) = between.split_once("## 2026-11-12").unwrap();
        assert!(
            above.ends_with("**Lessons**: L\n\n") && below.ends_with("**Lessons**: L\n"),
            "{between}"
        );
        assert!(
            below.starts_with("\n\n* **New**") || below.starts_with("\n* **New**"),
            "{between}"
        );
        assert!(below.contains("## 2026-11-10"), "{between}");
        let at_end = inserted(LOG, day("2026-11-01"), &lines("New")).unwrap();
        assert!(
            at_end.ends_with(
                "## 2026-11-01\n\n* **New**\n  * **Problems**: None\n  * **Lessons**: L\n"
            ),
            "{at_end}"
        );
        for written in [&at_top, &between, &at_end] {
            assert!(log_problems(written).is_empty(), "{written}");
        }
        // A day later than today (found anywhere else, the check allows it) stays above
        let later = inserted(LOG, day("2026-11-12"), &lines("N")).unwrap();
        assert!(later.find("2026-11-15").unwrap() < later.find("2026-11-12").unwrap());
    }

    #[test]
    fn a_log_with_only_its_title_or_nothing_gets_the_day_and_the_entry() {
        for (text, want) in [
            ("# Log\n", "# Log\n\n## 2026-11-16\n\n"),
            ("# Log\n\n", "# Log\n\n## 2026-11-16\n\n"),
            ("# Log", "# Log\n\n## 2026-11-16\n\n"),
            ("", "## 2026-11-16\n\n"),
            (
                "# Log\n\n<!-- A note. -->\n",
                "# Log\n\n<!-- A note. -->\n\n## 2026-11-16\n\n",
            ),
        ] {
            let written = inserted(text, day("2026-11-16"), &lines("New")).unwrap();
            assert_eq!(
                written,
                format!("{want}* **New**\n  * **Problems**: None\n  * **Lessons**: L\n"),
                "{text:?}"
            );
            assert!(log_problems(&written).is_empty());
        }
    }

    #[test]
    fn a_day_with_a_heading_and_no_entry_is_filled_without_a_stray_blank_line() {
        let written =
            inserted("# Log\n\n## 2026-11-16\n", day("2026-11-16"), &lines("New")).unwrap();
        assert_eq!(
            written,
            "# Log\n\n## 2026-11-16\n\n* **New**\n  * **Problems**: None\n  * **Lessons**: L\n"
        );
    }

    #[test]
    fn a_log_that_breaks_a_rule_already_is_written_as_it_is_but_a_new_break_is_refused() {
        let unordered = "# Log\n\n## 2026-11-01\n\n* **A**\n\n## 2026-11-10\n\n* **B**\n";
        assert!(!log_problems(unordered).is_empty());
        let written = inserted(unordered, day("2026-11-10"), &lines("New")).unwrap();
        assert!(written.contains("* **New**"), "{written}");
        // A heading hidden from the reader leaves no place that can be told
        for hidden in [
            "# Log\n\n<!--\n## 2026-11-16\n-->\n",
            "# Log\n\n```\n## 2026-11-16\n```\n",
        ] {
            let why = inserted(hidden, day("2026-11-16"), &lines("New")).unwrap_err();
            assert!(why.contains("cannot be told"), "{hidden:?}: {why}");
        }
        // A comment that a list item, a quote or a `<div>` leaves open is named, as it is what runs over the heading
        for open in ["* <!-- x", "> <!-- x", "<div>\n<!-- x\n</div>"] {
            let text = format!("# Log\n\n{open}\n\n## 2026-11-16\n");
            let why = inserted(&text, day("2026-11-16"), &lines("New")).unwrap_err();
            assert!(
                why.contains(
                    "a comment left open in a list item, a quote or a <div> runs on past it: look above for its <!--"
                ),
                "{open:?}: {why}"
            );
        }
        // An unclosed comment above the place hides the entry
        let why = inserted("# Log\n\n<!-- open\n", day("2026-11-16"), &lines("New")).unwrap_err();
        assert!(why.contains("does not see it"), "{why}");
    }
}
