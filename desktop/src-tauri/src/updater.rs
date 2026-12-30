//! In-app GitHub Releases updater: checks on launch & periodically, streams verified downloads,
//! and triggers a clean in-place passive upgrade (`/P /UPDATE /R`) on Windows or opens the
//! downloaded bundle on macOS/Linux.

use crate::{err, Result};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::Command,
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

pub const RELEASE_REPO: &str = "sha-git-dev/whisper-lm";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

static UPDATING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub version: String,
    pub tag_name: String,
    pub release_notes: String,
    pub asset_name: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub html_url: String,
    pub can_auto_install: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p.trim().to_ascii_lowercase())),
        None => (trimmed, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedVersion {
        major,
        minor,
        patch,
        pre: pre.filter(|s| !s.is_empty()),
    })
}

/// Returns true when `remote` is strictly newer than `current` (with stable > prerelease).
pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let (Some(r), Some(c)) = (parse_version(remote), parse_version(current)) else {
        return false;
    };
    let r_core = (r.major, r.minor, r.patch);
    let c_core = (c.major, c.minor, c.patch);
    if r_core != c_core {
        return r_core > c_core;
    }
    match (r.pre, c.pre) {
        (None, Some(_)) => true,  // e.g. 0.3.0 > 0.3.0-preview.7
        (Some(_), None) => false, // never downgrade stable to prerelease
        (None, None) => false,
        (Some(rp), Some(cp)) => rp > cp,
    }
}

fn is_trusted_download_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://github.com/")
        || lower.starts_with("https://objects.githubusercontent.com/")
        || lower.starts_with("https://release-assets.githubusercontent.com/")
}

fn is_trusted_release_page(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://github.com/sha-git-dev/whisper-lm")
        || lower.starts_with("https://github.com/sharif-git-dev/whisper-lm")
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn pick_asset_for<'a>(
    assets: &'a [GhAsset],
    os: &str,
    arch: &str,
    is_appimage: bool,
) -> Option<(&'a GhAsset, bool)> {
    let valid = |a: &&GhAsset| is_trusted_download_url(&a.browser_download_url);
    match os {
        "windows" => {
            let best = assets
                .iter()
                .filter(valid)
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("setup")
                })
                .or_else(|| {
                    assets
                        .iter()
                        .filter(valid)
                        .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
                })?;
            Some((best, true))
        }
        "macos" => {
            let want_arm = arch == "aarch64";
            let best = assets
                .iter()
                .filter(valid)
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    if !n.ends_with(".dmg") {
                        return false;
                    }
                    if want_arm {
                        n.contains("apple") || n.contains("aarch64") || n.contains("arm64")
                    } else {
                        n.contains("intel") || n.contains("x64") || n.contains("x86_64")
                    }
                })
                .or_else(|| {
                    assets
                        .iter()
                        .filter(valid)
                        .find(|a| a.name.to_ascii_lowercase().ends_with(".dmg"))
                })?;
            Some((best, false))
        }
        "linux" => {
            let primary_ext = if is_appimage { ".appimage" } else { ".deb" };
            let fallback_ext = if is_appimage { ".deb" } else { ".appimage" };
            let best = assets
                .iter()
                .filter(valid)
                .find(|a| a.name.to_ascii_lowercase().ends_with(primary_ext))
                .or_else(|| {
                    assets
                        .iter()
                        .filter(valid)
                        .find(|a| a.name.to_ascii_lowercase().ends_with(fallback_ext))
                })?;
            Some((best, false))
        }
        _ => None,
    }
}

fn parse_release(release: GhRelease, current: &str, os: &str, arch: &str) -> Option<UpdateInfo> {
    if release.draft || release.prerelease {
        return None;
    }
    let clean_ver = release.tag_name.trim().trim_start_matches(['v', 'V']).to_owned();
    if !is_newer_version(&clean_ver, current) {
        return None;
    }
    let is_appimage = std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty());
    let (asset, can_auto_install) = pick_asset_for(&release.assets, os, arch, is_appimage)?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:").or_else(|| d.strip_prefix("SHA256:")))
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let html_url = if is_trusted_release_page(&release.html_url) {
        release.html_url
    } else {
        format!("https://github.com/{RELEASE_REPO}/releases/latest")
    };
    Some(UpdateInfo {
        current_version: current.to_owned(),
        version: clean_ver,
        tag_name: release.tag_name,
        release_notes: release.body.trim().chars().take(1200).collect(),
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        size_bytes: asset.size,
        sha256,
        html_url,
        can_auto_install,
    })
}

