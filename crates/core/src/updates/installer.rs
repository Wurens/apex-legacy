use super::{check, Installer, Release};
use crate::{catalog, config::Store, integrity, paths, storage, Error, Result};
use reqwest::{blocking::Client, redirect::Policy, StatusCode, Url};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(serde::Deserialize)]
pub struct Request {
    version: String,
    preview: bool,
    sha256: String,
}

fn changed() -> Error {
    Error::Conflict("update_changed")
}

fn selected(release: Option<Release>, request: &Request) -> Result<Installer> {
    let release = release.ok_or_else(changed)?;
    let asset = release.installer.ok_or_else(changed)?;
    if !release.newer
        || release.version != request.version
        || release.preview != request.preview
        || asset.sha256 != request.sha256
    {
        return Err(changed());
    }
    Ok(asset)
}

fn trusted_redirect(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str() == Some("release-assets.githubusercontent.com")
}

fn fetch(asset: &Installer) -> Result<impl Read> {
    let response = Client::builder()
        .https_only(true)
        .user_agent("Apex-Legacy")
        .referer(false)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(120))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() <= 3 && trusted_redirect(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .and_then(|client| client.get(&asset.url).send())
        .map_err(|_| Error::Invalid("update_download"))?;
    if response.status() != StatusCode::OK {
        return Err(Error::Invalid("update_download"));
    }
    if response
        .content_length()
        .is_some_and(|size| size != asset.size)
    {
        return Err(Error::Invalid("integrity"));
    }
    Ok(response)
}

fn verify(path: &Path, asset: &Installer) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Keep writes and deletion blocked until Windows handles the launch.
        options.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
    }
    let mut guard = options.open(paths::clean(path)?)?;
    let mut magic = [0; 2];
    if guard.metadata()?.len() != asset.size
        || guard.read_exact(&mut magic).is_err()
        || magic != *b"MZ"
        || integrity::fingerprint(path)?.sha256 != asset.sha256
    {
        return Err(Error::Invalid("integrity"));
    }
    Ok(guard)
}

fn stage(dir: &Path, asset: &Installer, input: impl Read) -> Result<PathBuf> {
    let part = paths::child(dir, "download.part")?;
    let mut output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&part)?;
    let written = std::io::copy(&mut input.take(asset.size + 1), &mut output)
        .map_err(|_| Error::Invalid("update_download"))?;
    if written != asset.size {
        return Err(Error::Invalid("integrity"));
    }
    output.flush()?;
    output.sync_all()?;
    drop(output);
    verify(&part, asset)?;
    #[cfg(windows)]
    {
        // Retain Windows' normal Internet-zone checks on the downloaded installer.
        let mut zone = part.as_os_str().to_os_string();
        zone.push(":Zone.Identifier");
        std::fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
    }
    let setup = paths::child(dir, "Apex-Legacy-setup.exe")?;
    storage::publish_new(&part, &setup)?;
    Ok(setup)
}

fn launch(path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        crate::launcher::open_fixed(path.to_str().ok_or(Error::Unsafe("path"))?)
            .map_err(|_| Error::Invalid("update_launch"))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(Error::Invalid("platform"))
    }
}

/// Re-fetch trusted metadata. IPC only identifies the release the user saw.
pub fn download(
    store: &Store,
    pack: &Path,
    request: Request,
    confirm: impl FnOnce(&str, bool, &str, bool) -> bool,
) -> Result<bool> {
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    let cache = storage::directory(&store.root, "updates")?;
    let _download = storage::Lock::acquire(&cache)?;
    let asset = selected(check()?, &request)?;
    storage::ensure_space(&cache, asset.size)?;
    let temp = tempfile::Builder::new()
        .prefix("setup-")
        .tempdir_in(&cache)?;
    let path = stage(temp.path(), &asset, fetch(&asset)?)?;
    let confirmed = confirm(
        &request.version,
        request.preview,
        &asset.sha256,
        pack.is_dir(),
    );
    if !confirmed {
        temp.close()?;
        return Ok(false);
    }
    install_verified(store, pack, &path, &asset, launch)?;
    // The setup process may still be reading its resources when this app exits.
    let _ = temp.keep();
    Ok(true)
}

