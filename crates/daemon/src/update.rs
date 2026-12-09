//! Applying an update.
//!
//! The daemon is the only update initiator: the GUI asks over IPC, the daemon quiesces the
//! window and the overlays, replaces the file and restarts. Discovery, staging and the file
//! primitives live in `synector_platform::updater`; what stays here is the orchestration that
//! knows about the running application.

mod apply;
mod install;

pub use apply::{
    apply_update_and_restart, is_gui_closed_during_update, rollback_failed_update,
    set_gui_closed_during_update, shutdown_for_update,
};
pub use install::download_and_install_daemon;
