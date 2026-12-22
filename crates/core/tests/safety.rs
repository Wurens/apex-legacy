use apex_legacy_core::{
    backup,
    config::Store,
    discovery::{self, Platform},
    integrity, library, paths, recovery, storage,
    transaction::{self, Environment, Journal},
    Error, Result,
};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

#[test]
fn bink_without_terminal_offset_is_supported() {
    let f = Fixture::new();
    let mut bytes = bink_bytes(2);
    bytes[44..48].copy_from_slice(&49u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&80u32.to_le_bytes());
    bytes[48..].fill(2);
    fs::write(&f.source, bytes).unwrap();
    assert!(integrity::bink(&f.source).is_ok());
}
#[test]
fn legacy_settings_enable_update_checks_and_preserve_opt_out() {
    let f = Fixture::new();
    let path = f.store.root.join("settings.json");
    let mut legacy: serde_json::Value = storage::read_json(&path).unwrap();
    legacy.as_object_mut().unwrap().remove("check_updates");
    storage::atomic_json(&path, &legacy).unwrap();
    let mut settings = f.store.settings().unwrap();
    assert!(settings.check_updates);
    settings.check_updates = false;
    f.store.save_settings(&settings).unwrap();
    assert!(
        !Store::open(&f.store.root)
            .unwrap()
            .settings()
            .unwrap()
            .check_updates
    );
    assert_eq!(
        apex_legacy_core::catalog::link("releases").unwrap(),
        "https://github.com/Wurens/apex-legacy/releases"
    );
    assert!(apex_legacy_core::catalog::link("releases/other").is_err());
}