fn http_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .user_agent(format!("WhisperLM/{CURRENT_VERSION}"))
        .https_only(true)
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(err)
}

pub fn check_latest_sync() -> Result<Option<UpdateInfo>> {
    let url = format!("https://api.github.com/repos/{RELEASE_REPO}/releases/latest");
    let resp = http_client(12)?
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|_| "Could not reach GitHub Releases. Check your internet connection.")?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("Update check failed ({}).", resp.status()));
    }
    let release: GhRelease = resp
        .json()
        .map_err(|_| "Unexpected response from GitHub Releases.")?;
    Ok(parse_release(
        release,
        CURRENT_VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
    ))
}

#[tauri::command]
pub fn app_version() -> String {
    CURRENT_VERSION.to_owned()
}

#[tauri::command]
pub async fn check_for_update() -> Result<Option<UpdateInfo>> {
    tauri::async_runtime::spawn_blocking(check_latest_sync)
        .await
        .map_err(err)?
}

fn safe_asset_filename(name: &str) -> Result<String> {
    let raw = name.trim();
    if raw.is_empty()
        || raw.contains("..")
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains(':')
    {
        return Err("Invalid update file name.".into());
    }
    Ok(raw.to_owned())
}

fn download_asset(app: &AppHandle, info: &UpdateInfo) -> Result<PathBuf> {
    if !is_trusted_download_url(&info.download_url) {
        return Err("Refused to download update from an untrusted URL.".into());
    }
    let filename = safe_asset_filename(&info.asset_name)?;
    let dir = std::env::temp_dir().join("WhisperLM-Update");
    fs::create_dir_all(&dir).map_err(err)?;
    let dest = dir.join(&filename);
    let tmp = dir.join(format!("{filename}.part"));

    let mut resp = http_client(600)?
        .get(&info.download_url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Failed to download the update installer. Check your connection.")?;

    let total = resp.content_length().unwrap_or(info.size_bytes);
    let mut out = fs::File::create(&tmp).map_err(err)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut received: u64 = 0;
    let mut last_pct: u64 = 0;

    loop {
        let n = resp.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(err)?;
        hasher.update(&buf[..n]);
        received += n as u64;
        if total > 0 {
            let pct = ((received * 100) / total).min(99);
            if pct != last_pct {
                last_pct = pct;
                let _ = app.emit("update-progress", pct);
            }
        }
    }
    out.sync_all().map_err(err)?;
    drop(out);

    if !info.sha256.is_empty() {
        let actual = format!("{:x}", hasher.finalize());
        if actual != info.sha256.to_ascii_lowercase() {
            let _ = fs::remove_file(&tmp);
            return Err("Downloaded update failed SHA-256 verification.".into());
        }
    }

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest).map_err(err)?;
    let _ = app.emit("update-progress", 100u64);
    Ok(dest)
}

#[tauri::command]
pub async fn install_update(app: AppHandle, info: UpdateInfo) -> Result<String> {
    let app_clone = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<(String, bool)> {
        let _lock = UPDATING
            .try_lock()
            .map_err(|_| "An update download is already in progress.")?;
        let installer = download_asset(&app_clone, &info)?;

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            let installed = std::env::current_exe()
                .ok()
                .is_some_and(|p| crate::startup::is_installed_path(&p));
            let mut cmd = Command::new(&installer);
            if installed {
                // Tauri NSIS passive upgrade with automatic relaunch on completion.
                cmd.args(["/P", "/UPDATE", "/R"]);
            }
            cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
                .spawn()
                .map_err(err)?;
            Ok(("relaunching".to_owned(), true))
        }

        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(&installer).spawn().map_err(err)?;
            Ok((
                format!(
                    "Opened {}. Drag WhisperLM into Applications to finish updating.",
                    info.asset_name
                ),
                false,
            ))
        }

        #[cfg(target_os = "linux")]
        {
            if let Some(parent) = installer.parent() {
                let _ = Command::new("xdg-open").arg(parent).spawn();
            }
            Ok((
                format!("Downloaded {} to your temp folder.", info.asset_name),
                false,
            ))
        }
    })
    .await
    .map_err(err)??;

    if result.1 {
        let exit_app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            crate::caret::hide();
            crate::audio::restore_mute();
            crate::servers::stop_all();
            exit_app.exit(0);
        });
    }
    Ok(result.0)
}

