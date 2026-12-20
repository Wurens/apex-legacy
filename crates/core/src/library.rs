use crate::{config::Store, integrity, paths, storage, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Intro {
    pub id: String,
    pub title: String,
    pub season: Option<u16>,
    pub size: u64,
    pub imported_at: u64,
    pub cover: Option<String>,
}
fn validate_cover_name(name: &str) -> Result<()> {
    let path = Path::new(name);
    if !path.extension().is_some_and(|e| e == "png" || e == "jpg") {
        return Err(Error::Invalid("cover"));
    }
    paths::backup_id(
        path.file_stem()
            .and_then(|s| s.to_str())
            .ok_or(Error::Invalid("cover"))?,
    )
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn list(store: &Store) -> Result<Vec<Intro>> {
    let directory = store.settings()?.library_dir;
    let mut entries = Vec::new();
    for entry in fs::read_dir(&directory)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let intro: Intro = storage::read_json(&path)?;
            paths::hash_id(&intro.id)?;
            if path.file_stem().and_then(|s| s.to_str()) != Some(&intro.id) {
                return Err(Error::Invalid("metadata"));
            }
            entries.push(intro);
        }
    }
    entries.sort_by_key(|i| std::cmp::Reverse(i.imported_at));
    Ok(entries)
}
pub fn file(store: &Store, id: &str) -> Result<PathBuf> {
    paths::hash_id(id)?;
    paths::child(&store.settings()?.library_dir, &format!("{id}.bik"))
}
enum Label<'a> {
    Manual(&'a str, Option<u16>),
    Catalog(&'a [crate::catalog::Season]),
    Selection(u16, Option<&'a str>),
    Cached(&'a [crate::catalog::Season], &'a str),
}
pub fn import_selection(
    store: &Store,
    source: &Path,
    season: u16,
    expected: Option<&str>,
) -> Result<Intro> {
    import_inner(store, source, Label::Selection(season, expected))
}
pub fn import(store: &Store, source: &Path, title: &str, season: Option<u16>) -> Result<Intro> {
    import_inner(store, source, Label::Manual(title, season))
}
pub(crate) fn import_catalog(
    store: &Store,
    source: &Path,
    catalog: &[crate::catalog::Season],
) -> Result<Intro> {
    import_inner(store, source, Label::Catalog(catalog))
}
pub(crate) fn cache_variant(
    store: &Store,
    source: &Path,
    catalog: &[crate::catalog::Season],
    expected: &str,
) -> Result<Intro> {
    import_inner(store, source, Label::Cached(catalog, expected))
}
fn import_inner(store: &Store, source: &Path, label: Label<'_>) -> Result<Intro> {
    let _lock = storage::Lock::acquire(&store.root)?;
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    if !source
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bik"))
    {
        return Err(Error::Invalid("format"));
    }
    let info = integrity::bink(source)?;
    let caching = matches!(label, Label::Cached(..));
    let (title, season) = match label {
        Label::Selection(number, expected) => (
            crate::catalog::selection_label(number, expected, &info)?,
            Some(number),
        ),
        Label::Cached(_, expected) if expected != info.sha256 => {
            return Err(Error::Invalid("integrity"));
        }
        Label::Catalog(entries) | Label::Cached(entries, _) => {
            let (name, number) = crate::catalog::identify(entries, &info.sha256, info.size)?;
            (name, Some(number))
        }
        Label::Manual(title, season) => (title.to_owned(), season),
    };
    if title.trim().is_empty()
        || title.chars().count() > 100
        || title.chars().any(char::is_control)
        || season.is_some_and(|s| s > 999)
    {
        return Err(Error::Invalid("title"));
    }
    let directory = store.settings()?.library_dir;
    let metadata = paths::child(&directory, &format!("{}.json", info.sha256))?;
    let target = file(store, &info.sha256)?;
    let previous = if metadata.exists() {
        if !caching {
            return Err(Error::Conflict("duplicate"));
        }
        let intro: Intro = storage::read_json(&metadata)?;
        if intro.id != info.sha256 {
            return Err(Error::Invalid("metadata"));
        }
        Some(intro)
    } else {
        None
    };
    // An orphaned content-addressed file is reusable only after full verification.
    if !target.exists() {
        storage::ensure_space(&directory, info.size)?;
        let stage = paths::child(&directory, &format!("{}.tmp", uuid::Uuid::new_v4()))?;
        let result = (|| {
            storage::copy_new(source, &stage)?;
            integrity::verify(&stage, &info.sha256)?;
            storage::publish_new(&stage, &target)?;
            Ok::<_, Error>(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(stage);
        }
        result?;
    }
    integrity::verify(&target, &info.sha256)?;
    if let Some(previous) = previous {
        // A missing library file can be restored without rewriting custom labels or artwork.
        return Ok(Intro {
            id: info.sha256,
            title,
            season,
            size: info.size,
            ..previous
        });
    }
    let intro = Intro {
        id: info.sha256,
        title: title.trim().into(),
        season,
        size: info.size,
        imported_at: now(),
        cover: None,
    };
    storage::atomic_json(&metadata, &intro)?;
    tracing::info!("intro_imported");
    crate::activity::record(store, crate::activity::Kind::Imported);
    Ok(intro)
}
pub fn remove(store: &Store, id: &str) -> Result<()> {
    let _lock = storage::Lock::acquire(&store.root)?;
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    paths::hash_id(id)?;
    let directory = store.settings()?.library_dir;
    let metadata = paths::child(&directory, &format!("{id}.json"))?;
    let intro: Intro = storage::read_json(&metadata)?;
    if intro.id != id {
        return Err(Error::Invalid("metadata"));
    }
    if let Some(name) = &intro.cover {
        validate_cover_name(name)?;
    }
    fs::remove_file(metadata)?;
    let content = file(store, id)?;
    if content.exists() {
        fs::remove_file(content)?;
    }
    if let Some(cover) = intro.cover {
        let cover = paths::child(&directory, &cover)?;
        if cover.exists() {
            fs::remove_file(cover)?;
        }
    }
    crate::activity::record(store, crate::activity::Kind::Removed);
    Ok(())
}
pub fn add_cover(store: &Store, id: &str, source: &Path) -> Result<()> {
    let _lock = storage::Lock::acquire(&store.root)?;
    paths::hash_id(id)?;
    let directory = store.settings()?.library_dir;
    let metadata = paths::child(&directory, &format!("{id}.json"))?;
    let mut intro: Intro = storage::read_json(&metadata)?;
    let source = paths::clean(source)?;
    if fs::metadata(&source)?.len() > 8 * 1024 * 1024 {
        return Err(Error::Invalid("size"));
    }
    let bytes = fs::read(source)?;
    let extension = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(&[255, 216, 255]) {
        "jpg"
    } else {
        return Err(Error::Invalid("cover"));
    };
    let name = format!("{}.{extension}", uuid::Uuid::new_v4());
    let target = paths::child(&directory, &name)?;
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    intro.cover = Some(name);
    storage::atomic_json(&metadata, &intro)
}
pub fn cover_data(store: &Store, id: &str) -> Result<Option<String>> {
    use base64::Engine;
    paths::hash_id(id)?;
    let directory = store.settings()?.library_dir;
    let intro: Intro = storage::read_json(&paths::child(&directory, &format!("{id}.json"))?)?;
    if let Some(name) = intro.cover {
        validate_cover_name(&name)?;
        let path = paths::child(&directory, &name)?;
        if fs::metadata(&path)?.len() > 8 * 1024 * 1024 {
            return Err(Error::Invalid("size"));
        }
        let mime = if name.ends_with(".png") {
            "image/png"
        } else if name.ends_with(".jpg") {
            "image/jpeg"
        } else {
            return Err(Error::Invalid("cover"));
        };
        Ok(Some(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(fs::read(path)?)
        )))
    } else {
        Ok(None)
    }
}
