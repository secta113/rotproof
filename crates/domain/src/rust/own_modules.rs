//! What a path reaches through the modules of its own file: a name that one of them binds with `use` or `extern
//! crate`, which `self::p`, `super::p`, `crate::a::p` and `inner::p` say as the bare `p` does there. The readers of
//! the names of another crate, and of the levels of this one, look for the bare name, so the modules before it go.
//!
//! The rule: "The levels of a Rust crate" in SPECIFICATION.md.

use std::collections::{BTreeMap, BTreeSet};

use super::resolve::{Blocks, join};
use super::scan::{Token, blanked, end_of, punct, tokens, word};
use super::{bindings, declared_modules, in_modules, inline_modules, use_paths};

/// The code alone ([`code`](super::code)) of the file that is the module `module` of its crate, with the modules of the
/// file blanked in each path that goes through them to a name one of them binds: `self::p::Port` is `p::Port` beside
/// `use protocol as p;`, at the offset `p` stands at. Where an item of a `use` group reaches such a name, what is
/// before the group goes, and with it the items that reach none, which are the crate's own: who reads the paths from
/// `crate`, `self` and `super` reads the code as it was too.
pub fn without_own_modules(code: &str, module: &[String]) -> String {
    let tokens = tokens(code);
    let own = Own::new(code, &tokens, module);
    if own.bound.is_empty() {
        return code.to_string();
    }
    let mut passed = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let starts = match word(&tokens, i) {
            // `use<'a, T>` captures, and imports nothing
            Some("use") if !punct(&tokens, i + 1, '<') => i + 1,
            Some(first)
                if is_sep(&tokens, i + 1)
                    && !(i > 0 && (is_sep(&tokens, i - 1) || punct(&tokens, i - 1, '.')))
                    && own.starts(first) =>
            {
                i
            }
            _ => {
                i += 1;
                continue;
            }
        };
        let base = join(module, &in_modules(&own.bodies, tokens[i].0));
        // A path from a leading `::` starts in no module of the crate
        let (starts, walk) = if is_sep(&tokens, starts) {
            (starts + 1, Walk::outside())
        } else {
            (starts, Walk::default())
        };
        i = own
            .tree(&tokens, starts, &base, walk, &mut passed)
            .max(i + 1);
    }
    blanked(code, &passed)
}

fn is_sep(tokens: &[(usize, Token)], i: usize) -> bool {
    matches!(tokens.get(i), Some((_, Token::PathSep)))
}

/// Where a path has come to, a segment at a time.
#[derive(Default, Clone)]
struct Walk {
    /// The modules of the file it may be in: none before its first segment, and none once it has left them
    places: Vec<Vec<String>>,
    begun: bool,
    /// Whether it holds `self` and `super` alone, after which a `super` goes up
    rising: bool,
    /// The segments since the last name a module binds, by where each starts and where the next one does
    since: Vec<(usize, usize)>,
}

impl Walk {
    fn outside() -> Self {
        Walk {
            begun: true,
            ..Walk::default()
        }
    }
}

/// What a segment of a path is, in the modules the path has come to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Name {
    /// What the crate holds, in the file or elsewhere
    Own,
    /// What no module of the file binds: a crate, or a name at the root of this one
    Beyond,
    /// What a module of the file binds to a path that leads beyond it
    Bound,
}

/// The modules of a file and the names they bind, each by its path from the root of the crate.
struct Own {
    /// The modules with a body in the file, with where each opens and closes
    bodies: Vec<(String, usize, usize)>,
    /// Those modules, the file's own, and the ones above it, which a path from `crate` goes down through
    modules: BTreeSet<Vec<String>>,
    /// The modules the file declares without a body
    elsewhere: BTreeSet<Vec<String>>,
    /// The names they bind, each with the paths it is bound to
    bound: BTreeMap<Vec<String>, Vec<Vec<String>>>,
    /// The names a path that starts with neither `crate`, `self` nor `super` may enter the file's modules by
    names: BTreeSet<String>,
}

