//! The two hooks Rotproof wrote into `.claude/settings.json` before, by their commands, which `rotproof init` takes
//! out (`upgrade.rs`, `settings.rs`). A command line that names one is answered in `infrastructure::inbound::cli`.
//!
//! The rule: "The hooks Rotproof no longer writes" in SPECIFICATION.md.

/// The command of the stop hook Rotproof wrote before 1.0.
pub const STOP_COMMAND: &str = "rotproof stop-hook";

/// The command of the hook Rotproof wrote beside the stop hook in 0.4.0, which said so when `rotproof` was not on the
/// `PATH` the agent runs hooks with.
pub const ON_PATH: &str = "command -v rotproof >/dev/null 2>&1 || echo '{\"systemMessage\": \"rotproof is not on \
     the PATH the agent runs hooks with, so the stop hook of Rotproof did not run. Start the agent with the Rotproof \
     the project pins on the PATH: for a Python project, with its venv active.\"}'";

/// The command of the time hook Rotproof wrote from 0.4.0 until 1.0.0-rc.3.
pub const TIME_COMMAND: &str = "rotproof time-hook";

/// The events Claude Code ran the time hook on, in `hook_event_name`.
pub const TIME_EVENTS: [&str; 2] = ["SessionStart", "UserPromptSubmit"];
