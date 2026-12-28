//! Where a TypeScript import lands, the tree asked whether a module is under a `baseUrl`, and whether the module is a
//! test; what a file says by a `#name` that stands for a package, said by that package ([`by_package`]); and the files
//! a call of Vite's `import.meta.glob` imports, found in the tree ([`globbed`]).
//!
//! The rules: "TypeScript imports", "TypeScript imports of a test" and "Vite's `import.meta.glob`" in SPECIFICATION.md.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;

use crate::glob::expand;
use crate::tree::Seen;
use domain::code::{GlobImport, Import, Source, is_source, split_typescript_name, typescript_name};
use domain::declaration::Declared;
use domain::import_glob::{Unresolved, resolved, specifier};
use domain::landing::{Aliases, Reach, SpecifierLanding, Through, module_files};
use domain::layers::{Language, Layout};
use domain::outside::Why;
use domain::paths::{file_name, join};
use domain::units::package_roots;
use protocol::outbound::{Parsers, Tree};

/// The declaration and the TypeScript source an import of a `.js` file stands for, which a project that writes `.js` in
/// its imports (as `nodenext` asks) has the source of beside it
const SOURCE_OF: [(&str, &[&str]); 4] = [
    (".js", &[".ts", ".tsx", ".d.ts"]),
    (".jsx", &[".tsx"]),
    (".mjs", &[".mts", ".d.mts"]),
    (".cjs", &[".cts", ".d.cts"]),
];

/// The imports the calls of `import.meta.glob` in the file at `path` make, and what the direction check fails of them.
#[derive(Debug, Default)]
pub struct Globbed {
    /// An import of each file a call matches, on the line of the call, by its relative path from the file
    /// (`domain::import_glob::specifier`), so that it is judged as an import of that file written by hand is; and one
    /// of the place a pattern that matches no file starts from, when git ignores it
    pub imports: Vec<(usize, Import)>,
    /// A call that cannot be read, a pattern whose alias no `paths` maps (a `#name` also needs the `imports` of a
    /// `package.json` to), and a pattern that matches no file
    pub problems: Vec<String>,
}

/// What the calls `globs` of `import.meta.glob` in the file at `path` import: each pattern resolved
/// (`domain::import_glob::resolved`, which `aliases` and `root` are for) and matched against the files of the tree.
/// What a pattern that matches none of them imports, or that it fails, is decided here, as only the tree tells whether
/// git ignores the place it starts from.
pub fn globbed(
    tree: &dyn Tree,
    aliases: &Aliases,
    root: &str,
    path: &str,
    globs: &[(usize, Result<GlobImport, String>)],
) -> io::Result<Globbed> {
    let mut globbed = Globbed::default();
    for (line, call) in globs {
        let unreadable = |why: &str| {
            format!(
                "{path}:{line}: imports through import.meta.glob what cannot be judged, as its {why}"
            )
        };
        let call = match call {
            Ok(call) => call,
            Err(why) => {
                globbed.problems.push(unreadable(why));
                continue;
            }
        };
        let expanding = match resolved(call, path, root, aliases) {
            Ok(expanding) => expanding,
            Err(Unresolved::Unreadable(why)) => {
                globbed.problems.push(unreadable(&why));
                continue;
            }
            Err(Unresolved::Subpath { pattern, why }) => {
                globbed.problems.push(format!(
                    "{path}:{line}: imports through import.meta.glob {pattern}, which {why}, so its layer cannot be \
                     judged: map it in the imports of the package.json, or write the pattern from the file (./) or \
                     from the root (/)"
                ));
                continue;
            }
            Err(Unresolved::Unmapped(pattern)) => {
                globbed.problems.push(format!(
                    "{path}:{line}: imports through import.meta.glob {pattern}, which no compilerOptions.paths of a \
                     tsconfig*.json at the project's root or at the root of the file's unit maps, so its layer cannot \
                     be judged: map it in paths, which tsc reads where it does not read the bundler's alias, or write \
                     the pattern from the file (./) or from the root (/)"
                ));
                continue;
            }
        };
        let expansion = expand(tree, &expanding.globs, &[path])?;
        // A pattern that starts in what git ignores (code a build generates) matches no file on a fresh checkout, and
        // as many once it is built, as the walk yields none of it: it is an import of where it starts, written by hand,
        // so that `unchecked` lists it and a layer cannot hold it unread, as for any import of that code. Once for each
        // place, whatever the number of patterns that start there
        let mut ignored: Vec<&str> = Vec::new();
        for unmatched in expansion.unmatched {
            let start = &expanding.starts[unmatched];
            if !start.at.is_empty() && tree.ignores(&start.at) {
                if start.code && !ignored.contains(&start.at.as_str()) {
                    ignored.push(&start.at);
                    // A directory whose name holds a dot (`gen.v2`) is read as a file by the import of it written by
                    // hand, which names no code where no file is there: what the pattern says it names is code, so the
                    // import is of a module in it (`gen.v2/index`), which no name can make an asset
                    let place = if !start.whole && file_name(&start.at).contains('.') {
                        join(&start.at, "index")
                    } else {
                        start.at.clone()
                    };
                    globbed.imports.push((
                        *line,
                        Import {
                            specifier: specifier(path, &place),
                            names: call.names.clone(),
                        },
                    ));
                }
                continue;
            }
            let pattern = &expanding.written[unmatched];
            globbed.problems.push(format!(
                "{path}:{line}: imports through import.meta.glob {pattern}, which matches no file, so it imports \
                 nothing: fix a pattern its files moved away from, or take it out (a file git ignores, one under a \
                 name that starts with a dot and, unless exhaustive is true, one in node_modules are matched by none)"
            ));
        }
        for matched in expansion.matched {
            globbed.imports.push((
                *line,
                Import {
                    specifier: specifier(path, &matched),
                    names: call.names.clone(),
                },
            ));
        }
    }
    Ok(globbed)
}

