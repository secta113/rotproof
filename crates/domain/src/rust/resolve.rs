//! What a path written in a Rust crate names: the modules of the crate, the names each defines and binds (`use`, a
//! `type` alias), and the item, module or crate a path stands for where it is written. The names are read from the
//! code of each file as one scope per module: a name bound in a block (the body of a function) is taken for a name of
//! the module around it, beside everything else that name may stand for there, so an `impl` written through it is
//! found. A path that cannot be told is [`Resolved::Unknown`], and a rule that needs the item then fails on every item
//! of the name it was lost at, which is the side that lets no rule through.
//!
//! The rule: "The vocabularies a port imports" in SPECIFICATION.md.

use std::collections::{BTreeMap, BTreeSet};

use super::{Token, aliases, bindings, in_modules, inline_modules, nested_impls, tokens};
use crate::definitions::{Definition, Kind, Shape};

/// The most links of `use` and `type` a path is followed through, which ends a cycle.
const DEPTH: usize = 16;

/// A file of a crate, as the rules that read the crate's names take it: where it is, which module it is, its code
/// alone ([`super::code`], the items under `#[cfg(test)]` blanked), and its outline.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub path: &'a str,
    /// The module the file is, from the crate's root: `[]` for `lib.rs`, `["song"]` for `song.rs` and `song/mod.rs`
    pub module: &'a [String],
    pub code: &'a str,
    pub outline: &'a [Definition],
}

/// What a path stands for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Resolved {
    /// An item the crate defines, by its path from the root (its module, and its name)
    Item(Vec<String>),
    /// A module of the crate, by its path from the root
    Module(Vec<String>),
    /// A crate of another package, or the prelude, nothing the crate defines: what a name stands for that starts a
    /// path, that the module has no name of and that no glob (`use m::*;`) of the module could bring in
    External,
    /// What cannot be told, by the last name of the path it was lost in, which is the item's own: the name may come
    /// from a glob, or the crate does not define what the path says
    Unknown(String),
}

/// Where a path stands after some of its segments.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    /// At what it stands for, whatever segments follow
    Ends(Resolved),
    /// In a module, where the next segment is looked up
    In {
        module: Vec<String>,
        /// The links of `use` and `type` followed to get here
        depth: usize,
        /// Whether the path so far is `super` alone, so a `super` that follows goes up again
        up: bool,
    },
}

/// The places a walk has come to, each once, in the order it first came to them.
#[derive(Default)]
struct Places {
    in_order: Vec<Step>,
    /// The same places: a name of many bindings can lead to many, too many to look through for each one added
    held: BTreeSet<Step>,
}

impl Places {
    fn add(&mut self, step: Step) {
        if !self.held.contains(&step) {
            self.held.insert(step.clone());
            self.in_order.push(step);
        }
    }
}

/// How a name is looked up in a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Lookup {
    /// The links of `use` and `type` followed to get here
    depth: usize,
    /// Whether the name starts a path, so what the module has no name of may be a crate or the prelude
    bare: bool,
    /// Whether the path is one that very name is bound to (`use song::song;`), which starts from what else has the name
    from_itself: bool,
}

/// Where each bound name leads, by the name's path (its module, then the name) and how it is looked up.
///
/// This keeps a walk small however often names are bound. Where a name leads does not depend on the segments after it,
/// which are walked from there, so each name is followed once for each such lookup, not once for each way of reaching
/// it, and places that are the same are kept as one.
type Followed = BTreeMap<(Vec<String>, Lookup), Vec<Step>>;

/// What a name is bound to.
#[derive(Debug, Clone)]
struct Bound {
    path: Vec<String>,
    /// Whether it is bound in a block (the body of a function), where alone it hides what else has the name
    in_block: bool,
}

/// The names of a crate: its modules, what each defines, and what each binds.
#[derive(Debug, Clone, Default)]
pub struct Names {
    modules: BTreeSet<Vec<String>>,
    defined: BTreeMap<Vec<String>, BTreeSet<String>>,
    bound: BTreeMap<Vec<String>, BTreeMap<String, Vec<Bound>>>,
    globbed: BTreeSet<Vec<String>>,
}

