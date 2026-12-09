//! Application entry: one argv becomes exactly one runtime mode.
//!
//! [`run`] is the only entry point `main` calls. The stage sequence itself lives in
//! [`dispatch`], so the process contract is readable in one place, while the other modules own
//! the argument vocabulary ([`args`]), daemon start-up ([`spawn`]), self-elevation
//! ([`elevation`]), console reattachment ([`console`]), update-file cleanup ([`cleanup`]),
//! `--status` ([`status`]) and `--run-rule` ([`run_rule`]).
//!
//! The rule-authoring CLI is a separate workspace crate and executable; this module neither
//! references it nor accepts its arguments.

mod args;
mod cleanup;
mod console;
mod dispatch;
mod elevation;
mod run_rule;
mod spawn;
mod status;

/// Runs the process through the frozen dispatch stages.
pub(crate) fn run() {
    dispatch::run();
}