/// The aliases of a TypeScript project, which say where a specifier lands: `None` in another language.
pub fn aliases_of(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
) -> io::Result<Option<Aliases>> {
    match layout.language {
        Language::TypeScript => parsers
            .typescript_aliases(tree, &declared.home, &package_roots(&declared.units))
            .map(Some),
        Language::Python | Language::Rust => Ok(None),
    }
}

/// Where `specifier`, imported by the file at `file` (from the root), lands: through `paths`, then a `baseUrl` where a
/// module is, then, for a `#name`, the `imports` of the nearest `package.json`, then the package of a unit, as tsc
/// tries them. A path from the root, or `At(None)` for a package that is no unit's, or a path above the root;
/// `Unlisted` for a package of a unit that does not export what is imported; `Missing` for one that exports it as a
/// path where no file is; and `Unmapped` for a `#name` that the `imports` do not map.
pub fn lands(tree: &dyn Tree, aliases: &Aliases, file: &str, specifier: &str) -> Reach {
    if let Some(path) = local(tree, aliases, file, specifier) {
        return Reach::At(path);
    }
    match aliases.through_imports(file, specifier) {
        Some(Through::Path(path)) => Reach::At(Some(path)),
        Some(Through::Specifier(other)) => through_package(tree, aliases, &other),
        Some(Through::Unmapped(why)) => Reach::Unmapped { why },
        None => through_package(tree, aliases, specifier),
    }
}

/// The package's specifier a `#name` of the file at `file` stands for, when the `imports` of the nearest `package.json`
/// map it to one (`"#dep": "lodash"` gives `lodash`) and neither `paths` nor a `baseUrl` takes it first; `None` for
/// any other specifier. A check that judges a package by its name asks it, so that the import is the package's.
pub fn stands_for(
    tree: &dyn Tree,
    aliases: &Aliases,
    file: &str,
    specifier: &str,
) -> Option<String> {
    if !specifier.starts_with('#') || local(tree, aliases, file, specifier).is_some() {
        return None;
    }
    match aliases.through_imports(file, specifier)? {
        Through::Specifier(other) => Some(other),
        Through::Path(_) | Through::Unmapped(_) => None,
    }
}

/// `read`, the file at `file`, with what it says by a `#name` that stands for a package ([`stands_for`]) said by the
/// package: `"#fs": "fs"` is `fs` where it is imported and in the names of its uses and its types. Every check that
/// judges a module by its name asks it, so that no name of the project's own hides the package.
pub fn by_package<'r>(
    tree: &dyn Tree,
    aliases: &Aliases,
    file: &str,
    read: &'r Source<Import>,
) -> Cow<'r, Source<Import>> {
    let packages: BTreeMap<&str, String> = read
        .imports
        .iter()
        .filter_map(|(_, import)| {
            let package = stands_for(tree, aliases, file, &import.specifier)?;
            Some((import.specifier.as_str(), package))
        })
        .collect();
    if packages.is_empty() {
        return Cow::Borrowed(read);
    }
    let renamed = |name: &str| -> Option<String> {
        let (module, parts) = split_typescript_name(name);
        let package = packages.get(module?.as_str())?;
        Some(typescript_name(Some(package), &parts))
    };
    let mut said = read.clone();
    for (_, import) in &mut said.imports {
        if let Some(package) = packages.get(import.specifier.as_str()) {
            import.specifier.clone_from(package);
        }
    }
    for used in &mut said.uses {
        if let Some(name) = renamed(&used.name) {
            used.name = name;
        }
    }
    for typed in &mut said.typing.names {
        if let Some(name) = renamed(&typed.name) {
            typed.name = name;
        }
    }
    Cow::Owned(said)
}

