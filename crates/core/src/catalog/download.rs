//! Fetch only a catalog variant. Never accept a URL, destination or filename from IPC.
use super::{Season, Variant, CATALOG};
use crate::{config::Store, integrity, library, paths, storage, Error, Result};
use reqwest::{
    blocking::{Client, Response},
    redirect::Policy,
    Method, StatusCode, Url,
};
use serde::Deserialize;
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const API: &str = "https://cloud-api.yandex.net/v1/disk/public/resources/download";
const COLLECTION: &str = "https://disk.yandex.com/d/D6Me1SRZ-2V_Hg";

fn trusted(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "downloader.disk.yandex.ru"
                    | "downloader.disk.yandex.com"
                    | "mds.storage.yandex.net"
            )
        )
}

fn unavailable() -> Error {
    Error::Invalid("archive")
}

fn request(client: &Client, method: Method, url: Url) -> Result<Response> {
    let response = client
        .request(method, url)
        .send()
        .map_err(|_| unavailable())?;
    match response.status() {
        StatusCode::OK => Ok(response),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::INSUFFICIENT_STORAGE => {
            Err(Error::Conflict("quota"))
        }
        _ => Err(unavailable()),
    }
}

fn remote(variant: &Variant, method: Method) -> Result<Response> {
    #[derive(Deserialize)]
    struct Link {
        href: String,
        method: String,
    }
    let client = Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(90))
        .referer(false)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() <= 4 && trusted(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| unavailable())?;
    let mut api = Url::parse(API).map_err(|_| unavailable())?;
    api.query_pairs_mut()
        .append_pair("public_key", COLLECTION)
        .append_pair("path", &format!("/Intro/original/{}", variant.file));
    let response = request(&client, Method::GET, api)?;
    let link: Link =
        serde_json::from_reader(response.take(16 * 1024)).map_err(|_| unavailable())?;
    let url = Url::parse(&link.href).map_err(|_| unavailable())?;
    if link.method != "GET" || !trusted(&url) {
        return Err(unavailable());
    }
    let response = request(&client, method, url)?;
    if response
        .headers()
        .get("content-length")
        .is_some_and(|len| len != variant.size.to_string().as_str())
    {
        return Err(Error::Invalid("integrity"));
    }
    Ok(response)
}

pub fn acquire(
    store: &Store,
    season: u16,
    expected: &str,
    pack: &Path,
    downloads: Option<&Path>,
) -> Result<library::Intro> {
    prepare(
        store,
        &CATALOG,
        season,
        expected,
        [Some(pack), downloads].into_iter().flatten(),
        |variant| remote(variant, Method::GET),
    )
}