#[test]
fn favorites_upgrade_old_settings_and_preserve_distinct_variants_without_writing_media() {
    let f = Fixture::new();
    let path = f.store.root.join("settings.json");
    let mut legacy: serde_json::Value = storage::read_json(&path).unwrap();
    legacy.as_object_mut().unwrap().remove("favorites");
    storage::atomic_json(&path, &legacy).unwrap();
    assert!(f.store.settings().unwrap().favorites.is_empty());
    let catalog: serde_json::Value =
        serde_json::from_str(include_str!("../src/seasons.json")).unwrap();
    let first = catalog[8]["variants"][0]["sha256"].as_str().unwrap();
    let second = catalog[8]["variants"][1]["sha256"].as_str().unwrap();
    for key in [first, second, first, "season-0"] {
        f.store.set_favorite(key.into(), true).unwrap();
    }
    let reopened = Store::open(&f.store.root).unwrap();
    assert_eq!(reopened.settings().unwrap().favorites.len(), 3);
    let remaining = reopened.set_favorite(first.into(), false).unwrap();
    assert!(!remaining.contains(first));
    assert!(remaining.contains(second));
    assert!(remaining.contains("season-0"));
    for bad in ["season-8", "season-999", "../", "not-a-card"] {
        assert!(reopened.set_favorite(bad.into(), true).is_err());
    }
    assert_eq!(reopened.settings().unwrap().favorites, remaining);
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(backup::list(&reopened).unwrap().is_empty());
}
#[test]
fn activity_records_committed_operations_and_survives_restart() {
    use apex_legacy_core::activity;
    let f = Fixture::new();
    let intro = f.import();
    transaction::install(&f.store, &intro.id, &normal()).unwrap();
    let reopened = Store::open(&f.store.root).unwrap();
    let entries = activity::list(&reopened);
    assert_eq!(entries.len(), 2);
    assert!(matches!(entries[0].kind, activity::Kind::Installed));
    assert!(matches!(entries[1].kind, activity::Kind::Imported));
}
#[test]
fn forged_journal_cannot_create_a_lock_in_another_game() {
    let f = Fixture::new();
    let other = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    let path = f.store.root.join("transaction.json");
    let mut journal: Journal = storage::read_json(&path).unwrap();
    journal.media_dir = other.game.join("media");
    storage::atomic_json(&path, &journal).unwrap();
    assert!(recovery::recover(&f.store, &normal()).is_err());
    assert!(!other.game.join("media/operation.lock").exists());
    assert_eq!(fs::read(other.target()).unwrap(), bink_bytes(1));
}
struct UpdateDuringRecovery {
    target: PathBuf,
    calls: Cell<u8>,
}
impl Environment for UpdateDuringRecovery {
    fn game_running(&self) -> Result<bool> {
        self.calls.set(self.calls.get() + 1);
        if self.calls.get() == 2 {
            fs::write(&self.target, bink_bytes(3))?;
        }
        Ok(false)
    }
    fn space(&self, _: &Path, _: u64) -> Result<()> {
        Ok(())
    }
    fn replace(&self, _: &Path, _: &Path) -> Result<()> {
        panic!("unexpected replacement")
    }
}
#[test]
fn recovery_rechecks_external_update_after_preparing_copy() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    let result = recovery::recover(
        &f.store,
        &UpdateDuringRecovery {
            target: f.target(),
            calls: Cell::new(0),
        },
    );
    assert!(matches!(result, Err(Error::Unsafe("recovery_conflict"))));
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(3));
    assert!(f.store.pending());
    assert_eq!(backup::list(&f.store).unwrap().len(), 1);
}
#[test]
fn bink_k_revision_extra_header_supported() {
    let f = Fixture::new();
    let mut bytes = bink_bytes(2);
    bytes[3] = b'k';
    bytes[44..48].fill(0);
    bytes[48..52].copy_from_slice(&53u32.to_le_bytes());
    fs::write(&f.source, bytes).unwrap();
    assert!(integrity::bink(&f.source).is_ok());
}
#[test]
fn migrate_library_verifies_content_and_keeps_old_copy() {
    let f = Fixture::new();
    let intro = f.import();
    let previous = library::file(&f.store, &intro.id).unwrap();
    let destination = f.root.join("new-library");
    fs::create_dir(&destination).unwrap();
    f.store.relocate(&destination, false).unwrap();
    assert_eq!(library::list(&f.store).unwrap()[0].id, intro.id);
    integrity::verify(&library::file(&f.store, &intro.id).unwrap(), &intro.id).unwrap();
    assert!(previous.exists());
}
#[test]
fn migrate_backups_keeps_verified_backup_restorable() {
    let f = Fixture::new();
    let intro = f.import();
    let copy = transaction::install(&f.store, &intro.id, &normal()).unwrap();
    let previous = backup::file(&f.store, &copy.id).unwrap();
    let destination = f.root.join("new-backups");
    fs::create_dir(&destination).unwrap();
    f.store.relocate(&destination, true).unwrap();
    backup::verify(&f.store, &copy.id).unwrap();
    transaction::restore(&f.store, &copy.id, &normal()).unwrap();
    assert!(previous.exists());
}
#[test]
fn migration_rejects_nonempty_or_game_folders() {
    let f = Fixture::new();
    let previous = f.store.settings().unwrap().library_dir;
    assert!(f.store.relocate(&f.game, false).is_err());
    let inside = f.game.join("media/empty");
    fs::create_dir(&inside).unwrap();
    assert!(f.store.relocate(&inside, false).is_err());
    assert_eq!(f.store.settings().unwrap().library_dir, previous);
}
#[test]
fn malformed_settings_are_preserved_for_diagnostics() {
    let f = Fixture::new();
    let path = f.store.root.join("settings.json");
    fs::write(&path, b"corrupt").unwrap();
    let reopened = Store::open(&f.store.root).unwrap();
    assert!(reopened.settings().is_err());
    assert_eq!(fs::read(path).unwrap(), b"corrupt");
}
#[test]
fn forged_cover_name_cannot_delete_library_file() {
    let f = Fixture::new();
    let intro = f.import();
    let directory = f.store.settings().unwrap().library_dir;
    let path = directory.join(format!("{}.json", intro.id));
    let mut metadata: library::Intro = storage::read_json(&path).unwrap();
    metadata.cover = Some(format!("{}.bik", intro.id));
    storage::atomic_json(&path, &metadata).unwrap();
    assert!(library::remove(&f.store, &intro.id).is_err());
    assert!(library::file(&f.store, &intro.id).unwrap().exists());
    assert!(path.exists());
}
#[test]
fn cover_import_and_safe_data_url() {
    let f = Fixture::new();
    let intro = f.import();
    let source = f.root.join("cover.png");
    fs::write(
        &source,
        include_bytes!("../../../src-tauri/icons/32x32.png"),
    )
    .unwrap();
    library::add_cover(&f.store, &intro.id, &source).unwrap();
    assert!(library::cover_data(&f.store, &intro.id)
        .unwrap()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    fs::write(&source, b"<svg onload='alert(1)' />").unwrap();
    assert!(library::add_cover(&f.store, &intro.id, &source).is_err());
}
#[test]
fn local_factory_label_without_evidence_is_unknown() {
    let f = Fixture::new();
    let intro = f.import();
    let mut copy = transaction::install(&f.store, &intro.id, &normal()).unwrap();
    copy.origin = backup::Origin::Factory;
    let path = f
        .store
        .settings()
        .unwrap()
        .backup_dir
        .join(format!("{}.json", copy.id));
    storage::atomic_json(&path, &copy).unwrap();
    assert_eq!(
        backup::get(&f.store, &copy.id).unwrap().origin,
        backup::Origin::Unknown
    );
}
#[test]
fn recovery_rejects_corrupted_backup_and_keeps_journal() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    let copy = backup::list(&f.store).unwrap().remove(0);
    fs::write(backup::file(&f.store, &copy.id).unwrap(), bink_bytes(3)).unwrap();
    assert!(recovery::recover(&f.store, &normal()).is_err());
    assert!(f.store.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
}
#[cfg(windows)]
#[test]
fn junction_escape_is_rejected() {
    let f = Fixture::new();
    let outside = f.root.join("other");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("respawn.bik"), bink_bytes(2)).unwrap();
    let link = f.root.join("junction");
    let script = format!(
        "New-Item -ItemType Junction -Path '{}' -Target '{}' | Out-Null",
        link.display().to_string().replace('\'', "''"),
        outside.display().to_string().replace('\'', "''")
    );
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(matches!(
        paths::clean(&link.join("respawn.bik")),
        Err(Error::Unsafe("symlink"))
    ));
    // Remove only the junction itself; the target remains in the same fixture.
    fs::remove_dir(&link).unwrap();
    assert!(outside.join("respawn.bik").exists());
}