impl Names {
    /// The names of the crate that `files` are the program files of.
    pub fn new(files: &[Source]) -> Self {
        let mut names = Names::default();
        for file in files {
            names.modules.insert(file.module.to_vec());
            for chain in inline_chains(file.code) {
                names.modules.insert(join(file.module, &chain));
            }
        }
        for file in files {
            let bodies = inline_modules(file.code);
            let blocks = Blocks::new(file.code);
            let types = module_types(file);
            for definition in file.outline {
                // An alias is the name it gives, and not an item of its own that something else could be
                if types
                    .iter()
                    .any(|(at, name, _)| is_type(definition, *at, name))
                {
                    continue;
                }
                let [parents @ .., name] = definition.names.as_slice() else {
                    continue;
                };
                // An `impl` block defines no name of its own, and what is under a type or a function is no item of
                // a module
                let module = join(file.module, parents);
                if !matches!(definition.shape, Shape::Implementation(_))
                    && names.modules.contains(&module)
                {
                    names
                        .defined
                        .entry(module)
                        .or_default()
                        .insert(name.clone());
                }
            }
            let uses = bindings(file.code).into_iter().chain(
                types
                    .into_iter()
                    .map(|(at, name, path)| (at, Some(name), path)),
            );
            for (at, name, path) in uses {
                let module = join(file.module, &in_modules(&bodies, at));
                let Some(name) = name else {
                    names.globbed.insert(module);
                    continue;
                };
                names
                    .bound
                    .entry(module)
                    .or_default()
                    .entry(name)
                    .or_default()
                    .push(Bound {
                        path,
                        in_block: blocks.hold(at),
                    });
            }
        }
        names
    }

    /// Every module of the crate, by its path from the root.
    pub fn modules(&self) -> &BTreeSet<Vec<String>> {
        &self.modules
    }

    /// The path of every item of the crate, in any module, that is named `name`.
    pub fn items_named(&self, name: &str) -> Vec<Vec<String>> {
        self.defined
            .iter()
            .filter(|(_, names)| names.contains(name))
            .map(|(module, _)| join(module, &[name.to_string()]))
            .collect()
    }

    /// What `path`, written in the module `module`, stands for: every item it can be, as a name bound twice stands for
    /// both. Never empty.
    pub fn resolve(&self, module: &[String], path: &[String]) -> Vec<Resolved> {
        let mut found: Vec<Resolved> = Vec::new();
        for step in self.follow(module, path, 0, false, &mut Followed::new()) {
            let one = match step {
                Step::Ends(one) => one,
                Step::In { module, .. } => Resolved::Module(module),
            };
            if !found.contains(&one) {
                found.push(one);
            }
        }
        found
    }

    /// Where `path`, written in the module `module` and reached through `depth` links, leads: each place once, in the
    /// order of the bindings that lead there. `from_itself` says that the name it starts with is bound to it.
    fn follow(
        &self,
        module: &[String],
        path: &[String],
        depth: usize,
        from_itself: bool,
        followed: &mut Followed,
    ) -> Vec<Step> {
        let from = |module: &[String], up| {
            vec![Step::In {
                module: module.to_vec(),
                depth,
                up,
            }]
        };
        let Some((first, rest)) = path.split_first() else {
            return from(module, false);
        };
        if depth > DEPTH {
            return vec![lost(rest.last().unwrap_or(first))];
        }
        let (steps, rest) = match first.as_str() {
            "crate" => (from(&[], false), rest),
            "self" => (from(module, false), rest),
            // Every `super`, this one too, is walked below
            "super" => (from(module, true), path),
            _ => {
                let lookup = Lookup {
                    depth,
                    bare: true,
                    from_itself,
                };
                (self.named(module, first, lookup, followed), rest)
            }
        };
        self.below(steps, rest, followed)
    }

    /// Where the segments `rest` lead from the places `steps`.
    fn below(&self, mut steps: Vec<Step>, rest: &[String], followed: &mut Followed) -> Vec<Step> {
        for name in rest {
            let mut next = Places::default();
            for step in steps {
                match step {
                    Step::In {
                        mut module,
                        depth,
                        up: true,
                    } if name == "super" => {
                        let above = match module.pop() {
                            Some(_) => Step::In {
                                module,
                                depth,
                                up: true,
                            },
                            None => lost(name),
                        };
                        next.add(above);
                    }
                    Step::In { module, depth, .. } => {
                        let lookup = Lookup {
                            depth,
                            bare: false,
                            from_itself: false,
                        };
                        for one in self.named(&module, name, lookup, followed) {
                            next.add(one);
                        }
                    }
                    // Lost before this segment, so the item is the one a later name says
                    Step::Ends(Resolved::Unknown(_)) => next.add(lost(name)),
                    ends => next.add(ends),
                }
            }
            steps = next.in_order;
        }
        steps
    }

