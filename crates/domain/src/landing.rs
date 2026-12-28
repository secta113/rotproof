//! Where an import of TypeScript lands: through `paths`, a `baseUrl`, the `imports` of a `package.json` or the
//! package of a unit ([`Aliases`]).
//!
//! The answer is a path from the root, found without asking whether a file is there. What needs the tree is asked by
//! the caller: whether a module is under a `baseUrl` ([`Aliases::resolve`] gives the paths to ask about), and whether
//! a package's export leads to a file ([`Reach::Missing`]).
//!
//! The rule: "TypeScript imports" in SPECIFICATION.md.

use std::collections::BTreeSet;

use crate::code::EXTENSIONS;
use crate::glob::escaped;
use crate::paths::{inside, join, normalize, parent, within};

/// One entry of `compilerOptions.paths`: a pattern with at most one `*`, and the first of its targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    /// Before the `*`, or the whole pattern
    pub prefix: String,
    /// After the `*`; `None` for a pattern without one, which matches only itself
    pub suffix: Option<String>,
    /// The target, with `*` where the matched text goes, from the root
    pub target: String,
    /// The config that maps it, for the message
    pub config: String,
}

/// How a specifier that is not relative resolves in this project, from the `tsconfig*.json` files at the root and at
/// the root of each unit.
#[derive(Debug, Default)]
pub struct Aliases {
    /// The directory a specifier that starts with `/` is read from: the root of the part, "" where there is none
    pub home: String,
    pub paths: Vec<Alias>,
    /// The `baseUrl` directories, from the root
    pub base_urls: BTreeSet<String>,
    /// The aliases of each unit whose root holds a `tsconfig*.json` that gives some, once for each root: a file of the
    /// unit resolves through them before those of the project's root
    pub units: Vec<UnitAliases>,
    /// The package of each unit that has a `package.json` with a name, once for each root
    pub packages: Vec<Package>,
    /// The `imports` of each `package.json` at the root of a unit or of the project, once for each root
    pub imports: Vec<SubpathImports>,
    /// What could not be read, each with the config it is in: the aliases it would give are not known
    pub problems: Vec<String>,
}

/// The `imports` of one `package.json`, which a `#name` resolves through from the files under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubpathImports {
    /// The directory the `package.json` is in, from the root
    pub root: String,
    /// The `package.json`, from the root, for the message
    pub config: String,
    /// `imports` as its entries, each a key (`#name`, with at most one `*`) and what it leads to; `None` when the
    /// `package.json` has no `imports`, which still ends the search for one, as Node stops at the nearest
    pub entries: Option<Vec<(String, Target)>>,
}

/// What a specifier that starts with `#` stands for through `imports`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Through {
    /// A path from the root, in the package of the `package.json`
    Path(String),
    /// Another specifier, a package's (`"#dep": "lodash"`), which then resolves as a package does
    Specifier(String),
    /// Nothing that Node or tsc would resolve: the words that say why, after "which", for the message
    Unmapped(String),
}

/// The aliases of the `tsconfig*.json` files at the root of a unit (and the local files they extend).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UnitAliases {
    /// The unit's root, from the root of the tree
    pub root: String,
    pub paths: Vec<Alias>,
    /// The `baseUrl` directories, from the root of the tree
    pub base_urls: BTreeSet<String>,
}

/// Where a specifier lands, as far as the aliases say.
#[derive(Debug, PartialEq, Eq)]
pub enum SpecifierLanding {
    /// A path from the root, or `None` for a package, or a path above the root
    At(Option<String>),
    /// The first of these paths (from the root, under each `baseUrl` in turn) where a module is, by
    /// [`module_files`]; a package when there is none
    UnderBaseUrl(Vec<String>),
}

/// What an `exports` entry leads to, as `package.json` writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A path from the package's root, written `./...`, with a `*` where a pattern's match goes
    Path(String),
    /// Conditions, each with what it leads to, in the order written
    Conditions(Vec<(String, Target)>),
    /// A list, of which the first that leads to a path is taken
    Any(Vec<Target>),
    /// `null`: the subpath is not exported
    Nothing,
}

/// The conditions Rotproof takes, in the order it tries them: `types` is what tsc reads, `import` what an import
/// takes, and `default` what is left. Any other (`node`, `require`, `browser`) is passed over.
const CONDITIONS: [&str; 3] = ["types", "import", "default"];

/// What stands for the `*` of an entry while its target is read, so that the path it leads to can be written as a
/// pattern around what the `*` matched; no path holds it.
const STAR_MARK: &str = "\u{1}";

/// What an entry of `exports` or `imports` leads to, once its conditions are chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Lead {
    /// A path from the package's root
    Path(String),
    /// A package's specifier, which only `imports` may lead to
    Package(String),
}

impl Target {
    /// The path this leads to, `star` put where the pattern's `*` was, from the package's root; `None` when it leads
    /// to none: `null`, a path that is not written `./...`, or none of the three conditions.
    fn path(&self, star: &str) -> Option<String> {
        match self.lead(star, false)? {
            Lead::Path(path) => Some(path),
            Lead::Package(_) => None,
        }
    }

