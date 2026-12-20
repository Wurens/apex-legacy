use crate::{integrity, paths, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Steam,
    Ea,
    Manual,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    #[serde(flatten, with = "location")]
    pub media_dir: PathBuf,
    pub platform: Platform,
}

// Older settings stored "root", while backups and recovery journals stored
// "game_root". Convert on read only, including when a drive is disconnected.
pub(crate) mod location {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::path::{Path, PathBuf};

    pub fn serialize<S: Serializer>(media_dir: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Location<'a> {
            media_dir: &'a Path,
        }
        Location { media_dir }.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        #[derive(Deserialize)]
        struct Location {
            media_dir: Option<PathBuf>,
            #[serde(alias = "game_root")]
            root: Option<PathBuf>,
        }
        let location = Location::deserialize(deserializer)?;
        match (location.media_dir, location.root) {
            (Some(dir), None) => Ok(dir),
            (None, Some(root)) => Ok(root.join("media")),
            _ => Err(serde::de::Error::custom(
                "missing or ambiguous intro folder",
            )),
        }
    }
}

pub fn current_intro(game: &Game) -> Result<integrity::Fingerprint> {
    integrity::bink(&target(&game.media_dir)?)
}

// Recovery can recreate a missing movie in the same verified directory.
pub(crate) fn directory(folder: &Path) -> Result<PathBuf> {
    let dir = paths::clean(folder)?;
    if !dir.is_dir() {
        return Err(Error::Invalid("media_folder"));
    }
    Ok(dir)
}

pub fn select_media(folder: &Path, platform: Platform) -> Result<Game> {
    let media_dir = directory(folder)?;
    target(&media_dir)?;
    Ok(Game {
        media_dir,
        platform,
    })
}

pub fn target(folder: &Path) -> Result<PathBuf> {
    let dir = directory(folder)?;
    let file = paths::clean(&dir.join("respawn.bik")).map_err(|error| match error {
        Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound => Error::Invalid("missing_intro"),
        other => other,
    })?;
    if file.parent() != Some(dir.as_path()) || !file.is_file() {
        return Err(Error::Invalid("missing_intro"));
    }
    Ok(file)
}

/// Minimal quoted-token reader for Steam's text VDF. Escapes are decoded, never executed.
pub fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(c) = chars.next() {
            if c == '"' {
                break;
            }
            if c == '\\' {
                if let Some(next) = chars.next() {
                    token.push(next);
                }
            } else {
                token.push(c);
            }
        }
        tokens.push(token);
    }
    tokens
        .windows(2)
        .filter(|pair| pair[0].eq_ignore_ascii_case(key))
        .map(|pair| pair[1].clone())
        .collect()
}
pub fn steam_libraries(steam: &Path) -> Vec<PathBuf> {
    let mut roots = vec![steam.to_path_buf()];
    if let Ok(text) = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")) {
        roots.extend(vdf_values(&text, "path").into_iter().map(PathBuf::from));
    }
    roots
}
pub fn discover() -> Vec<Game> {
    let mut candidates: Vec<(PathBuf, Platform)> = Vec::new();
    let mut steam_roots = Vec::new();
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(path) = key.get_value::<String, _>("SteamPath") {
                steam_roots.push(PathBuf::from(path));
            }
        }
        for key_name in [
            "SOFTWARE\\Respawn\\Apex",
            "SOFTWARE\\WOW6432Node\\Respawn\\Apex",
            "SOFTWARE\\WOW6432Node\\EA Games\\Apex Legends",
        ] {
            if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(key_name) {
                for value in ["Install Dir", "InstallLocation"] {
                    if let Ok(path) = key.get_value::<String, _>(value) {
                        candidates.push((path.into(), Platform::Ea));
                    }
                }
            }
        }
    }
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(variable) {
            let base = PathBuf::from(base);
            steam_roots.push(base.join("Steam"));
            candidates.push((base.join("EA Games/Apex"), Platform::Ea));
            candidates.push((base.join("EA Games/Apex Legends"), Platform::Ea));
            candidates.push((base.join("Origin Games/Apex"), Platform::Ea));
        }
    }
    discover_from(steam_roots, candidates)
}

/// Deterministic discovery from supplied roots; also allows isolated fixture tests
/// without querying the machine's installed games or changing the registry.
pub fn discover_from(
    steam_roots: Vec<PathBuf>,
    mut candidates: Vec<(PathBuf, Platform)>,
) -> Vec<Game> {
    for steam in steam_roots {
        for library in steam_libraries(&steam) {
            let apps = library.join("steamapps");
            if let Ok(manifest) = fs::read_to_string(apps.join("appmanifest_1172470.acf")) {
                for name in vdf_values(&manifest, "installdir") {
                    if !name.contains(['/', '\\', ':']) && name != ".." {
                        candidates.push((apps.join("common").join(name), Platform::Steam));
                    }
                }
            }
            candidates.push((apps.join("common/Apex Legends"), Platform::Steam));
        }
    }
    let mut games: Vec<Game> = Vec::new();
    for (path, platform) in candidates {
        if let Ok(game) = select_media(&path.join("media"), platform) {
            if !games.iter().any(|g| g.media_dir == game.media_dir) {
                games.push(game);
            }
        }
    }
    games
}
