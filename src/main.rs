#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Synector application entry.
//!
//! This GUI-subsystem executable runs every runtime role: the tray daemon, the GUI, standalone
//! overlay windows and the one-shot `--status` / `--run-rule` clients. The rule-authoring CLI is a
//! separate console executable (`crates/cli`); the application neither links it nor accepts its
//! arguments.

mod app;

fn main() {
    app::run();
}
