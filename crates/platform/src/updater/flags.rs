//! Process-wide flag that tells the restart script how to come back.
//!
//! The GUI and the daemon both observe it: the daemon records whether the GUI was running when
//! the update started (so the restart knows whether to reopen the window), and the GUI sets it
//! when it is closed for an update.

use std::sync::atomic::{AtomicBool, Ordering};

static GUI_CLOSED_DURING_UPDATE: AtomicBool = AtomicBool::new(false);

pub fn set_gui_closed_during_update(closed: bool) {
    GUI_CLOSED_DURING_UPDATE.store(closed, Ordering::SeqCst);
}

pub fn is_gui_closed_during_update() -> bool {
    GUI_CLOSED_DURING_UPDATE.load(Ordering::SeqCst)
}
