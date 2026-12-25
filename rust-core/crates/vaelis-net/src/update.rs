//! Verified GitHub Releases update checker and SHA-256 package downloader
//! pinned strictly to the official Vaelis repository.
#![forbid(unsafe_code)]

use crate::{body, map_error, remote};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering as CmpOrd,
    fs,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use url::Url;
use vaelis_model::*;

pub const REPO: &str = "guieDSM/Vaelis";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const API_LATEST: &str = "https://api.github.com/repos/guieDSM/Vaelis/releases/latest";
const API_RELEASES: &str = "https://api.github.com/repos/guieDSM/Vaelis/releases?per_page=20";
const RELEASES_PAGE: &str = "https://github.com/guieDSM/Vaelis/releases";

const MAX_API_BYTES: usize = 512 * 1024;
const MAX_SHA256_BYTES: usize = 4 * 1024;
const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_NOTES_CHARS: usize = 4096;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreIdent>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PreIdent {
    Num(u64),
    Alpha(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> CmpOrd {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Alpha(_)) => CmpOrd::Less,
            (Self::Alpha(_), Self::Num(_)) => CmpOrd::Greater,
            (Self::Alpha(a), Self::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrd> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> CmpOrd {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => CmpOrd::Equal,
                (true, false) => CmpOrd::Greater,
                (false, true) => CmpOrd::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrd> {
        Some(self.cmp(other))
    }
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().strip_prefix(['v', 'V']).unwrap_or(raw.trim());
        let without_build = trimmed.split('+').next()?;
        let (core, pre_raw) = match without_build.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let mut pre = Vec::new();
        if let Some(p) = pre_raw {
            if p.is_empty() {
                return None;
            }
            for seg in p.split('.') {
                if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    return None;
                }
                if seg.bytes().all(|b| b.is_ascii_digit()) {
                    pre.push(PreIdent::Num(seg.parse::<u64>().ok()?));
                } else {
                    pre.push(PreIdent::Alpha(seg.to_ascii_lowercase()));
                }
            }
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

#[derive(Clone, Debug)]
struct Asset {
    name: String,
    url: String,
}

#[derive(Clone, Debug)]
struct ResolvedRelease {
    version: SemVer,
    tag: String,
    prerelease: bool,
    html_url: String,
    notes: String,
    published_at: Option<String>,
    package: Option<(Asset, bool)>,
    sha256_url: Option<String>,
}

fn allowed_github_host(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

fn validate_github_url(raw: &str) -> Result<Url> {
    let url = remote_url(raw)?;
    if url.scheme() != "https" {
        return Err(Error::InvalidUrl);
    }
    let host = url.host_str().ok_or(Error::InvalidUrl)?;
    if !allowed_github_host(host) {
        return Err(Error::InvalidUrl);
    }
    Ok(url)
}

fn get_github(
    raw_url: &str,
    accept: &str,
    budget: Duration,
    cancel: &AtomicBool,
) -> Result<Option<ureq::http::Response<ureq::Body>>> {
    let mut url = validate_github_url(raw_url)?;
    let start = Instant::now();
    let agent = remote(budget);
    for _ in 0..=5 {
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let remaining = budget.checked_sub(start.elapsed()).ok_or(Error::Timeout)?;
        let response = agent
            .get(url.as_str())
            .config()
            .timeout_global(Some(remaining))
            .build()
            .header("Accept", accept)
            .header("Accept-Encoding", "identity")
            .header("User-Agent", format!("Vaelis/{CURRENT_VERSION}"))
            .call()
            .map_err(map_error)?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let loc = response
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or(Error::InvalidUrl)?;
            text(loc, 8192)?;
            let next = url.join(loc).map_err(|_| Error::InvalidUrl)?;
            url = validate_github_url(next.as_str())?;
            continue;
        }
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(Error::Network);
        }
        return Ok(Some(response));
    }
    Err(Error::LimitExceeded)
}

fn safe_asset_name(name: &str) -> Option<String> {
    if name.is_empty()
        || name.len() > 160
        || name.contains(['/', '\\', ':', '\0'])
        || name == "."
        || name == ".."
        || name.ends_with(['.', ' '])
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return None;
    }
    Some(name.to_owned())
}

fn select_platform_asset(
    assets: &[Asset],
    prefer_installer: bool,
    windows: bool,
) -> Option<(Asset, bool)> {
    if windows {
        let installer = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("windows") && n.contains("x64") && n.ends_with("-setup.exe")
        });
        let portable = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("windows") && n.contains("x64") && n.ends_with("-portable.zip")
        });
        if prefer_installer {
            installer
                .map(|a| (a.clone(), true))
                .or_else(|| portable.map(|a| (a.clone(), false)))
        } else {
            portable
                .map(|a| (a.clone(), false))
                .or_else(|| installer.map(|a| (a.clone(), true)))
        }
    } else {
        assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.contains("linux") && n.contains("x64") && n.ends_with(".tar.gz")
            })
            .map(|a| (a.clone(), false))
    }
}