/// Where `specifier` lands through `paths`, or through a `baseUrl` where a module is: `Some` with the path (`None` in
/// it for a package, or a path above the root, that `paths` gives), `None` when neither takes it.
fn local(
    tree: &dyn Tree,
    aliases: &Aliases,
    file: &str,
    specifier: &str,
) -> Option<Option<String>> {
    match aliases.resolve(file, specifier) {
        SpecifierLanding::At(path) => Some(path),
        SpecifierLanding::UnderBaseUrl(paths) => paths
            .into_iter()
            .find(|path| {
                module_files(path)
                    .iter()
                    .any(|file| tree.found(file) == Some(false))
            })
            .map(Some),
    }
}

/// Where `specifier` lands through the package of a unit, or `At(None)` for a package that is no unit's.
fn through_package(tree: &dyn Tree, aliases: &Aliases, specifier: &str) -> Reach {
    match aliases.package_of(specifier) {
        Some((package, sub)) => match package.reach(sub) {
            Reach::At(Some(path)) if !is_there(tree, &path) => Reach::Missing {
                config: package.config.clone(),
                path,
            },
            reached => reached,
        },
        None => Reach::At(None),
    }
}

/// Whether a module is at `path`: a file of that name, one with an extension of source (`.ts`, `.d.ts`, ...), an
/// `index` in a directory of that name, or, for a path written with `.js`, the source it is built from.
fn is_there(tree: &dyn Tree, path: &str) -> bool {
    module_file(tree, path).is_some()
}

/// The file a module at `path` is, `path` being from the root as an import writes it: the first of the files that can
/// make it ([`module_candidates`]) that is there. `None` when none is.
pub fn module_file(tree: &dyn Tree, path: &str) -> Option<String> {
    module_candidates(path)
        .into_iter()
        .find(|file| tree.found(file) == Some(false))
}

/// Whether what an import lands at, `path` from the root, is code of the stack and no asset. Where no file is there, a
/// path with no extension is taken for code, as one a build generates.
pub fn names_code(tree: &dyn Tree, path: &str) -> bool {
    is_source(path)
        || match module_file(tree, path) {
            Some(file) => is_source(&file),
            None => !file_name(path).contains('.'),
        }
}

/// The file of the module an import lands at, `path` from the root, in the directory `layer`, that no check reads, with
/// why ([`Seen::unseen`]): `None` when the module is no code of the stack, or the files that make it are read. Of the
/// files that can make the module, the one that is there is asked, and where none is, each in turn, those with an
/// extension before the bare name, so that a fresh checkout and a machine that has built tell the same.
pub fn unseen_module(
    tree: &dyn Tree,
    seen: &Seen,
    layer: &str,
    path: &str,
) -> io::Result<Option<(String, Why)>> {
    // The common case, asked of every import, answered without the operating system: a file the walk finds makes it
    for file in module_files(path) {
        if seen.walks(layer, &file)? {
            return Ok(None);
        }
    }
    if !names_code(tree, path) {
        return Ok(None);
    }
    let candidates = match module_file(tree, path) {
        Some(file) => vec![file],
        None => {
            let mut files = module_files(path);
            if !is_source(path) {
                files.rotate_left(1);
            }
            files
        }
    };
    for file in candidates {
        if let Some(why) = seen.unseen(layer, &file)? {
            return Ok(Some((file, why)));
        }
    }
    Ok(None)
}

/// Whether the module an import lands at, `path` from the root, is a test of the layout ([`Layout::is_test_file`]), by
/// the path itself or by the file that makes the module there.
pub fn is_test_module(tree: &dyn Tree, layout: &Layout, path: &str) -> bool {
    layout.is_test_file(path)
        || module_candidates(path)
            .iter()
            .any(|file| layout.is_test_file(file) && tree.found(file) == Some(false))
}

