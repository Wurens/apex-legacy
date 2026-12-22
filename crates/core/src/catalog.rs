//! Metadata from community listings. A match does not establish factory origin.
use crate::{config::Store, error::UserError, library, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};
mod download;
pub use download::acquire;

#[derive(Deserialize)]
pub(crate) struct Season {
    name: String,
    season: u16,
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
struct Variant {
    file: String,
    sha256: String,
    size: u64,
    #[cfg(test)]
    video: String,
}

static CATALOG: LazyLock<Vec<Season>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("seasons.json")).expect("invalid bundled season catalog")
});

pub(crate) fn has_card(key: &str) -> bool {
    CATALOG.iter().any(|row| {
        if row.variants.is_empty() {
            key == format!("season-{}", row.season)
        } else {
            row.variants.iter().any(|variant| variant.sha256 == key)
        }
    })
}

pub fn pack_name(season: u16, info: &crate::integrity::Fingerprint) -> Result<&'static str> {
    CATALOG
        .iter()
        .find(|row| row.season == season)
        .and_then(|row| {
            row.variants
                .iter()
                .find(|v| v.sha256 == info.sha256 && v.size == info.size)
        })
        .map(|v| v.file.as_str())
        .ok_or(Error::Invalid("wrong_season"))
}

/// A lightweight availability hint. The install transaction verifies the complete file.
pub fn bundled_ids(pack: &Path) -> Vec<String> {
    if !pack.is_dir() {
        return Vec::new();
    }
    CATALOG
        .iter()
        .flat_map(|row| &row.variants)
        .filter(|v| {
            crate::paths::clean(&pack.join(&v.file)).is_ok_and(|path| {
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == v.size)
            })
        })
        .map(|v| v.sha256.clone())
        .collect()
}

pub(crate) fn bundled_file(pack: &Path, id: &str) -> Result<PathBuf> {
    let variant = CATALOG
        .iter()
        .flat_map(|row| &row.variants)
        .find(|v| v.sha256 == id)
        .ok_or(Error::Invalid("id"))?;
    crate::paths::clean(&pack.join(&variant.file))
}

/// A public installer can remove bundled resources during an upgrade.
/// Preserve verified videos without replacing existing library labels or covers.
pub(crate) fn preserve_bundle(store: &Store, pack: &Path) -> Result<()> {
    for variant in CATALOG.iter().flat_map(|row| &row.variants) {
        let file = pack.join(&variant.file);
        if file.try_exists()? {
            library::cache_variant(store, &file, &CATALOG, &variant.sha256)?;
        }
    }
    Ok(())
}

pub(crate) fn identify(catalog: &[Season], hash: &str, size: u64) -> Result<(String, u16)> {
    for season in catalog {
        for variant in &season.variants {
            if variant.sha256 == hash && variant.size == size {
                let mut title = season.name.clone();
                if variant.file.ends_with("pb.bik") {
                    title.push_str(" · Panic Button");
                }
                return Ok((title, season.season));
            }
        }
    }
    Err(Error::Invalid("unrecognized"))
}

/// IPC supplies an opaque key, never a URL, command or path.
pub fn link(key: &str) -> Result<String> {
    match key {
        "collection" => Ok("https://disk.yandex.com/d/D6Me1SRZ-2V_Hg/Intro/original".into()),
        "releases" => Ok("https://github.com/Wurens/apex-legacy/releases".into()),
        _ => Err(Error::Invalid("id")),
    }
}

/// Bind the picker to the precise card (including the Panic Button variant).
/// Early cards without a reference hash accept user-labelled, unknown Bink files.
pub(crate) fn selection_label(
    season: u16,
    expected: Option<&str>,
    actual: &crate::integrity::Fingerprint,
) -> Result<String> {
    let entry = CATALOG
        .iter()
        .find(|row| row.season == season)
        .ok_or(Error::Invalid("id"))?;
    let identified = identify(&CATALOG, &actual.sha256, actual.size);
    match (expected, identified) {
        (Some(id), Ok((name, number))) if id == actual.sha256 && number == season => Ok(name),
        (None, Err(Error::Invalid("unrecognized"))) if entry.variants.is_empty() => {
            Ok(entry.name.clone())
        }
        _ => Err(Error::Invalid("wrong_season")),
    }
}

