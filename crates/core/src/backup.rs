use crate::{config::Store, discovery::Game, integrity, library, paths, storage, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Factory,
    User,
    Unknown,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub sha256: String,
    pub size: u64,
    pub created_at: u64,
    pub origin: Origin,
    #[serde(flatten, with = "crate::discovery::location")]
    pub media_dir: PathBuf,
}
pub fn file(store: &Store, id: &str) -> Result<PathBuf> {
    paths::backup_id(id)?;
    paths::child(&store.settings()?.backup_dir, &format!("{id}.bik"))
}
pub fn get(store: &Store, id: &str) -> Result<Backup> {
    paths::backup_id(id)?;
    let mut data: Backup = storage::read_json(&paths::child(
        &store.settings()?.backup_dir,
        &format!("{id}.json"),
    )?)?;
    if data.id != id {
        return Err(Error::Invalid("metadata"));
    }
    paths::hash_id(&data.sha256)?;
    // v0.1.0 has no authoritative factory hash catalog. A local metadata label
    // alone is not evidence that a file is the original shipped with the game.
    if data.origin == Origin::Factory {
        data.origin = Origin::Unknown;
    }
    Ok(data)
}
pub fn list(store: &Store) -> Result<Vec<Backup>> {
    let mut backups = Vec::new();
    for entry in fs::read_dir(store.settings()?.backup_dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            backups.push(get(
                store,
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or(Error::Invalid("metadata"))?,
            )?);
        }
    }
    backups.sort_by_key(|b| std::cmp::Reverse(b.created_at));
    Ok(backups)
}
/// Caller holds the operation lock. Never overwrites or deletes another backup.
pub(crate) fn create(store: &Store, game: &Game, target: &Path) -> Result<Backup> {
    let info = integrity::bink(target)?;
    let directory = store.settings()?.backup_dir;
    storage::ensure_space(&directory, info.size)?;
    let origin = if library::list(store)?.iter().any(|i| i.id == info.sha256) {
        Origin::User
    } else {
        Origin::Unknown
    };
    let backup = Backup {
        id: uuid::Uuid::new_v4().to_string(),
        sha256: info.sha256,
        size: info.size,
        created_at: library::now(),
        origin,
        media_dir: game.media_dir.clone(),
    };
    let path = file(store, &backup.id)?;
    storage::copy_new(target, &path)?;
    integrity::verify(&path, &backup.sha256)?;
    storage::atomic_json(
        &paths::child(&directory, &format!("{}.json", backup.id))?,
        &backup,
    )?;
    tracing::info!("backup_verified");
    Ok(backup)
}
pub fn verify(store: &Store, id: &str) -> Result<()> {
    let backup = get(store, id)?;
    integrity::verify(&file(store, id)?, &backup.sha256)?;
    Ok(())
}
