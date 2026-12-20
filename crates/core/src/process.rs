use crate::{Error, Result};

pub fn is_game_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "r5apex.exe"
            | "r5apex_dx12.exe"
            | "r5apex"
            | "easyanticheat_eos.exe"
            | "easyanticheat_launcher.exe"
    )
}
#[cfg(windows)]
pub fn game_running() -> Result<bool> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    // Toolhelp enumerates process names only; never opens game memory.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(Error::Unsafe("process"));
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut next = unsafe { Process32FirstW(snapshot, &mut entry) };
    loop {
        if next == 0 {
            let error = std::io::Error::last_os_error();
            unsafe {
                CloseHandle(snapshot);
            }
            return if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                Ok(false)
            } else {
                Err(Error::Unsafe("process"))
            };
        }
        let length = entry
            .szExeFile
            .iter()
            .position(|v| *v == 0)
            .unwrap_or(entry.szExeFile.len());
        if is_game_name(&String::from_utf16_lossy(&entry.szExeFile[..length])) {
            unsafe {
                CloseHandle(snapshot);
            }
            return Ok(true);
        }
        next = unsafe { Process32NextW(snapshot, &mut entry) };
    }
}
#[cfg(not(windows))]
pub fn game_running() -> Result<bool> {
    Err(Error::Unsafe("platform"))
}