fn bink_bytes(value: u8) -> Vec<u8> {
    let mut bytes = vec![0; 128];
    bytes[..4].copy_from_slice(b"BIKi");
    for (offset, number) in [
        (4, 120u32),
        (8, 1),
        (12, 76),
        (16, 1),
        (20, 1920),
        (24, 1080),
        (28, 30),
        (32, 1),
        (44, 53),
        (48, 128),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&number.to_le_bytes());
    }
    bytes[52..].fill(value);
    bytes
}
struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    game: PathBuf,
    store: Store,
    source: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let game = root.join("game");
        fs::create_dir_all(game.join("media")).unwrap();
        fs::write(game.join("media/respawn.bik"), bink_bytes(1)).unwrap();
        let store = Store::open(&root.join("data")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.game =
            Some(discovery::select_media(&game.join("media"), Platform::Manual).unwrap());
        store.save_settings(&settings).unwrap();
        let source = root.join("new.bik");
        fs::write(&source, bink_bytes(2)).unwrap();
        Self {
            _temp: temp,
            root,
            game,
            store,
            source,
        }
    }
    fn target(&self) -> PathBuf {
        self.game.join("media/respawn.bik")
    }
    fn import(&self) -> library::Intro {
        library::import(&self.store, &self.source, "Shockwave", Some(22)).unwrap()
    }
}
struct Fake {
    running: bool,
    no_space: bool,
    replace_error: Option<i32>,
}
impl Environment for Fake {
    fn game_running(&self) -> Result<bool> {
        Ok(self.running)
    }
    fn space(&self, _: &Path, _: u64) -> Result<()> {
        if self.no_space {
            Err(Error::Unsafe("space"))
        } else {
            Ok(())
        }
    }
    fn replace(&self, target: &Path, stage: &Path) -> Result<()> {
        if let Some(code) = self.replace_error {
            return Err(std::io::Error::from_raw_os_error(code).into());
        }
        storage::replace(target, stage)
    }
}
fn normal() -> Fake {
    Fake {
        running: false,
        no_space: false,
        replace_error: None,
    }
}

