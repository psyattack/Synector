//! Rule-authoring command-line interface for Synector.
//!
//! The crate owns the console executable (`Synector-cli.exe`) and the command implementation:
//! validate, apply, list, export and delete rules without the GUI. Rule files are plain JSON in the
//! [`synector_core::models::Rule`] serde shape: one rule object, an array of rules, or
//! `{"rules": [...]}`. Applying upserts by `id`; when the daemon is running the change goes through
//! IPC so it takes effect immediately, otherwise `rules.json` is edited directly. Runtime counters
//! stay in the daemon-owned `runtime.json`, never in rule files.
//!
//! The application executable is a separate program and does not link this crate.

mod args;
mod commands;
mod discovery;
mod json;
mod rules_io;
mod share;
mod target;

pub use self::args::USAGE;

use self::args::{has_unresolved_rule_command, is_known_flag, log_invocation};
use self::commands::dispatch;

/// Parses and runs one rule-authoring invocation.
///
/// Returns `false` when the arguments are not a rule-authoring command; the console entry point
/// then prints the usage and exits. A handled command exits the process with its own status.
pub fn run(args: &[String]) -> bool {
    if !args.iter().any(|arg| is_known_flag(arg)) {
        // A mistyped `--rules-*` command fails closed with the usage instead of being ignored.
        if has_unresolved_rule_command(args) {
            synector_core::logging::error("CLI", "Unknown rule command");
            eprintln!("error: unknown rule command");
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
        return false;
    }
    let command = log_invocation(args);
    let exit_code = dispatch(args);
    if exit_code == 0 {
        synector_core::logging::info("CLI", &format!("{command} completed"));
    } else {
        synector_core::logging::error("CLI", &format!("{command} exited with code {exit_code}"));
    }
    std::process::exit(exit_code)
}