    /// What this leads to, `star` put where the pattern's `*` was: a path written `./...`, or, where `packages` (an
    /// entry of `imports`), a package's specifier. `None` when it leads to neither, or to none of the three conditions.
    fn lead(&self, star: &str, packages: bool) -> Option<Lead> {
        match self {
            Target::Path(path) => match path.strip_prefix("./") {
                Some(rest) => Some(Lead::Path(rest.replace('*', star))),
                None if packages
                    && !path.starts_with("../")
                    && !path.starts_with('/')
                    && !is_url(path) =>
                {
                    Some(Lead::Package(path.replace('*', star)))
                }
                None => None,
            },
            Target::Conditions(conditions) => CONDITIONS.iter().find_map(|wanted| {
                conditions
                    .iter()
                    .find(|(name, _)| name == wanted)
                    .and_then(|(_, target)| target.lead(star, packages))
            }),
            Target::Any(targets) => targets
                .iter()
                .find_map(|target| target.lead(star, packages)),
            Target::Nothing => None,
        }
    }
}

/// Whether `text` starts with a scheme, as a URL does (`node:fs`, `https:`): letters, digits, `+`, `-` and `.` before
/// a `:`, the first a letter.
fn is_url(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// The package of a unit, from its `package.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// `name`: what an import of the package starts with
    pub name: String,
    /// The directory the `package.json` is in, from the root
    pub root: String,
    /// The `package.json`, from the root, for the message
    pub config: String,
    /// `exports` as its entries, each a key (`.` or `./subpath`, with at most one `*`) and what it leads to: a string
    /// or a map of conditions alone is the entry `.`. `None` when the package has no `exports`
    pub exports: Option<Vec<(String, Target)>>,
    /// `types` (or `typings`) and `main`, as written, from the root of the package
    pub types: Option<String>,
    pub main: Option<String>,
}

/// Where an import through a unit's package lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// A path from the root, or `None` for one above the root
    At(Option<String>),
    /// The package has `exports` and the subpath is not among them (or is `null`, or leads to no path by the three
    /// conditions): Node and tsc fail it, and where it would land is not known
    Unlisted {
        /// The `package.json`, from the root
        config: String,
    },
    /// The package exports the subpath, but the path it leads to holds no file: a pattern such as
    /// `"./*": "./src/*/index.ts"` takes `domain/invoice.ts` to `src/domain/invoice.ts/index.ts`. The package never
    /// gives this itself, as it does not look at the tree: the caller that does (`lands`) turns an `At` into it
    Missing {
        /// The `package.json`, from the root
        config: String,
        /// Where the export leads, from the root, where no file is
        path: String,
    },
    /// A subpath import (`#name`) that the `imports` of the nearest `package.json` does not map: Node and tsc fail it,
    /// and where it lands is not known. The package never gives this: the caller that resolves a specifier does
    Unmapped {
        /// Why, after "which" ([`Through::Unmapped`])
        why: String,
    },
}

impl Package {
    /// Where the subpath `sub` of this package (`protocol/inbound`; "" for the package itself) lands.
    pub fn reach(&self, sub: &str) -> Reach {
        let at = |path: &str| Reach::At(normalize(&join(&self.root, path)));
        let Some(exports) = &self.exports else {
            let main = self.types.as_deref().or(self.main.as_deref()).unwrap_or("");
            return at(if sub.is_empty() { main } else { sub });
        };
        let key = if sub.is_empty() {
            ".".to_string()
        } else {
            format!("./{sub}")
        };
        match export_for(exports, &key).and_then(|(target, star)| target.path(&star)) {
            Some(path) => at(&path),
            None => Reach::Unlisted {
                config: self.config.clone(),
            },
        }
    }
}

/// The entry of `exports` that `key` is, and the text a `*` of its key matched: an exact key first, then the pattern
/// with the longest part before its `*`, as Node chooses.
fn export_for<'a>(exports: &'a [(String, Target)], key: &str) -> Option<(&'a Target, String)> {
    if let Some((_, target)) = exports.iter().find(|(name, _)| name == key)
        && !key.contains('*')
    {
        return Some((target, String::new()));
    }
    exports
        .iter()
        .filter(|(name, _)| name.matches('*').count() == 1)
        .filter_map(|(name, target)| {
            let (before, after) = name.split_once('*')?;
            let star = key.strip_prefix(before)?.strip_suffix(after)?;
            // `*` matches at least one character
            (!star.is_empty()).then(|| (before.len(), name.len(), target, star.to_string()))
        })
        .max_by_key(|(before, length, _, _)| (*before, *length))
        .map(|(_, _, target, star)| (target, star))
}