#[test]
fn season_selection_only_imports_and_never_changes_the_game() {
    let f = Fixture::new();
    let local = f.root.join("personal.bik");
    fs::write(&local, bink_bytes(2)).unwrap();
    assert!(matches!(
        library::import_selection(&f.store, &local, 22, None),
        Err(Error::Invalid("wrong_season"))
    ));
    assert!(library::list(&f.store).unwrap().is_empty());
    let item = library::import_selection(&f.store, &local, 4, None).unwrap();
    assert_eq!(item.season, Some(4));
    assert_eq!(item.title, "Assimilation");
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(backup::list(&f.store).unwrap().is_empty());
    transaction::install(&f.store, &item.id, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
    assert_eq!(backup::list(&f.store).unwrap().len(), 1);
}
#[test]
fn valid_game_directory() {
    let f = Fixture::new();
    assert!(discovery::select_media(&f.game.join("media"), Platform::Steam).is_ok());
}
#[test]
fn media_selection_keeps_backup_identity_and_changes_only_the_intro() {
    let f = Fixture::new();
    let other = f.game.join("media/other.bik");
    fs::write(&other, b"unchanged").unwrap();
    let mut settings = f.store.settings().unwrap();
    let selected = discovery::select_media(&f.game.join("media"), Platform::Ea).unwrap();
    assert_eq!(selected.media_dir, settings.game.unwrap().media_dir);
    assert_eq!(selected.platform, Platform::Ea);
    settings.game = Some(selected);
    f.store.save_settings(&settings).unwrap();
    assert_eq!(
        f.store.settings().unwrap().game.unwrap().media_dir,
        f.game.join("media")
    );
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    transaction::install(&f.store, &f.import().id, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
    assert_eq!(fs::read(other).unwrap(), b"unchanged");
    assert_eq!(
        backup::list(&f.store).unwrap()[0].media_dir,
        f.game.join("media")
    );
}
#[test]
fn selection_requires_a_direct_child_file_and_checks_content_before_writing() {
    let f = Fixture::new();
    let select = |path: &Path| discovery::select_media(path, Platform::Manual);
    let media = f.game.join("media");
    assert!(matches!(
        select(&f.game),
        Err(Error::Invalid("missing_intro"))
    ));
    assert!(select(&f.target()).is_err());
    assert!(select(&media.join("absent")).is_err());
    fs::remove_file(f.target()).unwrap();
    assert!(matches!(
        select(&media),
        Err(Error::Invalid("missing_intro"))
    ));
    fs::create_dir(f.target()).unwrap();
    assert!(select(&media).is_err());
    fs::remove_dir(f.target()).unwrap();
    fs::write(f.target(), b"broken").unwrap();
    let selected = select(&media).unwrap();
    assert!(matches!(
        discovery::current_intro(&selected),
        Err(Error::Invalid("size"))
    ));
    assert!(transaction::install(&f.store, &f.import().id, &normal()).is_err());
    assert_eq!(fs::read(f.target()).unwrap(), b"broken");
}
#[test]
fn arbitrary_folder_persists_and_restores_first_copy_after_two_changes() {
    let f = Fixture::new();
    let dir = f.root.join("Мои заставки 22");
    fs::create_dir(&dir).unwrap();
    let target = dir.join("respawn.bik");
    fs::write(&target, bink_bytes(4)).unwrap();
    let sibling = dir.join("other.bik");
    fs::write(&sibling, b"keep").unwrap();
    let mut settings = f.store.settings().unwrap();
    settings.game = Some(discovery::select_media(&dir, Platform::Manual).unwrap());
    f.store.save_settings(&settings).unwrap();
    let reopened = Store::open(&f.store.root).unwrap();
    let selected = reopened.settings().unwrap().game.unwrap();
    assert_eq!(selected.media_dir, dir);
    assert_eq!(discovery::target(&selected.media_dir).unwrap(), target);
    let first = transaction::install(&reopened, &f.import().id, &normal()).unwrap();
    assert_eq!(fs::read(&target).unwrap(), bink_bytes(2));
    fs::write(&f.source, bink_bytes(3)).unwrap();
    let next = library::import(&reopened, &f.source, "Another", Some(15)).unwrap();
    transaction::install(&reopened, &next.id, &normal()).unwrap();
    assert_eq!(fs::read(&target).unwrap(), bink_bytes(3));
    let restarted = Store::open(&f.store.root).unwrap();
    transaction::restore(&restarted, &first.id, &normal()).unwrap();
    assert_eq!(fs::read(&target).unwrap(), bink_bytes(4));
    assert_eq!(fs::read(sibling).unwrap(), b"keep");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert_eq!(backup::list(&restarted).unwrap().len(), 3);
}
#[test]
fn gui_fixture_does_not_leak_into_normal_profile_or_break_recovery() {
    let f = Fixture::new();
    let qa = f.root.join(".test-data/gui-smoke");
    let game = qa.join("game");
    fs::create_dir_all(game.join("media")).unwrap();
    fs::write(game.join("media/respawn.bik"), bink_bytes(2)).unwrap();
    let profile = Store::open(&qa.join("data")).unwrap();
    let mut settings = profile.settings().unwrap();
    settings.game = Some(discovery::select_media(&game.join("media"), Platform::Manual).unwrap());
    profile.save_settings(&settings).unwrap();
    assert_eq!(
        profile.settings().unwrap().game.unwrap().media_dir,
        game.join("media")
    );
    let mut old = f.store.settings().unwrap();
    old.game = settings.game;
    assert!(f.store.save_settings(&old).is_err());
    storage::atomic_json(&f.store.root.join("settings.json"), &old).unwrap();
    assert!(f.store.settings().unwrap().game.is_none());
    fs::write(f.store.root.join("transaction.json"), b"{}").unwrap();
    assert_eq!(
        f.store.settings().unwrap().game.unwrap().media_dir,
        game.join("media")
    );
}
#[test]
fn saved_path_is_rechecked_after_movie_breaks_or_disappears() {
    let f = Fixture::new();
    let game = f.store.settings().unwrap().game.unwrap();
    let original = discovery::current_intro(&game).unwrap();
    assert_eq!(
        original.sha256,
        integrity::fingerprint(&f.target()).unwrap().sha256
    );
    fs::write(f.target(), b"broken").unwrap();
    assert!(matches!(
        discovery::current_intro(&game),
        Err(Error::Invalid("size"))
    ));
    fs::remove_file(f.target()).unwrap();
    assert!(matches!(
        discovery::current_intro(&game),
        Err(Error::Invalid("missing_intro"))
    ));
    assert_eq!(
        f.store.settings().unwrap().game.unwrap().media_dir,
        game.media_dir
    );
}
#[test]
fn publishing_missing_target_cannot_overwrite_a_concurrent_creation() {
    let f = Fixture::new();
    let stage = f.game.join("media/recovery.tmp");
    fs::write(&stage, bink_bytes(2)).unwrap();
    assert!(storage::publish_new(&stage, &f.target()).is_err());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert_eq!(fs::read(stage).unwrap(), bink_bytes(2));
}
struct UpdatedBeforeBackup(PathBuf);
impl Environment for UpdatedBeforeBackup {
    fn game_running(&self) -> Result<bool> {
        Ok(false)
    }
    fn space(&self, _: &Path, _: u64) -> Result<()> {
        fs::write(&self.0, bink_bytes(3))?;
        Ok(())
    }
    fn replace(&self, _: &Path, _: &Path) -> Result<()> {
        panic!("unexpected replacement")
    }
}
#[test]
fn external_update_before_backup_does_not_leave_unrecoverable_journal() {
    let f = Fixture::new();
    let intro = f.import();
    let result = transaction::install(&f.store, &intro.id, &UpdatedBeforeBackup(f.target()));
    assert!(matches!(result, Err(Error::Conflict("changed"))));
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(3));
    assert!(!f.store.pending());
    let copies = backup::list(&f.store).unwrap();
    assert_eq!(copies.len(), 1);
    backup::verify(&f.store, &copies[0].id).unwrap();
}
#[test]
fn invalid_game_directory() {
    let f = Fixture::new();
    assert!(discovery::select_media(&f.root, Platform::Steam).is_err());
}
#[test]
fn missing_intro() {
    let f = Fixture::new();
    fs::remove_file(f.target()).unwrap();
    assert!(discovery::select_media(&f.game.join("media"), Platform::Steam).is_err());
}
#[test]
fn import_valid_and_metadata_persist() {
    let f = Fixture::new();
    let intro = f.import();
    assert_eq!(library::list(&f.store).unwrap()[0].id, intro.id);
    assert_eq!(intro.season, Some(22));
}
#[test]
fn import_rejects_bad_magic() {
    let f = Fixture::new();
    fs::write(&f.source, b"not bink").unwrap();
    assert!(library::import(&f.store, &f.source, "bad", None).is_err());
}
#[test]
fn import_rejects_truncated_file() {
    let f = Fixture::new();
    fs::write(&f.source, &bink_bytes(2)[..60]).unwrap();
    assert!(integrity::bink(&f.source).is_err());
}
#[test]
fn import_rejects_invalid_frame_offsets() {
    let f = Fixture::new();
    let mut b = bink_bytes(2);
    b[44..48].copy_from_slice(&12u32.to_le_bytes());
    fs::write(&f.source, b).unwrap();
    assert!(integrity::bink(&f.source).is_err());
}
#[test]
fn bink2_rejects_a_relabelled_bink1_header() {
    let f = Fixture::new();
    let mut b = bink_bytes(2);
    b[..4].copy_from_slice(b"KB2i");
    fs::write(&f.source, b).unwrap();
    assert!(integrity::bink(&f.source).is_err());
}
fn kb2(value: u8) -> Vec<u8> {
    let mut b = bink_bytes(value);
    b[..4].copy_from_slice(b"KB2i");
    b[12..16].copy_from_slice(&60u32.to_le_bytes());
    b[40..44].copy_from_slice(&1u32.to_le_bytes());
    b[44..60].fill(0);
    b[60..64].copy_from_slice(&69u32.to_le_bytes());
    b[64..68].copy_from_slice(&128u32.to_le_bytes());
    b
}
#[test]
fn extended_bink2_can_be_installed_and_restored() {
    let f = Fixture::new();
    fs::write(f.target(), kb2(1)).unwrap();
    fs::write(&f.source, kb2(2)).unwrap();
    let intro = f.import();
    let backup = transaction::install(&f.store, &intro.id, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), kb2(2));
    transaction::restore(&f.store, &backup.id, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), kb2(1));
    assert_eq!(backup::list(&f.store).unwrap().len(), 2);
}
#[test]
fn extended_bink2_rejects_bad_offsets_and_unsupported_revisions() {
    let f = Fixture::new();
    for rev in b"ijk" {
        let mut bytes = kb2(2);
        bytes[3] = *rev;
        fs::write(&f.source, bytes).unwrap();
        integrity::bink(&f.source).unwrap();
    }
    for (offset, value) in [(3, b'z'), (60, 64), (64, 127), (40, 2)] {
        let mut bytes = kb2(2);
        bytes[offset] = value;
        fs::write(&f.source, bytes).unwrap();
        assert!(integrity::bink(&f.source).is_err());
    }
}
#[test]
fn bundled_install_refuses_substitution_and_never_uses_an_arbitrary_path() {
    let f = Fixture::new();
    let catalog: serde_json::Value =
        serde_json::from_str(include_str!("../src/seasons.json")).unwrap();
    let item = &catalog[22]["variants"][0];
    let id = item["sha256"].as_str().unwrap();
    let pack = f.root.join("intros");
    fs::create_dir(&pack).unwrap();
    let source = pack.join("respawn_22.bik");
    fs::write(&source, kb2(2)).unwrap();
    assert!(apex_legacy_core::catalog::bundled_ids(&pack).is_empty());
    for input in [id, "../new.bik", &"1".repeat(64)] {
        assert!(transaction::install_bundled(&f.store, input, &pack, &normal()).is_err());
    }
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(backup::list(&f.store).unwrap().is_empty());
    assert!(!f.store.pending());
}
#[test]
#[ignore = "requires a locally prepared offline-intros pack"]
fn supplied_collection_import_round_trip() {
    let f = Fixture::new();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../offline-intros")
        .canonicalize()
        .unwrap();
    let collection = f.root.join("Коллекция");
    let catalog: serde_json::Value =
        serde_json::from_str(include_str!("../src/seasons.json")).unwrap();
    let mut ids = Vec::new();
    for row in catalog.as_array().unwrap() {
        for variant in row["variants"].as_array().unwrap() {
            let name = variant["file"].as_str().unwrap();
            if source.join(name).is_file() {
                let media = collection.join(name.trim_end_matches(".bik")).join("media");
                fs::create_dir_all(&media).unwrap();
                storage::copy_new(&source.join(name), &media.join("respawn.bik")).unwrap();
                ids.push(variant["sha256"].as_str().unwrap());
            }
        }
    }
    assert!(!ids.is_empty());
    for pass in 0..2 {
        let report = apex_legacy_core::catalog::import_folder(&f.store, &collection).unwrap();
        assert_eq!(report.len(), ids.len());
        for item in serde_json::to_value(report).unwrap().as_array().unwrap() {
            if pass == 0 {
                assert!(item["error"].is_null());
                assert!(item["title"].is_string());
            } else {
                assert_eq!(item["error"]["code"], "duplicate");
            }
        }
    }
    let reopened = Store::open(&f.store.root).unwrap();
    assert_eq!(library::list(&reopened).unwrap().len(), ids.len());
    for id in &ids {
        integrity::verify(&library::file(&reopened, id).unwrap(), id).unwrap();
    }
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(backup::list(&reopened).unwrap().is_empty());
    println!("Verified {} nested imports and repeat imports", ids.len());
}