fn install_verified(
    store: &Store,
    pack: &Path,
    path: &Path,
    asset: &Installer,
    start: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let _verified = verify(path, asset)?;
    catalog::preserve_bundle(store, pack).map_err(|_| Error::Conflict("update_pack"))?;
    let _lock = storage::Lock::acquire(&store.root)?;
    if store.pending() {
        return Err(Error::Conflict("pending"));
    }
    start(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn asset(data: &[u8]) -> Installer {
        Installer {
            size: data.len() as u64,
            sha256: format!("{:x}", Sha256::digest(data)),
            url: String::new(),
        }
    }

    #[test]
    fn only_a_matching_newer_windows_asset_is_eligible() {
        let hash = "b".repeat(64);
        let mut metadata = serde_json::json!([{
            "tag_name":"v1.2.3","draft":false,"prerelease":true,
            "assets":[{"name":"Apex-Legacy-1.2.3-x64-setup.exe","size":2000,
            "digest":format!("sha256:{hash}"),"state":"uploaded",
            "browser_download_url":"https://example.org/other.exe"}]
        }]);
        let request = Request {
            version: "1.2.3".into(),
            sha256: hash,
            preview: true,
        };
        let resolve = |value: &serde_json::Value, current| {
            selected(
                super::super::latest(&serde_json::to_vec(value).unwrap(), current).unwrap(),
                &request,
            )
        };
        assert_eq!(resolve(&metadata, "1.0.0").unwrap().url, "https://github.com/Wurens/apex-legacy/releases/download/v1.2.3/Apex-Legacy-1.2.3-x64-setup.exe");
        assert!(resolve(&metadata, "1.2.3").is_err());
        assert!(resolve(&metadata, "1.3.0").is_err());
        for (field, value) in [
            ("digest", serde_json::json!(null)),
            (
                "digest",
                serde_json::json!(format!("sha256:{}", "a".repeat(64))),
            ),
            ("size", serde_json::json!(0)),
            ("size", serde_json::json!(134217729)),
            ("state", serde_json::json!("open")),
            (
                "name",
                serde_json::json!("Apex-Legacy-1.2.3-x64-with-intros-setup.exe"),
            ),
        ] {
            let mut other = metadata.clone();
            other[0]["assets"][0][field] = value;
            assert!(resolve(&other, "1.0.0").is_err());
        }
        metadata[0]["prerelease"] = false.into();
        assert!(resolve(&metadata, "1.0.0").is_err());
    }

    #[test]
    fn redirects_stay_on_github_asset_host() {
        assert!(trusted_redirect(
            &Url::parse("https://release-assets.githubusercontent.com/file").unwrap()
        ));
        for url in [
            "http://release-assets.githubusercontent.com/file",
            "https://release-assets.githubusercontent.com.example.org/file",
            "https://release-assets.githubusercontent.com:8443/file",
            "https://other@release-assets.githubusercontent.com/file",
        ] {
            assert!(!trusted_redirect(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn rejects_truncated_oversized_and_corrupt_downloads() {
        for bytes in [b"MZ1".as_slice(), b"MZ123", b"MZxx"] {
            let temp = tempfile::tempdir().unwrap();
            assert!(stage(temp.path(), &asset(b"MZ12"), bytes).is_err());
            assert!(!temp.path().join("Apex-Legacy-setup.exe").exists());
        }
        let temp = tempfile::tempdir().unwrap();
        assert!(stage(temp.path(), &asset(b"html"), &b"html"[..]).is_err());
    }

    #[test]
    fn rechecks_before_launch_and_blocks_pending_recovery() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("profile")).unwrap();
        let pack = temp.path().join("intros");
        let file = asset(b"MZ12");
        let setup = stage(temp.path(), &file, &b"MZ12"[..]).unwrap();
        install_verified(&store, &pack, &setup, &file, |path| {
            assert_eq!(path, setup);
            #[cfg(windows)]
            assert!(fs::write(path, b"MZxx").is_err());
            Ok(())
        })
        .unwrap();
        fs::write(store.root.join("transaction.json"), b"{}").unwrap();
        assert!(matches!(
            install_verified(&store, &pack, &setup, &file, |_| panic!()),
            Err(Error::Conflict("pending"))
        ));
        fs::write(&setup, b"MZxx").unwrap();
        assert!(matches!(
            install_verified(&store, &pack, &setup, &file, |_| panic!()),
            Err(Error::Invalid("integrity"))
        ));
    }

    #[test]
    fn damaged_bundle_blocks_installation() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("profile")).unwrap();
        let pack = temp.path().join("intros");
        fs::create_dir(&pack).unwrap();
        fs::write(pack.join("respawn_22.bik"), b"broken").unwrap();
        let file = asset(b"MZ12");
        let setup = stage(temp.path(), &file, &b"MZ12"[..]).unwrap();
        assert!(matches!(
            install_verified(&store, &pack, &setup, &file, |_| panic!()),
            Err(Error::Conflict("update_pack"))
        ));
    }

    #[test]
    #[ignore = "requires a locally prepared offline-intros pack"]
    fn supplied_update_preserves_library() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("profile")).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../offline-intros")
            .canonicalize()
            .unwrap();
        let pack = temp.path().join("intros");
        fs::create_dir(&pack).unwrap();
        let ids = catalog::bundled_ids(&source);
        assert!(!ids.is_empty());
        for id in &ids {
            let file = catalog::bundled_file(&source, id).unwrap();
            fs::copy(&file, pack.join(file.file_name().unwrap())).unwrap();
        }
        let first = catalog::bundled_file(&pack, &ids[0]).unwrap();
        crate::library::import(&store, &first, "Custom title", None).unwrap();
        let file = asset(b"MZ12");
        let setup = stage(temp.path(), &file, &b"MZ12"[..]).unwrap();
        install_verified(&store, &pack, &setup, &file, |_| {
            assert_eq!(crate::library::list(&store)?.len(), ids.len());
            Ok(())
        })
        .unwrap();
        let reopened = Store::open(&store.root).unwrap();
        let library = crate::library::list(&reopened).unwrap();
        assert_eq!(
            library.iter().find(|i| i.id == ids[0]).unwrap().title,
            "Custom title"
        );
        for id in &ids {
            integrity::verify(&crate::library::file(&reopened, id).unwrap(), id).unwrap();
        }
        println!(
            "Preserved {} videos and custom metadata without running setup",
            ids.len()
        );
    }

    #[test]
    #[ignore = "optional network test, download and verify only, never launch"]
    fn github_download_only() {
        let asset = check().unwrap().unwrap().installer.unwrap();
        let temp = tempfile::tempdir().unwrap();
        let path = stage(temp.path(), &asset, fetch(&asset).unwrap()).unwrap();
        verify(&path, &asset).unwrap();
        println!("Verified {} bytes, SHA-256 {}", asset.size, asset.sha256);
    }
}
