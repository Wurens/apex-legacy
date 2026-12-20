use crate::{Error, Result};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// Reject every reparse point, including junctions, before following a path.
pub fn clean(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(Error::Unsafe("path"));
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            return Err(Error::Unsafe("path"));
        }
        current.push(component);
        // A Windows drive prefix (C: or \\?\C:) is not itself a directory.
        // Inspect it only once the following root separator is appended.
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(Error::Unsafe("symlink"));
            }
        }
        if metadata.file_type().is_symlink() {
            return Err(Error::Unsafe("symlink"));
        }
    }
    Ok(fs::canonicalize(path)?)
}

pub fn child(root: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        || name.starts_with('.')
        || name.contains("..")
    {
        return Err(Error::Unsafe("path"));
    }
    let root = clean(root)?;
    let path = root.join(name);
    if path.exists() {
        let resolved = clean(&path)?;
        if !resolved.starts_with(&root) {
            return Err(Error::Unsafe("path"));
        }
    }
    Ok(path)
}

pub fn hash_id(id: &str) -> Result<()> {
    if id.len() != 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Invalid("id"));
    }
    Ok(())
}

pub fn backup_id(id: &str) -> Result<()> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(Error::Invalid("id"));
    }
    Ok(())
}
