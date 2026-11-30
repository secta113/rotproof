//! Reading a project's declaration, `.config/rotproof.toml`, from its tree.

use std::io;

use crate::tree::{Lookup, exactly, lookup};
use domain::declaration::{
    DECLARATION, Declaration, Declared, MISSING, parse_declaration, unreadable,
};
use protocol::outbound::Tree;

/// The declaration with the layout it names, or what every command says when it is missing, cannot be read or does not
/// fit its stack (every reason, one to a line).
pub fn declared(tree: &dyn Tree) -> io::Result<Result<Declared, String>> {
    Ok(read(tree)?
        .and_then(|declaration| Declared::new(declaration).map_err(|found| found.join("\n"))))
}

/// The areas a project declares, or why the declaration cannot be read.
pub fn areas(tree: &dyn Tree) -> io::Result<Result<Vec<String>, String>> {
    Ok(read(tree)?.map(|declaration| declaration.areas))
}

/// The declaration, or what every command says when it is missing or cannot be read.
pub fn read(tree: &dyn Tree) -> io::Result<Result<Declaration, String>> {
    Ok(match declaration(tree)? {
        None => Err(MISSING.into()),
        Some(Err(why)) => Err(unreadable(&why)),
        Some(Ok(declaration)) => Ok(declaration),
    })
}

/// The declaration, or why it cannot be read. `Ok(None)` when the file does not exist.
pub fn declaration(tree: &dyn Tree) -> io::Result<Option<Result<Declaration, String>>> {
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