#[test]
#[ignore = "requires a locally prepared offline-intros pack"]
fn supplied_pack_round_trip() {
    let f = Fixture::new();
    let mut settings = f.store.settings().unwrap();
    settings.game = Some(discovery::select_media(&f.game.join("media"), Platform::Manual).unwrap());
    f.store.save_settings(&settings).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../offline-intros")
        .canonicalize()
        .unwrap();
    let pack = f.root.join("intros");
    fs::create_dir(&pack).unwrap();
    let catalog: serde_json::Value =
        serde_json::from_str(include_str!("../src/seasons.json")).unwrap();
    for row in catalog.as_array().unwrap() {
        for variant in row["variants"].as_array().unwrap() {
            let name = variant["file"].as_str().unwrap();
            if source.join(name).is_file() {
                storage::copy_new(&source.join(name), &pack.join(name)).unwrap();
            }
        }
    }
    let ids = apex_legacy_core::catalog::bundled_ids(&pack);
    assert!(!ids.is_empty());
    assert_eq!(ids.len(), fs::read_dir(&pack).unwrap().count());
    let mut first = None;
    for (index, id) in ids.iter().enumerate() {
        let before = integrity::bink(&f.target()).unwrap().sha256;
        let copy =
            transaction::install_bundled(&f.store, id, &pack, &normal()).unwrap_or_else(|error| {
                assert_eq!(integrity::bink(&f.target()).unwrap().sha256, before);
                assert!(!f.store.pending());
                panic!(
                    "Install {} failed, previous intro intact: {error:?}",
                    index + 1
                );
            });
        assert_eq!(copy.sha256, before);
        backup::verify(&f.store, &copy.id).unwrap();
        first.get_or_insert(copy.id);
        integrity::verify(&f.target(), id).unwrap();
        assert!(!f.store.pending());
    }
    transaction::restore(&f.store, &first.unwrap(), &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert_eq!(backup::list(&f.store).unwrap().len(), ids.len() + 1);
    assert!(library::list(&f.store).unwrap().is_empty());
    println!(
        "Verified {} bundled replacements and restored fixture",
        ids.len()
    );
}

#[test]
fn import_rejects_duplicate() {
    let f = Fixture::new();
    f.import();
    assert!(matches!(
        library::import(&f.store, &f.source, "again", None),
        Err(Error::Conflict("duplicate"))
    ));
}
#[test]
fn sha256_known_vector() {
    let f = Fixture::new();
    fs::write(&f.source, b"abc").unwrap();
    assert_eq!(
        integrity::fingerprint(&f.source).unwrap().sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
#[test]
fn install_backups_and_restore() {
    let f = Fixture::new();
    let intro = f.import();
    let original = fs::read(f.target()).unwrap();
    let copy = transaction::install(&f.store, &intro.id, &normal()).unwrap();
    assert_eq!(copy.origin, backup::Origin::Unknown);
    backup::verify(&f.store, &copy.id).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
    assert!(!f.store.pending());
    let newer = transaction::restore(&f.store, &copy.id, &normal()).unwrap();
    assert_eq!(newer.origin, backup::Origin::User);
    assert_eq!(fs::read(f.target()).unwrap(), original);
    assert_eq!(backup::list(&f.store).unwrap().len(), 2);
}
#[test]
fn running_game_blocks_before_backup() {
    let f = Fixture::new();
    let intro = f.import();
    let mut env = normal();
    env.running = true;
    assert!(matches!(
        transaction::install(&f.store, &intro.id, &env),
        Err(Error::Unsafe("running"))
    ));
    assert!(backup::list(&f.store).unwrap().is_empty());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
}
#[test]
fn low_space_blocks_before_backup() {
    let f = Fixture::new();
    let intro = f.import();
    let mut env = normal();
    env.no_space = true;
    assert!(matches!(
        transaction::install(&f.store, &intro.id, &env),
        Err(Error::Unsafe("space"))
    ));
    assert!(backup::list(&f.store).unwrap().is_empty());
    assert!(storage::check_space(100, 101).is_err());
}
#[test]
fn permission_failure_keeps_original_and_backup() {
    replacement_failure(5);
}
#[test]
fn sharing_violation_keeps_original_and_backup() {
    replacement_failure(32);
}
struct DelayedReplace {
    calls: Cell<usize>,
    corrupt_stage: bool,
}
impl Environment for DelayedReplace {
    fn game_running(&self) -> Result<bool> {
        Ok(false)
    }
    fn space(&self, _: &Path, _: u64) -> Result<()> {
        Ok(())
    }
    fn replace(&self, target: &Path, stage: &Path) -> Result<()> {
        self.calls.set(self.calls.get() + 1);
        if self.calls.get() == 1 {
            if self.corrupt_stage {
                fs::write(stage, bink_bytes(3))?;
            }
            return Err(std::io::Error::from_raw_os_error(1175).into());
        }
        storage::replace(target, stage)
    }
}
#[test]
fn temporary_windows_replace_failure_rechecks_stage_and_keeps_one_backup() {
    for corrupt_stage in [false, true] {
        let f = Fixture::new();
        let env = DelayedReplace {
            calls: Cell::new(0),
            corrupt_stage,
        };
        let result = transaction::install(&f.store, &f.import().id, &env);
        assert_eq!(result.is_err(), corrupt_stage);
        assert_eq!(env.calls.get(), if corrupt_stage { 1 } else { 2 });
        assert_eq!(
            fs::read(f.target()).unwrap(),
            bink_bytes(if corrupt_stage { 1 } else { 2 })
        );
        assert_eq!(backup::list(&f.store).unwrap().len(), 1);
        assert!(!f.store.pending());
    }
}
#[test]
fn persistent_windows_replace_failure_stops_and_rolls_back() {
    replacement_failure(1175);
}
fn replacement_failure(code: i32) {
    let f = Fixture::new();
    let intro = f.import();
    let mut env = normal();
    env.replace_error = Some(code);
    assert!(transaction::install(&f.store, &intro.id, &env).is_err());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(!f.store.pending());
    let copies = backup::list(&f.store).unwrap();
    assert_eq!(copies.len(), 1);
    backup::verify(&f.store, &copies[0].id).unwrap();
}
#[test]
fn damaged_backup_cannot_restore() {
    let f = Fixture::new();
    let intro = f.import();
    let copy = transaction::install(&f.store, &intro.id, &normal()).unwrap();
    fs::write(backup::file(&f.store, &copy.id).unwrap(), b"corrupted").unwrap();
    assert!(backup::verify(&f.store, &copy.id).is_err());
    assert!(transaction::restore(&f.store, &copy.id, &normal()).is_err());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
}
struct Interrupted;
impl Environment for Interrupted {
    fn game_running(&self) -> Result<bool> {
        Ok(false)
    }
    fn space(&self, _: &Path, _: u64) -> Result<()> {
        Ok(())
    }
    fn replace(&self, target: &Path, stage: &Path) -> Result<()> {
        storage::replace(target, stage)?;
        panic!("simulated process termination after replace");
    }
}
#[test]
fn interrupted_transaction_recovers_after_reopen() {
    let f = Fixture::new();
    let intro = f.import();
    assert!(
        std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted))
            .is_err()
    );
    assert!(f.store.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
    let reopened = Store::open(&f.store.root).unwrap();
    recovery::recover(&reopened, &normal()).unwrap();
    assert!(!reopened.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
}
#[test]
fn recovery_does_not_overwrite_external_update() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    fs::write(f.target(), bink_bytes(3)).unwrap();
    assert!(matches!(
        recovery::recover(&f.store, &normal()),
        Err(Error::Unsafe("recovery_conflict"))
    ));
    assert!(f.store.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(3));
}
#[test]
fn interrupted_recovery_removes_only_its_temporary_copy() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    let media = f.game.join("media");
    fs::write(media.join("unrelated.tmp"), b"keep").unwrap();
    let env = StartsDuringCopy {
        calls: Cell::new(0),
        start_after: 2,
    };
    assert!(matches!(
        recovery::recover(&f.store, &env),
        Err(Error::Unsafe("running"))
    ));
    assert!(f.store.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
    let temps: Vec<_> = fs::read_dir(&media)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "tmp"))
        .collect();
    assert_eq!(temps, vec![media.join("unrelated.tmp")]);
    recovery::recover(&f.store, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert_eq!(fs::read(media.join("unrelated.tmp")).unwrap(), b"keep");
}
#[test]
fn recovery_rejects_missing_folder_and_retains_backup() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    fs::remove_file(f.target()).unwrap();
    fs::rename(f.game.join("media"), f.game.join("moved")).unwrap();
    assert!(recovery::recover(&f.store, &normal()).is_err());
    assert!(!f.target().exists());
    assert!(f.store.pending());
    assert_eq!(backup::list(&f.store).unwrap().len(), 1);
}
#[test]
fn legacy_settings_backups_and_journals_resolve_to_the_same_media_folder() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    let settings = f.store.settings().unwrap();
    let copy = backup::list(&f.store).unwrap().pop().unwrap();
    let settings_path = f.store.root.join("settings.json");
    let journal_path = f.store.root.join("transaction.json");
    let backup_path = settings.backup_dir.join(format!("{}.json", copy.id));
    for path in [&settings_path, &journal_path, &backup_path] {
        let mut json: serde_json::Value = storage::read_json(path).unwrap();
        let (record, key) = if path == &settings_path {
            (&mut json["game"], "root")
        } else {
            (&mut json, "game_root")
        };
        assert_eq!(record["media_dir"], serde_json::json!(f.game.join("media")));
        record.as_object_mut().unwrap().remove("media_dir");
        record[key] = serde_json::json!(f.game);
        storage::atomic_json(path, &json).unwrap();
    }
    let reopened = Store::open(&f.store.root).unwrap();
    recovery::recover(&reopened, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(!reopened.pending());
    transaction::install(&reopened, &intro.id, &normal()).unwrap();
    transaction::restore(&reopened, &copy.id, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
}
#[test]
fn recovery_restores_missing_target() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    fs::remove_file(f.target()).unwrap();
    recovery::recover(&f.store, &normal()).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
}
#[test]
fn pending_operation_blocks_new_import_and_replace() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    assert!(matches!(
        transaction::install(&f.store, &intro.id, &normal()),
        Err(Error::Conflict("pending"))
    ));
    assert!(matches!(
        library::import(&f.store, &f.source, "new", None),
        Err(Error::Conflict("pending"))
    ));
}
#[test]
fn traversal_and_invalid_ids_rejected() {
    let f = Fixture::new();
    assert!(paths::child(&f.root, "../outside").is_err());
    assert!(library::file(&f.store, "../../bad").is_err());
    assert!(backup::file(&f.store, "bad").is_err());
    // PathBuf::join normalizes parent segments for verbatim Windows paths;
    // construct the raw user input to exercise the rejection itself.
    let raw = PathBuf::from(format!("{}\\..\\new.bik", f.game.display()));
    assert!(paths::clean(&raw).is_err());
}
#[test]
fn concurrent_operations_blocked() {
    let f = Fixture::new();
    let intro = f.import();
    let _lock = storage::Lock::acquire(&f.store.root).unwrap();
    assert!(matches!(
        transaction::install(&f.store, &intro.id, &normal()),
        Err(Error::Conflict("busy"))
    ));
}
#[test]
fn concurrent_game_operation_blocked_across_stores() {
    let f = Fixture::new();
    let intro = f.import();
    let _lock = storage::Lock::acquire_media(&f.game.join("media")).unwrap();
    assert!(matches!(
        transaction::install(&f.store, &intro.id, &normal()),
        Err(Error::Conflict("busy"))
    ));
}
#[test]
fn corrupt_library_file_cannot_install() {
    let f = Fixture::new();
    let intro = f.import();
    fs::write(library::file(&f.store, &intro.id).unwrap(), bink_bytes(3)).unwrap();
    assert!(matches!(
        transaction::install(&f.store, &intro.id, &normal()),
        Err(Error::Invalid("integrity"))
    ));
}
#[test]
fn settings_round_trip_and_validation() {
    let f = Fixture::new();
    let mut s = f.store.settings().unwrap();
    s.language = "en".into();
    s.notifications = false;
    f.store.save_settings(&s).unwrap();
    assert_eq!(
        Store::open(&f.store.root)
            .unwrap()
            .settings()
            .unwrap()
            .language,
        "en"
    );
    s.language = "x".into();
    assert!(f.store.save_settings(&s).is_err());
}
#[test]
fn nonstandard_steam_library_vdf() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("steamapps")).unwrap();
    fs::write(
        f.root.join("steamapps/libraryfolders.vdf"),
        "\"libraryfolders\" { \"1\" { \"path\" \"D:\\\\Games\\\\Steam\" } }",
    )
    .unwrap();
    assert!(discovery::steam_libraries(&f.root).contains(&PathBuf::from("D:\\Games\\Steam")));
}
#[test]
fn discovery_finds_manifest_in_nonstandard_steam_library() {
    let f = Fixture::new();
    let steam = f.root.join("steam-client");
    let extra = f.root.join("extra-library");
    let game = extra.join("steamapps/common/Custom Apex");
    fs::create_dir_all(steam.join("steamapps")).unwrap();
    fs::create_dir_all(game.join("media")).unwrap();
    fs::write(game.join("media/respawn.bik"), bink_bytes(1)).unwrap();
    let escaped = extra.to_string_lossy().replace('\\', "\\\\");
    fs::write(
        steam.join("steamapps/libraryfolders.vdf"),
        format!("\"1\" {{ \"path\" \"{escaped}\" }}"),
    )
    .unwrap();
    fs::write(
        extra.join("steamapps/appmanifest_1172470.acf"),
        "\"AppState\" { \"installdir\" \"Custom Apex\" }",
    )
    .unwrap();
    let games = discovery::discover_from(vec![steam], vec![]);
    assert_eq!(games.len(), 1);
    assert_eq!(
        games[0].media_dir,
        paths::clean(&game.join("media")).unwrap()
    );
    assert_eq!(games[0].platform, Platform::Steam);
}
#[test]
fn discovery_validates_ea_candidates_and_deduplicates_roots() {
    let f = Fixture::new();
    let games = discovery::discover_from(
        vec![],
        vec![
            (f.game.clone(), Platform::Ea),
            (f.game.clone(), Platform::Ea),
            (f.root.join("absent-game"), Platform::Ea),
        ],
    );
    assert_eq!(games.len(), 1);
    assert_eq!(
        games[0].media_dir,
        paths::clean(&f.game.join("media")).unwrap()
    );
    assert_eq!(games[0].platform, Platform::Ea);
}
#[test]
fn process_names_cover_dx12_and_case() {
    assert!(apex_legacy_core::process::is_game_name("R5APEX_DX12.EXE"));
    assert!(!apex_legacy_core::process::is_game_name("notepad.exe"));
}
#[test]
fn startup_does_not_write_game_or_recover_automatically() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    Store::open(&f.store.root).unwrap();
    assert!(f.store.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
}
#[test]
fn forged_recovery_journal_rejected() {
    let f = Fixture::new();
    let intro = f.import();
    let _ = std::panic::catch_unwind(|| transaction::install(&f.store, &intro.id, &Interrupted));
    let path = f.store.root.join("transaction.json");
    let mut j: Journal = storage::read_json(&path).unwrap();
    j.stage_id = "../../other".into();
    storage::atomic_json(&path, &j).unwrap();
    assert!(recovery::recover(&f.store, &normal()).is_err());
}
struct StartsDuringCopy {
    calls: Cell<u8>,
    start_after: u8,
}
impl Environment for StartsDuringCopy {
    fn game_running(&self) -> Result<bool> {
        let calls = self.calls.get();
        self.calls.set(calls + 1);
        Ok(calls >= self.start_after)
    }
    fn space(&self, _: &Path, _: u64) -> Result<()> {
        Ok(())
    }
    fn replace(&self, _: &Path, _: &Path) -> Result<()> {
        panic!("must never replace")
    }
}
#[test]
fn game_starting_during_operation_retains_recovery_journal() {
    let f = Fixture::new();
    let intro = f.import();
    assert!(transaction::install(
        &f.store,
        &intro.id,
        &StartsDuringCopy {
            calls: Cell::new(0),
            start_after: 1,
        }
    )
    .is_err());
    assert!(f.store.pending());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    recovery::recover(&f.store, &normal()).unwrap();
}
#[test]
fn game_starting_during_final_hash_blocks_commit() {
    let f = Fixture::new();
    let intro = f.import();
    let env = StartsDuringCopy {
        calls: Cell::new(0),
        start_after: 2,
    };
    assert!(transaction::install(&f.store, &intro.id, &env).is_err());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    assert!(f.store.pending());
    recovery::recover(&f.store, &normal()).unwrap();
    assert!(!f.store.pending());
}
#[cfg(windows)]
#[test]
fn real_windows_file_lock_blocks_replacement() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new();
    let intro = f.import();
    let handle = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(f.target())
        .unwrap();
    assert!(transaction::install(&f.store, &intro.id, &normal()).is_err());
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(1));
    drop(handle);
}
#[cfg(windows)]
#[test]
fn read_only_target_is_rejected() {
    let f = Fixture::new();
    let intro = f.import();
    let original = fs::metadata(f.target()).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(f.target(), readonly).unwrap();
    let result = transaction::install(&f.store, &intro.id, &normal());
    fs::set_permissions(f.target(), original).unwrap();
    assert!(matches!(result, Err(Error::Unsafe("permission"))));
}
#[test]
fn deletion_only_removes_library_not_backups_or_game() {
    let f = Fixture::new();
    let intro = f.import();
    let copy = transaction::install(&f.store, &intro.id, &normal()).unwrap();
    library::remove(&f.store, &intro.id).unwrap();
    assert!(library::list(&f.store).unwrap().is_empty());
    backup::verify(&f.store, &copy.id).unwrap();
    assert_eq!(fs::read(f.target()).unwrap(), bink_bytes(2));
}