impl Alias {
    /// The alias one entry of `paths`, `pattern` mapped to its first `target`, makes, the target resolved against the
    /// directory `base` (from the root) and the entry kept as the one of `config`. `None` when the entry cannot be
    /// read, as when its target has a `*` that the pattern gives no text for.
    pub fn from_entry(pattern: &str, target: &str, base: &str, config: &str) -> Option<Alias> {
        let stars = pattern.matches('*').count();
        if stars > 1 || target.matches('*').count() > stars {
            return None;
        }
        let (prefix, suffix) = match pattern.split_once('*') {
            Some((prefix, suffix)) => (prefix.to_string(), Some(suffix.to_string())),
            None => (pattern.to_string(), None),
        };
        Some(Alias {
            prefix,
            suffix,
            target: join(base, target),
            config: config.to_string(),
        })
    }

    /// Whether `other` lands where this one does whatever the `*` matches, its target spelled another way or not
    /// (`./src/*`, `././src/*` and `src/*` are one path). Two targets that cannot be folded so ([`folded_target`]) are
    /// one only as written.
    pub fn same_target(&self, other: &Alias) -> bool {
        match (folded_target(&self.target), folded_target(&other.target)) {
            (Some(one), Some(two)) => one == two,
            _ => self.target == other.target,
        }
    }

    /// The target `specifier` maps to, with what the `*` matched in place of the target's `*`; `None` when the
    /// pattern does not match it.
    pub fn mapped(&self, specifier: &str) -> Option<String> {
        self.star(specifier)
            .map(|star| self.target.replacen('*', star, 1))
    }

    /// The pattern of `import.meta.glob` that `pattern` maps to: the target with what the `*` matched in place of its
    /// `*`, and the rest of the target, a path of the tree, escaped so that a pattern reads it as written
    /// (`domain::glob::escaped`); `None` when the pattern of the alias does not match it.
    fn mapped_pattern(&self, pattern: &str) -> Option<String> {
        let star = self.star(pattern)?;
        Some(match self.target.split_once('*') {
            Some((before, after)) => format!("{}{star}{}", escaped(before), escaped(after)),
            None => escaped(&self.target),
        })
    }

    /// What the `*` of this alias matches in `specifier` ("" for an alias without one, which matches only itself);
    /// `None` when it does not match.
    fn star<'a>(&self, specifier: &'a str) -> Option<&'a str> {
        let rest = specifier.strip_prefix(&self.prefix)?;
        match &self.suffix {
            None => rest.is_empty().then_some(rest),
            Some(suffix) => rest.strip_suffix(suffix.as_str()),
        }
    }
}

impl Aliases {
    /// Where `specifier`, imported by the file at `file` (from the root), lands, as far as it is told without the tree:
    /// tried as a relative path, a path from the root of the part, through `paths`, then under each `baseUrl`.
    pub fn resolve(&self, file: &str, specifier: &str) -> SpecifierLanding {
        let specifier = without_query(specifier);
        if is_relative(specifier) {
            return SpecifierLanding::At(normalize(&join(parent(file), specifier)));
        }
        if let Some(from_home) = specifier.strip_prefix('/') {
            // Joined before it is normalized: Vite follows a `..` out of its root, so the import lands there
            return SpecifierLanding::At(normalize(&join(&self.home, from_home)));
        }
        let unit = self.unit_of(file);
        let target = unit
            .and_then(|unit| mapped(&unit.paths, specifier))
            .or_else(|| mapped(&self.paths, specifier));
        if let Some(target) = target {
            return SpecifierLanding::At(normalize(&target));
        }
        let unit_bases = unit.into_iter().flat_map(|unit| unit.base_urls.iter());
        let mut under = Vec::new();
        for base in unit_bases.chain(self.base_urls.iter()) {
            if let Some(path) = normalize(&join(base, specifier))
                && !under.contains(&path)
            {
                under.push(path);
            }
        }
        SpecifierLanding::UnderBaseUrl(under)
    }

    /// Whether an entry of `paths` maps `specifier` for the file at `file`: one of its unit's, or of the root's.
    pub fn maps(&self, file: &str, specifier: &str) -> bool {
        let specifier = without_query(specifier);
        self.unit_of(file)
            .is_some_and(|unit| mapped(&unit.paths, specifier).is_some())
            || mapped(&self.paths, specifier).is_some()
    }

    /// The pattern from the root an entry of `paths` maps the pattern of `import.meta.glob` `pattern` to for the file
    /// at `file`, one of its unit's before one of the root's, the entry chosen as for an import ([`chosen`],
    /// [`Alias::mapped_pattern`]). The pattern is taken as written: a query is not cut from it, as `?` is a wildcard
    /// there. `None` when no entry maps it, and `Some(None)` for a pattern above the root.
    pub fn through_paths(&self, file: &str, pattern: &str) -> Option<Option<String>> {
        let through = |paths: &[Alias]| chosen(paths, |alias| alias.mapped_pattern(pattern));
        self.unit_of(file)
            .and_then(|unit| through(&unit.paths))
            .or_else(|| through(&self.paths))
            .map(|target| normalize(&target))
    }

