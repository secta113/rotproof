//! Each command of Rotproof from start to finish: `commands.rs` implements the input port of `protocol::inbound`, each
//! use case reads through the output ports of `protocol::outbound`, whose implementations `composition` passes in,
//! and leaves each decision to the rules in `domain`.
//!
//! May import `protocol` and `domain`, never `infrastructure`.

pub mod approvals;
pub mod baseline;
pub mod bundle;
pub mod check;
pub mod code;
pub mod commands;
pub mod copies;
pub mod create;
pub mod declaration;
pub mod dependencies;
pub mod direction;
pub mod environment;
pub mod finding;
pub mod follows;
pub mod glob;
pub mod index;
pub mod init;
pub mod inner_io;
pub mod links;
pub mod locked;
pub mod log;
pub mod markers;
pub mod pin;
pub mod project;
pub mod raw_html;
pub mod raw_types;
pub mod readers;
pub mod records;
pub mod scaffold;
pub mod sizes;
pub mod structure;
pub mod tree;
pub mod validated_types;
pub mod written;
