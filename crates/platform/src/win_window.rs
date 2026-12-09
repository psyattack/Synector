//! Window queries that both tiers ask directly.

/// Process id that owns the foreground window, if any.
#[cfg(windows)]
pub fn get_foreground_window_pid() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut fg_pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut fg_pid));
        if fg_pid != 0 {
            Some(fg_pid)
        } else {
            None
        }
    }
}
