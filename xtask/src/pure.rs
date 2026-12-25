//! `domain` calls no port and does no I/O: a rule takes the values a use case in `application` has read, and not even
//! a closure that reads is passed in. The ports are traits in `protocol::outbound`, which `domain` cannot depend on, so
//! the direction check keeps it from naming them; this check keeps the rest: a trait `domain` declares itself, a reader
//! passed in as a function, and I/O.
//!
//! - **Anywhere:** a port taken (every trait of `protocol::outbound`, and every trait `domain` declares, so a new one
//!   is a port from the start), and I/O.
//! - **What `application` can reach:** whether a function passed in reads cannot be told from its type, so what
//!   could carry a reader in is not taken where `application` can pass it: a function or a closure, or an iterator, in
//!   the signature of a `pub` function, a `pub` field, or a `pub` struct, enum or type alias. A private or
//!   `pub(crate)` function is called by `domain` alone, with what `domain` made. A type parameter calls nothing without
//!   a bound, and a bound is read as the forms above. Returning a closure or an iterator is a value going out.
//!
//! Read in the code alone (comments and literals blanked), outside the items under `#[cfg(test)]` and the blocks of the
//! traits themselves, whose methods take ports and return `io::Result` by design. A form is read line by line, as
//! rustfmt writes it; a parser would also see a signature split inside a type, and would still not see what a value
//! does once taken.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use domain::rust::item_end;
use regex::Regex;

/// The ports Rotproof has: each has to be found as a trait, so the check cannot pass with the traits moved away
pub const KNOWN: [&str; 3] = ["Tree", "Writer", "Parsers"];

/// Where the rules are
pub const DOMAIN: &str = "crates/domain/src";

/// Where the ports are
pub const PORTS: &str = "crates/protocol/src/outbound";

/// A form, what it says, whether it passes right after `->` (what a function gives back), and whether it counts only
/// where `application` can reach
struct Form {
    pattern: Regex,
    what: &'static str,
    returned_passes: bool,
    reached_only: bool,
}

fn form(pattern: &str, what: &'static str, returned_passes: bool, reached_only: bool) -> Form {
    Form {
        pattern: Regex::new(pattern).expect("a valid pattern"),
        what,
        returned_passes,
        reached_only,
    }
}

/// The three ways a type that `name` matches is taken: by `dyn` or `impl`, as a bound after `:`, and as one added with
/// `+`. `end` is what has to follow the name in the last two, and `returned_passes` is of the first alone, the one that
/// can stand right after `->`
fn taken(
    name: &str,
    end: &str,
    what: &'static str,
    returned_passes: bool,
    reached_only: bool,
) -> [Form; 3] {
    [
        form(
            &format!(r"\b(?:dyn|impl)\s+{name}\b"),
            what,
            returned_passes,
            reached_only,
        ),
        // A bound, `T: Tree`: one `:`, not the `::` of a path that `use` names a port by
        form(
            &format!(r"(?:^|[^:]):\s*{name}{end}"),
            what,
            false,
            reached_only,
        ),
        form(&format!(r"\+\s*{name}{end}"), what, false, reached_only),
    ]
}

/// The forms that take a port, for the traits `domain` declares
fn port_forms(ports: &BTreeSet<String>) -> Vec<Form> {
    if ports.is_empty() {
        return Vec::new();
    }
    let names: Vec<&str> = ports.iter().map(String::as_str).collect();
    // A port by its name, or by a path to it (`crate::tree::Tree`)
    let port = format!(r"(?:[A-Za-z_][A-Za-z0-9_]*::)*(?:{})\b", names.join("|"));
    taken(&port, "", "takes a port", false, false).into()
}

