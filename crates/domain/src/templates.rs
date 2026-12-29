//! Server-side templates, the views of a Python project with screens that the server renders: the references between
//! template files, and the template languages they are read as.
//!
//! The libraries' syntax is known here and in the layout (`[templates]` in `layers/python.toml`), which names each
//! language with its versions. What a project asks for is read from the requirements of its manifest.
//!
//! The rule: "Views that are templates" in SPECIFICATION.md.

use crate::dependencies::python::normalize;
use crate::layers::{TemplateLanguage, Templates};
use crate::python_requirements::{Requirement, requirements};

/// The tags a layout may name: every tag Rotproof reads a reference from.
pub const TAGS: [&str; 4] = ["extends", "include", "import", "from"];

/// A template's reference to another template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// Counted from 1: the line the tag begins on
    pub line: usize,
    /// The tag, one of [`TAGS`]
    pub tag: String,
    /// The name of the template as written, a path in the loader's directory
    pub target: String,
}

impl Reference {
    /// What the reference does, as a finding says it: "extends", "includes", "imports".
    pub fn verb(&self) -> &'static str {
        match self.tag.as_str() {
            "extends" => "extends",
            "include" => "includes",
            _ => "imports",
        }
    }
}

/// The references in the text of a template, in the order they are written, of the tags `tags`.
pub fn references(text: &str, tags: &[&str]) -> Vec<Reference> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(rel) = text[at..].find('{') {
        let open = at + rel;
        match text.as_bytes().get(open + 1) {
            Some(b'#') => {
                at = text[open + 2..]
                    .find("#}")
                    .map_or(text.len(), |end| open + 2 + end + 2);
            }
            Some(b'%') => {
                let Some(end) = text[open + 2..].find("%}") else {
                    break;
                };
                let (name, rest) = split_tag(&text[open + 2..open + 2 + end]);
                at = open + 2 + end + 2;
                if matches!(name, "raw" | "verbatim" | "comment") {
                    at = after_block(text, at, &format!("end{name}"));
                } else if tags.contains(&name)
                    && let Some(target) = target_of(name, rest)
                {
                    found.push(Reference {
                        line: 1 + text[..open].matches('\n').count(),
                        tag: name.to_string(),
                        target,
                    });
                }
            }
            _ => at = open + 1,
        }
    }
    found
}

/// The offset after the tag named `end` that closes a block opened before `from`, or the end of the text.
fn after_block(text: &str, from: usize, end: &str) -> usize {
    let mut at = from;
    while let Some(rel) = text[at..].find("{%") {
        let open = at + rel;
        let Some(close) = text[open + 2..].find("%}") else {
            return text.len();
        };
        at = open + 2 + close + 2;
        if split_tag(&text[open + 2..open + 2 + close]).0 == end {
            return at;
        }
    }
    text.len()
}

/// The name of the tag a `{% ... %}` holds and what follows it, without the signs that trim white space (`-`, `+`).
fn split_tag(body: &str) -> (&str, &str) {
    let body = body.strip_prefix(['-', '+']).unwrap_or(body);
    let body = body.strip_suffix('-').unwrap_or(body).trim();
    let end = body
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(body.len());
    let (name, rest) = body.split_at(end);
    (name, rest.trim_start())
}

/// The name of the template a tag refers to, when it is a literal and nothing else names a template: what may follow
/// is what the tag takes of its own (`ignore missing`, `with`, `only`, `as`, `import`).
fn target_of(tag: &str, rest: &str) -> Option<String> {
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let inner = &rest[1..];
    let end = inner.find(quote)?;
    let (name, after) = (&inner[..end], &inner[end + 1..]);
    if name.is_empty()
        || name.contains('\\')
        || !(after.is_empty() || after.starts_with(char::is_whitespace))
    {
        return None;
    }
    let word = after.split_whitespace().next();
    let follows = match tag {
        "extends" => word.is_none(),
        "include" => word.is_none_or(|w| matches!(w, "ignore" | "with" | "without" | "only")),
        "import" => word == Some("as"),
        "from" => word == Some("import"),
        _ => false,
    };
    follows.then(|| name.to_string())
}

