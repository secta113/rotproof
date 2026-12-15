//! Where the command line writes: standard output and standard error, a line at a time. A write that fails ends
//! nothing: a reader that stops reading early (`rotproof check | head -n 3`, `grep -q`) closes the pipe while the
//! command is still writing, and the command goes on to its end without writing more there, so that it exits as its
//! work went rather than with a panic. [`failed`] says afterwards what could not be written, for the exit code: nothing
//! for a closed pipe, which changes no exit code, and one line for any other failure, which `cli.rs` turns into exit 2.
//! Every line the command prints goes through `say!` and `tell!`, which take the arguments of `println!` and
//! `eprintln!`.

use std::fmt;
use std::io::{self, ErrorKind, Write};
use std::sync::OnceLock;

/// The first failure to write to standard output, and to standard error: once one is there, nothing more is written
/// to that stream.
static OUT: OnceLock<io::Error> = OnceLock::new();
static ERR: OnceLock<io::Error> = OnceLock::new();

/// Write `text` to standard output, as it is.
pub(super) fn text(text: fmt::Arguments) {
    write(&OUT, &mut io::stdout().lock(), text, "");
}

/// Write one line to standard output.
pub(super) fn line(text: fmt::Arguments) {
    write(&OUT, &mut io::stdout().lock(), text, "\n");
}

/// Write one line to standard error.
pub(super) fn error_line(text: fmt::Arguments) {
    write(&ERR, &mut io::stderr().lock(), text, "\n");
}

/// Write `text` and `end` to `stream` and flush it, unless a write to it has failed already; keep the failure if this
/// one fails.
fn write(failed: &OnceLock<io::Error>, stream: &mut dyn Write, text: fmt::Arguments, end: &str) {
    if failed.get().is_some() {
        return;
    }
    let written = stream
        .write_fmt(text)
        .and_then(|()| stream.write_all(end.as_bytes()))
        .and_then(|()| stream.flush());
    if let Err(why) = written {
        let _ = failed.set(why);
    }
}

/// What could not be written, as the one line the command says of it, or `None` when every write went through or the
/// reader only stopped reading. A closed pipe is the reader's choice, and the command's work is done all the same;
/// any other failure (a full disk, a device that refuses) lost output nobody chose to drop.
pub(super) fn failed() -> Option<String> {
    lost(&OUT, "standard output").or_else(|| lost(&ERR, "standard error"))
}

/// The line [`failed`] says of `stream`, whose first failure `failed` keeps.
fn lost(failed: &OnceLock<io::Error>, stream: &str) -> Option<String> {
    failed
        .get()
        .filter(|why| why.kind() != ErrorKind::BrokenPipe)
        .map(|why| format!("could not write to {stream}: {why}"))
}

/// [`line`] with the arguments of `println!`.
macro_rules! say {
    () => {
        $crate::inbound::out::line(format_args!(""))
    };
    ($($arg:tt)*) => {
        $crate::inbound::out::line(format_args!($($arg)*))
    };
}

/// [`error_line`] with the arguments of `eprintln!`.
macro_rules! tell {
    ($($arg:tt)*) => {
        $crate::inbound::out::error_line(format_args!($($arg)*))
    };
}

pub(super) use {say, tell};

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream that refuses every write with `kind`, and counts the writes it was asked for.
    struct Refusing {
        kind: ErrorKind,
        asked: usize,
    }

    impl Write for Refusing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.asked += 1;
            Err(self.kind.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_stream_that_refused_a_write_is_not_written_to_again() {
        let failed = OnceLock::new();
        let mut stream = Refusing {
            kind: ErrorKind::BrokenPipe,
            asked: 0,
        };
        write(&failed, &mut stream, format_args!("a"), "\n");
        write(&failed, &mut stream, format_args!("b"), "\n");
        assert_eq!(stream.asked, 1);
        assert_eq!(
            failed.get().map(io::Error::kind),
            Some(ErrorKind::BrokenPipe)
        );
    }

    #[test]
    fn a_stream_that_takes_the_writes_keeps_no_failure() {
        let failed = OnceLock::new();
        let mut written = Vec::new();
        write(&failed, &mut written, format_args!("a {}", 1), "\n");
        write(&failed, &mut written, format_args!("b"), "");
        assert_eq!(written, b"a 1\nb");
        assert!(failed.get().is_none());
    }

    #[test]
    fn only_a_failure_other_than_a_closed_pipe_is_said() {
        let closed = OnceLock::new();
        let _ = closed.set(io::Error::from(ErrorKind::BrokenPipe));
        assert_eq!(lost(&closed, "standard output"), None);
        let full = OnceLock::new();
        let _ = full.set(io::Error::from(ErrorKind::StorageFull));
        let said = lost(&full, "standard output").expect("a full disk is said");
        assert!(
            said.starts_with("could not write to standard output: "),
            "{said}"
        );
        assert_eq!(lost(&OnceLock::new(), "standard error"), None);
    }
}