/// The forms that could carry a reader in, or do I/O
static FORMS: LazyLock<Vec<Form>> = LazyLock::new(|| {
    let function = r"(?:FnOnce|FnMut|Fn)";
    let iterator = r"(?:Iterator|IntoIterator|DoubleEndedIterator|ExactSizeIterator)";
    let reader = r"(?:io::)?(?:Read|BufRead|Seek)";
    let mut forms = Vec::from(taken(function, r"\s*\(", "takes a function", true, true));
    // A function pointer: a definition is `fn name(`
    forms.push(form(r"\bfn\s*\(", "takes a function", true, true));
    forms.extend(taken(iterator, r"\b", "takes an iterator", true, true));
    // Of a reader the first two ways alone are read
    let readers = taken(reader, r"\b", "does I/O", false, false);
    forms.extend(readers.into_iter().take(2));
    forms.extend([
        form(
            r"\bio::(?:Result|Error|ErrorKind|Read|BufRead|Write|Seek|stdin|stdout|stderr)\b",
            "does I/O",
            false,
            false,
        ),
        form(r"\bstd::(?:fs|process|net|env)\b", "does I/O", false, false),
        form(
            r"\bstd::\{[^}]*\b(?:fs|process|net|env)\b",
            "does I/O",
            false,
            false,
        ),
        form(
            r"\b(?:print|println|eprint|eprintln|dbg)!",
            "does I/O",
            false,
            false,
        ),
    ]);
    forms
});

static TRAIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btrait\s+([A-Za-z_][A-Za-z0-9_]*)").expect("a valid pattern"));

/// A `pub` item: a function (its signature), or a struct, an enum, a union or a type alias (all of it). `pub(crate)`
/// and the like are seen by `domain` alone, and do not match
static PUBLIC_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*pub\s+(?:(?:const|async|unsafe|extern)\s+)*(fn|struct|enum|union|type)\b")
        .expect("a valid pattern")
});

/// A `pub` field, of a struct or of a variant
static PUBLIC_FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*pub\s+[A-Za-z_][A-Za-z0-9_]*\s*:.*$").expect("a valid pattern")
});

/// A type the file declares itself: a `type`, `struct` or `enum`
static DECLARED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:type|struct|enum)\s+([A-Za-z_][A-Za-z0-9_]*)").expect("a valid pattern")
});

/// What the forms are read in, in one file of `domain`
struct Scanned {
    /// The code, with the tests and the trait blocks blanked too
    code: String,
    /// The traits the file declares
    traits: BTreeSet<String>,
    /// The other types the file declares, whose names are the file's own and not `std::io`'s (`type Read<T>`)
    declared: BTreeSet<String>,
    /// The byte ranges `application` can reach
    reached: Vec<(usize, usize)>,
}

