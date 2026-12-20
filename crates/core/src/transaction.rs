use crate::{
    backup, config::Store, discovery, integrity, paths, process, recovery, storage, Error, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Journal {
    #[serde(flatten, with = "crate::discovery::location")]
    pub media_dir: PathBuf,
    pub backup_id: String,
    pub before: String,
    pub after: String,
    pub stage_id: String,
}
pub trait Environment {
    fn game_running(&self) -> Result<bool>;
    fn space(&self, directory: &Path, required: u64) -> Result<()>;
    fn replace(&self, target: &Path, stage: &Path) -> Result<()>;
}
pub struct Native;
impl Environment for Native {
    fn game_running(&self) -> Result<bool> {
        process::game_running()
    }
    fn space(&self, directory: &Path, required: u64) -> Result<()> {
        storage::ensure_space(directory, required)
    }
    fn replace(&self, target: &Path, stage: &Path) -> Result<()> {
        storage::replace(target, stage)
    }
}
pub fn ensure_stopped(environment: &impl Environment) -> Result<()> {
    if environment.game_running()? {
        return Err(Error::Unsafe("running"));
    }
    Ok(())
}

pub fn install(store: &Store, id: &str, environment: &impl Environment) -> Result<backup::Backup> {
    install_from(store, id, None, environment)
}

pub fn install_bundled(
    store: &Store,
    id: &str,
    pack: &Path,
    environment: &impl Environment,
) -> Result<backup::Backup> {
    install_from(store, id, Some(pack), environment)
}

fn install_from(
    store: &Store,
    id: &str,
    pack: Option<&Path>,
    environment: &impl Environment,
) -> Result<backup::Backup> {
    let _lock = storage::Lock::acquire(&store.root)?;
    paths::hash_id(id)?;
    let source = match pack {
        Some(dir) => crate::catalog::bundled_file(dir, id)?,
        None => crate::library::file(store, id)?,
    };
    let result = change_locked(store, &source, id, environment);
    if result.is_ok() {
        crate::activity::record(store, crate::activity::Kind::Installed);
    }
    result
}
pub fn restore(store: &Store, id: &str, environment: &impl Environment) -> Result<backup::Backup> {
    let _lock = storage::Lock::acquire(&store.root)?;
    let backup = backup::get(store, id)?;
    let game = store.settings()?.game.ok_or(Error::Invalid("game"))?;
    if backup.media_dir != paths::clean(&game.media_dir)? {
        return Err(Error::Unsafe("backup_game"));
    }
    let result = change_locked(
        store,
        &backup::file(store, id)?,
        &backup.sha256,
        environment,
    );
    if result.is_ok() {
        crate::activity::record(store, crate::activity::Kind::Restored);
    }
    result
}

fn change_locked(
    store: &Store,
    source: &Path,
    expected: &str,
    environment: &impl Environment,
) -> Result<backup::Backup> {
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    ensure_stopped(environment)?;
    let game = store.settings()?.game.ok_or(Error::Invalid("game"))?;
    let target = discovery::target(&game.media_dir)?;
    let media = paths::clean(target.parent().ok_or(Error::Unsafe("path"))?)?;
    // Shared lock follows the game even if two app instances use different data roots.
    let _game_lock = storage::Lock::acquire_media(&media)?;
    let new = integrity::verify(source, expected)?;
    let before = integrity::bink(&target)?;
    if before.sha256 == new.sha256 {
        return Err(Error::Conflict("installed"));
    }
    if fs::metadata(&target)?.permissions().readonly() {
        return Err(Error::Unsafe("permission"));
    }
    environment.space(&media, new.size.saturating_add(before.size))?;
    environment.space(&store.settings()?.backup_dir, before.size)?;
    let backup = backup::create(store, &game, &target)?;
    if backup.sha256 != before.sha256 {
        // An external update during preflight must not leave a mismatched journal.
        return Err(Error::Conflict("changed"));
    }
    let journal = Journal {
        media_dir: game.media_dir,
        backup_id: backup.id.clone(),
        before: before.sha256,
        after: new.sha256,
        stage_id: uuid::Uuid::new_v4().to_string(),
    };
    storage::atomic_json(&store.root.join("transaction.json"), &journal)?;
    let stage = paths::child(&media, &format!("{}.tmp", journal.stage_id))?;
    let result = (|| {
        storage::copy_new(source, &stage)?;
        let mut delays = [150, 500].into_iter();
        loop {
            ensure_stopped(environment)?;
            integrity::verify(&stage, &journal.after)?;
            integrity::verify(&target, &journal.before)?;
            if discovery::target(&journal.media_dir)? != target {
                return Err(Error::Unsafe("path"));
            }
            // Hashing a large movie can take seconds. Check again immediately before commit.
            ensure_stopped(environment)?;
            match environment.replace(&target, &stage) {
                Ok(()) => break,
                // ERROR_UNABLE_TO_REMOVE_REPLACED leaves both names in place.
                // Only retry after rechecking both files under the same lock.
                Err(Error::Io(error)) if error.raw_os_error() == Some(1175) => {
                    let Some(ms) = delays.next() else {
                        return Err(error.into());
                    };
                    tracing::warn!(ms, "replace_retry");
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                }
                Err(error) => return Err(error),
            }
        }
        integrity::verify(&target, &journal.after)?;
        fs::remove_file(store.root.join("transaction.json"))?;
        tracing::info!("intro_replaced");
        Ok(())
    })();
    if let Err(error) = result {
        // If a race starts the game, retain the journal and stop; recovery is explicit.
        if recovery::rollback_locked(store, &journal, environment).is_err() {
            tracing::error!("recovery_required");
            return Err(Error::Unsafe("recovery"));
        }
        return Err(error);
    }
    Ok(backup)
}
