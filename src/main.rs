#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Synector process entry.
//!
//! One executable runs every role: the tray daemon, the GUI, standalone overlay windows and the
//! rule-authoring CLI. This crate owns only the dispatch between them — the stages live in
//! [`app`] and the console tooling in [`cli`]; the domain layer is `synector-core`, the Windows
//! capabilities are `synector-platform`, the engine is `synector-daemon` and the rendering tree
//! is `synector-ui`.

mod app;
mod cli;

fn main() {
    app::run();
}
