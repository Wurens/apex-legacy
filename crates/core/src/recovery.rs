use crate::{
    backup,
    config::Store,
    discovery, integrity, paths, storage,
    transaction::{ensure_stopped, Environment, Journal},
    Error, Result,
};
use std::fs;

/// No automatic game writes on startup. UI explicitly offers verified rollback.
pub fn recover(store: &Store, environment: &impl Environment) -> Result<()> {
    let _lock = storage::Lock::acquire(&store.root)?;
    if !store.pending() {
        return Ok(());
    }
    let journal: Journal = storage::read_json(&store.root.join("transaction.json"))?;
    let game = store.settings()?.game.ok_or(Error::Invalid("game"))?;
    if paths::clean(&journal.media_dir)? != discovery::directory(&game.media_dir)? {
        return Err(Error::Unsafe("recovery"));
    }
    let media = discovery::directory(&journal.media_dir)?;
    let _game_lock = storage::Lock::acquire_media(&media)?;
    rollback_locked(store, &journal, environment)?;
    crate::activity::record(store, crate::activity::Kind::Recovered);
    Ok(())
}
pub(crate) fn rollback_locked(
    store: &Store,
    journal: &Journal,
    environment: &impl Environment,
) -> Result<()> {
    ensure_stopped(environment)?;
    paths::hash_id(&journal.before)?;
    paths::hash_id(&journal.after)?;
    paths::backup_id(&journal.stage_id)?;
    let backup = backup::get(store, &journal.backup_id)?;
    let game = store.settings()?.game.ok_or(Error::Invalid("game"))?;
    let media = discovery::directory(&game.media_dir)?;
    if media != paths::clean(&journal.media_dir)?
        || backup.media_dir != media
        || backup.sha256 != journal.before
    {
        return Err(Error::Unsafe("recovery"));
    }
    let source = backup::file(store, &backup.id)?;
    integrity::verify(&source, &journal.before)?;
    let target = paths::child(&media, "respawn.bik")?;
    let current = if target.exists() {
        Some(integrity::fingerprint(&target)?.sha256)
    } else {
        None
    };
    if current.as_deref() != Some(&journal.before) {
        // Do not overwrite an external update after a crash. Keep backup and journal.
        if current.is_some() && current.as_deref() != Some(&journal.after) {
            return Err(Error::Unsafe("recovery_conflict"));
        }
        environment.space(&media, backup.size)?;
        let stage = paths::child(&media, &format!("{}.tmp", uuid::Uuid::new_v4()))?;
        let temporary = storage::TemporaryCopy::create(&source, &stage)?;
        integrity::verify(&stage, &journal.before)?;
        ensure_stopped(environment)?;
        // A launcher may update the file while the rollback copy is prepared.
        let latest = if target.exists() {
            Some(integrity::fingerprint(&target)?.sha256)
        } else {
            None
        };
        if latest != current {
            return Err(Error::Unsafe("recovery_conflict"));
        }
        discovery::directory(&media)?;
        ensure_stopped(environment)?;
        if current.is_some() {
            storage::replace(&target, &stage)?;
        } else {
            // A concurrent file creation must never be replaced by rename.
            storage::publish_new(&stage, &target)?;
        }
        temporary.published();
        integrity::verify(&target, &journal.before)?;
    }
    let old_stage = paths::child(&media, &format!("{}.tmp", journal.stage_id))?;
    if old_stage.exists() {
        fs::remove_file(old_stage)?;
    }
    fs::remove_file(store.root.join("transaction.json"))?;
    tracing::info!("transaction_rolled_back");
    Ok(())
}