fn scan(source: &str) -> Scanned {
    // The items under `#[cfg(test)]` are blanked by the reading `rotproof check` uses for the inner layers' I/O
    let code = domain::rust::without_tests(&domain::rust::code(source));
    let mut skipped: Vec<(usize, usize)> = Vec::new();
    let mut traits = BTreeSet::new();
    for found in TRAIT.captures_iter(&code) {
        let whole = found.get(0).expect("a match");
        traits.insert(found[1].to_string());
        skipped.push((whole.start(), item_end(&code, whole.start())));
    }
    let mut bytes = code.into_bytes();
    for (start, end) in skipped {
        for byte in &mut bytes[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    let code = String::from_utf8(bytes).expect("only ASCII spaces were written");
    let declared = DECLARED
        .captures_iter(&code)
        .map(|found| found[1].to_string())
        .collect();
    let mut reached = Vec::new();
    for found in PUBLIC_ITEM.captures_iter(&code) {
        let start = found.get(0).expect("a match").start();
        let end = if &found[1] == "fn" {
            signature_end(&code, start)
        } else {
            item_end(&code, start)
        };
        reached.push((start, end));
    }
    reached.extend(PUBLIC_FIELD.find_iter(&code).map(|m| (m.start(), m.end())));
    Scanned {
        code,
        traits,
        declared,
        reached,
    }
}

/// Whether the form matched as `text` names a type of the file's own: written bare, without `io::`, and declared in
/// the file. `io::Read` is `std::io`'s whatever the file declares.
fn own_type(text: &str, declared: &BTreeSet<String>) -> bool {
    let name = text
        .trim_start_matches(|c: char| !c.is_ascii_alphabetic())
        .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    !text.contains("io::") && declared.contains(name)
}

/// The findings in one file of `domain` at `path`: on each line, the first form found.
fn in_file(path: &str, source: &str, read: &Scanned, ports: &[Form]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut at = 0;
    for (number, line) in read.code.split('\n').enumerate() {
        let start = at;
        at += line.len() + 1;
        let reached = |m: &regex::Match| {
            read.reached
                .iter()
                .any(|&(from, to)| start + m.start() < to && from < start + m.end())
        };
        let found = ports.iter().chain(FORMS.iter()).find_map(|form| {
            form.pattern
                .find_iter(line)
                .find(|m| {
                    !(form.returned_passes && line[..m.start()].trim_end().ends_with("->"))
                        && (!form.reached_only || reached(m))
                        && !own_type(m.as_str(), &read.declared)
                })
                .map(|m| (form.what, m.as_str().trim()))
        });
        if let Some((what, text)) = found {
            let original = source.lines().nth(number).unwrap_or_default().trim();
            problems.push(format!(
                "{path}:{}: {what} (`{text}`): a rule in domain takes the values application has read\n    {original}",
                number + 1
            ));
        }
    }
    problems
}

/// The end of the signature of the function that starts at `start`: its body's `{`, or the `;` of a declaration.
fn signature_end(code: &str, start: usize) -> usize {
    code[start..]
        .find(['{', ';'])
        .map_or(code.len(), |n| start + n)
}

/// Every finding in `files` (path, text) of `domain`, beside the files of the ports `ports`, with the floor: at least
/// one file of each read, and every port Rotproof has found as a trait among the ports.
pub fn problems(files: &[(String, String)], ports: &[(String, String)]) -> Vec<String> {
    let read: Vec<Scanned> = files.iter().map(|(_, source)| scan(source)).collect();
    let declared: BTreeSet<String> = ports
        .iter()
        .flat_map(|(_, source)| scan(source).traits)
        .collect();
    let traits: BTreeSet<String> = read
        .iter()
        .flat_map(|r| r.traits.clone())
        .chain(declared.iter().cloned())
        .collect();
    let forms = port_forms(&traits);
    let mut found = Vec::new();
    for ((path, source), read) in files.iter().zip(&read) {
        found.extend(in_file(path, source, read, &forms));
    }
    if files.is_empty() {
        found.push(format!("no .rs file of {DOMAIN}/ was read"));
    }
    if ports.is_empty() {
        found.push(format!("no .rs file of {PORTS}/ was read"));
    }
    for port in KNOWN {
        if !declared.contains(port) {
            found.push(format!(
                "no trait {port} in {PORTS}/: a port renamed or moved would escape this check; name it in KNOWN \
                 (xtask/src/pure.rs)"
            ));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORT_TRAITS: &str = "pub trait Tree {\n    fn read(&self, path: &str) -> io::Result<String>;\n}\n\
        pub trait Writer {\n    fn write(&self, path: &str) -> io::Result<()>;\n}\n\
        pub trait Parsers {\n    fn aliases(&self, tree: &dyn Tree) -> io::Result<()>;\n}\n\
        pub trait Changes {\n    fn changed(&self) -> bool;\n}\n";

    /// The port traits, as the ports' file holds them
    fn ports() -> [(String, String); 1] {
        [(
            "crates/protocol/src/outbound/mod.rs".to_string(),
            PORT_TRAITS.to_string(),
        )]
    }

    /// The findings beside the port traits, each as `line: what`
    fn named(source: &str) -> Vec<String> {
        let files = [("crates/domain/src/x.rs".to_string(), source.to_string())];
        problems(&files, &ports())
            .iter()
            .map(|why| {
                why.trim_start_matches("crates/domain/src/x.rs:")
                    .split(" (")
                    .next()
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    /// The findings beside the port traits, each as its line and the text of the form that was found
    fn matched(source: &str) -> Vec<String> {
        let files = [("crates/domain/src/x.rs".to_string(), source.to_string())];
        problems(&files, &ports())
            .iter()
            .map(|why| {
                let line = why.split(':').nth(1).unwrap();
                format!("{line} {}", why.split('`').nth(1).unwrap())
            })
            .collect()
    }

    #[test]
    fn a_port_is_taken_by_dyn_or_impl_as_a_bound_and_as_one_added() {
        let source = "fn a(t: &dyn Tree) {}\n\
                      fn b(t: impl Tree) {}\n\
                      fn c<T: Tree>(t: T) {}\n\
                      fn d<T: Clone + Tree>(t: T) {}\n";
        assert_eq!(
            matched(source),
            ["1 dyn Tree", "2 impl Tree", "3 T: Tree", "4 + Tree"]
        );
    }

    #[test]
    fn a_function_is_taken_by_dyn_or_impl_as_a_bound_and_as_one_added() {
        let source = "pub fn a(f: &dyn Fn(u8)) {}\n\
                      pub fn b(f: impl FnOnce(u8)) {}\n\
                      pub fn c<F: Fn(u8)>(f: F) {}\n\
                      pub fn d<F: Clone + FnMut(u8)>(f: F) {}\n\
                      fn e<F: Fn(u8)>(f: F) {}\n\
                      fn f<F: Clone + Fn(u8)>(f: F) {}\n";
        assert_eq!(
            matched(source),
            ["1 dyn Fn", "2 impl FnOnce", "3 F: Fn(", "4 + FnMut("]
        );
    }

    #[test]
    fn an_iterator_is_taken_by_dyn_or_impl_as_a_bound_and_as_one_added() {
        let source = "pub fn a(i: &mut dyn Iterator<Item = u8>) {}\n\
                      pub fn b(i: impl IntoIterator<Item = u8>) {}\n\
                      pub fn c<I: DoubleEndedIterator>(i: I) {}\n\
                      pub fn d<I: Clone + ExactSizeIterator>(i: I) {}\n\
                      fn e<I: Iterator>(i: I) {}\n\
                      fn f<I: Clone + Iterator>(i: I) {}\n";
        assert_eq!(
            matched(source),
            [
                "1 dyn Iterator",
                "2 impl IntoIterator",
                "3 I: DoubleEndedIterator",
                "4 + ExactSizeIterator"
            ]
        );
    }

    #[test]
    fn a_reader_is_taken_by_dyn_or_impl_and_as_a_bound() {
        let source = "fn a(r: &mut dyn Read) {}\n\
                      fn b(r: impl Seek) {}\n\
                      fn c<R: BufRead>(r: R) {}\n\
                      fn d<R: Clone + Read>(r: R) {}\n";
        assert_eq!(
            matched(source),
            ["1 dyn Read", "2 impl Seek", "3 R: BufRead"]
        );
    }

    #[test]
    fn a_type_the_file_names_after_a_reader_is_its_own() {
        // As schema.rs names the value a field reads: `Read<Status>` there is no reader
        let own = "type Read<T> = Option<T>;\nfn f(s: Read<u8>) {}\nfn g(r: &mut dyn io::Read) {}\n\
                   fn h(r: impl io::Read) {}\n";
        assert_eq!(named(own), ["3: does I/O", "4: does I/O"]);
        // Without the file's own type, the same name is std's
        assert_eq!(named("fn f(s: Read<u8>) {}\n"), ["1: does I/O"]);
    }

    #[test]
    fn a_port_or_io_anywhere_outside_the_traits_and_the_tests_is_found_by_its_line() {
        let source = "use crate::tree::Tree;\nuse std::io;\n\
            pub fn a(tree: &dyn Tree) {}\n\
            fn b(tree: &impl Writer) {}\n\
            pub(crate) fn c<T: Parsers>(t: T) {}\n\
            pub fn d<T: Clone + Changes>(t: T) {}\n\
            fn e() -> io::Result<()> { Ok(()) }\n\
            fn f() { let _ = std::fs::read(\"x\"); }\n\
            use std::{collections, process};\n\
            fn g() { println!(\"x\"); }\n\
            fn i(tree: &dyn crate::tree::Tree) {}\n\
            pub fn j<T>(t: T) where T: crate::hook::Changes {}\n\
            use crate::tree::{Tree, Writer};\n\
            fn k(input: &mut dyn Read) {}\n\
            fn l<R: io::BufRead>(input: R) {}\n";
        assert_eq!(
            named(source),
            [
                "3: takes a port",
                "4: takes a port",
                "5: takes a port",
                "6: takes a port",
                "7: does I/O",
                "8: does I/O",
                "9: does I/O",
                "10: does I/O",
                "11: takes a port",
                "12: takes a port",
                "14: does I/O",
                "15: does I/O",
            ]
        );
    }

    #[test]
    fn what_could_carry_a_reader_in_is_not_taken_where_application_reaches() {
        let source = "pub trait Clock {\n    fn now(&self) -> u64;\n}\n\
            pub fn a(clock: &dyn Clock) {}\n\
            pub fn b(read: &dyn Fn(&str) -> Option<String>) {}\n\
            pub fn c(\n    path: &str,\n    read: impl FnMut(&str) -> bool,\n) {}\n\
            pub fn d(read: fn(&str) -> bool) {}\n\
            pub fn e(lines: impl Iterator<Item = String>) {}\n\
            pub fn f<F: Fn(&str) -> bool>(read: F) {}\n\
            pub fn g<I>(lines: I) where I: Iterator<Item = String> {}\n\
            pub type Reader = Box<dyn Fn(&str) -> String>;\n\
            pub struct Holder {\n    pub read: Box<dyn Fn(&str) -> String>,\n}\n\
            struct Private {\n    pub read: Box<dyn Fn(&str) -> String>,\n}\n\
            impl Thing {\n    pub fn h(&self, read: &dyn Fn(&str) -> String) {}\n}\n";
        assert_eq!(
            named(source),
            [
                "4: takes a port",
                "5: takes a function",
                "8: takes a function",
                "10: takes a function",
                "11: takes an iterator",
                "12: takes a function",
                "13: takes an iterator",
                "14: takes a function",
                "16: takes a function",
                "19: takes a function",
                "22: takes a function",
            ]
        );
    }

    #[test]
    fn what_domain_alone_calls_what_goes_out_and_what_is_not_code_pass() {
        let source = "// a rule never takes a &dyn Tree or a &dyn Fn\n\
             pub const SAID: &str = \"io::Result {{ std::fs }} fn(x) dyn Fn\";\n\
             pub fn a() -> impl Iterator<Item = u8> { [1].into_iter() }\n\
             pub fn b() -> impl Fn(&str) -> bool { |s| s.is_empty() }\n\
             pub fn c<'a, T>(s: &'a str, t: T) -> T { let keep = |x: &dyn Fn() -> u8| x(); t }\n\
             fn d(convert: impl Fn(&str) -> u8) -> u8 { convert(\"x\") }\n\
             pub(crate) fn e<F: Fn() -> u8>(f: F) -> u8 { f() }\n\
             impl<I> Default for Source<I> {}\n\
             struct Private {\n    read: Box<dyn Fn(&str) -> String>,\n}\n\
             use std::fmt::Write;\n\
             #[cfg(test)]\nuse std::fs;\n\
             #[cfg(test)]\nmod tests {\n    pub fn t(tree: &dyn Tree) { std::fs::read(\"}\").unwrap(); }\n}\n";
        assert_eq!(named(source), Vec::<String>::new());
    }

    #[test]
    fn nothing_read_or_a_port_not_found_fails_by_the_floor() {
        assert_eq!(problems(&[], &[]).len(), 2 + KNOWN.len());
        let domain = [("crates/domain/src/x.rs".to_string(), String::new())];
        let found = problems(
            &domain,
            &[(
                "crates/protocol/src/outbound/mod.rs".into(),
                "pub trait Tree {}\n".into(),
            )],
        );
        assert_eq!(found.len(), KNOWN.len() - 1, "{found:?}");
        assert!(found.iter().all(|why| why.starts_with("no trait ")));
        // A port declared in domain counts for the forms, and not as the port Rotproof has among the ports
        let in_domain = [(
            "crates/domain/src/tree.rs".to_string(),
            "pub trait Tree {}\n".to_string(),
        )];
        assert_eq!(problems(&in_domain, &[]).len(), 1 + KNOWN.len());
        assert_eq!(problems(&domain, &ports()), Vec::<String>::new());
    }
}