#[tauri::command]
pub fn open_release_page(url: String) -> Result<()> {
    if !is_trusted_release_page(&url) {
        return Err("Unsupported release URL.".into());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer").arg(&url).spawn().map_err(err)?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(&url).spawn().map_err(err)?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open").arg(&url).spawn().map_err(err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_and_prerelease_cleanly() {
        assert!(is_newer_version("0.3.1", "0.3.0"));
        assert!(is_newer_version("v0.4.0", "0.3.9"));
        assert!(is_newer_version("0.3.0", "0.3.0-preview.7"));
        assert!(!is_newer_version("0.3.0", "0.3.0"));
        assert!(!is_newer_version("0.2.5", "0.3.0"));
        assert!(!is_newer_version("0.3.0-preview.8", "0.3.0"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
    }

    #[test]
    fn picks_right_platform_asset_and_parses_sha256() {
        let release = GhRelease {
            tag_name: "v0.3.1".into(),
            body: "Faster dictation and bug fixes.".into(),
            html_url: "https://github.com/sha-git-dev/whisper-lm/releases/tag/v0.3.1".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                GhAsset {
                    name: "WhisperLM-Setup.exe".into(),
                    browser_download_url:
                        "https://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Setup.exe"
                            .into(),
                    size: 25_000_000,
                    digest: Some("sha256:ABCDEF0123456789".into()),
                },
                GhAsset {
                    name: "WhisperLM-Mac-Apple-chip.dmg".into(),
                    browser_download_url:
                        "https://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Mac-Apple-chip.dmg"
                            .into(),
                    size: 30_000_000,
                    digest: None,
                },
                GhAsset {
                    name: "WhisperLM-Mac-Intel.dmg".into(),
                    browser_download_url:
                        "https://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Mac-Intel.dmg"
                            .into(),
                    size: 31_000_000,
                    digest: None,
                },
                GhAsset {
                    name: "WhisperLM-Linux.deb".into(),
                    browser_download_url:
                        "https://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Linux.deb"
                            .into(),
                    size: 28_000_000,
                    digest: None,
                },
            ],
        };

        let win = parse_release(
            GhRelease {
                tag_name: release.tag_name.clone(),
                body: release.body.clone(),
                html_url: release.html_url.clone(),
                draft: false,
                prerelease: false,
                assets: release.assets.iter().map(|a| GhAsset {
                    name: a.name.clone(),
                    browser_download_url: a.browser_download_url.clone(),
                    size: a.size,
                    digest: a.digest.clone(),
                }).collect(),
            },
            "0.3.0",
            "windows",
            "x86_64",
        )
        .unwrap();
        assert_eq!(win.asset_name, "WhisperLM-Setup.exe");
        assert_eq!(win.sha256, "abcdef0123456789");
        assert!(win.can_auto_install);

        let mac_arm = parse_release(
            GhRelease {
                tag_name: release.tag_name.clone(),
                body: release.body.clone(),
                html_url: release.html_url.clone(),
                draft: false,
                prerelease: false,
                assets: release.assets.iter().map(|a| GhAsset {
                    name: a.name.clone(),
                    browser_download_url: a.browser_download_url.clone(),
                    size: a.size,
                    digest: a.digest.clone(),
                }).collect(),
            },
            "0.3.0",
            "macos",
            "aarch64",
        )
        .unwrap();
        assert_eq!(mac_arm.asset_name, "WhisperLM-Mac-Apple-chip.dmg");
        assert!(!mac_arm.can_auto_install);

        let linux = parse_release(release, "0.3.0", "linux", "x86_64").unwrap();
        assert_eq!(linux.asset_name, "WhisperLM-Linux.deb");
    }

    #[test]
    fn rejects_untrusted_urls_and_path_traversal() {
        assert!(is_trusted_download_url("https://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Setup.exe"));
        assert!(!is_trusted_download_url("http://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Setup.exe"));
        assert!(!is_trusted_download_url("https://evil.example.com/WhisperLM-Setup.exe"));
        assert!(safe_asset_filename("../evil.exe").is_err());
        assert_eq!(safe_asset_filename("WhisperLM-Setup.exe").unwrap(), "WhisperLM-Setup.exe");
    }
}
