//! The finding of an import a rule forbids, which every rule that can be approved makes, and the rule that found it.

use crate::copies::CopyKey;

/// An import a rule forbids: the file, what it imports as the check names it, and the finding. The file and `import`
/// are what an approval or a baseline entry is keyed by; [`Rule`] says what `import` holds.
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
    /// The layer table. `import` is what is imported: a Python dotted name (`m.n` for `from m import n`), a TypeScript
    /// specifier, a crate's dependency
    Direction,
    /// The I/O of the inner layers. `import` is the entry of the table (`shutil`, `std::fs`, `fs`), and `names` are
    /// what the file uses under it, printed with its approval
    InnerIo { names: Vec<String> },
    /// The file that writes HTML as a string. `import` is the key of the file as it is now (`domain::raw_html::key`)
    RawHtml,
    /// A raw type of the `protocol` layer. `import` is what the finding names (`typing.Any`, `any`,
    /// `parameter x of f has no annotation`), one for all the lines of the file that write it
    /// ([`crate::raw_types::findings`])
    RawType,
    /// A parameter of a port. `import` is the parameter (`parameter limit of Search.run`)
    /// ([`crate::validated_types::findings`])
    ValidatedType,
    /// A copy of a function, one for each file it stands in. `import` is its key (`copy:ed67102f`); the baseline takes
    /// it, and no approval of an import ([`crate::copies`])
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