/// The path from the loader's directory of the file that `language` reads the name `target` of the tag `tag` as,
/// written by a template in the directory `dir` of it: `None` when it names no template of the project. `.` and empty
/// parts are dropped.
pub fn path_of(language: &TemplateLanguage, tag: &str, target: &str, dir: &str) -> Option<String> {
    let target = match target.split_once('#') {
        Some((name, _)) if language.parts_in.iter().any(|t| t == tag) => name,
        _ => target,
    };
    if target.starts_with('/') || target.contains('\\') {
        return None;
    }
    let from_here =
        language.resolves_dots && (target.starts_with("./") || target.starts_with("../"));
    let start = if from_here { dir } else { "" };
    let mut parts: Vec<&str> = start.split('/').filter(|part| !part.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            // A name that climbs above the loader's directory names nothing
            ".." if language.resolves_dots => {
                parts.pop()?;
            }
            ".." => return None,
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// What the template languages of a layout say of the references: how they are read, as the check says it on every
/// run ("Jinja2 3 and Django 5/6").
pub fn read_as(templates: &Templates) -> String {
    let named: Vec<String> = templates.languages.iter().map(named).collect();
    named.join(" and ")
}

/// A language with its versions: "Django 5/6".
fn named(language: &TemplateLanguage) -> String {
    let versions: Vec<String> = language.versions.iter().map(u64::to_string).collect();
    format!("{} {}", language.name, versions.join("/"))
}

/// The languages the references of one unit are read as, from the manifest of its package.
#[derive(Debug)]
pub struct Reading<'a> {
    /// The languages the references are read as
    pub read: Vec<&'a TemplateLanguage>,
    /// The languages that are not, as named with their versions, each with why: what the manifest asks for
    pub left: Vec<(String, String)>,
}

/// What `rotproof check` says of the templates on every run: how the references are read, and for which unit they are
/// not, in whole or for a language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Premise {
    /// The languages and versions the references are read as: [`read_as`]
    pub read_as: String,
    /// One line for each unit that is not read as every language, from [`Reading::not_judged`]
    pub not_judged: Vec<String>,
}

impl Reading<'_> {
    /// What to say of the unit named `unit` ("" for the implicit unit) when some language is left: that its references
    /// are not judged when none is read, and as which language they are not read otherwise, with why. `None` when
    /// every language is read.
    pub fn not_judged(&self, unit: &str) -> Option<String> {
        if self.left.is_empty() {
            return None;
        }
        let of = if unit.is_empty() {
            String::new()
        } else {
            format!("unit {unit}: ")
        };
        let names: Vec<&str> = self.left.iter().map(|(name, _)| name.as_str()).collect();
        let why: Vec<&str> = self.left.iter().map(|(_, why)| why.as_str()).collect();
        let what = if self.read.is_empty() {
            "are not judged".to_string()
        } else {
            format!("are not read as {}", names.join(" and "))
        };
        Some(format!("{of}references {what}: {}", why.join("; ")))
    }

    /// The tags of every language read, without repeats, in the order the layout names them.
    pub fn tags(&self) -> Vec<&str> {
        let mut tags: Vec<&str> = Vec::new();
        for tag in self.read.iter().flat_map(|language| &language.tags) {
            if !tags.contains(&tag.as_str()) {
                tags.push(tag);
            }
        }
        tags
    }
}