    /// The aliases of the innermost unit whose root holds `file`.
    fn unit_of(&self, file: &str) -> Option<&UnitAliases> {
        self.units
            .iter()
            .filter(|unit| within(file, &unit.root))
            .max_by_key(|unit| unit.root.len())
    }

    /// Where `specifier` lands through the package of a unit ([`Aliases::package_of`]), or `None` when it names no such
    /// package.
    pub fn package(&self, specifier: &str) -> Option<Reach> {
        self.package_of(specifier)
            .map(|(package, sub)| package.reach(sub))
    }

    /// The package of a unit whose name `specifier` starts with (the longest, when two do), and the subpath that is
    /// left of it (`protocol/inbound`; "" for the package itself).
    pub fn package_of<'a>(&'a self, specifier: &'a str) -> Option<(&'a Package, &'a str)> {
        let specifier = without_query(specifier);
        self.packages
            .iter()
            .filter_map(|package| {
                let rest = specifier.strip_prefix(&package.name)?;
                let sub = if rest.is_empty() {
                    rest
                } else {
                    rest.strip_prefix('/')?
                };
                Some((package, sub))
            })
            .max_by_key(|(package, _)| package.name.len())
    }

    /// What `specifier`, imported by the file at `file` (from the root), stands for through the `imports` of the
    /// nearest `package.json` above the file; `None` when it does not start with `#`. It is asked after `paths` and a
    /// `baseUrl`, which tsc tries first.
    pub fn through_imports(&self, file: &str, specifier: &str) -> Option<Through> {
        self.subpath(file, without_query(specifier), false)
    }

    /// What the pattern of `import.meta.glob` `pattern`, written in the file at `file` (from the root), stands for
    /// through the `imports` of the nearest `package.json`, as [`Aliases::through_imports`] says of a specifier, but
    /// for the pattern: it is taken as written, a `?` is a wildcard and no query, and a path it leads to is a pattern
    /// that matches that path alone but for what the `*` of the entry matched, which is the text of the pattern (as
    /// [`Alias::mapped_pattern`] makes one of `paths`). `None` when it does not start with `#`.
    pub fn through_imports_pattern(&self, file: &str, pattern: &str) -> Option<Through> {
        self.subpath(file, pattern, true)
    }

    /// [`Aliases::through_imports`] for the text `specifier` as it stands, with the path it leads to written as a
    /// pattern when `pattern` is true.
    fn subpath(&self, file: &str, specifier: &str, pattern: bool) -> Option<Through> {
        if !specifier.starts_with('#') {
            return None;
        }
        let Some(scope) = self
            .imports
            .iter()
            .filter(|scope| inside(file, &scope.root))
            .max_by_key(|scope| scope.root.len())
        else {
            return Some(Through::Unmapped(
                "no package.json at the root of the file's unit or of the project maps in its imports".to_string(),
            ));
        };
        let config = &scope.config;
        let Some(entries) = &scope.entries else {
            return Some(Through::Unmapped(format!(
                "the nearest package.json, {config}, has no imports to map"
            )));
        };
        let unmapped = || {
            Through::Unmapped(format!(
                "the imports of {config} do not map to a path written ./... or to a package"
            ))
        };
        // What the `*` of the entry matched goes where the target has its `*`, as it is, and the rest of a path is
        // written as a pattern reads it when it is one
        let (target, star) = match export_for(entries, specifier) {
            Some((target, star)) => (Some(target), star),
            None => (None, String::new()),
        };
        let put = |text: &str| text.replace(STAR_MARK, &star);
        Some(
            match target.and_then(|target| target.lead(STAR_MARK, true)) {
                Some(Lead::Path(path)) => {
                    let path_put = put(&path);
                    let refused = path_put.split('/').any(|part| {
                        matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case("node_modules")
                    });
                    if refused {
                        Through::Unmapped(format!(
                            "the imports of {config} map to {path_put:?}, a path Node refuses (an empty part, ., .. \
                             or node_modules)"
                        ))
                    } else if pattern {
                        let written: Vec<String> = path.split(STAR_MARK).map(escaped).collect();
                        Through::Path(join(&escaped(&scope.root), &written.join(&star)))
                    } else {
                        Through::Path(join(&scope.root, &path_put))
                    }
                }
                // Node does not resolve a subpath import through another
                Some(Lead::Package(other)) if !other.starts_with('#') => {
                    Through::Specifier(put(&other))
                }
                Some(Lead::Package(_)) | None => unmapped(),
            },
        )
    }
}

/// The parts of `target` with `.`, `..` and empty parts folded and the part that holds the `*` kept as it is, so that
/// two targets with the same parts land on the same path whatever the `*` matches: [`Aliases::resolve`] folds the path
/// after it puts the match in, and the parts before the match fold the same whatever it is. `None` when they need not:
/// a `..` after the `*`, which takes back a part of the match, or a target that climbs above the root.
fn folded_target(target: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = target.split('/').collect();
    let star = parts.iter().position(|part| part.contains('*'));
    let (before, from_star) = parts.split_at(star.unwrap_or(parts.len()));
    if from_star.contains(&"..") {
        return None;
    }
    let mut folded: Vec<String> = normalize(&before.join("/"))?
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    folded.extend(
        from_star
            .iter()
            .filter(|part| !matches!(**part, "" | "."))
            .map(|part| part.to_string()),
    );
    Some(folded)
}

