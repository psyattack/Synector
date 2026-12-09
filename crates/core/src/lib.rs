//! Shared domain layer of Synector.
//!
//! Everything both tiers need regardless of process role: the rule model and its JSON schema,
//! the persisted configuration sections, the IPC protocol, localization, logging, structural
//! validation and the share-code format. Nothing here knows about the daemon engine, the GUI,
//! Win32 handles or the network — those live in `synector-platform`, `synector-daemon` and
//! `synector-ui`, which all depend on this crate and never on each other.

pub mod arg_spellings;
pub mod config;
pub mod i18n;
pub mod ipc;
pub mod logging;
pub mod models;
pub mod sharing;
pub mod validation;
