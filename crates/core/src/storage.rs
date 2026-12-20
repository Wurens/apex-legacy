use crate::{paths, Error, Result};
use fs2::FileExt;
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

pub struct Lock {
    _file: File,
}
impl Lock {
    /// Share a lock between profiles without writing operation.lock into the
    /// selected folder. The last handle releases the name even after a crash.
    #[cfg(windows)]
    pub fn acquire_media(folder: &Path) -> Result<std::os::windows::io::OwnedHandle> {
        use sha2::{Digest, Sha256};
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::{
            Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
            System::Threading::CreateMutexW,
        };
        let path = paths::clean(folder)?;
        let hash = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let name: Vec<_> = format!("Global\\ApexLegacy-{hash:x}")
            .encode_utf16()
            .chain([0])
            .collect();
        // The name is NUL terminated. We use creation as the atomic exclusive
        // operation, without thread ownership or waiting on the mutex.
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let owned = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) };
        if exists {
            return Err(Error::Conflict("busy"));
        }
        Ok(owned)
    }

    #[cfg(not(windows))]
    pub fn acquire_media(folder: &Path) -> Result<Self> {
        let file = File::open(paths::clean(folder)?)?;
        file.try_lock_exclusive()
            .map_err(|_| Error::Conflict("busy"))?;
        Ok(Self { _file: file })
    }

    pub fn acquire(root: &Path) -> Result<Self> {
        let path = paths::child(root, "operation.lock")?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        file.try_lock_exclusive()
            .map_err(|_| Error::Conflict("busy"))?;
        Ok(Self { _file: file })
    }
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let path = paths::clean(path)?;
    if fs::metadata(&path)?.len() > 8 * 1024 * 1024 {
        return Err(Error::Invalid("metadata"));
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn atomic_json<T: Serialize>(path: &Path, data: &T) -> Result<()> {
    let parent = paths::clean(path.parent().ok_or(Error::Unsafe("path"))?)?;
    let stage = parent.join(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)?;
    file.write_all(&serde_json::to_vec_pretty(data)?)?;
    file.sync_all()?;
    drop(file);
    let result = if path.exists() {
        paths::clean(path)?;
        replace(path, &stage)
    } else {
        fs::rename(&stage, path).map_err(Error::from)
    };
    if result.is_err() {
        let _ = fs::remove_file(stage);
    }
    result
}

/// Own only a file we successfully created. A failed rollback keeps its journal
/// and verified backup, but must not accumulate untracked copies in media.
pub(crate) struct TemporaryCopy<'a>(Option<&'a Path>);
impl<'a> TemporaryCopy<'a> {
    pub(crate) fn create(source: &Path, target: &'a Path) -> Result<Self> {
        let mut source = File::open(paths::clean(source)?)?;
        let output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)?;
        let temporary = Self(Some(target));
        let mut output = output; // Close the handle before cleanup on an I/O error.
        std::io::copy(&mut source, &mut output)?;
        output.sync_all()?;
        Ok(temporary)
    }

    pub(crate) fn published(mut self) {
        self.0 = None;
    }
}
impl Drop for TemporaryCopy<'_> {
    fn drop(&mut self) {
        if let Some(path) = self.0 {
            if fs::remove_file(path).is_err() {
                tracing::warn!("temporary_copy_cleanup_failed");
            }
        }
    }
}

pub fn copy_new(source: &Path, target: &Path) -> Result<()> {
    TemporaryCopy::create(source, target)?.published();
    Ok(())
}

pub fn ensure_space(directory: &Path, bytes: u64) -> Result<()> {
    check_space(fs2::available_space(directory)?, bytes)
}
pub fn check_space(available: u64, required: u64) -> Result<()> {
    if available < required.saturating_add(16 * 1024 * 1024) {
        return Err(Error::Unsafe("space"));
    }
    Ok(())
}

/// Publish a same-directory stage only if the destination is still absent.
#[cfg(windows)]
pub fn publish_new(stage: &Path, target: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let from: Vec<u16> = stage.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    // Both buffers are live and NUL-terminated. MoveFileW cannot overwrite a destination.
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn publish_new(stage: &Path, target: &Path) -> Result<()> {
    fs::hard_link(stage, target)?;
    fs::remove_file(stage)?;
    Ok(())
}

#[cfg(windows)]
pub fn replace(target: &Path, stage: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    let stage: Vec<u16> = stage.as_os_str().encode_wide().chain(Some(0)).collect();
    // Both names point to validated files on the same volume. No ignore-ACL flags.
    let ok = unsafe {
        ReplaceFileW(
            target.as_ptr(),
            stage.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn replace(target: &Path, stage: &Path) -> Result<()> {
    fs::rename(stage, target)?;
    Ok(())
}

pub fn directory(root: &Path, name: &str) -> Result<PathBuf> {
    let path = paths::child(root, name)?;
    fs::create_dir_all(&path)?;
    paths::clean(&path)
}
