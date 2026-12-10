//! The composition root: the one place that wires the program. It builds the implementations in
//! `infrastructure.outbound`, passes them to the use cases in `application`, and passes the use cases to the entry
//! points in `infrastructure.inbound` and to the UI.
//!
//! What the entry points and the connections both need at run time (configuration, a database connection, a logger,
//! a clock) is built here and passed to each.
//!
//! May import `infrastructure`, `application`, `protocol` and `domain`.

use std::process::ExitCode;
use std::thread;

use application::commands::Rotproof;
use infrastructure::inbound::cli;
use infrastructure::outbound::Local;

/// The stack of the thread that runs the command. The parsers of Python and TypeScript, the walks over what they give
/// and the readers of Rust and of the records go down a nesting a level at a time, and on the stack of the main
/// thread (1 MiB on Windows) a file nested some hundreds of levels deep (an array in an array, a sum of many terms)
/// ended the process with no finding and no name of the file. The system reserves the size and gives memory only as
/// the stack grows into it, so a run over shallow code costs no more. A nesting deeper than this holds (arrays in
/// arrays in TypeScript some 100,000 levels deep, in a release build) still ends the process so.
const STACK: usize = 256 << 20;

/// Build Rotproof on the machine it runs on, and run the command line with it, on a thread of its own with the stack
/// [`STACK`]. Where the system refuses such a thread, on the main thread as it is.
pub fn run() -> ExitCode {
    // Named, as a panic or an overflow names the thread it happened in
    let thread = thread::Builder::new()
        .name("rotproof".into())
        .stack_size(STACK);
    match thread.spawn(command) {
        // A panic was told by the hook as the thread ended: the code is the one a panic on the main thread exits with
        Ok(running) => running.join().unwrap_or(ExitCode::from(101)),
        Err(_) => command(),
    }
}

/// The command line, run with Rotproof built on the machine it runs on.
fn command() -> ExitCode {
    let machine = Local::default();
    cli::run(&Rotproof::new(&machine))
}
