use crate::{discovery::Platform, Error, Result};

#[cfg(windows)]
pub(crate) fn open_fixed(value: &str) -> Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let value: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            value.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result as isize) <= 32 {
        return Err(Error::Invalid("launcher"));
    }
    Ok(())
}
pub fn open_catalog_link(key: &str) -> Result<()> {
    #[cfg(windows)]
    {
        open_fixed(&crate::catalog::link(key)?).map_err(|_| Error::Invalid("browser"))
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        Err(Error::Invalid("platform"))
    }
}
pub fn launch(platform: Platform) -> Result<()> {
    #[cfg(windows)]
    {
        match platform {
            Platform::Steam => open_fixed("steam://run/1172470"),
            Platform::Ea => {
                // EA does not publish a stable game-specific launch API. Open its installed
                // official client, then let the user launch Apex from the library.
                let base = std::env::var_os("ProgramFiles").ok_or(Error::Invalid("launcher"))?;
                let path = std::path::PathBuf::from(base)
                    .join("Electronic Arts/EA Desktop/EA Desktop/EADesktop.exe");
                if !path.is_file() {
                    return Err(Error::Invalid("launcher"));
                }
                open_fixed(path.to_str().ok_or(Error::Invalid("launcher"))?)
            }
            Platform::Manual => Err(Error::Invalid("platform")),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = platform;
        Err(Error::Invalid("platform"))
    }
}
