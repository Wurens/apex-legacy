//! Get release metadata and bind an update to a specific GitHub asset.
use crate::{Error, Result};
use reqwest::{blocking::Client, redirect::Policy, StatusCode};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};

const RELEASES: &str = "https://api.github.com/repos/Wurens/apex-legacy/releases?per_page=30";
const MAX_BYTES: u64 = 2 * 1024 * 1024;
mod installer;
pub use installer::{download, Request};

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    state: String,
    digest: Option<String>,
}

#[derive(Debug, Serialize)]
struct Installer {
    size: u64,
    sha256: String,
    #[serde(skip)]
    url: String,
}

fn installer_for(entry: &Entry, version: &Version) -> Option<Installer> {
    let name = format!("Apex-Legacy-{version}-x64-setup.exe");
    let mut matching = entry.assets.iter().filter(|asset| asset.name == name);
    let asset = matching.next()?;
    if matching.next().is_some()
        || asset.state != "uploaded"
        || !(1..=128 * 1024 * 1024).contains(&asset.size)
    {
        return None;
    }
    let sha256 = asset.digest.as_ref()?.strip_prefix("sha256:")?;
    crate::paths::hash_id(sha256).ok()?;
    // The tag has already been parsed as SemVer. Ignore URLs from release text and assets.
    let url = format!(
        "https://github.com/Wurens/apex-legacy/releases/download/{}/{name}",
        entry.tag_name
    );
    Some(Installer {
        size: asset.size,
        sha256: sha256.into(),
        url,
    })
}

#[derive(Deserialize)]
struct Entry {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Serialize)]
pub struct Release {
    version: String,
    preview: bool,
    newer: bool,
    installer: Option<Installer>,
}

fn unavailable() -> Error {
    Error::Invalid("updates")
}

fn latest(bytes: &[u8], current: &str) -> Result<Option<Release>> {
    let installed = Version::parse(current).map_err(|_| unavailable())?;
    let entries: Vec<Entry> = serde_json::from_slice(bytes).map_err(|_| unavailable())?;
    let best = entries
        .into_iter()
        .filter(|entry| !entry.draft && entry.tag_name.len() <= 64)
        .filter_map(|entry| {
            let tag = entry.tag_name.strip_prefix('v').unwrap_or(&entry.tag_name);
            let version = Version::parse(tag).ok()?;
            let preview = entry.prerelease || !version.pre.is_empty();
            Some((version, preview, entry))
        })
        .max_by(|(a, preview_a, _), (b, preview_b, _)| {
            a.cmp_precedence(b).then_with(|| preview_b.cmp(preview_a))
        });
    Ok(best.map(|(version, preview, entry)| Release {
        installer: installer_for(&entry, &version),
        newer: version.cmp_precedence(&installed).is_gt(),
        version: version.to_string(),
        preview,
    }))
}

pub fn check() -> Result<Option<Release>> {
    let response = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(10))
        .user_agent("Apex-Legacy")
        .build()
        .and_then(|client| client.get(RELEASES).send())
        .map_err(|_| unavailable())?;
    match response.status() {
        StatusCode::OK => {}
        StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN => {
            return Err(Error::Conflict("updates_limit"));
        }
        _ => return Err(unavailable()),
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(unavailable());
    }
    latest(&bytes, env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_numeric_versions_and_excludes_drafts_and_invalid_tags() {
        let releases = br#"[
            {"tag_name":"v9.0.0","draft":true,"prerelease":false},
            {"tag_name":"v0.10.0","draft":false,"prerelease":true},
            {"tag_name":"0.9.9","draft":false,"prerelease":false},
            {"tag_name":"https://example.org","draft":false,"prerelease":false}
        ]"#;
        let result = latest(releases, "0.9.10").unwrap().unwrap();
        assert_eq!(result.version, "0.10.0");
        assert!(result.preview && result.newer);
        for current in ["0.10.0", "0.10.0+local", "1.0.0"] {
            assert!(!latest(releases, current).unwrap().unwrap().newer);
        }
    }

    #[test]
    fn handles_preview_suffix_empty_and_broken_responses() {
        let rc = br#"[{"tag_name":"1.0.0-rc.2","draft":false,"prerelease":false}]"#;
        let result = latest(rc, "1.0.0").unwrap().unwrap();
        assert!(result.preview && !result.newer);
        assert!(latest(b"[]", "1.0.0").unwrap().is_none());
        assert!(latest(b"{}", "1.0.0").is_err());
        assert!(latest(b"[", "1.0.0").is_err());
    }

    #[test]
    #[ignore = "optional network check against the public project releases"]
    fn github_metadata() {
        let release = check().unwrap().unwrap();
        println!("{release:?}");
    }
}
