//! Process inspection shared by the daemon watcher, the engine and the GUI pickers.
//!
//! The daemon owns the change detection (ETW when elevated, adaptive polling otherwise); these are
//! the stateless lookups both tiers use to resolve a PID to an image path or a name to a running
//! process, plus the elevation probe.

use std::collections::HashMap;

#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};

    #[cfg(windows)]
pub fn snapshot_process_map() -> HashMap<u32, String> {
        let mut map = HashMap::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_err() {
                return map;
            }
            let handle = snapshot.unwrap();

            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

            if Process32FirstW(handle, &mut entry).is_ok() {
                loop {
                    let name_len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name =
                        String::from_utf16_lossy(&entry.szExeFile[..name_len]).to_lowercase();
                    map.insert(entry.th32ProcessID, name);

                    if Process32NextW(handle, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(handle);
        }
        map
    }

    #[cfg(windows)]
pub fn get_process_image_path(pid: u32) -> Option<String> {
        unsafe {
            if let Ok(h_proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 1024];
                let mut size = buf.len() as u32;
                let res = QueryFullProcessImageNameW(
                    h_proc,
                    PROCESS_NAME_FORMAT(0),
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut size,
                );
                let _ = CloseHandle(h_proc);
                if res.is_ok() {
                    return Some(String::from_utf16_lossy(&buf[..size as usize]));
                }
            }
            None
        }
    }

pub fn find_exe_path_by_name(process_name: &str) -> Option<String> {
        let lower = process_name.to_lowercase();
        let stripped_lower = lower.strip_suffix(".exe").unwrap_or(&lower);
        let map = snapshot_process_map();
        for (&pid, name) in &map {
            let name_lower = name.to_lowercase();
            let name_stripped = name_lower.strip_suffix(".exe").unwrap_or(&name_lower);
            if name_lower == lower || name_stripped == stripped_lower {
                if let Some(path) = get_process_image_path(pid) {
                    return Some(path);
                }
            }
        }
        let sys_root = std::env::var_os("SystemRoot")
            .or_else(|| std::env::var_os("WINDIR"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"));
        let exe_name = if lower.ends_with(".exe") {
            process_name.to_string()
        } else {
            format!("{}.exe", process_name)
        };
        let sys32_candidate = sys_root.join("System32").join(&exe_name);
        if sys32_candidate.exists() {
            return Some(sys32_candidate.to_string_lossy().to_string());
        }
        None
    }

/// The first administrator integrity level (`SECURITY_MANDATORY_HIGH_RID`).
#[cfg(windows)]
const SECURITY_MANDATORY_HIGH_RID: u32 = 0x3000;

/// Whether this process holds administrator rights that actually apply.
///
/// The UAC elevation flag alone is not proof. Windows 11 with Administrator Protection lets a
/// "highest available" scheduled task start an `asInvoker` executable with the user's full token
/// at the **Medium** integrity level: `TokenElevation` reports elevated, while UIPI and every
/// integrity check still treat the process as an ordinary user, so it cannot terminate, message or
/// inject into an elevated window or game. Those checks read the token's integrity label, so the
/// label — High or above — is the authority here.
#[cfg(windows)]
pub fn is_elevated() -> bool {
    current_integrity_rid().is_some_and(|rid| rid >= SECURITY_MANDATORY_HIGH_RID)
}

/// Integrity level of the current process token (a `SECURITY_MANDATORY_*_RID`), when readable.
#[cfg(windows)]
fn current_integrity_rid() -> Option<u32> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::TOKEN_QUERY;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let rid = unsafe { token_integrity_rid(token) };
    let _ = unsafe { CloseHandle(token) };
    rid
}

/// Reads the last SID sub-authority of `TokenIntegrityLevel` from an open process token.
#[cfg(windows)]
unsafe fn token_integrity_rid(token: windows::Win32::Foundation::HANDLE) -> Option<u32> {
    use windows::Win32::Security::{
        GetTokenInformation, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL,
    };

    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    if needed == 0 {
        return None;
    }
    // The label holds a SID pointer, so the buffer must stay pointer-aligned.
    let mut buffer = vec![0u64; (needed as usize).div_ceil(std::mem::size_of::<u64>())];
    unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr() as *mut _),
            needed,
            &mut needed,
        )
        .ok()?;
    }
    let label = buffer.as_ptr() as *const TOKEN_MANDATORY_LABEL;
    let sid = unsafe { (*label).Label.Sid };
    if sid.0.is_null() {
        return None;
    }
    let sid = sid.0 as *const windows::Win32::Security::SID;
    let count = unsafe { (*sid).SubAuthorityCount } as usize;
    if count == 0 {
        return None;
    }
    Some(unsafe { *(*sid).SubAuthority.as_ptr().add(count - 1) })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Elevation follows the integrity label, not the UAC flag: a full token at Medium integrity
    /// (what a "highest available" task yields under Windows 11 Administrator Protection) is not
    /// an administrator for UIPI or for any access check the daemon relies on.
    #[test]
    fn test_elevation_follows_the_integrity_label() {
        let rid = current_integrity_rid().expect("the process token carries an integrity label");
        assert!(rid >= 0x1000, "an integrity level is at least Low: {rid:#x}");
        assert_eq!(is_elevated(), rid >= SECURITY_MANDATORY_HIGH_RID);
    }
}