/// The target of the alias among `paths` that maps `specifier` ([`chosen`]).
fn mapped(paths: &[Alias], specifier: &str) -> Option<String> {
    chosen(paths, |alias| alias.mapped(specifier))
}

/// What `target` gives for the alias among `paths` that TypeScript takes, of those it gives something for: one without
/// a `*`, which matches the whole text, before any pattern; then the longest prefix; and of two as long, the one
/// written first.
fn chosen(paths: &[Alias], target: impl Fn(&Alias) -> Option<String>) -> Option<String> {
    paths
        .iter()
        // `max_by_key` gives the last of those that are equal
        .rev()
        .filter_map(|alias| Some((alias, target(alias)?)))
        .max_by_key(|(alias, _)| (alias.suffix.is_none(), alias.prefix.len()))
        .map(|(_, target)| target)
}

/// Whether `specifier` is spelled as an alias of the project's own files, `@/...` or `~/...`, which is how no package
/// of npm is named.
pub fn is_alias_spelling(specifier: &str) -> bool {
    let specifier = without_query(specifier);
    specifier.starts_with("@/") || specifier.starts_with("~/")
}

/// `specifier` without a query: the part before the first `?`.
pub fn without_query(specifier: &str) -> &str {
    specifier.split('?').next().unwrap_or(specifier)
}

/// The scheme `specifier` starts with and what follows its colon, when it starts with one as RFC 3986 writes a scheme:
/// `node:fs` is `node` and `fs`, `web+x:y` is `web+x` and `y`. `None` for `./a:b`, `@x:y/z` and `1a:b`, whose colon
/// makes no scheme. Node reads a specifier as a URL by the same form, so every check that asks whether a specifier
/// names a package asks here.
pub fn scheme(specifier: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = specifier.split_once(':')?;
    let mut chars = scheme.chars();
    let written = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    written.then_some((scheme, rest))
}

/// Whether `specifier` is relative to the file that imports it: `.`, `..`, or a path that starts with either.
fn is_relative(specifier: &str) -> bool {
    specifier == "."
        || specifier == ".."
        || specifier.starts_with("./")
        || specifier.starts_with("../")
}

