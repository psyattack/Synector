//! Windows capabilities shared by both tiers.
//!
//! This crate owns everything that talks to the operating system on behalf of both the daemon and
//! the GUI: input simulation, audio endpoints, process control and inspection, telemetry, monitor
//! enumeration, the tray-free Win32 plumbing (named-pipe guard, autostart, clipboard, icons), the
//! update discovery and the bounded subprocess runner. It depends on `synector-core` and knows
//! nothing about the rule engine or the rendering tree.

pub mod audio;
pub mod autorun;
pub mod clipboard;
pub mod command;
pub mod input;
pub mod macro_playback;
pub mod monitors;
pub mod overlay_text;
pub mod pe_mask;
pub mod process;
pub mod process_info;
pub mod rule_icon;
pub mod runtime_env;
pub mod single_instance;
pub mod telemetry;
pub mod tokens;
pub mod updater;
pub mod win_args;
pub mod win_com;
pub mod win_window;
