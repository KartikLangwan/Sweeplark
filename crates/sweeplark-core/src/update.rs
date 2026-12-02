//! Update check against GitHub Releases. Never installs anything without the user saying yes.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ai::download::{self, Progress};
use crate::branding::UPDATE_REPO;
use crate::{Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub published_at: String,
    pub page_url: String,
    pub setup_url: Option<String>,
    pub setup_size: u64,
    pub setup_sha256: Option<String>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

/// Version as numbers. Any pre-release suffix ("-beta.2") is kept as a flag, so
/// "1.5.0-beta.2" is older than "1.5.0". Returns None for anything that is not digits and dots.
fn parse(v: &str) -> Option<(Vec<u64>, bool)> {
    let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut nums = Vec::new();
    for p in core.split('.') {
        nums.push(p.parse::<u64>().ok()?);
    }
    if nums.is_empty() || nums.len() > 4 {
        return None;
    }
    nums.resize(4, 0);
    Some((nums, pre))
}

/// `true` if `latest` is newer than `current` ("1.2" > "1.1.0"; "1.5.0" > "1.5.0-beta.2").
/// Unparseable versions are never newer, so a bad tag cannot trigger an update prompt.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse(latest), parse(current)) {
        (Some((a, a_pre)), Some((b, b_pre))) => (a.as_slice(), !a_pre) > (b.as_slice(), !b_pre),
        _ => false,
    }
}

/// Latest published (non-draft, non-prerelease) release, if newer than `current`.
pub fn check(current: &str) -> Result<Option<UpdateInfo>> {
    let url = format!("https://api.github.com/repos/{UPDATE_REPO}/releases/latest");
    let mut resp = download::web_agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| Error::Other(format!("update check failed: {e}")))?;
    match resp.status().as_u16() {
        200 => {}
        404 => return Ok(None), // no public release yet
        s => return Err(Error::Other(format!("update check failed: HTTP {s}"))),
    }
    let r: Release = resp.body_mut().read_json().map_err(|e| Error::Other(format!("bad release info: {e}")))?;
    if r.draft || r.prerelease || !is_newer(&r.tag_name, current) {
        return Ok(None);
    }
    // The version ends up in a file name: digits and dots only.
    let clean = r.tag_name.strip_prefix(['v', 'V']).unwrap_or(&r.tag_name).to_string();
    if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Ok(None);
    }
    // Exactly the installer this app builds, never another "*setup.exe" from the same release.
    let want = format!("Sweeplark-{clean}-Setup.exe");
    // The download must come from GitHub itself, never from another host named in the response.
    let setup = r
        .assets
        .iter()
        .find(|a| a.name == want && a.browser_download_url.starts_with("https://github.com/"));
    Ok(Some(UpdateInfo {
        version: clean,
        notes: r.body.unwrap_or_default().chars().take(1500).collect(),
        published_at: r.published_at.unwrap_or_default(),
        page_url: r.html_url,
        setup_url: setup.map(|a| a.browser_download_url.clone()),
        setup_size: setup.map(|a| a.size).unwrap_or(0),
        setup_sha256: setup.and_then(|a| a.digest.as_deref()).and_then(|d| d.strip_prefix("sha256:")).map(String::from),
    }))
}

/// Download the installer (SHA-256 checked) into `dir`. Returns its path.
pub fn download_setup(info: &UpdateInfo, dir: &Path, progress: Progress) -> Result<PathBuf> {
    let url = info.setup_url.as_deref().ok_or_else(|| Error::NotFound("installer in this release".into()))?;
    let sha = info.setup_sha256.as_deref().ok_or_else(|| Error::Other("release has no checksum; refusing".into()))?;
    let dest = dir.join(format!("Sweeplark-{}-Setup.exe", info.version));
    download::download(url, &dest, Some(info.setup_size), sha, progress)?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("v1.2", "1.1.0"));
        assert!(is_newer("1.1.1", "1.1.0"));
        assert!(!is_newer("v1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"));
        assert!(is_newer("2.0", "1.9.9"));
        assert!(is_newer("1.4.10", "1.4.9"));
        assert!(is_newer("V1.4.2", "1.4.1"));
        assert!(is_newer("1.5.0", "1.5.0-beta.2"));
        assert!(!is_newer("1.5.0-beta.3", "1.5.0"));
        assert!(!is_newer("release-1.2", "1.1.0"));
        assert!(!is_newer("1.x.2", "1.1.0"));
    }
}
