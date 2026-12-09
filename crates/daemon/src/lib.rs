pub mod actions;
pub mod analytics;
pub mod conditions;
pub mod discord_rpc;
pub mod engine;
pub mod file_watcher;
pub mod hotkeys;
pub mod ipc_server;
pub mod lua_runner;
pub mod overlay_manager;
pub mod runtime;
pub mod system_events;
pub mod tray;
pub mod update;
pub mod watcher;
pub mod webhook_server;

pub use engine::activity as rule_activity;
pub use engine::rule_call;

pub use runtime::shutdown::request_shutdown;

pub fn run_daemon() {
    runtime::bootstrap::run();
}

#[cfg(test)]
mod tests {
    use crate::runtime::shutdown::{run_shutdown_sequence, ShutdownSignal};
    use std::sync::Arc;

    #[test]
    fn test_shutdown_signal_wakes_waiter() {
        let signal = Arc::new(ShutdownSignal::new());
        let waiter = {
            let signal = Arc::clone(&signal);
            std::thread::spawn(move || signal.wait())
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(
            !waiter.is_finished(),
            "the headless wait must block until a shutdown is requested"
        );
        signal.request();
        waiter.join().expect("waiter must finish after the shutdown request");
    }

    #[test]
    fn test_shutdown_request_is_idempotent() {
        let signal = ShutdownSignal::new();
        signal.request();
        signal.request();
        signal.wait();
    }

    #[test]
    fn test_shutdown_sequence_keeps_engine_first_and_flushes_last() {
        let order = std::cell::RefCell::new(Vec::new());
        run_shutdown_sequence(
            || order.borrow_mut().push("shutdown-rules"),
            || order.borrow_mut().push("overlays"),
            || order.borrow_mut().push("persist"),
        );
        assert_eq!(
            *order.borrow(),
            vec!["shutdown-rules", "overlays", "persist"],
            "overlays must fade out before the final runtime/overlay-position flush"
        );
    }
}
