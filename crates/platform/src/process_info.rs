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

#[cfg(windows)]
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
            let mut elevation = TOKEN_ELEVATION::default();
            let mut ret_len = 0u32;
            let success = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            if success {
                return elevation.TokenIsElevated != 0;
            }
        }
    }
    false
}
