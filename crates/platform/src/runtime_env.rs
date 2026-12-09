//! Runtime facts about the process that were established at start-up.
//!
//! The GUI hands `--gui-exe <path>` to the daemon it spawns; a portable installation with process
//! masking then runs the daemon from a cache copy, so the updater needs the recorded path to
//! replace the user's real executable. The value is recorded once by the daemon start-up and read
//! by the updater, which is why it lives below both.

use std::path::PathBuf;
use std::sync::Mutex;

static LAUNCHING_GUI_EXE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Parses the `--gui-exe <path>` argument. An absent flag or an empty value means "unknown" and
/// leaves the updater with its GUI-window lookup.
pub fn parse_gui_exe_argument(args: &[String]) -> Option<PathBuf> {
    let position = args
        .iter()
        .position(|arg| arg == synector_core::arg_spellings::GUI_EXE)?;
    let path = PathBuf::from(args.get(position + 1)?);
    (!path.as_os_str().is_empty()).then_some(path)
}

/// Records the launching GUI executable once, at daemon start-up.
pub fn record_launching_gui_exe(args: &[String]) {
    let Some(path) = parse_gui_exe_argument(args) else {
        return;
    };
    let mut lock = LAUNCHING_GUI_EXE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *lock = Some(path);
}

/// The executable the updater must replace when this daemon runs as the masked copy.
///
/// The path is recorded as the GUI passed it; the consumer validates that it still exists before
/// replacing it. `None` when the daemon was not spawned by the GUI (`--daemon` directly or by
/// autostart).
pub fn launching_gui_exe() -> Option<PathBuf> {
    LAUNCHING_GUI_EXE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_gui_exe_argument_keeps_the_launching_path() {
        let args = vec![
            "Synector.exe".to_string(),
            "--daemon".to_string(),
            "--spawned-by-gui".to_string(),
            "--gui-exe".to_string(),
            "C:\\Program Files\\Synector\\Synector.exe".to_string(),
        ];
        assert_eq!(
            parse_gui_exe_argument(&args),
            Some(PathBuf::from("C:\\Program Files\\Synector\\Synector.exe"))
        );
        assert_eq!(
            parse_gui_exe_argument(&[
                "Synector.exe".to_string(),
                "--daemon".to_string()
            ]),
            None
        );
        assert_eq!(
            parse_gui_exe_argument(&[
                "Synector.exe".to_string(),
                "--daemon".to_string(),
                "--gui-exe".to_string(),
                String::new()
            ]),
            None,
            "an empty value is treated as unknown, not as an empty path"
        );
        assert_eq!(
            parse_gui_exe_argument(&[
                "Synector.exe".to_string(),
                "--daemon".to_string(),
                "--gui-exe".to_string()
            ]),
            None,
            "a missing value is ignored"
        );
    }
}
