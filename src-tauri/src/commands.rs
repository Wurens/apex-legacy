use apex_legacy_core::{
    self as core, backup,
    config::{Settings, Store},
    discovery::{Game, Platform},
    error::UserError,
    library, paths, storage, transaction, Error,
};
use serde::Serialize;
use std::{fs, path::PathBuf};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

type Reply<T> = std::result::Result<T, UserError>;
async fn work<T: Send + 'static>(
    task: impl FnOnce() -> core::Result<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|_| UserError {
            code: "internal".into(),
        })?
        .map_err(Into::into)
}
fn picked(path: tauri_plugin_dialog::FilePath) -> core::Result<PathBuf> {
    path.into_path().map_err(|_| Error::Invalid("path"))
}
#[derive(Serialize)]
pub struct IntroView {
    #[serde(flatten)]
    intro: library::Intro,
    available: bool,
}
#[derive(Serialize)]
pub struct Snapshot {
    settings: Settings,
    bundled: Vec<String>,
    intros: Vec<IntroView>,
    backups: Vec<backup::Backup>,
    current_hash: Option<String>,
    current_error: Option<String>,
    running: Option<bool>,
    pending: bool,
    activities: Vec<core::activity::Activity>,
}
fn pack_dir(app: &AppHandle) -> core::Result<PathBuf> {
    Ok(app
        .path()
        .resource_dir()
        .map_err(|_| Error::Invalid("path"))?
        .join("intros"))
}
#[tauri::command]
pub async fn snapshot(app: AppHandle, store: State<'_, Store>) -> Reply<Snapshot> {
    let store = store.inner().clone();
    work(move || {
        if store.settings()?.game.is_none() && !store.pending() {
            let games = core::discovery::discover();
            if games.len() == 1 {
                set_game(&store, games[0].clone())?;
            }
        }
        let _lock = storage::Lock::acquire(&store.root)?;
        let settings = store.settings()?;
        let current = settings.game.as_ref().map(core::discovery::current_intro);
        let (current_hash, current_error) = match current {
            Some(Ok(info)) => (Some(info.sha256), None),
            Some(Err(e)) => (None, Some(UserError::from(e).code)),
            None => (None, None),
        };
        let intros = library::list(&store)?
            .into_iter()
            .map(|intro| {
                let available = library::file(&store, &intro.id).is_ok_and(|path| path.is_file());
                IntroView { intro, available }
            })
            .collect();
        Ok(Snapshot {
            settings,
            bundled: core::catalog::bundled_ids(&pack_dir(&app)?),
            intros,
            backups: backup::list(&store)?,
            current_hash,
            current_error,
            running: core::process::game_running().ok(),
            pending: store.pending(),
            activities: core::activity::list(&store),
        })
    })
    .await
}
#[tauri::command]
pub async fn pack_tracker(
    store: State<'_, Store>,
    revision: Option<u32>,
    action: Option<core::packs::Action>,
) -> Reply<core::packs::Tracker> {
    let store = store.inner().clone();
    work(move || core::packs::tracker(&store, revision, action)).await
}
#[tauri::command]
pub async fn detect_games() -> Reply<Vec<Game>> {
    work(|| Ok(core::discovery::discover())).await
}
fn set_game(store: &Store, game: Game) -> core::Result<()> {
    let _lock = storage::Lock::acquire(&store.root)?;
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    let mut settings = store.settings()?;
    settings.game = Some(game);
    store.save_settings(&settings)
}
#[tauri::command]
pub async fn select_detected(store: State<'_, Store>, index: usize) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        let game = core::discovery::discover()
            .get(index)
            .cloned()
            .ok_or(Error::Invalid("game"))?;
        set_game(&store, game)
    })
    .await
}
#[tauri::command]
pub async fn choose_game(
    app: AppHandle,
    store: State<'_, Store>,
    platform: Platform,
) -> Reply<bool> {
    let store = store.inner().clone();
    work(move || {
        let Some(path) = app.dialog().file().blocking_pick_folder() else {
            return Ok(false);
        };
        set_game(
            &store,
            core::discovery::select_media(&picked(path)?, platform)?,
        )?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn check_updates() -> Reply<Option<core::updates::Release>> {
    work(core::updates::check).await
}
#[tauri::command]
pub async fn download_update(
    app: AppHandle,
    store: State<'_, Store>,
    request: core::updates::Request,
) -> Reply<bool> {
    let store = store.inner().clone();
    work(move || {
        let language = store.settings()?.language;
        let launched = core::updates::download(
            &store,
            &pack_dir(&app)?,
            request,
            |version, preview, hash, packed| {
                crate::update_dialog::confirm(&app, &language, version, preview, hash, packed)
            },
        )?;
        if launched {
            app.exit(0);
        }
        Ok(launched)
    })
    .await
}
#[tauri::command]
pub async fn open_catalog_link(key: String) -> Reply<()> {
    work(move || core::launcher::open_catalog_link(&key)).await
}
#[tauri::command]
pub async fn import_catalog(
    app: AppHandle,
    store: State<'_, Store>,
    folder: Option<bool>,
) -> Reply<Option<Vec<core::catalog::ImportItem>>> {
    let store = store.inner().clone();
    work(move || {
        if folder == Some(true) {
            let Some(root) = app.dialog().file().blocking_pick_folder() else {
                return Ok(None);
            };
            return core::catalog::import_folder(&store, &picked(root)?).map(Some);
        }
        let Some(files) = app
            .dialog()
            .file()
            .add_filter("Bink Video", &["bik"])
            .blocking_pick_files()
        else {
            return Ok(None);
        };
        let paths = files
            .into_iter()
            .map(picked)
            .collect::<core::Result<Vec<_>>>()?;
        core::catalog::import_selected(&store, paths).map(Some)
    })
    .await
}
#[tauri::command]
pub async fn import_intro(
    app: AppHandle,
    store: State<'_, Store>,
    title: String,
    season: Option<u16>,
) -> Reply<bool> {
    let store = store.inner().clone();
    work(move || {
        let Some(path) = app
            .dialog()
            .file()
            .add_filter("Bink Video", &["bik"])
            .blocking_pick_file()
        else {
            return Ok(false);
        };
        library::import(&store, &picked(path)?, &title, season)?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn prepare_season(
    app: AppHandle,
    store: State<'_, Store>,
    season: u16,
    expected: Option<String>,
) -> Reply<Option<library::Intro>> {
    let store = store.inner().clone();
    work(move || {
        let Some(path) = app
            .dialog()
            .file()
            .add_filter("Bink Video", &["bik"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        // This only imports a file. install_intro is a separate, acknowledged operation.
        library::import_selection(&store, &picked(path)?, season, expected.as_deref()).map(Some)
    })
    .await
}
#[tauri::command]
pub async fn download_season(
    app: AppHandle,
    store: State<'_, Store>,
    season: u16,
    expected: String,
) -> Reply<library::Intro> {
    let store = store.inner().clone();
    work(move || {
        let pack = pack_dir(&app)?;
        let downloads = app.path().download_dir().ok();
        core::catalog::acquire(&store, season, &expected, &pack, downloads.as_deref())
    })
    .await
}
#[tauri::command]
pub async fn install_intro(
    app: AppHandle,
    store: State<'_, Store>,
    id: String,
    acknowledged: bool,
    bundled: Option<bool>,
) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        if !acknowledged {
            return Err(Error::Unsafe("acknowledge"));
        }
        if bundled == Some(true) {
            transaction::install_bundled(&store, &id, &pack_dir(&app)?, &transaction::Native)?;
        } else {
            transaction::install(&store, &id, &transaction::Native)?;
        }
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn restore_backup(store: State<'_, Store>, id: String, acknowledged: bool) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        if !acknowledged {
            return Err(Error::Unsafe("acknowledge"));
        }
        transaction::restore(&store, &id, &transaction::Native)?;
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn verify_backup(store: State<'_, Store>, id: String) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        let _lock = storage::Lock::acquire(&store.root)?;
        backup::verify(&store, &id)
    })
    .await
}
#[tauri::command]
pub async fn remove_intro(store: State<'_, Store>, id: String) -> Reply<()> {
    let store = store.inner().clone();
    work(move || library::remove(&store, &id)).await
}
#[tauri::command]
pub async fn choose_cover(app: AppHandle, store: State<'_, Store>, id: String) -> Reply<bool> {
    let store = store.inner().clone();
    work(move || {
        let Some(path) = app
            .dialog()
            .file()
            .add_filter("Image", &["png", "jpg", "jpeg"])
            .blocking_pick_file()
        else {
            return Ok(false);
        };
        library::add_cover(&store, &id, &picked(path)?)?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn cover_data(store: State<'_, Store>, id: String) -> Reply<Option<String>> {
    let store = store.inner().clone();
    work(move || library::cover_data(&store, &id)).await
}
#[tauri::command]
pub async fn set_favorite(
    store: State<'_, Store>,
    key: String,
    enabled: bool,
) -> Reply<std::collections::BTreeSet<String>> {
    let store = store.inner().clone();
    work(move || store.set_favorite(key, enabled)).await
}
#[tauri::command]
pub async fn save_preferences(
    store: State<'_, Store>,
    language: String,
    notifications: bool,
    check_updates: Option<bool>,
) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        let _lock = storage::Lock::acquire(&store.root)?;
        let mut settings = store.settings()?;
        settings.language = language;
        settings.notifications = notifications;
        if let Some(enabled) = check_updates {
            settings.check_updates = enabled;
        }
        store.save_settings(&settings)
    })
    .await
}
#[tauri::command]
pub async fn choose_storage(app: AppHandle, store: State<'_, Store>, backups: bool) -> Reply<bool> {
    let store = store.inner().clone();
    work(move || {
        let Some(path) = app.dialog().file().blocking_pick_folder() else {
            return Ok(false);
        };
        store.relocate(&picked(path)?, backups)?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn recover(store: State<'_, Store>, acknowledged: bool) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        if !acknowledged {
            return Err(Error::Unsafe("acknowledge"));
        }
        core::recovery::recover(&store, &transaction::Native)
    })
    .await
}
#[tauri::command]
pub async fn launch(store: State<'_, Store>) -> Reply<()> {
    let store = store.inner().clone();
    work(move || {
        let _lock = storage::Lock::acquire(&store.root)?;
        if store.pending() {
            return Err(Error::Unsafe("pending"));
        }
        transaction::ensure_stopped(&transaction::Native)?;
        let game = store.settings()?.game.ok_or(Error::Invalid("game"))?;
        core::discovery::target(&game.media_dir)?;
        core::launcher::launch(game.platform)
    })
    .await
}
#[tauri::command]
pub async fn read_log(store: State<'_, Store>) -> Reply<String> {
    let store = store.inner().clone();
    work(move || {
        let directory = paths::clean(&store.root.join("logs"))?;
        let mut files = fs::read_dir(directory)?.collect::<std::io::Result<Vec<_>>>()?;
        files.retain(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("apex-legacy.")
        });
        files.sort_by_key(|entry| entry.file_name());
        if let Some(entry) = files.last() {
            use std::io::{Read, Seek, SeekFrom};
            let mut file = fs::File::open(paths::clean(&entry.path())?)?;
            let length = file.metadata()?.len();
            file.seek(SeekFrom::Start(length.saturating_sub(64 * 1024)))?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        } else {
            Ok(String::new())
        }
    })
    .await
}