fn prepare<'a, R: Read>(
    store: &Store,
    catalog: &[Season],
    season: u16,
    expected: &str,
    sources: impl IntoIterator<Item = &'a Path>,
    fetch: impl FnOnce(&Variant) -> Result<R>,
) -> Result<library::Intro> {
    let variant = catalog
        .iter()
        .find(|row| row.season == season)
        .and_then(|row| row.variants.iter().find(|v| v.sha256 == expected))
        .ok_or(Error::Invalid("wrong_season"))?;
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    let import = |path: &Path| library::cache_variant(store, path, catalog, expected);
    let local = library::file(store, expected)?;
    if local.exists() {
        return import(&local);
    }
    // Probe only the one known filename. Never enumerate or modify Downloads.
    for directory in sources {
        let path = directory.join(&variant.file);
        if paths::clean(&path).is_ok_and(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.len() == variant.size)
                && integrity::verify(&p, expected).is_ok()
        }) {
            return import(&path);
        }
    }
    storage::ensure_space(&store.root, variant.size)?;
    let mut body = fetch(variant)?;
    let mut stage = tempfile::Builder::new()
        .prefix("season-")
        .suffix(".bik")
        .tempfile_in(&store.root)?;
    let mut buffer = [0; 64 * 1024];
    let mut remaining = variant.size;
    while remaining > 0 {
        let limit = remaining.min(buffer.len() as u64) as usize;
        let n = body.read(&mut buffer[..limit]).map_err(|_| unavailable())?;
        if n == 0 {
            return Err(Error::Invalid("integrity"));
        }
        stage.write_all(&buffer[..n])?;
        remaining -= n as u64;
    }
    if body.read(&mut buffer[..1]).map_err(|_| unavailable())? != 0 {
        return Err(Error::Invalid("integrity"));
    }
    stage.as_file().sync_all()?;
    // Close the write handle on Windows before Bink validation. TempPath removes partial files.
    let path = stage.into_temp_path();
    import(&path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample() -> [Season; 1] {
        use sha2::{Digest, Sha256};
        [Season {
            name: "Test".into(),
            season: 22,
            variants: vec![Variant {
                file: "respawn_22.bik".into(),
                sha256: format!("{:x}", Sha256::digest(crate::catalog::fixture())),
                size: 128,
                video: String::new(),
            }],
        }]
    }

    #[test]
    fn stream_is_bounded_verified_and_cached() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(temp.path()).unwrap();
        let catalog = sample();
        let id = &catalog[0].variants[0].sha256;
        let bytes = crate::catalog::fixture();
        let mut altered = bytes;
        altered[126] = 15;
        let fetch = |body: &[u8]| prepare(&store, &catalog, 22, id, [], |_| Ok(body));
        for bad in [&bytes[..127], &[0; 129], &[0; 128], &altered] {
            assert!(fetch(bad).is_err());
            assert!(library::list(&store).unwrap().is_empty());
            assert!(!library::file(&store, id).unwrap().exists());
            assert!(!fs::read_dir(temp.path()).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("season-")));
        }
        assert_eq!(fetch(&bytes).unwrap().id, *id);
        assert_eq!(fetch(&[]).unwrap().id, *id);
        assert_eq!(library::list(&store).unwrap().len(), 1);
        assert!(!store.pending());
    }

    #[test]
    fn pack_and_downloads_are_read_only_and_repair_a_missing_library_file() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(temp.path()).unwrap();
        let catalog = sample();
        let variant = &catalog[0].variants[0];
        let id = &variant.sha256;
        let bytes = crate::catalog::fixture();
        let pack = storage::directory(temp.path(), "intros").unwrap();
        let downloads = storage::directory(temp.path(), "downloads").unwrap();
        let acquire = || {
            prepare(
                &store,
                &catalog,
                22,
                id,
                [pack.as_path(), downloads.as_path()],
                |_| -> Result<&[u8]> { panic!("no network") },
            )
        };
        fs::write(pack.join(&variant.file), bytes).unwrap();
        acquire().unwrap();
        assert_eq!(fs::read(pack.join(&variant.file)).unwrap(), bytes);
        fs::remove_file(library::file(&store, id).unwrap()).unwrap();
        fs::write(pack.join(&variant.file), [0; 128]).unwrap();
        fs::write(downloads.join(&variant.file), bytes).unwrap();
        acquire().unwrap();
        assert_eq!(fs::read(downloads.join(&variant.file)).unwrap(), bytes);
        assert_eq!(fs::read(library::file(&store, id).unwrap()).unwrap(), bytes);
        assert_eq!(library::list(&store).unwrap().len(), 1);
    }

    #[test]
    fn limits_signed_links_and_redirects() {
        assert!(trusted(
            &Url::parse("https://mds.storage.yandex.net/file").unwrap()
        ));
        for url in [
            "http://mds.storage.yandex.net/",
            "https://mds.storage.yandex.net:8443/",
            "https://downloader.disk.yandex.ru.example.org/",
            "https://user@downloader.disk.yandex.ru/",
            "https://127.0.0.1/",
            "file:///C:/test",
        ] {
            assert!(!trusted(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn validates_card_and_pending_before_fetch() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(temp.path()).unwrap();
        let id = &CATALOG[22].variants[0].sha256;
        let attempt = |season, id: &str| {
            prepare(&store, &CATALOG, season, id, [], |_| -> Result<&[u8]> {
                panic!("no network")
            })
        };
        assert!(attempt(4, id).is_err());
        assert!(attempt(23, id).is_err());
        assert!(attempt(22, "https://example.com").is_err());
        fs::write(store.root.join("transaction.json"), "{}").unwrap();
        assert!(matches!(attempt(22, id), Err(Error::Conflict("pending"))));
    }

    #[test]
    #[ignore = "Optional network check of public metadata only"]
    fn archive_headers() {
        let mut matched = 0;
        for variant in CATALOG.iter().flat_map(|row| &row.variants) {
            let response =
                remote(variant, Method::HEAD).unwrap_or_else(|e| panic!("{}: {e}", variant.file));
            let len = response
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok());
            assert_eq!(len, Some(variant.size.to_string().as_str()));
            matched += 1;
        }
        assert_eq!(matched, 28);
    }
}
