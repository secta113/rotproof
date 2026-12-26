//! What a path written in a Rust crate names: the modules of the crate, the names each defines and binds (`use`, a
//! `type` alias), and the item, module or crate a path stands for where it is written. The names are read from the
//! code of each file as one scope per module, which only makes a rule fail more. A path that cannot be told is
//! [`Resolved::Unknown`], and a rule that needs the item then fails on every item of that last name, which is the
//! side that never lets a rule through.
//!
//! The rule: "The vocabularies a port imports" in SPECIFICATION.md.

use std::collections::{BTreeMap, BTreeSet};

use super::{aliases, bindings, in_modules, inline_modules};
use crate::definitions::{Definition, Shape};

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
    /// What cannot be told: the name may come from a glob, or the crate does not define what the path says
    Unknown,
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

/// Where each bound name leads, by the name's path (its module, then the name) and the links followed to reach it.
///
/// This keeps a walk small however often names are bound. Where a name leads does not depend on the segments after it,
/// which are walked from there, so each name is followed once at each number of links, not once for each way of
/// reaching it, and places that are the same are kept as one.
type Followed = BTreeMap<(Vec<String>, usize), Vec<Step>>;

/// The names of a crate: its modules, what each defines, and what each binds.
#[derive(Debug, Clone, Default)]
pub struct Names {
    modules: BTreeSet<Vec<String>>,
    defined: BTreeMap<Vec<String>, BTreeSet<String>>,
    bound: BTreeMap<Vec<String>, BTreeMap<String, Vec<Vec<String>>>>,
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
            for definition in file.outline {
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
            let uses = bindings(file.code)
                .into_iter()
                .map(|(at, name, path)| (at, name, path, false));
            let types = aliases(file.code)
                .into_iter()
                .map(|(at, name, path)| (at, Some(name), path, true));
            for (at, name, path, alias) in uses.chain(types) {
                let module = join(file.module, &in_modules(&bodies, at));
                let Some(name) = name else {
                    names.globbed.insert(module);
                    continue;
                };
                // An alias is the name it gives, and not an item of its own that something else could be
                if alias && let Some(defined) = names.defined.get_mut(&module) {
                    defined.remove(&name);
                }
                names
                    .bound
                    .entry(module)
                    .or_default()
                    .entry(name)
                    .or_default()
                    .push(path);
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
        for step in self.follow(module, path, 0, &mut Followed::new()) {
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
    /// order of the bindings that lead there.
    fn follow(
        &self,
        module: &[String],
        path: &[String],
        depth: usize,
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
            return vec![Step::Ends(Resolved::Unknown)];
        }
        let (steps, rest) = match first.as_str() {
            "crate" => (from(&[], false), rest),
            "self" => (from(module, false), rest),
            // Every `super`, this one too, is walked below
            "super" => (from(module, true), path),
            _ => (self.named(module, first, depth, true, followed), rest),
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
                            None => Step::Ends(Resolved::Unknown),
                        };
                        next.add(above);
                    }
                    Step::In { module, depth, .. } => {
                        for one in self.named(&module, name, depth, false, followed) {
                            next.add(one);
                        }
                    }
                    ends => next.add(ends),
                }
            }
            steps = next.in_order;
        }
        steps
    }

    /// Where `first`, looked up in `module`, leads: a module below it, an item it defines, or what it is bound to.
    /// `bare` says that `first` starts a path, so what the module has no name of may be a crate or the prelude.
    fn named(
        &self,
        module: &[String],
        first: &str,
        depth: usize,
        bare: bool,
        followed: &mut Followed,
    ) -> Vec<Step> {
        let child = join(module, &[first.to_string()]);
        if self.modules.contains(&child) {
            return vec![Step::In {
                module: child,
                depth,
                up: false,
            }];
        }
        // The rest of the path, if any, names a variant or an associated item of it
        let item = self
            .defined
            .get(module)
            .is_some_and(|names| names.contains(first))
            .then(|| Step::Ends(Resolved::Item(child.clone())));
        let Some(paths) = self.bound.get(module).and_then(|names| names.get(first)) else {
            let none = if self.globbed.contains(module) || !bare {
                Resolved::Unknown
            } else {
                Resolved::External
            };
            return vec![item.unwrap_or(Step::Ends(none))];
        };
        let key = (child, depth);
        if let Some(found) = followed.get(&key) {
            return found.clone();
        }
        let mut found = Places::default();
        if let Some(item) = item {
            found.add(item);
        }
        for bound in paths {
            for one in self.follow(module, bound, depth + 1, followed) {
                found.add(one);
            }
        }
        followed.insert(key, found.in_order.clone());
        found.in_order
    }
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
        assert_eq!(resolved(&names, "a", "Missing"), [Resolved::Unknown]);
        // Below a module, a name it does not have is nothing that can be told
        assert_eq!(resolved(&names, "b", "crate::a::Nope"), [Resolved::Unknown]);
        assert_eq!(resolved(&names, "", "super::x"), [Resolved::Unknown]);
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
        assert_eq!(resolved(&names, "b", "X"), [Resolved::Unknown]);
    }

    #[test]
    fn a_name_bound_many_times_to_paths_that_start_with_it_is_resolved_at_once() {
        // Eight bindings, each walked anew at every link, never end
        let uses: String = [
            "log", "info", "warn", "error", "debug", "trace", "Level", "Record",
        ]
        .iter()
        .map(|of| format!("use log::{of} as log;\n"))
        .collect();
        let names = names_of(&[("", &uses)]);
        let (send, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(resolved(&names, "", "log::Log")));
        let found = answer
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the path is resolved within 10 s");
        assert_eq!(found, [Resolved::Unknown]);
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
        assert_eq!(resolved(&names, "", "m0"), [Resolved::Unknown]);
    }

    #[test]
    fn a_name_met_again_through_fewer_links_is_followed_anew() {
        // `x` leads to `y` first through `c1` to `c15`, where following `y` is one link too many, then directly
        let mut uses = String::from("use self::c1 as x;\nuse self::y as x;\n");
        uses.extend((1..15).map(|i| format!("use self::c{} as c{i};\n", i + 1)));
        uses.push_str("use self::y as c15;\nuse self::Kind as y;\npub enum Kind { A }\n");
        let names = names_of(&[("", &uses)]);
        assert_eq!(resolved(&names, "", "x"), [Resolved::Unknown, item("Kind")]);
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
        assert_eq!(resolved(&names, "", "x"), [Resolved::Unknown]);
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