    /// Where `first`, looked up in `module`, leads: a module below it, an item it defines, or what it is bound to, and
    /// all of them where a block binds it, as which block a path is written in is not told.
    fn named(
        &self,
        module: &[String],
        first: &str,
        lookup: Lookup,
        followed: &mut Followed,
    ) -> Vec<Step> {
        let child = join(module, &[first.to_string()]);
        let of_itself = |bound: &Bound| bound.path.first().is_some_and(|start| start == first);
        let mut bound: Vec<&Bound> = self
            .bound
            .get(module)
            .and_then(|names| names.get(first))
            .into_iter()
            .flatten()
            .filter(|bound| !(lookup.from_itself && of_itself(bound)))
            .collect();
        let below = self.modules.contains(&child).then(|| Step::In {
            module: child.clone(),
            depth: lookup.depth,
            up: false,
        });
        // The rest of the path, if any, names a variant or an associated item of it. A module is defined too, and is no
        // such item
        let defined = self.defined.get(module);
        let item = (below.is_none() && defined.is_some_and(|names| names.contains(first)))
            .then(|| Step::Ends(Resolved::Item(child.clone())));
        // Whether the module has the name outside its blocks, which a glob then does not bring
        let own = below.is_some() || item.is_some() || bound.iter().any(|bound| !bound.in_block);
        // No path from a module (`crate::song`) sees a name of a block. Where the module has no other of the name, what
        // looks like a block is the call of a macro, whose names are the module's
        if own && !lookup.bare {
            bound.retain(|bound| !bound.in_block);
        }
        // What the module binds itself beside a module below it is a function or a macro, which no path goes through
        if let Some(below) = &below
            && !bound.iter().any(|bound| bound.in_block)
        {
            return vec![below.clone()];
        }
        let globbed = self.globbed.contains(module);
        if bound.is_empty() {
            let none = if globbed || !lookup.bare {
                lost(first)
            } else {
                Step::Ends(Resolved::External)
            };
            return vec![item.unwrap_or(none)];
        }
        let key = (child, lookup);
        if let Some(found) = followed.get(&key) {
            return found.clone();
        }
        let mut found = Places::default();
        let glob = (globbed && !own).then(|| lost(first));
        for step in below.into_iter().chain(item).chain(glob) {
            found.add(step);
        }
        for one in bound {
            let depth = lookup.depth + 1;
            for step in self.follow(module, &one.path, depth, of_itself(one), followed) {
                found.add(step);
            }
        }
        followed.insert(key, found.in_order.clone());
        found.in_order
    }
}

/// The place of a path that cannot be told, lost at `name`.
fn lost(name: &str) -> Step {
    Step::Ends(Resolved::Unknown(name.to_string()))
}

/// The blocks of a file: the braces its modules hold, those of a function or of a constant.
pub(crate) struct Blocks {
    /// Every brace of the code, with how many are open after it
    braces: Vec<(usize, usize)>,
    /// The modules with a body
    modules: Vec<(String, usize, usize)>,
}

impl Blocks {
    pub(crate) fn new(code: &str) -> Self {
        let mut open = 0usize;
        let mut braces = Vec::new();
        for (at, token) in tokens(code) {
            match token {
                Token::Punct('{') => open += 1,
                Token::Punct('}') => open = open.saturating_sub(1),
                _ => continue,
            }
            braces.push((at, open));
        }
        Blocks {
            braces,
            modules: inline_modules(code),
        }
    }

    /// Whether the offset `at` of the code is in a block, and not at the top of its module.
    pub(crate) fn hold(&self, at: usize) -> bool {
        let open = |at: usize| {
            self.braces[..self.braces.partition_point(|(brace, _)| *brace <= at)]
                .last()
                .map_or(0, |(_, open)| *open)
        };
        let module = self
            .modules
            .iter()
            .filter(|(_, from, to)| (*from..=*to).contains(&at))
            .map(|(_, from, _)| *from)
            .max();
        open(at) > module.map_or(0, open)
    }
}

