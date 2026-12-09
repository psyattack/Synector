//! Update discovery, install-mode detection and file staging shared by both tiers.
//!
//! Applying an update belongs to the daemon (`synector-daemon::update`): it quiesces the GUI and
//! the overlays before anything is replaced, and that knowledge must not reach this layer. What
//! lives here is everything both tiers need without side effects on the running application — the
//! GitHub release check, the install mode, the staged-file primitives and the progress events.

mod flags;
pub mod health;
mod install_mode;
mod portable;
mod release;
mod temp;
mod verify;

pub use flags::*;
pub use health::*;
pub use install_mode::*;
pub use portable::*;
pub use release::*;
pub use temp::*;
pub use verify::*;
