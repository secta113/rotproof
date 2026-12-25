//! The finding of an import a rule forbids, which every rule that can be approved makes, and the rule that found it.

use crate::copies::CopyKey;

/// An import the table forbids: the file that imports, what it imports as the check names it (a Python dotted name,
/// `m.n` for `from m import n`; a TypeScript specifier; a crate's dependency), and the finding. The file and the
/// import are what an approval is keyed by (`approvals.rs`). An entry of the table of I/O the inner layers do none of
/// ([`crate::inner_io`]) is kept the same way, as the `import`: `shutil`, `std::fs`, `fs`; and so is a raw type of the
/// `protocol` layer ([`crate::raw_types`]), as what the finding names: `typing.Any`, `any`; and a parameter of a port
/// that takes a type of no kind that checks ([`crate::validated_types`]), as the parameter. A copy of a function
/// ([`crate::copies`]) is one too, for each file it stands in, for the baseline to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forbidden {
    pub file: String,
    pub import: String,
    pub detail: String,
    /// The rule that found it, which says where the finding is printed
    pub rule: Rule,
}

/// The rule that forbids an import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// The layer table: the import lands where the layer may not import
    Direction,
    /// The inner layers do no I/O: the import is of a table entry, and these are the names the file uses under it,
    /// which an approval prints on every run
    InnerIo { names: Vec<String> },
    /// No code writes a string into the page as HTML: the file is the one place the declaration names for it, and
    /// the import is the key of the file as it is now (`domain::raw_html::key`)
    RawHtml,
    /// The `protocol` layer and its levels write no raw type: the import is what the finding names
    /// (`typing.Any`, `any`, `parameter x of f has no annotation`), and covers every line of the file that writes it
    /// ([`crate::raw_types::findings`])
    RawType,
    /// A port of `protocol.inbound` takes only types that check their fields: the import is the parameter
    /// (`parameter limit of Search.run`) ([`crate::validated_types::findings`])
    ValidatedType,
    /// No function is a copy of another: the file is one the copy stands in, and the import its key
    /// (`copy:ed67102f`). The baseline freezes it, and no approval of an import covers it ([`crate::copies`])
    Copy(CopyKey),
}

impl Forbidden {
    /// Whether `import` is what this one imports: for a copy, either key it answers to.
    pub fn is(&self, import: &str) -> bool {
        match &self.rule {
            Rule::Copy(named) => named.is(import),
            _ => self.import == import,
        }
    }
}