fn parse_release(
    item: &Value,
    allow_prerelease: bool,
    prefer_installer: bool,
    windows: bool,
) -> Option<ResolvedRelease> {
    if item.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let tag = item.get("tag_name").and_then(Value::as_str)?.trim();
    let version = SemVer::parse(tag)?;
    let prerelease = item
        .get("prerelease")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || version.is_prerelease();
    if prerelease && !allow_prerelease {
        return None;
    }
    let html_url = item
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| validate_github_url(u).is_ok())
        .unwrap_or(RELEASES_PAGE)
        .to_owned();
    let notes: String = item
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(MAX_NOTES_CHARS)
        .collect();
    let published_at = item
        .get("published_at")
        .and_then(Value::as_str)
        .filter(|s| s.len() <= 64)
        .map(str::to_owned);

    let mut assets = Vec::new();
    if let Some(list) = item.get("assets").and_then(Value::as_array) {
        for raw in list.iter().take(64) {
            let Some(name) = raw
                .get("name")
                .and_then(Value::as_str)
                .and_then(safe_asset_name)
            else {
                continue;
            };
            let Some(url) = raw
                .get("browser_download_url")
                .and_then(Value::as_str)
                .filter(|u| validate_github_url(u).is_ok())
            else {
                continue;
            };
            assets.push(Asset {
                name,
                url: url.to_owned(),
            });
        }
    }

    let package = select_platform_asset(&assets, prefer_installer, windows);
    let sha256_url = package.as_ref().and_then(|(pkg, _)| {
        let wanted = format!("{}.sha256", pkg.name);
        assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&wanted))
            .map(|a| a.url.clone())
    });

    Some(ResolvedRelease {
        version,
        tag: tag.to_owned(),
        prerelease,
        html_url,
        notes,
        published_at,
        package,
        sha256_url,
    })
}

fn select_best_release(
    payload: &Value,
    allow_prerelease: bool,
    prefer_installer: bool,
    windows: bool,
) -> Option<ResolvedRelease> {
    if let Some(arr) = payload.as_array() {
        arr.iter()
            .filter_map(|item| parse_release(item, allow_prerelease, prefer_installer, windows))
            .max_by(|a, b| a.version.cmp(&b.version))
    } else {
        parse_release(payload, allow_prerelease, prefer_installer, windows)
    }
}

pub fn parse_sha256_line(raw: &str) -> Option<String> {
    let cleaned = raw.trim_start_matches('\u{feff}').trim();
    let token = cleaned.split_whitespace().next()?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(token.to_ascii_lowercase())
}

fn fetch_best_release(
    prerelease: bool,
    prefer_installer: bool,
    cancel: &AtomicBool,
) -> Result<Option<ResolvedRelease>> {
    let budget = Duration::from_secs(20);
    let windows = cfg!(windows);
    let primary = if prerelease { API_RELEASES } else { API_LATEST };
    let mut response = get_github(primary, "application/vnd.github+json", budget, cancel)?;
    if response.is_none() && !prerelease {
        response = get_github(API_RELEASES, "application/vnd.github+json", budget, cancel)?;
    }
    let Some(resp) = response else {
        return Ok(None);
    };
    let bytes = body(resp, MAX_API_BYTES)?;
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    let payload = strict_json(&bytes, MAX_API_BYTES).map_err(|_| Error::InvalidInput)?;
    Ok(select_best_release(
        &payload,
        prerelease,
        prefer_installer,
        windows,
    ))
}