/// The files a module at `path` can be, any one of them enough, which `is_there` looks for and the code that is moving
/// is searched for: [`module_files`], the declarations (`.d.ts`) of the module and of its `index`, and, for a path
/// written with `.js`, the TypeScript source it is built from.
pub fn module_candidates(path: &str) -> Vec<String> {
    let mut files = module_files(path);
    files.push(format!("{path}.d.ts"));
    files.push(format!("{path}/index.d.ts"));
    for (extension, sources) in SOURCE_OF {
        if let Some(stem) = path.strip_suffix(extension) {
            files.extend(sources.iter().map(|source| format!("{stem}{source}")));
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::landing::{Alias, Package, SubpathImports, Target};
    use infrastructure::outbound::readers::Readers;

    #[test]
    fn under_a_base_url_a_specifier_lands_only_where_a_module_is() {
        let aliases = Aliases {
            base_urls: ["src".to_string()].into(),
            ..Aliases::default()
        };
        let tree = Fake::new(&[("src/domain/song.ts", ""), ("src/ui/index.tsx", "")]);
        let at = |s: &str| lands(&tree, &aliases, "src/ui/pages/home.tsx", s);
        assert_eq!(at("domain/song"), Reach::At(Some("src/domain/song".into())));
        assert_eq!(at("ui"), Reach::At(Some("src/ui".into())));
        // A package of the same name otherwise
        assert_eq!(at("domain/missing"), Reach::At(None));
        assert_eq!(at("react"), Reach::At(None));
        assert_eq!(at("../atoms/x"), Reach::At(Some("src/ui/atoms/x".into())));
    }

    #[test]
    fn a_subpath_import_lands_through_imports_after_paths_and_a_base_url_and_may_stand_for_a_package()
     {
        let path = |p: &str| Target::Path(p.to_string());
        let aliases = Aliases {
            paths: vec![Alias::from_entry("#mapped", "lib/mapped", "", "tsconfig.json").unwrap()],
            base_urls: ["src".to_string()].into(),
            imports: vec![SubpathImports {
                root: String::new(),
                config: "package.json".into(),
                entries: Some(vec![
                    ("#infra/*".into(), path("./src/infrastructure/*")),
                    ("#mapped".into(), path("./src/elsewhere.ts")),
                    ("#under".into(), path("./src/elsewhere.ts")),
                    ("#dep".into(), path("lodash")),
                    ("#billing".into(), path("@acme/billing/domain")),
                ]),
            }],
            packages: vec![Package {
                name: "@acme/billing".into(),
                root: "packages/billing".into(),
                config: "packages/billing/package.json".into(),
                exports: None,
                types: None,
                main: None,
            }],
            ..Aliases::default()
        };
        // A module under the base URL named like the import, which tsc finds first
        let tree = Fake::new(&[
            ("src/#under.ts", ""),
            ("packages/billing/domain/index.ts", ""),
        ]);
        let at = |s: &str| lands(&tree, &aliases, "src/domain/a.ts", s);
        let stands = |s: &str| stands_for(&tree, &aliases, "src/domain/a.ts", s);
        assert_eq!(
            at("#infra/db"),
            Reach::At(Some("src/infrastructure/db".into()))
        );
        assert_eq!(at("#mapped"), Reach::At(Some("lib/mapped".into())));
        assert_eq!(at("#under"), Reach::At(Some("src/#under".into())));
        // A package's specifier resolves as that package: one of npm, and a unit's
        assert_eq!(at("#dep"), Reach::At(None));
        assert_eq!(
            at("#billing"),
            Reach::At(Some("packages/billing/domain".into()))
        );
        assert_eq!(stands("#dep"), Some("lodash".into()));
        assert_eq!(stands("#billing"), Some("@acme/billing/domain".into()));
        assert!(matches!(at("#gone"), Reach::Unmapped { .. }));
        // Only a package stands for something: a path, one taken first, one not mapped and no `#name` do not
        for specifier in ["#infra/db", "#mapped", "#under", "#gone", "lodash", "./a"] {
            assert_eq!(stands(specifier), None, "{specifier}");
        }
    }

    #[test]
    fn what_a_file_says_by_a_subpath_import_of_a_package_is_said_by_the_package() {
        let target = |to: &str| Target::Path(to.to_string());
        let aliases = Aliases {
            imports: vec![SubpathImports {
                root: String::new(),
                config: "package.json".into(),
                entries: Some(vec![
                    ("#fs".into(), target("fs/promises")),
                    ("#own".into(), target("./src/own.ts")),
                ]),
            }],
            ..Aliases::default()
        };
        let tree = Fake::new(&[("src/own.ts", "")]);
        let said = |source: &str| {
            let read = Readers.typescript(source, "src/domain/a.ts");
            let read = by_package(&tree, &aliases, "src/domain/a.ts", &read).into_owned();
            let imports: Vec<String> = read.imports.into_iter().map(|(_, i)| i.specifier).collect();
            let uses: Vec<String> = read.uses.into_iter().map(|used| used.name).collect();
            let types: Vec<String> = read.typing.names.into_iter().map(|n| n.name).collect();
            (imports, uses, types)
        };
        let (imports, uses, types) = said(
            "import { open } from '#fs';\nimport { own } from '#own';\nimport type { A } from 'a';\n\
             export function f(x: import('#fs').FileHandle, y: A): void { open(own(x)); }\n",
        );
        assert_eq!(imports, ["fs/promises", "#own", "a", "fs/promises"]);
        assert_eq!(
            uses,
            [
                "\"fs/promises\".open",
                "\"#own\".own",
                "\"fs/promises\".open",
                "\"#own\".own"
            ]
        );
        assert_eq!(types, ["\"fs/promises\".FileHandle", "\"a\".A"]);
    }

    #[test]
    fn a_units_package_is_tried_after_paths_and_a_base_url() {
        let package = |name: &str, root: &str| Package {
            name: name.into(),
            root: root.into(),
            config: format!("{root}/package.json"),
            exports: Some(vec![("./*".into(), Target::Path("./src/*".into()))]),
            types: None,
            main: None,
        };
        let aliases = Aliases {
            paths: vec![Alias::from_entry("@acme/mapped/*", "lib/*", "", "tsconfig.json").unwrap()],
            base_urls: ["src".to_string()].into(),
            packages: vec![
                package("@acme/billing", "packages/billing"),
                package("@acme/mapped", "packages/mapped"),
                package("@acme/billing-extra", "packages/extra"),
            ],
            ..Aliases::default()
        };
        let tree = Fake::new(&[
            ("src/@acme/billing/x.ts", ""),
            ("packages/billing/src/domain/index.ts", ""),
            ("packages/extra/src/x.ts", ""),
        ]);
        let at = |s: &str| lands(&tree, &aliases, "src/a.ts", s);
        let path = |p: &str| Reach::At(Some(p.into()));
        assert_eq!(
            at("@acme/billing/domain"),
            path("packages/billing/src/domain")
        );
        // `paths` first, then a module under the base URL, and only then the package
        assert_eq!(at("@acme/mapped/x"), path("lib/x"));
        assert_eq!(at("@acme/billing/x"), path("src/@acme/billing/x"));
        // The name ends at a `/`: `@acme/billing-extra` is another package
        assert_eq!(at("@acme/billing-extra/x"), path("packages/extra/src/x"));
        assert_eq!(at("@acme/other/x"), Reach::At(None));
    }

    #[test]
    fn what_a_package_exports_as_a_path_with_no_file_is_missing_and_a_file_of_another_extension_is_one()
     {
        let aliases = Aliases {
            packages: vec![Package {
                name: "@acme/db".into(),
                root: "packages/db".into(),
                config: "packages/db/package.json".into(),
                exports: Some(vec![
                    ("./*".into(), Target::Path("./src/*/index.ts".into())),
                    ("./esm/*".into(), Target::Path("./src/esm/*".into())),
                ]),
                types: None,
                main: None,
            }],
            ..Aliases::default()
        };
        let tree = Fake::new(&[
            ("packages/db/src/domain/index.ts", ""),
            ("packages/db/src/esm/a.ts", ""),
            ("packages/db/src/esm/b.d.ts", ""),
            ("packages/db/src/esm/c/index.tsx", ""),
        ]);
        let at = |s: &str| lands(&tree, &aliases, "x.ts", s);
        let path = |p: &str| Reach::At(Some(p.into()));
        assert_eq!(
            at("@acme/db/domain"),
            path("packages/db/src/domain/index.ts")
        );
        // The `.js` a file is built to stands for its source, and a module is a file with a type declaration, or a
        // directory with an `index`
        for specifier in ["a.js", "a", "b", "c"] {
            assert!(
                matches!(at(&format!("@acme/db/esm/{specifier}")), Reach::At(Some(_))),
                "{specifier}"
            );
        }
        assert_eq!(
            at("@acme/db/domain/invoice.ts"),
            Reach::Missing {
                config: "packages/db/package.json".into(),
                path: "packages/db/src/domain/invoice.ts/index.ts".into()
            }
        );
        assert!(matches!(at("@acme/db/esm/d.js"), Reach::Missing { .. }));
    }

    fn glob(patterns: &[&str]) -> Vec<(usize, Result<GlobImport, String>)> {
        let call = GlobImport {
            patterns: patterns.iter().map(|p| p.to_string()).collect(),
            base: None,
            case_sensitive: true,
            exhaustive: false,
            names: vec!["setup".to_string()],
        };
        vec![(3, Ok(call))]
    }

    #[test]
    fn a_pattern_that_starts_in_what_git_ignores_imports_that_place_and_any_other_that_matches_none_fails()
     {
        let tree = Fake::new(&[
            ("generated/a.ts", ""),
            ("generated/sub/b.ts", ""),
            ("src/domain/x.ts", ""),
            ("src/domain/lone.gen.ts", ""),
        ]);
        tree.ignore("generated");
        tree.ignore("later");
        let aliases = Aliases::default();
        let imports = |patterns: &[&str]| {
            let found = globbed(&tree, &aliases, "", "src/domain/x.ts", &glob(patterns)).unwrap();
            let imports: Vec<String> = found
                .imports
                .iter()
                .map(|(line, import)| format!("{line} {} {:?}", import.specifier, import.names))
                .collect();
            (imports, found.problems)
        };
        // The place, once, as written by hand from the file, with the names the call takes; a place that is not there
        // yet is the same
        let (found, problems) = imports(&[
            "../../generated/*.ts",
            "../../generated/*.tsx",
            "../../later/*.ts",
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            found,
            [
                r#"3 ../../generated ["setup"]"#,
                r#"3 ../../later ["setup"]"#
            ]
        );
        // A pattern written out whole is the file
        let (found, problems) = imports(&["../../generated/a.ts"]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(found, [r#"3 ../../generated/a.ts ["setup"]"#]);
        // What git does not ignore fails as it did: a directory that is not there, one with no such file, and a file
        // that is there
        let (found, problems) =
            imports(&["../../gone/*.ts", "./*.css", "../../src/domain/nope.ts"]);
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().all(|p| p.contains("matches no file")));
        // A pattern that matches a file is no import of the place beside it
        let (found, problems) = imports(&["../../generated/*.ts", "../domain/*.gen.ts"]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            found,
            [
                r#"3 ../../generated ["setup"]"#,
                r#"3 ./lone.gen.ts ["setup"]"#
            ]
        );
    }

    #[test]
    fn what_a_pattern_in_what_git_ignores_names_is_told_by_its_last_part_and_not_by_the_name_of_the_place()
     {
        let tree = Fake::new(&[("src/domain/x.ts", "")]);
        for ignored in ["gen.v2", "icons", "mixed", "any"] {
            tree.ignore(ignored);
        }
        let aliases = Aliases::default();
        let imports = |patterns: &[&str]| {
            let found = globbed(&tree, &aliases, "", "src/domain/x.ts", &glob(patterns)).unwrap();
            assert!(found.problems.is_empty(), "{:?}", found.problems);
            found
                .imports
                .iter()
                .map(|(_, import)| import.specifier.clone())
                .collect::<Vec<_>>()
        };
        // Code, whatever the place is called: a name with a dot is no extension that makes it an asset
        assert_eq!(imports(&["../../gen.v2/*.ts"]), ["../../gen.v2/index"]);
        assert_eq!(
            imports(&["../../gen.v2/**/*.{ts,tsx}"]),
            ["../../gen.v2/index"]
        );
        // Written out whole, the file is the place, as it is written
        assert_eq!(imports(&["../../gen.v2/a.ts"]), ["../../gen.v2/a.ts"]);
        // No code: as an import of such a file is, not judged at all, and no failure either
        assert!(imports(&["../../icons/*.svg"]).is_empty());
        assert!(imports(&["../../icons/*.{png,svg}", "../../gen.v2/*.css"]).is_empty());
        // Mixed, or told by nothing: code, so that it does not pass in silence
        assert_eq!(imports(&["../../mixed/*.{ts,svg}"]), ["../../mixed"]);
        assert_eq!(imports(&["../../any/*", "../../any/*.*"]), ["../../any"]);
        // Of two patterns that start in one place, the one that names code makes the import, once
        assert_eq!(
            imports(&["../../icons/*.svg", "../../icons/*.ts", "../../icons/*.tsx"]),
            ["../../icons"]
        );
    }
}
