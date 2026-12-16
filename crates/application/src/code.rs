//! Where a TypeScript import lands, the tree asked whether a module is under a `baseUrl`, and whether the module is a
//! test; and the files a call of Vite's `import.meta.glob` imports, found in the tree ([`globbed`]).

use std::io;

use crate::glob::{Entries, expand};
use crate::tree::Seen;
use domain::code::{
    Aliases, GlobImport, Import, Reach, SpecifierLanding, Through, is_source, module_files,
};
use domain::import_glob::{Unresolved, resolved, specifier};
use domain::layers::Layout;
use domain::outside::Why;
use domain::paths::file_name;
use protocol::outbound::Tree;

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
    /// (`domain::import_glob::specifier`), so that it is judged as an import of that file written by hand is
    pub imports: Vec<(usize, Import)>,
    /// A call that cannot be read, a pattern whose alias no `paths` maps, and a pattern that matches no file
    pub problems: Vec<String>,
}

/// What the calls `globs` of `import.meta.glob` in the file at `path` import: each pattern read as Vite reads it
/// (`domain::import_glob`), the alias through `aliases`, and matched against the files of the tree.
pub fn globbed(
    tree: &dyn Tree,
    aliases: &Aliases,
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
        let expanding = match resolved(call, path, aliases) {
            Ok(expanding) => expanding,
            Err(Unresolved::Unreadable(why)) => {
                globbed.problems.push(unreadable(&why));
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
        let expansion = expand(tree, &expanding.globs, Entries::Files, &[path])?;
        for unmatched in expansion.unmatched {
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

/// Whether an import that lands at `path`, from the root, names code of the stack: a path with an extension of source,
/// a module whose file is source (`./vite.config` is `vite.config.ts`), or a module written without an extension where
/// no file is yet (code a build generates). An asset (`.css`, `.svg?react`, `.json`) is none.
pub fn names_code(tree: &dyn Tree, path: &str) -> bool {
    is_source(path)
        || match module_file(tree, path) {
            Some(file) => is_source(&file),
            None => !file_name(path).contains('.'),
        }
}

/// The file of the module an import lands at, `path` from the root, in the directory `layer`, that no check reads, with
/// why ([`Seen::unseen`]): `None` when the module is no code of the stack (an asset), or the files that make it are
/// read. The file that is there decides; where none is (code a build generates), the files the module may be, by the
/// path the import writes, so that a fresh checkout and a machine that has built tell the same: the first of them that
/// is left out, the bare name after the ones with an extension.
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

/// Whether the module an import lands at, `path` from the root, is a test of the layout ([`Layout::is_test_file`]): a
/// path in a directory of tests, a file named as a test, or a module written without its extension that a file named
/// as a test is there for (`./song.test` is `song.test.ts`, which is no test only by its extension's absence).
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
    use domain::code::{Alias, Package, SubpathImports, Target};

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
}