/// The languages of `templates` a project's references are read as, given the text of the manifest of its package
/// (`None` when it has none), which is named `manifest` in the reasons.
pub fn reading<'a>(templates: &'a Templates, manifest: &str, text: Option<&str>) -> Reading<'a> {
    let requirements = match text.map(requirements) {
        None => Ok(Vec::new()),
        Some(read) => read,
    };
    let mut reading = Reading {
        read: Vec::new(),
        left: Vec::new(),
    };
    for language in &templates.languages {
        let asked = match &requirements {
            Ok(requirements) => asked_of(language, requirements),
            Err(why) => Asked::Broken(why.clone()),
        };
        let why = match asked {
            Asked::Read => {
                reading.read.push(language);
                continue;
            }
            Asked::Outside(asks) => format!(
                "{manifest} asks for {}, which is not {}",
                asks.join(", "),
                named(language)
            ),
            Asked::Unreadable(asks) => format!(
                "{manifest} asks for {}, which Rotproof cannot read as a version of {}",
                asks.join(", "),
                language.name
            ),
            Asked::Broken(why) => format!(
                "{manifest} cannot be read ({why}), so the version of {} it asks for is not known",
                language.name
            ),
        };
        reading.left.push((named(language), why));
    }
    reading
}

/// What a manifest says of the package of a language.
enum Asked {
    /// It asks for no version outside the language's, or does not name the package
    Read,
    /// It asks only for versions outside it: each requirement as written
    Outside(Vec<String>),
    /// It asks in a form that cannot be read as a version
    Unreadable(Vec<String>),
    /// The manifest cannot be read at all
    Broken(String),
}