#[derive(Serialize)]
pub struct ImportItem {
    file: String,
    title: Option<String>,
    error: Option<UserError>,
}

pub fn import_selected(store: &Store, paths: Vec<PathBuf>) -> Result<Vec<ImportItem>> {
    import_batch(store, paths, &CATALOG, None)
}

/// Only inspect the selected folder and the two known collection layouts.
/// Never recursively walk an installation or follow junctions.
pub fn import_folder(store: &Store, root: &Path) -> Result<Vec<ImportItem>> {
    import_collection(store, root, &CATALOG)
}

fn import_collection(store: &Store, root: &Path, catalog: &[Season]) -> Result<Vec<ImportItem>> {
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    let root = crate::paths::clean(root)?;
    let paths = collection_files(&root)?;
    import_batch(store, paths, catalog, Some(&root))
}

fn collection_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for (index, entry) in std::fs::read_dir(root)?.enumerate() {
        if index >= 1024 {
            return Err(Error::Invalid("collection_large"));
        }
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bik"))
        {
            files.push(path);
        } else if kind.is_dir() {
            for candidate in [
                path.join("respawn.bik"),
                path.join("media").join("respawn.bik"),
            ] {
                match crate::paths::clean(&candidate) {
                    Ok(resolved) if resolved.is_file() && resolved.starts_with(root) => {
                        files.push(candidate);
                    }
                    Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Ok(_) | Err(Error::Unsafe(_)) => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    files.sort();
    Ok(files)
}

fn import_batch(
    store: &Store,
    paths: Vec<PathBuf>,
    catalog: &[Season],
    root: Option<&Path>,
) -> Result<Vec<ImportItem>> {
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    Ok(paths
        .into_iter()
        .map(|path| {
            let file = root
                .and_then(|base| path.strip_prefix(base).ok())
                .map(Path::as_os_str)
                .or_else(|| path.file_name())
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let (title, error) = match library::import_catalog(store, &path, catalog) {
                Ok(intro) => (Some(intro.title), None),
                Err(error) => (None, Some(error.into())),
            };
            ImportItem { file, title, error }
        })
        .collect())
}

#[cfg(test)]
fn fixture() -> [u8; 128] {
    let mut bytes = [0u8; 128];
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
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, fs};

    #[test]
    fn catalog_and_links_are_consistent() {
        let mut ids = HashSet::new();
        let mut videos = HashSet::new();
        assert_eq!(CATALOG.len(), 32);
        for (index, s) in CATALOG.iter().enumerate() {
            assert_eq!(index, s.season as usize);
            assert_eq!(
                s.variants.is_empty(),
                matches!(index, 0 | 1 | 2 | 4 | 5 | 6)
            );
            for v in &s.variants {
                crate::paths::hash_id(&v.sha256).unwrap();
                assert!(ids.insert(&v.sha256));
                assert!(videos.insert(&v.video));
                assert_eq!(v.video.len(), 11);
                assert!(v
                    .video
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)));
                assert!(link(&v.sha256).is_err());
                let (title, n) = identify(&CATALOG, &v.sha256, v.size).unwrap();
                assert_eq!(n, s.season);
                assert_eq!(title.contains("Panic Button"), v.file.ends_with("pb.bik"));
                assert!(identify(&CATALOG, &v.sha256, v.size + 1).is_err());
            }
        }
        assert_eq!(ids.len(), 28);
        for key in [
            "file:///tmp/x",
            "https://example.com",
            "steam://run/1",
            "collection?x",
            "",
        ] {
            assert!(link(key).is_err());
        }
    }

    #[test]
    fn card_selection_rejects_other_variants_and_forged_season_numbers() {
        let variant = &CATALOG[8].variants[1];
        let actual = crate::integrity::Fingerprint {
            sha256: variant.sha256.clone(),
            size: variant.size,
        };
        assert!(selection_label(8, Some(&variant.sha256), &actual)
            .unwrap()
            .contains("Panic Button"));
        assert!(selection_label(8, Some(&CATALOG[8].variants[0].sha256), &actual).is_err());
        assert!(selection_label(9, Some(&variant.sha256), &actual).is_err());
        assert!(selection_label(8, None, &actual).is_err());
        assert!(selection_label(4, None, &actual).is_err());
        assert!(selection_label(100, None, &actual).is_err());
        assert!(link("collection")
            .unwrap()
            .starts_with("https://disk.yandex.com/"));
        assert!(link("compilation").is_err());
    }

    #[test]
    fn folder_import_recognizes_layouts_and_keeps_source_files_intact() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("store")).unwrap();
        let root = temp.path().join("Коллекция");
        let nested = root.join("07_Ascension").join("media");
        let deep = nested.join("extra");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(root.join("22_Shockwave")).unwrap();
        let first = nested.join("respawn.bik");
        let second = root.join("22_Shockwave").join("respawn.bik");
        let flat = root.join("trailer.BIK");
        fs::write(&first, fixture()).unwrap();
        fs::write(&second, fixture()).unwrap();
        fs::write(&flat, b"broken").unwrap();
        fs::write(deep.join("respawn.bik"), fixture()).unwrap();
        fs::write(nested.join("other.bik"), fixture()).unwrap();
        fs::write(root.join("files.txt"), b"ignored").unwrap();
        let catalog = [Season {
            name: "Test".into(),
            season: 8,
            variants: vec![Variant {
                file: "respawn_08.bik".into(),
                sha256: crate::integrity::bink(&first).unwrap().sha256,
                size: 128,
                video: String::new(),
            }],
        }];
        let report = import_collection(&store, &root, &catalog).unwrap();
        assert_eq!(report.len(), 3);
        assert_eq!(report[0].title.as_deref(), Some("Test"));
        assert_eq!(
            Path::new(&report[0].file),
            first.strip_prefix(&root).unwrap()
        );
        assert!(report[0].error.is_none());
        assert_eq!(report[1].error.as_ref().unwrap().code, "duplicate");
        assert_eq!(report[2].error.as_ref().unwrap().code, "size");
        let repeated = import_collection(&store, &root, &catalog).unwrap();
        assert_eq!(repeated[0].error.as_ref().unwrap().code, "duplicate");
        let entries = library::list(&store).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].season, Some(8));
        for path in [first, second] {
            assert_eq!(fs::read(path).unwrap(), fixture());
        }
        assert!(store.settings().unwrap().game.is_none());
    }

    #[test]
    fn folder_import_distinguishes_empty_unknown_and_pending() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("store")).unwrap();
        let root = temp.path().join("collection");
        fs::create_dir(&root).unwrap();
        assert!(import_folder(&store, &root).unwrap().is_empty());
        fs::write(root.join("respawn.bik"), fixture()).unwrap();
        let report = import_folder(&store, &root).unwrap();
        assert_eq!(report[0].error.as_ref().unwrap().code, "unrecognized");
        assert!(library::list(&store).unwrap().is_empty());
        fs::write(store.root.join("transaction.json"), b"{}").unwrap();
        assert!(matches!(
            import_folder(&store, &root),
            Err(Error::Conflict("pending"))
        ));
    }

    #[test]
    fn import_uses_content_not_filename_and_isolates_failures() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("store")).unwrap();
        let path = temp.path().join("renamed.bik");
        let mut bytes = fixture();
        fs::write(&path, bytes).unwrap();
        let hash = crate::integrity::bink(&path).unwrap().sha256;
        let catalog = [Season {
            name: "Test".into(),
            season: 8,
            variants: vec![Variant {
                file: "respawn_08pb.bik".into(),
                sha256: hash,
                size: 128,
                video: String::new(),
            }],
        }];
        let other = temp.path().join("respawn_08pb.bik");
        bytes[127] = 1;
        fs::write(&other, bytes).unwrap();
        let invalid = temp.path().join("broken.bik");
        fs::write(&invalid, b"broken").unwrap();
        let report = import_batch(
            &store,
            vec![other, invalid, path.clone(), path],
            &catalog,
            None,
        )
        .unwrap();
        assert_eq!(report[0].error.as_ref().unwrap().code, "unrecognized");
        assert_eq!(report[1].error.as_ref().unwrap().code, "size");
        assert!(report[2].error.is_none());
        assert_eq!(report[3].error.as_ref().unwrap().code, "duplicate");
        let entries = library::list(&store).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Test · Panic Button");
        assert_eq!(entries[0].season, Some(8));
        fs::write(store.root.join("transaction.json"), b"{}").unwrap();
        assert!(matches!(
            import_selected(&store, vec![]),
            Err(Error::Conflict("pending"))
        ));
    }
}