/// The `type` aliases of `file` that bind a name in a module ([`aliases`]): each but the associated types of its `impl`
/// blocks and traits, which are reached through a type alone.
fn module_types(file: &Source) -> Vec<(usize, String, Vec<String>)> {
    let mut types = aliases(file.code);
    if types.is_empty() {
        return types;
    }
    let nested = nested_impls(file.code);
    types.retain(|(at, name, _)| {
        !file
            .outline
            .iter()
            .chain(&nested)
            .any(|d| d.kind == Kind::Other && names_at(d, *at, name))
    });
    types
}

/// Whether `definition` is the one of the `type` at the offset `at` that has the name `name`.
fn is_type(definition: &Definition, at: usize, name: &str) -> bool {
    definition.kind == Kind::Type && names_at(definition, at, name)
}

/// Whether `definition` has the name `name` and holds the offset `at`.
fn names_at(definition: &Definition, at: usize, name: &str) -> bool {
    definition.names.last().is_some_and(|last| last == name)
        && (definition.start..definition.end).contains(&at)
}

/// `module` and then `names`.
pub(crate) fn join(module: &[String], names: &[String]) -> Vec<String> {
    module.iter().chain(names).cloned().collect()
}

/// The path, from the file's own module, of every module with a body the code declares (`mod a { mod b { } }` is `a`
/// and `a::b`).
pub fn inline_chains(code: &str) -> Vec<Vec<String>> {
    let bodies = inline_modules(code);
    bodies
        .iter()
        .map(|(_, open, _)| in_modules(&bodies, *open))
        .collect()
}

