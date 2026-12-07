//! Reading a project's declaration, `.config/rotproof.toml`, from its tree.

use std::io;

use crate::tree::{Lookup, exactly, lookup};
use domain::declaration::{
    DECLARATION, Declaration, Declared, MISSING, parse_declaration, unreadable,
};
use domain::paths::join;
use protocol::outbound::Tree;

/// The declaration with the layout it names, or what every command says when it is missing, cannot be read, does not
/// fit its stack or names a root of a part that is a file (every reason, one to a line).
pub fn declared(tree: &dyn Tree) -> io::Result<Result<Declared, String>> {
    Ok(read(tree)?
        .and_then(|declaration| Declared::new(declaration).map_err(|found| found.join("\n")))
        .and_then(|declared| {
            let files = file_roots(tree, &declared);
            if files.is_empty() {
                Ok(declared)
            } else {
                Err(files.join("\n"))
            }
        }))
}

/// Every part of `declared` whose root is a file, or lies in one, said as the declaration's other reasons are: a root
/// that is not there is no reason (its layers are missing, which the structure check says), but one that is a file is
/// no directory a project can start at, and asking the file system for what is in it fails with no name in the error.
/// None for a project that declares no part.
pub fn file_roots(tree: &dyn Tree, declared: &Declared) -> Vec<String> {
    declared
        .parts
        .iter()
        .filter_map(|part| {
            let root = part.part.as_deref()?;
            let mut at = String::new();
            for name in part.home.split('/').filter(|name| !name.is_empty()) {
                at = join(&at, name);
                match lookup(tree, "", &at) {
                    Lookup::Found { is_dir: false, .. } => {
                        let what = if at == part.home {
                            format!("root {root:?} is a file, not a directory")
                        } else {
                            format!("root {root:?} is in {at}, which is a file, not a directory")
                        };
                        return Some(unreadable(&format!(
                            "part {root}: {what}: a part starts at a directory, so write the one its project starts \
                             in as root"
                        )));
                    }
                    Lookup::Found { .. } => {}
                    Lookup::Spelled(_) | Lookup::Missing => return None,
                }
            }
            None
        })
        .collect()
}

/// The areas a project declares, or why the declaration cannot be read.
pub fn areas(tree: &dyn Tree) -> io::Result<Result<Vec<String>, String>> {
    Ok(read(tree)?.map(|declaration| declaration.areas))
}

/// The declaration, or what every command says when it is missing or cannot be read.
pub fn read(tree: &dyn Tree) -> io::Result<Result<Declaration, String>> {
    Ok(match parsed(tree)? {
        None => Err(MISSING.into()),
        Some(Err(why)) => Err(unreadable(&why)),
        Some(Ok(declaration)) => Ok(declaration),
    })
}

/// The declaration, or why it cannot be read. `Ok(None)` when the file does not exist.
pub fn parsed(tree: &dyn Tree) -> io::Result<Option<Result<Declaration, String>>> {
    Ok(match source(tree)? {
        Source::Missing => None,
        Source::Spelled(why) => Some(Err(why)),
        Source::Text(text) => Some(parse_declaration(&text)),
    })
}

/// What the tree holds as the declaration.
pub enum Source {
    /// There is no such file
    Missing,
    /// The file is there only under another spelling: what to say of it
    Spelled(String),
    /// The text of the file, as it is
    Text(String),
}

/// The declaration file of `tree`, read once. An error is a file that could not be read, in the words of the commands.
pub fn source(tree: &dyn Tree) -> io::Result<Source> {
    // By the exact name, before anything asks the operating system: `.config/Rotproof.toml` opens as the declaration on
    // Windows, and is not there on Linux, where asking first would say only that the declaration is missing
    let path = match lookup(tree, "", DECLARATION) {
        Lookup::Found { path, .. } => path,
        Lookup::Missing => return Ok(Source::Missing),
        Lookup::Spelled(_) => {
            return Ok(Source::Spelled(
                exactly(tree, DECLARATION).expect_err("spelled otherwise"),
            ));
        }
    };
    let text = tree
        .read(&path)
        .map_err(|e| io::Error::new(e.kind(), unreadable(&e.to_string())))?;
    Ok(Source::Text(text))
}