fn to_info(current: &str, release: Option<ResolvedRelease>) -> UpdateInfo {
    let current_sv = SemVer::parse(current);
    let Some(rel) = release else {
        return UpdateInfo {
            current_version: current.to_owned(),
            latest_version: current.to_owned(),
            available: false,
            prerelease: false,
            release_url: RELEASES_PAGE.to_owned(),
            notes: String::new(),
            asset_name: None,
            has_sha256: false,
            is_installer: false,
            published_at: None,
        };
    };
    let available = current_sv.is_some_and(|cur| rel.version > cur);
    let (asset_name, is_installer) = match rel.package {
        Some((asset, inst)) => (Some(asset.name), inst),
        None => (None, false),
    };
    UpdateInfo {
        current_version: current.to_owned(),
        latest_version: rel.tag.trim_start_matches(['v', 'V']).to_owned(),
        available,
        prerelease: rel.prerelease,
        release_url: rel.html_url,
        notes: rel.notes,
        asset_name,
        has_sha256: rel.sha256_url.is_some(),
        is_installer,
        published_at: rel.published_at,
    }
}

pub fn check_update(
    current: &str,
    prerelease: bool,
    prefer_installer: bool,
    cancel: &AtomicBool,
) -> Result<UpdateInfo> {
    let release = fetch_best_release(prerelease, prefer_installer, cancel)?;
    Ok(to_info(current, release))
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn download_verified(
    dest_dir: &Path,
    current: &str,
    prerelease: bool,
    prefer_installer: bool,
    cancel: &AtomicBool,
) -> Result<UpdatePackage> {
    let current_sv = SemVer::parse(current).ok_or(Error::InvalidInput)?;
    let release =
        fetch_best_release(prerelease, prefer_installer, cancel)?.ok_or(Error::NotFound)?;
    if release.version <= current_sv {
        return Err(Error::NotFound);
    }
    let (asset, is_installer) = release.package.ok_or(Error::Unsupported)?;
    let sha_url = release.sha256_url.ok_or(Error::Unsupported)?;

    // 1. Download and strictly parse expected SHA-256 checksum.
    let sha_resp = get_github(
        &sha_url,
        "application/octet-stream",
        Duration::from_secs(20),
        cancel,
    )?
    .ok_or(Error::NotFound)?;
    let sha_bytes = body(sha_resp, MAX_SHA256_BYTES)?;
    let sha_text = std::str::from_utf8(&sha_bytes).map_err(|_| Error::InvalidInput)?;
    let expected = parse_sha256_line(sha_text).ok_or(Error::InvalidInput)?;

    // 2. Validate destination directory is regular and non-reparse.
    let native_dir = host_path(dest_dir)?;
    let dir_meta = fs::symlink_metadata(&native_dir).map_err(|_| Error::PermissionDenied)?;
    if !dir_meta.is_dir() || dir_meta.file_type().is_symlink() {
        return Err(Error::PermissionDenied);
    }
    let final_path = dest_dir.join(&asset.name);
    let native_final = host_path(&final_path)?;

    // 3. Stream package into a private temp file while hashing with SHA-256.
    let pkg_resp = get_github(
        &asset.url,
        "application/octet-stream",
        Duration::from_secs(300),
        cancel,
    )?
    .ok_or(Error::NotFound)?;
    if pkg_resp
        .headers()
        .get("content-length")
        .and_then(|s| s.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|n| n > MAX_PACKAGE_BYTES)
    {
        return Err(Error::LimitExceeded);
    }

    let mut tmp = tempfile::NamedTempFile::new_in(&native_dir).map_err(|_| Error::Io)?;
    let mut reader = pkg_resp.into_body().into_reader();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let n = reader.read(&mut buf).map_err(|_| Error::Network)?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n as u64).ok_or(Error::LimitExceeded)?;
        if total > MAX_PACKAGE_BYTES {
            return Err(Error::LimitExceeded);
        }
        hasher.update(&buf[..n]);
        tmp.write_all(&buf[..n]).map_err(|_| Error::Io)?;
    }
    if total == 0 {
        return Err(Error::Network);
    }
    tmp.as_file().sync_all().map_err(|_| Error::Io)?;

    // 4. Verify SHA-256 digest before persisting.
    let actual = hex_encode(&hasher.finalize());
    if actual != expected {
        return Err(Error::SecretProtection);
    }
    if let Ok(meta) = fs::symlink_metadata(&native_final)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(Error::PermissionDenied);
    }
    tmp.persist(&native_final).map_err(|_| Error::Io)?;

    Ok(UpdatePackage {
        version: release.tag.trim_start_matches(['v', 'V']).to_owned(),
        asset_name: asset.name,
        path: final_path.to_string_lossy().into_owned(),
        sha256: actual,
        is_installer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn semver_parsing_and_ordering_matches_semver_2() {
        let v010 = SemVer::parse("v0.1.0").unwrap();
        let v020_beta = SemVer::parse("v0.2.0-beta.1").unwrap();
        let v020_beta2 = SemVer::parse("0.2.0-beta.2").unwrap();
        let v020 = SemVer::parse("0.2.0").unwrap();
        let v100 = SemVer::parse("v1.0.0+build.5").unwrap();
        assert!(v010 < v020_beta);
        assert!(v020_beta < v020_beta2);
        assert!(v020_beta2 < v020);
        assert!(v020 < v100);
        assert!(v020_beta.is_prerelease());
        assert!(!v020.is_prerelease());
        assert!(SemVer::parse("not-a-version").is_none());
        assert!(SemVer::parse("1.2.3.4").is_none());
    }

    #[test]
    fn selects_highest_release_and_platform_assets_with_sha256() {
        let releases = json!([
            {
                "tag_name": "v0.3.0-beta.1",
                "draft": false,
                "prerelease": true,
                "html_url": "https://github.com/guieDSM/Vaelis/releases/tag/v0.3.0-beta.1",
                "body": "Beta notes",
                "assets": [
                    {
                        "name": "Vaelis-0.3.0-beta.1-windows-x64-setup.exe",
                        "browser_download_url": "https://github.com/guieDSM/Vaelis/releases/download/v0.3.0-beta.1/Vaelis-0.3.0-beta.1-windows-x64-setup.exe"
                    },
                    {
                        "name": "Vaelis-0.3.0-beta.1-windows-x64-setup.exe.sha256",
                        "browser_download_url": "https://github.com/guieDSM/Vaelis/releases/download/v0.3.0-beta.1/Vaelis-0.3.0-beta.1-windows-x64-setup.exe.sha256"
                    }
                ]
            },
            {
                "tag_name": "v0.2.0",
                "draft": false,
                "prerelease": false,
                "html_url": "https://github.com/guieDSM/Vaelis/releases/tag/v0.2.0",
                "body": "Stable notes",
                "assets": [
                    {
                        "name": "Vaelis-0.2.0-windows-x64-portable.zip",
                        "browser_download_url": "https://github.com/guieDSM/Vaelis/releases/download/v0.2.0/Vaelis-0.2.0-windows-x64-portable.zip"
                    },
                    {
                        "name": "Vaelis-0.2.0-windows-x64-portable.zip.sha256",
                        "browser_download_url": "https://github.com/guieDSM/Vaelis/releases/download/v0.2.0/Vaelis-0.2.0-windows-x64-portable.zip.sha256"
                    },
                    {
                        "name": "Vaelis-0.2.0-windows-x64-setup.exe",
                        "browser_download_url": "https://github.com/guieDSM/Vaelis/releases/download/v0.2.0/Vaelis-0.2.0-windows-x64-setup.exe"
                    },
                    {
                        "name": "Vaelis-0.2.0-windows-x64-setup.exe.sha256",
                        "browser_download_url": "https://github.com/guieDSM/Vaelis/releases/download/v0.2.0/Vaelis-0.2.0-windows-x64-setup.exe.sha256"
                    }
                ]
            }
        ]);

        // Stable mode skips prerelease and honors prefer_installer=false -> portable zip
        let stable = select_best_release(&releases, false, false, true).unwrap();
        let info = to_info("0.1.0", Some(stable));
        assert!(info.available);
        assert_eq!(info.latest_version, "0.2.0");
        assert!(!info.is_installer);
        assert!(info.has_sha256);
        assert_eq!(
            info.asset_name.as_deref(),
            Some("Vaelis-0.2.0-windows-x64-portable.zip")
        );

        // Beta mode picks v0.3.0-beta.1 and installer
        let beta = select_best_release(&releases, true, true, true).unwrap();
        let info_beta = to_info("0.2.0", Some(beta));
        assert!(info_beta.available);
        assert!(info_beta.prerelease);
        assert!(info_beta.is_installer);
        assert_eq!(info_beta.latest_version, "0.3.0-beta.1");
    }

    #[test]
    fn sha256_parser_and_github_host_allowlist_are_strict() {
        let valid = "a".repeat(64);
        assert_eq!(
            parse_sha256_line(&format!("\u{feff}{}  Vaelis.zip\n", valid.to_uppercase())),
            Some(valid)
        );
        assert!(parse_sha256_line("not-a-hash  file.zip").is_none());
        assert!(
            validate_github_url("https://api.github.com/repos/guieDSM/Vaelis/releases").is_ok()
        );
        assert!(validate_github_url("https://evil.example/Vaelis.exe").is_err());
        assert!(validate_github_url("http://github.com/guieDSM/Vaelis").is_err());
    }
}