/// The module that the offset `at` of the code is in, from the file's own module: the names of the modules with a body
/// around it.
pub fn module_at(code: &str, at: usize) -> Vec<String> {
    in_modules(&inline_modules(code), at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rust::{code, outline};

    fn path(text: &str) -> Vec<String> {
        text.split("::")
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }

    fn item(text: &str) -> Resolved {
        Resolved::Item(path(text))
    }

    fn lost(name: &str) -> Resolved {
        Resolved::Unknown(name.to_string())
    }

    /// The names of a crate of these files, each given its module and its source.
    fn names_of(files: &[(&str, &str)]) -> Names {
        let programs: Vec<(Vec<String>, String, Vec<Definition>)> = files
            .iter()
            .map(|(module, source)| (path(module), code(source), outline(source)))
            .collect();
        let sources: Vec<Source> = programs
            .iter()
            .map(|(module, code, outline)| Source {
                path: "x.rs",
                module,
                code,
                outline,
            })
            .collect();
        Names::new(&sources)
    }

    fn resolved(names: &Names, module: &str, written: &str) -> Vec<Resolved> {
        names.resolve(&path(module), &path(written))
    }

    #[test]
    fn a_bare_name_is_the_item_of_its_module_and_a_path_goes_down_modules() {
        let names = names_of(&[
            (
                "",
                "pub mod song;\npub enum Top { A }\nmod inner { pub struct Deep; }\n",
            ),
            ("song", "pub enum Kind { A }\n"),
        ]);
        assert_eq!(resolved(&names, "song", "Kind"), [item("song::Kind")]);
        assert_eq!(resolved(&names, "", "Top"), [item("Top")]);
        assert_eq!(resolved(&names, "", "song::Kind"), [item("song::Kind")]);
        assert_eq!(resolved(&names, "song", "crate::Top"), [item("Top")]);
        assert_eq!(resolved(&names, "song", "super::Top"), [item("Top")]);
        assert_eq!(resolved(&names, "song", "self::Kind"), [item("song::Kind")]);
        assert_eq!(resolved(&names, "", "inner::Deep"), [item("inner::Deep")]);
        // A variant is an item of the type, which is what it names
        assert_eq!(resolved(&names, "", "song::Kind::A"), [item("song::Kind")]);
        assert_eq!(
            resolved(&names, "", "song"),
            [Resolved::Module(path("song"))]
        );
        assert!(
            names.modules().contains(&path("inner")) && !names.modules().contains(&path("Top"))
        );
    }

    #[test]
    fn an_associated_type_binds_no_name_in_the_module_around_it() {
        for written in [
            "impl Port for Db { type Kind = Other; }\n",
            "impl Port for Db { fn f() {} type Kind = Other; fn g() {} }\n",
            "trait Port { type Kind = Other; }\n",
            "fn f() { impl Port for Db { type Kind = Other; } }\n",
        ] {
            let source =
                format!("pub enum Kind {{ A }}\npub struct Other;\npub struct Db;\n{written}");
            let names = names_of(&[("", source.as_str())]);
            assert_eq!(resolved(&names, "", "Kind"), [item("Kind")], "{written}");
        }
        // With no item of the name, the name is of none this crate defines
        let names = names_of(&[(
            "",
            "pub struct Other;\nimpl Port for Other { type Kind = Other; }\n",
        )]);
        assert_ne!(resolved(&names, "", "Kind"), [item("Other")]);
    }

    #[test]
    fn a_type_leaves_an_item_of_the_same_name_defined_and_is_followed_beside_it() {
        // The enum of the module, and the `type` in the body of a function, which binds in the module around it
        for (written, stands) in [
            ("fn f() { type Kind = Other; }\n", true),
            ("fn f() {}\ntype Alias = Other;\n", false),
        ] {
            let source = format!("pub enum Kind {{ A }}\npub struct Other;\n{written}");
            let names = names_of(&[("", source.as_str())]);
            let found = resolved(&names, "", "Kind");
            assert!(found.contains(&item("Kind")), "{written}: {found:?}");
            assert_eq!(
                found.contains(&item("Other")),
                stands,
                "{written}: {found:?}"
            );
        }
        // An alias alone is what it names, and no item of its own
        let names = names_of(&[("", "pub struct Other;\ntype Kind = Other;\n")]);
        assert_eq!(resolved(&names, "", "Kind"), [item("Other")]);
    }

    #[test]
    fn a_name_bound_with_use_or_type_is_what_it_is_bound_to_as_far_as_it_goes() {
        let names = names_of(&[
            (
                "",
                "pub mod song; pub mod rank;\nuse crate::song::Kind as K;\nuse self::rank::{Order, self as r};\n\
                 type Alias = K;\ntype Boxed = Box<song::Kind>;\ntype Refd<'a> = &'a mut song::Kind;\n",
            ),
            ("song", "pub enum Kind { A }\n"),
            ("rank", "pub trait Order {}\n"),
        ]);
        assert_eq!(resolved(&names, "", "K"), [item("song::Kind")]);
        assert_eq!(resolved(&names, "", "Alias"), [item("song::Kind")]);
        assert_eq!(resolved(&names, "", "Order"), [item("rank::Order")]);
        assert_eq!(resolved(&names, "", "r::Order"), [item("rank::Order")]);
        assert_eq!(resolved(&names, "", "Refd"), [item("song::Kind")]);
        // A box of the type is the box, which names a crate or the prelude
        assert_eq!(resolved(&names, "", "Boxed"), [Resolved::External]);
    }

    #[test]
    fn a_name_re_exported_by_another_module_is_followed_to_where_it_is_defined() {
        let names = names_of(&[
            (
                "",
                "pub mod song; pub mod prelude { pub use crate::song::Kind; pub use crate::song::Kind as Genre; }\n",
            ),
            ("song", "pub enum Kind { A }\n"),
        ]);
        assert_eq!(resolved(&names, "", "prelude::Kind"), [item("song::Kind")]);
        assert_eq!(resolved(&names, "", "prelude::Genre"), [item("song::Kind")]);
    }

    #[test]
    fn a_name_that_stands_for_nothing_is_external_unless_a_glob_could_bring_it() {
        let names = names_of(&[
            ("", "pub mod a; pub mod b;\nuse std::fmt::Display;\n"),
            ("a", "use super::*;\nimpl Missing {}\n"),
            ("b", "impl Missing {}\n"),
        ]);
        // A crate, or the prelude
        assert_eq!(resolved(&names, "b", "Missing"), [Resolved::External]);
        assert_eq!(
            resolved(&names, "b", "std::fmt::Display"),
            [Resolved::External]
        );
        assert_eq!(resolved(&names, "", "Display"), [Resolved::External]);
        // The glob of module `a` may bring any name in
        assert_eq!(resolved(&names, "a", "Missing"), [lost("Missing")]);
        // Below a module, a name it does not have is nothing that can be told
        assert_eq!(resolved(&names, "b", "crate::a::Nope"), [lost("Nope")]);
        assert_eq!(resolved(&names, "", "super::x"), [lost("x")]);
    }

    #[test]
    fn a_name_bound_twice_stands_for_both_and_a_cycle_ends() {
        let names = names_of(&[
            (
                "",
                "pub mod a; pub mod b;\nfn f() { use a::Kind as K; }\nfn g() { use b::Kind as K; }\n\
                 pub enum Own {}\nfn h() { use a::Kind as Own; }\n",
            ),
            ("a", "pub enum Kind { A }\n"),
            (
                "b",
                "pub enum Kind { B }\nuse self::X as Y;\nuse self::Y as X;\n",
            ),
        ]);
        assert_eq!(
            resolved(&names, "", "K"),
            [item("a::Kind"), item("b::Kind")]
        );
        // What the module defines comes before what it binds the name to
        assert_eq!(resolved(&names, "", "Own"), [item("Own"), item("a::Kind")]);
        assert_eq!(resolved(&names, "b", "X"), [lost("Y")]);
    }

    /// What `written` stands for in a crate of the one file `source`, which has to be told within 10 s.
    fn resolved_at_once(source: &str, written: &'static str) -> Vec<Resolved> {
        let names = names_of(&[("", source)]);
        let (send, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(resolved(&names, "", written)));
        answer
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the path is resolved within 10 s")
    }

    #[test]
    fn a_name_bound_many_times_to_paths_that_start_with_it_is_resolved_at_once() {
        // Eight bindings, each walked anew at every link, never end
        let of = [
            "log", "info", "warn", "error", "debug", "trace", "Level", "Record",
        ];
        let uses: String = of
            .iter()
            .map(|of| format!("use log::{of} as log;\n"))
            .collect();
        // Each starts from what else `log` stands for: the crate
        assert_eq!(resolved_at_once(&uses, "log::Log"), [Resolved::External]);
        // Nor do two names, each bound many times to paths that start with the other
        let uses: String = of
            .iter()
            .map(|of| format!("use b::{of} as a;\nuse a::{of} as b;\n"))
            .collect();
        assert_eq!(resolved_at_once(&uses, "a::Log"), [lost("Log")]);
    }

    #[test]
    fn a_name_bound_in_a_block_is_read_beside_what_else_the_module_has_of_the_name() {
        let kind = "pub enum Kind { A }\npub struct Other;\n";
        for (written, name, stands) in [
            // Beside a module below, whichever way the block binds it
            (
                "pub mod k {}\nfn f() { use crate::Kind as k; }\n",
                "k",
                vec![Resolved::Module(path("k")), item("Kind")],
            ),
            (
                "pub mod k {}\nconst _: () = { type k = Kind; };\n",
                "k",
                vec![Resolved::Module(path("k")), item("Kind")],
            ),
            // Beside what a glob may bring, unless the module itself has the name
            (
                "use x::*;\nfn f() { type Song = Other; }\n",
                "Song",
                vec![lost("Song"), item("Other")],
            ),
            (
                "use x::*;\nuse self::Kind as Song;\nfn f() { type Song = Other; }\n",
                "Song",
                vec![item("Kind"), item("Other")],
            ),
            // At the top of a module inside a function the name is the module's
            (
                "fn f() { mod n { use x::*; use crate::Kind as K; } }\n",
                "n::K",
                vec![item("Kind")],
            ),
        ] {
            let names = names_of(&[("", format!("{kind}{written}").as_str())]);
            assert_eq!(resolved(&names, "", name), stands, "{written}");
        }
    }

    #[test]
    fn a_name_of_a_block_starts_from_what_else_has_it_and_no_path_from_a_module_sees_it() {
        let names = names_of(&[
            (
                "",
                "pub mod song;\nfn f() { use song::song; }\nfn g() { use crate::Own as song; }\npub struct Own;\n",
            ),
            ("song", "pub fn song() {}\npub struct Kind;\n"),
        ]);
        // Each once, and nothing lost on the way
        assert_eq!(
            resolved(&names, "", "song::Kind"),
            [item("song::Kind"), item("song::song"), item("Own")]
        );
        assert_eq!(
            resolved(&names, "", "crate::song::Kind"),
            [item("song::Kind")]
        );
        // The call of a macro looks like a block, and binds in the module
        let names = names_of(&[(
            "",
            "pub enum Kind { A }\npub mod m { cfg_if! { use super::Kind as K; } }\n",
        )]);
        assert_eq!(resolved(&names, "", "m::K"), [item("Kind")]);
    }

    #[test]
    fn a_path_that_cannot_be_told_is_lost_at_the_name_the_item_has() {
        // A glob brings the enum, and the module gives it another name
        let names = names_of(&[(
            "",
            "use x::*;\ntype K = Kind;\nuse self::m::Song as S;\nmod m {}\n",
        )]);
        assert_eq!(resolved(&names, "", "K"), [lost("Kind")]);
        assert_eq!(resolved(&names, "", "S"), [lost("Song")]);
        // Lost at a module, the item is the last name of what is written
        assert_eq!(resolved(&names, "", "y::Song"), [lost("Song")]);
    }

    #[test]
    fn a_path_is_followed_through_16_links_and_no_more() {
        // `n0` is 16 links from the item, `m0` 17
        let mut uses: String = (1..16)
            .map(|i| format!("use self::n{i} as n{};\n", i - 1))
            .collect();
        uses.push_str("use self::Kind as n15;\nuse self::n0 as m0;\npub enum Kind { A }\n");
        let names = names_of(&[("", &uses)]);
        assert_eq!(resolved(&names, "", "n0"), [item("Kind")]);
        assert_eq!(resolved(&names, "", "m0"), [lost("Kind")]);
    }

    #[test]
    fn a_name_met_again_through_fewer_links_is_followed_anew() {
        // `x` leads to `y` first through `c1` to `c15`, where following `y` is one link too many, then directly
        let mut uses = String::from("use self::c1 as x;\nuse self::y as x;\n");
        uses.extend((1..15).map(|i| format!("use self::c{} as c{i};\n", i + 1)));
        uses.push_str("use self::y as c15;\nuse self::Kind as y;\npub enum Kind { A }\n");
        let names = names_of(&[("", &uses)]);
        assert_eq!(resolved(&names, "", "x"), [lost("Kind"), item("Kind")]);
    }

    #[test]
    fn one_name_in_two_modules_is_two_names() {
        let names = names_of(&[
            (
                "",
                "pub mod a; pub mod b;\nuse self::a::K as x;\nuse self::b::K as x;\npub enum P {}\npub enum Q {}\n",
            ),
            ("a", "pub use crate::P as K;\n"),
            ("b", "pub use crate::Q as K;\n"),
        ]);
        assert_eq!(resolved(&names, "", "x"), [item("P"), item("Q")]);
    }

    #[test]
    fn a_name_bound_to_two_modules_leads_into_both_each_time_it_is_met() {
        let names = names_of(&[(
            "",
            "mod m { pub enum A {} pub enum B {} }\nmod n { pub enum A {} pub enum B {} }\n\
             use self::m as both;\nuse self::n as both;\nuse self::both::A as x;\nuse self::both::B as x;\n",
        )]);
        assert_eq!(
            resolved(&names, "", "x"),
            [item("m::A"), item("n::A"), item("m::B"), item("n::B")]
        );
    }

    #[test]
    fn a_cycle_through_a_module_ends() {
        let names = names_of(&[(
            "",
            "pub mod m { pub use super::x as y; }\nuse self::m::y as x;\n",
        )]);
        assert_eq!(resolved(&names, "", "x"), [lost("y")]);
    }

    #[test]
    fn the_names_of_inline_modules_are_modules_of_their_own() {
        let names = names_of(&[(
            "song",
            "pub mod inner { pub enum Deep { A } mod more { pub struct E; } }\nuse inner::Deep as D;\n\
             enum Top { A }\nimpl Top {}\n",
        )]);
        assert!(names.modules().contains(&path("song::inner::more")));
        assert_eq!(resolved(&names, "song", "D"), [item("song::inner::Deep")]);
        assert_eq!(
            resolved(&names, "song::inner", "more::E"),
            [item("song::inner::more::E")]
        );
        assert_eq!(
            resolved(&names, "song::inner::more", "super::super::Top"),
            [item("song::Top")]
        );
        assert_eq!(names.items_named("Deep"), [path("song::inner::Deep")]);
        // A variant and a method are no item of a module
        assert!(names.items_named("A").is_empty());
    }
}