/// The files that make a module at `path` (from the root), any one of them enough: the file itself, with one of
/// [`EXTENSIONS`], or an `index` in it.
pub fn module_files(path: &str) -> Vec<String> {
    let mut files = vec![path.to_string()];
    for extension in EXTENSIONS {
        files.push(format!("{path}.{extension}"));
        files.push(format!("{path}/index.{extension}"));
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alias_with_the_longest_prefix_maps_and_a_suffix_must_match() {
        let alias = |pattern: &str, target: &str| {
            Alias::from_entry(pattern, target, "", "tsconfig.json").unwrap()
        };
        let aliases = Aliases {
            paths: vec![
                alias("@/*", "src/*"),
                alias("@/ui/*", "lib/ui/*"),
                alias("#styles/*.css", "src/styles/*.css"),
                alias("#theme", "src/theme"),
            ],
            ..Aliases::default()
        };
        let at = |s: &str| match aliases.resolve("src/a.ts", s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(at("@/domain/song"), Some("src/domain/song".into()));
        assert_eq!(at("@/ui/button"), Some("lib/ui/button".into()));
        assert_eq!(at("#styles/main.css"), Some("src/styles/main.css".into()));
        assert_eq!(at("#theme"), Some("src/theme".into()));
        // A pattern without `*` matches only itself, and one with a suffix only what ends in it
        assert_eq!(
            aliases.resolve("src/a.ts", "#theme/dark"),
            SpecifierLanding::UnderBaseUrl(Vec::new())
        );
        assert_eq!(
            aliases.resolve("src/a.ts", "#styles/main.scss"),
            SpecifierLanding::UnderBaseUrl(Vec::new())
        );
    }

    #[test]
    fn an_entry_of_paths_with_one_star_at_most_on_both_sides_is_an_alias() {
        let alias = Alias::from_entry("@/*", "*", "src", "tsconfig.app.json").unwrap();
        assert_eq!(alias.prefix, "@/");
        assert_eq!(alias.suffix.as_deref(), Some(""));
        assert_eq!(alias.target, "src/*");
        assert_eq!(alias.config, "tsconfig.app.json");
        // A pattern without `*` is itself, and so is its target, from the root when the base is
        let theme = Alias::from_entry("#theme", "ui/theme", "", "tsconfig.json").unwrap();
        assert_eq!((theme.prefix.as_str(), theme.suffix), ("#theme", None));
        assert_eq!(theme.target, "ui/theme");
        // A suffix is what follows the `*`
        let css = Alias::from_entry("#styles/*.css", "s/*.css", "src", "t.json").unwrap();
        assert_eq!(
            (css.prefix.as_str(), css.suffix.as_deref()),
            ("#styles/", Some(".css"))
        );
        // Two `*` in the pattern, or more in the target than in the pattern, cannot be read
        for (pattern, target) in [("*/*", "src/*"), ("a", "src/*"), ("a/*", "*/*")] {
            assert_eq!(
                Alias::from_entry(pattern, target, "", "t.json"),
                None,
                "{pattern} {target}"
            );
        }
    }

    #[test]
    fn two_targets_are_one_when_they_land_on_one_path_whatever_the_star_matches() {
        let target =
            |base: &str, target: &str| Alias::from_entry("@/*", target, base, "t.json").unwrap();
        let same = |one: &Alias, two: &Alias| (one.same_target(two), two.same_target(one));
        let src = target("", "src/*");
        // `./`, a base of `.` read through `./tsconfig.json`, an empty part, a `..` before the `*`, and a `.` or an
        // empty part after it
        for (base, written) in [
            ("", "./src/*"),
            ("./.", "src/*"),
            (".", "./src/*"),
            ("", "src//*"),
            ("lib/..", "src/*"),
            ("", "src/*/"),
            ("", "src/*/."),
        ] {
            assert_eq!(
                same(&src, &target(base, written)),
                (true, true),
                "{base} {written}"
            );
        }
        // Another directory, the `*` in another part, or after the `..` the match takes back
        for (base, written) in [("", "lib/*"), ("", "src/x*"), ("", "src/*/../lib")] {
            assert_eq!(
                same(&src, &target(base, written)),
                (false, false),
                "{written}"
            );
        }
        // Above the root, or with a `..` after the `*`, a target is one only with itself as written
        for written in ["../src/*", "src/*/../lib"] {
            assert!(
                target("", written).same_target(&target("", written)),
                "{written}"
            );
        }
        assert!(!target("", "../src/*").same_target(&target("", "./../src/*")));
        // Two targets that are one land on one path, whatever the `*` matches: several parts, a `..` or nothing
        let aliases = |alias: Alias| Aliases {
            paths: vec![alias],
            ..Aliases::default()
        };
        for specifier in ["@/a", "@/a/b", "@/../x", "@/"] {
            assert_eq!(
                aliases(src.clone()).resolve("x.ts", specifier),
                aliases(target("./.", "./src//*/.")).resolve("x.ts", specifier),
                "{specifier}"
            );
        }
    }

    #[test]
    fn a_relative_or_rooted_specifier_resolves_against_the_file() {
        let aliases = Aliases::default();
        let at = |s: &str| match aliases.resolve("src/ui/atoms/button.tsx", s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(at("../molecules/row"), Some("src/ui/molecules/row".into()));
        assert_eq!(
            at("./theme.css?inline"),
            Some("src/ui/atoms/theme.css".into())
        );
        assert_eq!(at("../../domain"), Some("src/domain".into()));
        assert_eq!(at("/src/utils/x"), Some("src/utils/x".into()));
        assert_eq!(at("../../../../../out"), None);
        assert_eq!(at("/../out"), None);
        // Without a baseUrl, nothing to ask about: a package
        assert_eq!(
            aliases.resolve("src/a.ts", "react"),
            SpecifierLanding::UnderBaseUrl(Vec::new())
        );
    }

    #[test]
    fn in_a_part_a_rooted_specifier_resolves_against_the_root_of_the_part() {
        let aliases = Aliases {
            home: "apps/ui".into(),
            ..Aliases::default()
        };
        let at = |s: &str| match aliases.resolve("apps/ui/src/domain/a.ts", s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(at("/src/domain/b"), Some("apps/ui/src/domain/b".into()));
        assert_eq!(at("/src/logo.svg?url"), Some("apps/ui/src/logo.svg".into()));
        // Out of the part it lands beside it, and only above the root of the repository nowhere
        assert_eq!(at("/../web/src/a"), Some("apps/web/src/a".into()));
        assert_eq!(at("/../../../out"), None);
        // A relative one is from the file, as anywhere
        assert_eq!(at("../b"), Some("apps/ui/src/b".into()));
    }

    #[test]
    fn a_file_of_a_unit_resolves_through_the_aliases_of_its_unit_before_those_of_the_root() {
        let alias = |pattern: &str, target: &str, config: &str| {
            Alias::from_entry(pattern, target, "", config).unwrap()
        };
        let aliases = Aliases {
            paths: vec![
                alias("@/*", "src/*", "tsconfig.json"),
                alias("#root", "src/root", "tsconfig.json"),
            ],
            base_urls: ["src".to_string()].into(),
            units: vec![
                UnitAliases {
                    root: "packages/billing".into(),
                    paths: vec![alias(
                        "@/*",
                        "packages/billing/src/*",
                        "packages/billing/tsconfig.json",
                    )],
                    base_urls: ["packages/billing/src".to_string()].into(),
                },
                UnitAliases {
                    root: "packages/billing/nested".into(),
                    paths: vec![alias(
                        "@/*",
                        "packages/billing/nested/lib/*",
                        "packages/billing/nested/tsconfig.json",
                    )],
                    base_urls: BTreeSet::new(),
                },
            ],
            ..Aliases::default()
        };
        let at = |file: &str, s: &str| match aliases.resolve(file, s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        // The unit's alias wins in the unit, the innermost unit's in a nested one, and the root's everywhere else
        assert_eq!(
            at("packages/billing/src/domain/a.ts", "@/infra/db"),
            Some("packages/billing/src/infra/db".into())
        );
        assert_eq!(
            at("packages/billing/nested/lib/a.ts", "@/b"),
            Some("packages/billing/nested/lib/b".into())
        );
        assert_eq!(at("src/domain/a.ts", "@/b"), Some("src/b".into()));
        // A directory that only starts with the unit's name is not in it
        assert_eq!(at("packages/billing-old/a.ts", "@/b"), Some("src/b".into()));
        // What the unit does not map, the root's aliases still do
        assert_eq!(
            at("packages/billing/src/a.ts", "#root"),
            Some("src/root".into())
        );
        // The unit's `baseUrl` is asked about first, then the root's
        assert_eq!(
            aliases.resolve("packages/billing/src/a.ts", "domain/song"),
            SpecifierLanding::UnderBaseUrl(vec![
                "packages/billing/src/domain/song".into(),
                "src/domain/song".into()
            ])
        );
    }

    #[test]
    fn only_at_slash_and_tilde_slash_are_spelled_as_an_alias() {
        for alias in ["@/a", "~/a/b", "@/a.md?raw", "~/"] {
            assert!(is_alias_spelling(alias), "{alias}");
        }
        for other in [
            "~icons/mdi/home",
            "@scope/pkg",
            "#internal",
            "./a",
            "/a",
            "react",
            "@",
        ] {
            assert!(!is_alias_spelling(other), "{other}");
        }
    }

    /// What TypeScript takes, measured with tsc 5.9 and 7.1 in both orders of the keys.
    #[test]
    fn of_two_entries_of_paths_an_exact_one_wins_then_the_longer_prefix_then_the_first_written() {
        let lands = |entries: [(&str, &str); 2], specifier: &str| {
            let alias = |(pattern, target): (&str, &str)| {
                Alias::from_entry(pattern, target, "", "tsconfig.json").unwrap()
            };
            let aliases = Aliases {
                paths: entries.into_iter().map(alias).collect(),
                ..Aliases::default()
            };
            // An import and a pattern of `import.meta.glob` go through the same entry
            let globbed = aliases.through_paths("src/a.ts", specifier).flatten();
            match aliases.resolve("src/a.ts", specifier) {
                SpecifierLanding::At(path) if path == globbed => path.unwrap(),
                other => panic!("{other:?}, and as a pattern {globbed:?}"),
            }
        };
        let exact = [("@app", "one.ts"), ("@app*", "two.ts")];
        let longer = [("@a/b/*", "one.ts"), ("@a/*", "two.ts")];
        for ([one, two], specifier) in [(exact, "@app"), (longer, "@a/b/m")] {
            assert_eq!(lands([one, two], specifier), "one.ts", "{specifier}");
            assert_eq!(
                lands([two, one], specifier),
                "one.ts",
                "{specifier}, the other way round"
            );
        }
        assert_eq!(lands(exact, "@apple"), "two.ts");
        let as_long = [("@a/*", "one.ts"), ("@a/*.x", "two.ts")];
        assert_eq!(lands(as_long, "@a/m.x"), "one.ts");
        let [one, two] = as_long;
        assert_eq!(lands([two, one], "@a/m.x"), "two.ts");
    }

    #[test]
    fn paths_map_a_specifier_for_a_file_through_its_unit_or_the_root() {
        let alias = |pattern: &str, target: &str| {
            Alias::from_entry(pattern, target, "", "tsconfig.json").unwrap()
        };
        let aliases = Aliases {
            paths: vec![alias("~/*", "src/*")],
            units: vec![UnitAliases {
                root: "packages/a".into(),
                paths: vec![alias("@/*", "packages/a/src/*")],
                base_urls: BTreeSet::new(),
            }],
            ..Aliases::default()
        };
        assert!(aliases.maps("packages/a/src/x.ts", "@/y?raw"));
        assert!(aliases.maps("packages/a/src/x.ts", "~/y"));
        assert!(!aliases.maps("packages/b/src/x.ts", "@/y"));
        assert!(aliases.maps("packages/b/src/x.ts", "~/y"));
    }

    #[test]
    fn under_a_base_url_a_specifier_is_each_path_it_names_in_turn() {
        let aliases = Aliases {
            base_urls: ["src".to_string(), "lib".to_string()].into(),
            ..Aliases::default()
        };
        assert_eq!(
            aliases.resolve("src/a.ts", "domain/song?raw"),
            SpecifierLanding::UnderBaseUrl(vec![
                "lib/domain/song".into(),
                "src/domain/song".into()
            ])
        );
        let files = module_files("src/domain/song");
        assert_eq!(files.len(), 1 + 2 * EXTENSIONS.len());
        assert!(files.contains(&"src/domain/song".into()));
        assert!(files.contains(&"src/domain/song.tsx".into()));
        assert!(files.contains(&"src/domain/song/index.mjs".into()));
    }

    #[test]
    fn a_subpath_import_stands_for_what_the_imports_of_the_nearest_package_json_map() {
        let path = |p: &str| Target::Path(p.to_string());
        let scope = |root: &str, entries: Option<Vec<(&str, Target)>>| SubpathImports {
            root: root.to_string(),
            config: join(root, "package.json"),
            entries: entries.map(|e| e.into_iter().map(|(k, t)| (k.to_string(), t)).collect()),
        };
        let aliases = Aliases {
            imports: vec![
                scope(
                    "",
                    Some(vec![
                        ("#infra/*", path("./src/infrastructure/*")),
                        ("#infra/db", path("./src/infrastructure/outbound/db.ts")),
                        ("#helper", path("./libs/helper.ts")),
                        ("#dep", path("lodash")),
                        ("#fp/*", path("lodash/*")),
                        ("#fs", path("node:fs")),
                        ("#up", path("../outside.ts")),
                        ("#rooted", path("/etc/x")),
                        ("#loop", path("#helper")),
                        ("#gone", Target::Nothing),
                        ("#dots/*", path("./src/*")),
                        ("#modules", path("./node_modules/x/index.js")),
                        (
                            "#env",
                            Target::Conditions(vec![
                                ("node".into(), path("./src/node.ts")),
                                ("import".into(), path("./src/browser.ts")),
                            ]),
                        ),
                    ]),
                ),
                scope(
                    "packages/billing",
                    Some(vec![("#infra/*", path("./src/infra/*"))]),
                ),
                scope("packages/plain", None),
            ],
            ..Aliases::default()
        };
        let at = |file: &str, specifier: &str| aliases.through_imports(file, specifier);
        let to_path = |p: &str| Some(Through::Path(p.into()));
        let to_package = |p: &str| Some(Through::Specifier(p.into()));
        // A path in the package: the exact key before the pattern, the query left off, a condition of the three
        assert_eq!(
            at("src/domain/a.ts", "#infra/cache"),
            to_path("src/infrastructure/cache")
        );
        assert_eq!(
            at("src/domain/a.ts", "#infra/db"),
            to_path("src/infrastructure/outbound/db.ts")
        );
        assert_eq!(
            at("src/domain/a.ts", "#helper?raw"),
            to_path("libs/helper.ts")
        );
        assert_eq!(at("src/domain/a.ts", "#env"), to_path("src/browser.ts"));
        // A package, the match put in its subpath
        assert_eq!(at("src/domain/a.ts", "#dep"), to_package("lodash"));
        assert_eq!(at("src/domain/a.ts", "#fp/map"), to_package("lodash/map"));
        // The nearest package.json decides: a unit's, and one with no imports, which ends the search
        assert_eq!(
            at("packages/billing/src/domain/a.ts", "#infra/db"),
            to_path("packages/billing/src/infra/db")
        );
        assert!(
            matches!(at("packages/plain/src/a.ts", "#infra/db"), Some(Through::Unmapped(why)) if why.contains("has no imports"))
        );
        // What Node refuses or does not map
        for specifier in [
            "#missing",
            "#gone",
            "#fs",
            "#up",
            "#rooted",
            "#loop",
            "#dots/../x",
            "#dots/./x",
            "#modules",
        ] {
            assert!(
                matches!(at("src/domain/a.ts", specifier), Some(Through::Unmapped(_))),
                "{specifier}"
            );
        }
        // Not a subpath import
        assert_eq!(at("src/domain/a.ts", "lodash"), None);
        assert_eq!(at("src/domain/a.ts", "./a"), None);
        // No package.json above the file
        let none = Aliases::default();
        assert!(matches!(
            none.through_imports("src/a.ts", "#x"),
            Some(Through::Unmapped(_))
        ));
    }

    #[test]
    fn an_export_leads_to_a_path_alone_where_an_import_may_lead_to_a_package() {
        let target = Target::Any(vec![
            Target::Path("lodash".into()),
            Target::Path("./a/*.ts".into()),
        ]);
        assert_eq!(target.path("x"), Some("a/x.ts".into()));
        assert_eq!(target.lead("x", true), Some(Lead::Package("lodash".into())));
        for url in ["node:fs", "https://x", "data:text/javascript,"] {
            assert!(is_url(url), "{url}");
        }
        for name in ["lodash", "@scope/pkg", "fs", "a/b:c", ":x", "1a:b"] {
            assert!(!is_url(name), "{name}");
        }
    }
}
