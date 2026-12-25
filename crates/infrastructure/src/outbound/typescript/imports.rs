//! What a file imports: each form that names a module with a literal string, and the calls of Vite's
//! `import.meta.glob`, both collected in one walk of the syntax.

use oxc_ast::ast::{
    CallExpression, ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, Program, TSImportEqualsDeclaration, TSImportType,
    TSModuleReference,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::Scoping;

use domain::code::{GlobImport, Import};
use domain::text::line_of;

use super::{globs, is_global_require, literal, module_argument};

/// What [`read`] finds, each with its line.
pub(super) struct Found {
    pub(super) imports: Vec<(usize, Import)>,
    /// Every call of `import.meta.glob`, or why it cannot be read
    pub(super) globs: Vec<(usize, Result<GlobImport, String>)>,
}

/// What `program`, parsed from `source`, imports.
pub(super) fn read(source: &str, program: &Program, scoping: &Scoping) -> Found {
    let mut imports = Imports {
        source,
        scoping,
        found: Vec::new(),
        globs: Vec::new(),
    };
    imports.visit_program(program);
    Found {
        imports: imports.found,
        globs: imports.globs,
    }
}

struct Imports<'s> {
    source: &'s str,
    /// The scopes of the file, which say whether `require` is the global one
    scoping: &'s Scoping,
    found: Vec<(usize, Import)>,
    /// Every call of `import.meta.glob`, or why it cannot be read
    globs: Vec<(usize, Result<GlobImport, String>)>,
}

impl Imports<'_> {
    /// An import of `specifier` at `at` that takes the `names`.
    fn add_names(&mut self, at: u32, specifier: &str, names: Vec<String>) {
        let import = Import {
            specifier: specifier.to_string(),
            names,
        };
        self.found.push((line_of(self.source, at as usize), import));
    }

    /// An import of `specifier` at `at` that takes no name: the module.
    fn add(&mut self, at: u32, specifier: &str) {
        self.add_names(at, specifier, Vec::new());
    }
}

impl<'a> Visit<'a> for Imports<'_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let names = it
            .specifiers
            .iter()
            .flatten()
            .map(|specifier| match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(named) => {
                    named.imported.name().to_string()
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => "default".to_string(),
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => "*".to_string(),
            })
            .collect();
        self.add_names(it.source.span.start, &it.source.value, names);
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.add_names(
            it.source.span.start,
            &it.source.value,
            vec!["*".to_string()],
        );
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        let names = it
            .specifiers
            .iter()
            .map(|specifier| specifier.local.name().to_string())
            .collect();
        self.add_names(it.source.span.start, &it.source.value, names);
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Some(specifier) = literal(&it.source) {
            self.add(it.span.start, specifier);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        // `import.meta.resolve("./x")` names a module as `import("./x")` does, from the file it is written in
        let names_a_module = is_global_require(self.scoping, &it.callee)
            || matches!(&it.callee, Expression::StaticMemberExpression(member)
                if member.property.name == "resolve" && matches!(member.object, Expression::ImportMeta(_)));
        if names_a_module && let Some(specifier) = module_argument(&it.arguments) {
            self.add(it.span.start, specifier);
        }
        if globs::is_glob(&it.callee) {
            let line = line_of(self.source, it.span.start as usize);
            self.globs.push((line, globs::read(&it.arguments)));
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_ts_import_equals_declaration(&mut self, it: &TSImportEqualsDeclaration<'a>) {
        if let TSModuleReference::ExternalModuleReference(reference) = &it.module_reference {
            self.add(reference.expression.span.start, &reference.expression.value);
        }
        walk::walk_ts_import_equals_declaration(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.add(it.source.span.start, &it.source.value);
        walk::walk_ts_import_type(self, it);
    }
}