fn asked_of(language: &TemplateLanguage, requirements: &[Requirement]) -> Asked {
    let package = normalize(&language.package);
    let mut outside = Vec::new();
    let mut unreadable = Vec::new();
    for requirement in requirements.iter().filter(|r| r.name == package) {
        match requirement.holds_any(&language.versions) {
            Some(true) => return Asked::Read,
            Some(false) => outside.push(requirement.text.clone()),
            None => unreadable.push(requirement.text.clone()),
        }
    }
    outside.dedup();
    unreadable.dedup();
    if !unreadable.is_empty() {
        Asked::Unreadable(unreadable)
    } else if !outside.is_empty() {
        Asked::Outside(outside)
    } else {
        Asked::Read
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::layout;

    fn read(text: &str) -> Vec<(String, String, usize)> {
        references(text, &TAGS)
            .into_iter()
            .map(|r| (r.tag, r.target, r.line))
            .collect()
    }

    fn one(tag: &str, target: &str, line: usize) -> (String, String, usize) {
        (tag.to_string(), target.to_string(), line)
    }

    #[test]
    fn a_tag_that_names_a_template_with_a_literal_is_a_reference() {
        let text = "{% extends \"templates/base.html\" %}\n\
                    {%- include 'organisms/nav.html' ignore missing with context -%}\n\
                    {% import \"atoms/forms.html\" as forms %}\n\
                    {%+ from \"atoms/macros.html\" import button, link %}\n\
                    {% include \"atoms/x.html\" only %}\n";
        assert_eq!(
            read(text),
            [
                one("extends", "templates/base.html", 1),
                one("include", "organisms/nav.html", 2),
                one("import", "atoms/forms.html", 3),
                one("from", "atoms/macros.html", 4),
                one("include", "atoms/x.html", 5),
            ]
        );
    }

    #[test]
    fn a_name_built_at_run_time_is_not_seen() {
        let text = "{% extends layout %}{% include \"a\" ~ b %}{% include [\"a.html\", \"b.html\"] %}\n\
                    {% extends \"a.html\" if wide else \"b.html\" %}{% include name %}\n\
                    {% from \"x.html\" %}{% include \"\" %}{% include \"a\\b.html\" %}{% load static %}\n\
                    {% include \"a.html\"x %}";
        assert_eq!(read(text), []);
    }

    #[test]
    fn what_is_written_inside_a_comment_or_a_block_that_is_not_read_is_no_tag() {
        let text = "{# {% include \"a.html\" %} #}\n\
                    {% raw %}{% include \"b.html\" %}{% endraw %}\n\
                    {% verbatim %}{% extends \"c.html\" %}{% endverbatim %}\n\
                    {% comment \"why\" %}{% include \"d.html\" %}{% endcomment %}\n\
                    {% include \"e.html\" %}\n";
        assert_eq!(read(text), [one("include", "e.html", 5)]);
        // A comment or a block that is never closed ends the text
        assert_eq!(read("{# {% include \"a.html\" %}"), []);
        assert_eq!(read("{% raw %}{% include \"a.html\" %}"), []);
        assert_eq!(read("{% include \"a.html\" "), []);
    }

    #[test]
    fn only_the_tags_a_language_has_are_read() {
        let text = "{% import \"a.html\" as a %}{% include \"b.html\" %}";
        let tags = ["extends", "include"];
        let found: Vec<String> = references(text, &tags)
            .into_iter()
            .map(|r| r.target)
            .collect();
        assert_eq!(found, ["b.html"]);
    }

    #[test]
    fn a_name_is_read_as_each_language_reads_it() {
        let templates = languages();
        let [jinja, django] = &templates.languages[..] else {
            panic!("two languages")
        };
        // The name, what Jinja reads and what Django reads, written by a template in `atoms/forms`
        let names = [
            ("atoms/a.html", Some("atoms/a.html"), Some("atoms/a.html")),
            (
                "atoms//./a.html",
                Some("atoms/a.html"),
                Some("atoms/a.html"),
            ),
            ("./a.html", Some("a.html"), Some("atoms/forms/a.html")),
            ("../a.html", None, Some("atoms/a.html")),
            ("./../../a.html", None, Some("a.html")),
            ("../../../a.html", None, None),
            ("atoms/../pages/a.html", None, Some("pages/a.html")),
            ("atoms/../../a.html", None, None),
            (".../a.html", Some(".../a.html"), Some(".../a.html")),
            ("a.html#part", Some("a.html#part"), Some("a.html")),
            ("../a.html#part", None, Some("atoms/a.html")),
            ("#part", Some("#part"), None),
            ("/a.html", None, None),
            ("a\\b.html", None, None),
            ("", None, None),
            (".", None, None),
        ];
        for (name, by_jinja, by_django) in names {
            let read = |language| path_of(language, "include", name, "atoms/forms");
            assert_eq!(
                (read(jinja).as_deref(), read(django).as_deref()),
                (by_jinja, by_django),
                "{name}"
            );
        }
        // Only an `include` takes a part of a template
        assert_eq!(
            path_of(django, "extends", "a.html#part", "").as_deref(),
            Some("a.html#part")
        );
    }

    fn languages() -> Templates {
        layout("python", "atomic").unwrap().templates.unwrap()
    }

    #[test]
    fn the_languages_are_named_with_their_versions() {
        assert_eq!(read_as(&languages()), "Jinja2 3 and Django 5/6");
    }

    fn outcome(manifest: &str) -> (Vec<String>, Vec<String>) {
        let templates = languages();
        let reading = reading(&templates, "pyproject.toml", Some(manifest));
        (
            reading.read.iter().map(|l| l.name.clone()).collect(),
            reading.left.into_iter().map(|(_, why)| why).collect(),
        )
    }

    #[test]
    fn a_manifest_that_names_no_package_or_a_version_that_holds_the_languages_leaves_them_read() {
        let templates = languages();
        let read = |r: Reading| r.read.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        for text in [None, Some(""), Some("[project]\nname = \"x\"\n")] {
            let reading = reading(&templates, "pyproject.toml", text);
            assert!(reading.left.is_empty(), "{text:?}");
            assert_eq!(read(reading), ["Jinja2", "Django"]);
        }
        let (read, left) = outcome(
            "[project]\ndependencies = [\"Jinja2>=3\", \"django >= 5.2, < 7 ; python_version >= '3.10'\"]\n",
        );
        assert_eq!(
            (read, left),
            (vec!["Jinja2".into(), "Django".into()], vec![])
        );
        // No upper bound, an extra and a name written otherwise are all the same package
        let (read, _) = outcome("[project]\ndependencies = [\"jinja2[i18n]\", \"Django\"]\n");
        assert_eq!(read, ["Jinja2", "Django"]);
    }

    #[test]
    fn a_manifest_that_asks_for_another_version_leaves_the_language_out_and_says_what_it_asks() {
        let (read, left) = outcome("[project]\ndependencies = [\"jinja2>=4\", \"django\"]\n");
        assert_eq!(read, ["Django"]);
        assert_eq!(
            left,
            ["pyproject.toml asks for jinja2>=4, which is not Jinja2 3"]
        );
        let (read, left) = outcome(
            "[project]\ndependencies = [\"Jinja2<3\"]\n[project.optional-dependencies]\nweb = [\"django>=7\"]\n",
        );
        assert!(read.is_empty());
        assert_eq!(
            left,
            [
                "pyproject.toml asks for Jinja2<3, which is not Jinja2 3",
                "pyproject.toml asks for django>=7, which is not Django 5/6",
            ]
        );
        // One requirement that holds the version is enough, wherever it is: the project ships it
        for manifest in [
            "[project]\ndependencies = [\"jinja2>=3\"]\n[dependency-groups]\ndev = [\"jinja2>=4\", { include-group = \"x\" }]\n",
            "[project]\ndependencies = [\"jinja2>=4\", \"jinja2>=3\"]\n",
            "[project]\ndependencies = [\"jinja2>=4\"]\n[project.optional-dependencies]\nweb = [\"jinja2>=3\"]\n",
            "[project]\ndependencies = [\"jinja2>=4\"]\n[dependency-groups]\ndev = [\"jinja2>=3\"]\n",
        ] {
            let (read, left) = outcome(manifest);
            assert_eq!(read, ["Jinja2", "Django"], "{manifest}");
            assert!(left.is_empty(), "{manifest}: {left:?}");
        }
    }

    #[test]
    fn a_unit_that_is_not_read_as_every_language_is_named_with_why() {
        let templates = languages();
        let said = |manifest: &str, unit: &str| {
            reading(&templates, "pyproject.toml", Some(manifest)).not_judged(unit)
        };
        assert_eq!(said("[project]\n", ""), None);
        assert_eq!(
            said("[project]\ndependencies = [\"jinja2>=4\"]\n", "").unwrap(),
            "references are not read as Jinja2 3: pyproject.toml asks for jinja2>=4, which is not Jinja2 3"
        );
        assert_eq!(
            said(
                "[project]\ndependencies = [\"jinja2>=4\", \"django>=7\"]\n",
                "billing"
            )
            .unwrap(),
            "unit billing: references are not judged: pyproject.toml asks for jinja2>=4, which is not Jinja2 3; \
             pyproject.toml asks for django>=7, which is not Django 5/6"
        );
    }

    #[test]
    fn what_cannot_be_read_as_a_version_is_not_judged_and_said() {
        let (read, left) =
            outcome("[project]\ndependencies = [\"jinja2===3.1\", \"django @ https://x/d.zip\"]\n");
        assert!(read.is_empty());
        assert_eq!(
            left,
            [
                "pyproject.toml asks for jinja2===3.1, which Rotproof cannot read as a version of Jinja2",
                "pyproject.toml asks for django @ https://x/d.zip, which Rotproof cannot read as a version of Django",
            ]
        );
        let (read, left) = outcome("[project\n");
        assert!(read.is_empty());
        assert_eq!(left.len(), 2);
        assert!(
            left[0].starts_with("pyproject.toml cannot be read ("),
            "{left:?}"
        );
    }

    #[test]
    fn every_layout_that_reads_templates_names_the_tags_it_knows() {
        let templates = languages();
        assert!(!templates.extensions.is_empty() && !templates.languages.is_empty());
        for language in &templates.languages {
            assert!(!language.versions.is_empty(), "{}", language.name);
            for tag in &language.tags {
                assert!(TAGS.contains(&tag.as_str()), "{}: {tag}", language.name);
            }
        }
        // The tags of the languages together are every tag there is, so none is read by nothing
        for tag in TAGS {
            assert!(
                templates
                    .languages
                    .iter()
                    .any(|l| l.tags.iter().any(|t| t == tag)),
                "{tag}"
            );
        }
    }
}
