use crate::{discovery::Game, paths, storage, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn default_update_check() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub favorites: BTreeSet<String>,
    pub language: String,
    pub notifications: bool,
    #[serde(default = "default_update_check")]
    pub check_updates: bool,
    pub game: Option<Game>,
    pub library_dir: PathBuf,
    pub backup_dir: PathBuf,
}
#[derive(Debug, Clone)]
pub struct Store {
    pub root: PathBuf,
}
impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        let store = Self {
            root: paths::clean(root)?,
        };
        let _lock = storage::Lock::acquire(&store.root)?;
        if !store.root.join("settings.json").exists() {
            let settings = Settings {
                favorites: BTreeSet::new(),
                language: "ru".into(),
                notifications: true,
                check_updates: default_update_check(),
                game: None,
                library_dir: storage::directory(&store.root, "library")?,
                backup_dir: storage::directory(&store.root, "backups")?,
            };
            store.save_settings(&settings)?;
        }
        // Existing corrupt settings must not be overwritten. Let snapshot return
        // a localized error while the GUI and local diagnostic log remain usable.
        Ok(store)
    }
    pub fn settings(&self) -> Result<Settings> {
        let mut settings: Settings = storage::read_json(&self.root.join("settings.json"))?;
        // A GUI test installation is valid only in its paired test profile.
        // Never detach an in-progress transaction from its recovery target.
        if self.foreign_fixture(&settings) && !self.pending() {
            settings.game = None;
        }
        self.validate_settings(&settings)?;
        Ok(settings)
    }
    fn foreign_fixture(&self, settings: &Settings) -> bool {
        let Some(game) = &settings.game else {
            return false;
        };
        let Some(root) = game.media_dir.parent() else {
            return false;
        };
        let Some(fixture) = root.parent() else {
            return false;
        };
        game.media_dir.ends_with("media")
            && root
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("game"))
            && fixture
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|n| n.eq_ignore_ascii_case(".test-data"))
            && self.root != fixture.join("data")
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        if self.foreign_fixture(settings) && !self.pending() {
            return Err(Error::Invalid("media_folder"));
        }
        self.validate_settings(settings)?;
        storage::atomic_json(&self.root.join("settings.json"), settings)
    }
    fn validate_settings(&self, settings: &Settings) -> Result<()> {
        if !["ru", "en"].contains(&settings.language.as_str()) {
            return Err(Error::Invalid("language"));
        }
        let library = paths::clean(&settings.library_dir)?;
        let backup = paths::clean(&settings.backup_dir)?;
        if library.starts_with(&backup) || backup.starts_with(&library) {
            return Err(Error::Unsafe("path"));
        }
        if let Some(game) = &settings.game {
            // Do not require the game to be online just to read settings.
            if self.root.starts_with(&game.media_dir)
                || game.media_dir.starts_with(&self.root)
                || library.starts_with(&game.media_dir)
                || backup.starts_with(&game.media_dir)
                || game.media_dir.starts_with(&library)
                || game.media_dir.starts_with(&backup)
            {
                return Err(Error::Unsafe("path"));
            }
        }
        Ok(())
    }
    pub fn set_favorite(&self, key: String, enabled: bool) -> Result<BTreeSet<String>> {
        if !crate::catalog::has_card(&key) {
            return Err(Error::Invalid("id"));
        }
        let _lock = storage::Lock::acquire(&self.root)?;
        let mut settings = self.settings()?;
        let changed = if enabled {
            settings.favorites.insert(key)
        } else {
            settings.favorites.remove(&key)
        };
        if changed {
            self.save_settings(&settings)?;
        }
        Ok(settings.favorites)
    }

    pub fn pending(&self) -> bool {
        self.root.join("transaction.json").exists()
    }

    /// Copy to a user-selected empty directory; keep the old copy until the user removes it.
    pub fn relocate(&self, destination: &Path, backups: bool) -> Result<()> {
        let _lock = storage::Lock::acquire(&self.root)?;
        if self.pending() {
            return Err(Error::Conflict("pending"));
        }
        let destination = paths::clean(destination)?;
        if fs::read_dir(&destination)?.next().is_some() {
            return Err(Error::Invalid("empty_directory"));
        }
        let mut settings = self.settings()?;
        let source = if backups {
            settings.backup_dir.clone()
        } else {
            settings.library_dir.clone()
        };
        if destination.starts_with(&source) || source.starts_with(&destination) {
            return Err(Error::Unsafe("path"));
        }
        if backups {
            settings.backup_dir = destination.clone();
        } else {
            settings.library_dir = destination.clone();
        }
        self.validate_settings(&settings)?;
        let entries = fs::read_dir(&source)?.collect::<std::io::Result<Vec<_>>>()?;
        let mut required = 0u64;
        for entry in &entries {
            let path = paths::clean(&entry.path())?;
            if !path.is_file() {
                return Err(Error::Invalid("metadata"));
            }
            required = required.saturating_add(fs::metadata(path)?.len());
        }
        storage::ensure_space(&destination, required)?;
        for entry in entries {
            let name = entry.file_name();
            let name = name.to_str().ok_or(Error::Unsafe("path"))?;
            let output = paths::child(&destination, name)?;
            let before = crate::integrity::fingerprint(&entry.path())?;
            storage::copy_new(&entry.path(), &output)?;
            if crate::integrity::fingerprint(&output)?.sha256 != before.sha256 {
                return Err(Error::Invalid("integrity"));
            }
        }
        self.save_settings(&settings)
    }
}