impl Own {
    fn new(code: &str, tokens: &[(usize, Token)], module: &[String]) -> Self {
        // Both readers of the modules read the tokens of the file anew, and most files hold no `mod`
        let holds = |keyword| (0..tokens.len()).any(|i| word(tokens, i) == Some(keyword));
        let (bodies, elsewhere) = if holds("mod") {
            (inline_modules(code), declared_modules(code))
        } else {
            Default::default()
        };
        let mut modules: BTreeSet<Vec<String>> = (0..=module.len())
            .map(|length| module[..length].to_vec())
            .collect();
        for (_, open, _) in &bodies {
            modules.insert(join(module, &in_modules(&bodies, *open)));
        }
        let elsewhere: BTreeSet<Vec<String>> = elsewhere
            .into_iter()
            .map(|(_, names)| join(module, &names))
            .collect();
        let mut bound: BTreeMap<Vec<String>, Vec<Vec<String>>> = BTreeMap::new();
        let mut names: BTreeSet<String> = bodies.iter().map(|(name, _, _)| name.clone()).collect();
        let used = bindings(code)
            .into_iter()
            .filter_map(|(at, name, path)| Some((at, name?, path)));
        let mut blocks = None;
        for (at, name, path) in used.chain(extern_crates(tokens)) {
            let mut key = join(module, &in_modules(&bodies, at));
            key.push(name.clone());
            // Beside a module of the name, a name that a block binds is not the one a path sees
            if (modules.contains(&key) || elsewhere.contains(&key))
                && blocks.get_or_insert_with(|| Blocks::new(code)).hold(at)
            {
                continue;
            }
            names.insert(name);
            bound.entry(key).or_default().push(path);
        }
        Own {
            bodies,
            modules,
            elsewhere,
            bound,
            names,
        }
    }

    /// Whether a path that starts with `first` may go through a module of the file.
    fn starts(&self, first: &str) -> bool {
        matches!(first, "crate" | "self" | "super") || self.names.contains(first)
    }

    /// Reads the path, or the tree of a `use`, from token `i` on, written in the module `base` and come to `walk`: puts
    /// the segments before each name a module binds into `passed`. The index after it.
    fn tree(
        &self,
        tokens: &[(usize, Token)],
        mut i: usize,
        base: &[String],
        mut walk: Walk,
        passed: &mut Vec<(usize, usize)>,
    ) -> usize {
        while let Some(name) = word(tokens, i) {
            if self.advance(base, &mut walk, name, &mut BTreeSet::new()) == Name::Bound {
                passed.append(&mut walk.since);
            }
            if !is_sep(tokens, i + 1) {
                return i + 1;
            }
            walk.since.push((tokens[i].0, end_of(&tokens[i + 1])));
            i += 2;
        }
        if !punct(tokens, i, '{') {
            return i;
        }
        i += 1;
        let before_group = passed.len();
        let mut others = Vec::new();
        while i < tokens.len() && !punct(tokens, i, '}') {
            if punct(tokens, i, ',') {
                i += 1;
                continue;
            }
            let (start, before) = (tokens[i].0, passed.len());
            // What starts no path (a `*`) is passed
            i = self.tree(tokens, i, base, walk.clone(), passed).max(i + 1);
            if word(tokens, i) == Some("as") {
                i = (i + 2).min(tokens.len());
            }
            if passed.len() == before {
                others.push((start, end_of(&tokens[i - 1])));
            }
        }
        if passed.len() > before_group && !walk.since.is_empty() {
            passed.append(&mut others);
        }
        (i + 1).min(tokens.len())
    }

    /// Takes `walk`, written in the module `base`, on through the segment `name`, and says what the name is. `seen` is
    /// the names whose bindings were followed on the way, each once, as a chain may come back.
    fn advance(
        &self,
        base: &[String],
        walk: &mut Walk,
        name: &str,
        seen: &mut BTreeSet<Vec<String>>,
    ) -> Name {
        let first = !std::mem::replace(&mut walk.begun, true);
        if first {
            walk.places = match name {
                "crate" => vec![Vec::new()],
                _ => vec![base.to_vec()],
            };
            walk.rising = matches!(name, "self" | "super");
            if matches!(name, "crate" | "self") {
                return Name::Own;
            }
        }
        if walk.rising && name == "super" {
            walk.places.retain_mut(|module| module.pop().is_some());
            return Name::Own;
        }
        walk.rising = false;
        let mut is = Name::Own;
        let mut next: Vec<Vec<String>> = Vec::new();
        for module in std::mem::take(&mut walk.places) {
            let child = join(&module, &[name.to_string()]);
            let below = self.modules.contains(&child);
            let declared = below || self.elsewhere.contains(&child);
            let bindings = self.bound.get(&child).map_or(&[][..], Vec::as_slice);
            let mut to = Vec::new();
            if bindings.is_empty() || !seen.insert(child.clone()) {
                // The first name of a path is a crate's too, as a binding does not keep the `::` before its path
                if first || (module.is_empty() && !declared) {
                    is = is.max(Name::Beyond);
                }
            } else {
                for binding in bindings {
                    let (modules, leaves) = self.leads(&module, binding, seen);
                    to.extend(modules);
                    if leaves {
                        is = Name::Bound;
                    }
                }
            }
            if below {
                to.push(child);
            }
            for module in to {
                if !next.contains(&module) {
                    next.push(module);
                }
            }
        }
        walk.places = next;
        is
    }

    /// The modules of the file that `path`, written in the module `base`, leads to, and whether it may lead to what the
    /// readers look for: another crate, or the root of this one, where its levels stand.
    fn leads(
        &self,
        base: &[String],
        path: &[String],
        seen: &mut BTreeSet<Vec<String>>,
    ) -> (Vec<Vec<String>>, bool) {
        let mut walk = Walk::default();
        let mut leaves = false;
        for name in path {
            leaves |= self.advance(base, &mut walk, name, seen) != Name::Own;
        }
        leaves |= walk.places.iter().any(Vec::is_empty);
        (walk.places, leaves)
    }
}

/// Every name an `extern crate` of the tokens binds, with the offset of the statement and the path it stands for: the
/// name of the crate, or `crate` for `extern crate self as me;`.
fn extern_crates(tokens: &[(usize, Token)]) -> Vec<(usize, String, Vec<String>)> {
    (0..tokens.len())
        .filter(|&i| word(tokens, i) == Some("extern") && word(tokens, i + 1) == Some("crate"))
        .flat_map(|i| {
            use_paths(tokens, i + 2)
                .into_iter()
                .map(move |(path, alias)| (i, path, alias))
        })
        .filter_map(|(i, path, alias)| {
            let name = alias.or_else(|| path.last().cloned())?;
            let path = match path.as_slice() {
                [own] if own == "self" => vec!["crate".to_string()],
                _ => path,
            };
            Some((tokens[i].0, name, path))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rust::code;

    /// What is left of `source`, the file of the module `module`, without its spaces
    fn left(module: &str, source: &str) -> String {
        let module: Vec<String> = module
            .split("::")
            .filter(|name| !name.is_empty())
            .map(String::from)
            .collect();
        let code = code(source);
        let left = without_own_modules(&code, &module);
        assert_eq!(left.len(), code.len(), "the offsets stay: {source}");
        left.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_name_a_module_binds_is_read_bare_after_the_modules_that_lead_to_it() {
        for (module, source, wanted) in [
            // From the module itself, from one in it, from the root, and through a module by its name
            (
                "a",
                "use p as q; type T = self::q::X;",
                "use p as q; type T = q::X;",
            ),
            (
                "a",
                "use p as q; mod m { type T = super::q::X; }",
                "use p as q; mod m { type T = q::X; }",
            ),
            (
                "a",
                "use p as q; mod m { mod n { type T = self::super::super::q::X; } }",
                "use p as q; mod m { mod n { type T = q::X; } }",
            ),
            (
                "a::b",
                "use p as q; type T = crate::a::b::q::X;",
                "use p as q; type T = q::X;",
            ),
            (
                "",
                "use p::q; type T = crate::q::X;",
                "use p::q; type T = q::X;",
            ),
            (
                "a",
                "mod m { pub use p::q; } type T = (m::q::X, self::m::q::Y);",
                "mod m { pub use p::q; } type T = ( q::X, q::Y);",
            ),
            // The whole crate, by a `use` or an `extern crate`
            ("a", "use p; type T = self::p::X;", "use p; type T = p::X;"),
            (
                "a",
                "extern crate p; type T = self::p::X;",
                "extern crate p; type T = p::X;",
            ),
            (
                "a",
                "extern crate p as q; self::q::x()",
                "extern crate p as q; q::x()",
            ),
            // The root of the crate, and what stands there
            (
                "a",
                "use crate as c; type T = self::c::b::X;",
                "use crate as c; type T = c::b::X;",
            ),
            (
                "a",
                "use super::b as c; type T = self::c::X;",
                "use super::b as c; type T = c::X;",
            ),
            (
                "a",
                "mod p {} use ::p as q; type T = self::q::X;",
                "mod p {} use ::p as q; type T = q::X;",
            ),
            // A name with nothing after it, and one in the tokens of a macro
            (
                "a",
                "use p::E; self::E.elapsed();",
                "use p::E; E.elapsed();",
            ),
            ("a", "use p::q; m!(self::q::X);", "use p::q; m!( q::X);"),
        ] {
            assert_eq!(left(module, source), wanted, "{module}: {source}");
        }
    }

    #[test]
    fn a_use_through_the_modules_of_the_file_is_read_so_and_so_is_each_item_of_a_group() {
        for (source, wanted) in [
            ("use p as q; use self::q as r;", "use p as q; use q as r;"),
            ("use p as q; use self::q::X;", "use p as q; use q::X;"),
            (
                "use p as q; use self::q::{X, Y};",
                "use p as q; use q::{X, Y};",
            ),
            (
                "use p as q; use self::{q as r, m::X};",
                "use p as q; use {q as r, };",
            ),
            (
                "mod m { pub use p as q; } use self::{own::X, m::{q::Y, Z}};",
                "mod m { pub use p as q; } use { , {q::Y, }};",
            ),
            (
                "use p as q; use self::{m::X as Y, *, q::Z as W, V};",
                "use p as q; use { , , q::Z as W, };",
            ),
            (
                "use p as q; use {self::q::X, z::Y};",
                "use p as q; use { q::X, z::Y};",
            ),
            (
                "use p as q; use {self::q::X as Y, std::Z as W};",
                "use p as q; use { q::X as Y, std::Z as W};",
            ),
            // Nothing in the group is such a name
            (
                "use p as q; use self::{m::X, *};",
                "use p as q; use self::{m::X, *};",
            ),
        ] {
            assert_eq!(left("a", source), wanted, "{source}");
        }
    }

    #[test]
    fn a_module_of_the_file_is_followed_through_the_names_it_is_given() {
        for (source, wanted) in [
            (
                "mod m { pub use p as q; } use self::m as n; type T = n::q::X;",
                "mod m { pub use p as q; } use self::m as n; type T = q::X;",
            ),
            (
                "mod m { pub use p as q; } use m as n; use n as o; type T = self::o::q::X;",
                "mod m { pub use p as q; } use m as n; use n as o; type T = q::X;",
            ),
            (
                "extern crate self as me; use p as q; type T = me::a::q::X;",
                "extern crate self as me; use p as q; type T = q::X;",
            ),
            // One of two modules, or a module or a name, as the platform decides, and a chain with no end
            (
                "#[cfg(x)] mod q; #[cfg(y)] use p as q; type T = self::q::X;",
                "#[cfg(x)] mod q; #[cfg(y)] use p as q; type T = q::X;",
            ),
            (
                "mod m { pub use p as q; } mod n {} use m as o; use n as o; type T = o::q::X;",
                "mod m { pub use p as q; } mod n {} use m as o; use n as o; type T = q::X;",
            ),
            (
                "use c as b; use b as c; type T = self::b::c::X;",
                "use c as b; use b as c; type T = b::c::X;",
            ),
        ] {
            assert_eq!(left("a", source), wanted, "{source}");
        }
    }

    #[test]
    fn a_path_to_what_no_module_of_the_file_binds_stays_as_it_is() {
        for (module, source) in [
            // A module of the name, in the file or in one of its own, and an item
            ("a", "mod p { pub struct X; } type T = self::p::X;"),
            ("a", "mod p; mod m { use z as p; } type T = self::p::X;"),
            ("a", "mod p; fn f() { use z as p; let x: self::p::X; }"),
            ("a", "use z::y; struct X; type T = self::X;"),
            ("a", "mod p; pub use self::p::p; type T = self::p::X;"),
            ("a", "mod m { use super::p; type T = self::p::X; } mod p;"),
            (
                "a",
                "mod m { use super::p; type T = self::p::X; } mod p { pub struct X; }",
            ),
            ("a::b", "use super::p; type T = self::p::X;"),
            ("", "mod p; mod m { use super::p; type T = self::p::X; }"),
            ("", "mod p; mod m { use z as p; } type T = crate::p::X;"),
            ("", "struct Y; mod m { use z::Y; } type T = crate::Y;"),
            // The name is bound in another module than the one the path comes to
            ("a", "use z as p; mod m {} type T = self::m::p::X;"),
            ("a", "use z as p; type T = super::p::X;"),
            ("a", "use z as p; type T = crate::b::p::X;"),
            ("a", "use z as p; mod m { type T = self::p::X; }"),
            ("a", "use z as p; type T = super::super::super::p::X;"),
            // The first name of the path is a crate's, or it is a part of a path or a field
            ("a", "mod m { pub use p as q; } use ::m::q::X;"),
            ("a", "mod m { pub use p as q; } use ::{m::q::X, z};"),
            ("a", "mod m { pub use p as q; } use z::{m::q::X, y};"),
            ("a", "mod m { pub use p as q; } type T = z::m::q::X;"),
            ("a", "use z as p; fn f<'a>() -> impl T + use<'a> { p::x() }"),
            // Left open
            ("a", "use z as p; use self::{"),
            ("a", "use z as p; use"),
            ("a", ""),
        ] {
            assert_eq!(left(module, source), source, "{module}");
        }
        // What a macro holds looks like a block: where the module has no other of the name, it is the module's
        assert_eq!(
            left(
                "a",
                "cfg_if! { if #[cfg(x)] { use z as p; } } type T = self::p::X;"
            ),
            "cfg_if! { if #[cfg(x)] { use z as p; } } type T = p::X;"
        );
    }
}
