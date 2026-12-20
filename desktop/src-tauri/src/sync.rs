use crate::{err, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

const BACKUP_FILE: &str = "whisperlm_backup.json";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudDrive {
    pub provider: String,
    pub name: String,
    pub path: String,
    pub has_backup: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupNote {
    pub id: String,
    pub date: i64,
    pub text: String,
    pub seconds: f64,
    pub meeting: bool,
    pub model: String,
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub video: Option<bool>,
    #[serde(default)]
    pub app: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupBundle {
    pub version: u32,
    pub updated_at: i64,
    #[serde(default)]
    pub notes: Vec<BackupNote>,
    #[serde(default)]
    pub words: Vec<String>,
    #[serde(default)]
    pub ignored: Vec<String>,
}

fn user_home() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

pub fn detect_drives() -> Vec<CloudDrive> {
    let mut candidates: Vec<(&str, &str, PathBuf)> = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'D'..=b'Z' {
            let ch = letter as char;
            let gd = PathBuf::from(format!("{ch}:\\My Drive"));
            if gd.is_dir() {
                candidates.push(("google_drive", "Google Drive", gd));
            }
        }
        for var in ["OneDriveConsumer", "OneDrive", "OneDriveCommercial"] {
            if let Some(val) = std::env::var_os(var) {
                let p = PathBuf::from(val);
                if p.is_dir() {
                    candidates.push(("onedrive", "OneDrive", p));
                }
            }
        }
    }
    if let Some(home) = user_home() {
        for rel in ["Google Drive/My Drive", "Google Drive", "My Drive"] {
            candidates.push(("google_drive", "Google Drive", home.join(rel)));
        }
        candidates.push(("onedrive", "OneDrive", home.join("OneDrive")));
        candidates.push(("dropbox", "Dropbox", home.join("Dropbox")));
        candidates.push(("icloud", "iCloud Drive", home.join("iCloudDrive")));
        #[cfg(target_os = "macos")]
        {
            candidates.push((
                "icloud",
                "iCloud Drive",
                home.join("Library/Mobile Documents/com~apple~CloudDocs"),
            ));
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (provider, name, root) in candidates {
        if !root.is_dir() {
            continue;
        }
        let Ok(resolved) = fs::canonicalize(&root) else {
            continue;
        };
        let key = resolved.to_string_lossy().to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let backup_dir = resolved.join("WhisperLM");
        let has_backup = backup_dir.join(BACKUP_FILE).is_file();
        out.push(CloudDrive {
            provider: provider.to_owned(),
            name: name.to_owned(),
            path: backup_dir.to_string_lossy().to_string(),
            has_backup,
        });
    }
    out
}

pub fn merge_bundles(local: BackupBundle, remote: Option<BackupBundle>) -> BackupBundle {
    let mut note_map: HashMap<String, BackupNote> = HashMap::new();
    if let Some(rem) = &remote {
        for n in &rem.notes {
            note_map.insert(n.id.clone(), n.clone());
        }
    }
    for n in local.notes {
        note_map.insert(n.id.clone(), n);
    }
    let mut notes: Vec<BackupNote> = note_map.into_values().collect();
    notes.sort_by(|a, b| b.date.cmp(&a.date));

    let mut seen_words = HashSet::new();
    let mut words = Vec::new();
    for w in local
        .words
        .into_iter()
        .chain(remote.as_ref().into_iter().flat_map(|r| r.words.clone()))
    {
        let clean = w.trim().to_owned();
        if !clean.is_empty() && seen_words.insert(clean.to_ascii_lowercase()) {
            words.push(clean);
        }
    }

    let mut seen_ign = HashSet::new();
    let mut ignored = Vec::new();
    for w in local
        .ignored
        .into_iter()
        .chain(remote.as_ref().into_iter().flat_map(|r| r.ignored.clone()))
    {
        let clean = w.trim().to_owned();
        if !clean.is_empty() && seen_ign.insert(clean.to_ascii_lowercase()) {
            ignored.push(clean);
        }
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);

    BackupBundle {
        version: 2,
        updated_at: now,
        notes,
        words,
        ignored,
    }
}

#[tauri::command]
pub async fn choose_backup_folder() -> Result<Option<String>> {
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_title("Choose WhisperLM backup folder")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    Ok(Some(folder.path().to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn sync_backup(folder: String, local: BackupBundle) -> Result<BackupBundle> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(folder.trim());
        if dir.as_os_str().is_empty() {
            return Err("Choose a backup folder first.".into());
        }
        fs::create_dir_all(&dir).map_err(err)?;
        let target = dir.join(BACKUP_FILE);
        let remote = fs::read_to_string(&target)
            .ok()
            .and_then(|txt| serde_json::from_str::<BackupBundle>(&txt).ok());
        let merged = merge_bundles(local, remote);
        let tmp = dir.join(format!("{BACKUP_FILE}.tmp"));
        let json = serde_json::to_string_pretty(&merged).map_err(err)?;
        fs::write(&tmp, json).map_err(err)?;
        fs::rename(&tmp, &target).map_err(err)?;
        Ok(merged)
    })
    .await
    .map_err(err)?
}

fn legacy_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("WhisperLM"))
            .filter(|p| p.is_dir())
    }
    #[cfg(not(windows))]
    {
        user_home()
            .map(|p| p.join(".whisper_lm"))
            .filter(|p| p.is_dir())
    }
}

pub fn legacy_data_available() -> bool {
    legacy_root().is_some_and(|root| {
        root.join("config.json").is_file() || root.join("history/dictations.jsonl").is_file()
    })
}

fn parse_iso_millis(s: &str) -> Option<i64> {
    // Parse "YYYY-MM-DDTHH:MM:SS" into approximate epoch ms without pulling chrono.
    let bytes = s.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let y: i64 = s.get(0..4)?.parse().ok()?;
    let m: i64 = s.get(5..7)?.parse().ok()?;
    let d: i64 = s.get(8..10)?.parse().ok()?;
    let hh: i64 = s.get(11..13)?.parse().ok()?;
    let mm: i64 = s.get(14..16)?.parse().ok()?;
    let ss: i64 = s.get(17..19)?.parse().ok()?;
    // Howard Hinnant civil-from-days inverse
    let yr = if m <= 2 { y - 1 } else { y };
    let era = if yr >= 0 { yr } else { yr - 399 } / 400;
    let yoe = yr - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + hh * 3600 + mm * 60 + ss) * 1000)
}

fn parse_legacy_root(root: &Path) -> BackupBundle {
    let mut words = Vec::new();
    let mut ignored = Vec::new();
    if let Ok(raw) = fs::read_to_string(root.join("config.json")) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
            for field in ["custom_dictionary", "auto_dictionary"] {
                if let Some(arr) = json[field].as_array() {
                    for v in arr {
                        if let Some(s) = v.as_str() {
                            words.push(s.to_owned());
                        }
                    }
                }
            }
            if let Some(arr) = json["auto_dictionary_dismissed"].as_array() {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        ignored.push(s.to_owned());
                    }
                }
            }
        }
    }
    let mut notes = Vec::new();
    if let Ok(lines) = fs::read_to_string(root.join("history/dictations.jsonl")) {
        for (idx, line) in lines.lines().enumerate() {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let text = v["cleaned_text"]
                .as_str()
                .or_else(|| v["text"].as_str())
                .or_else(|| v["raw_text"].as_str())
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                continue;
            }
            let raw = v["raw_text"]
                .as_str()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty() && s != text);
            let seconds = v["duration_s"].as_f64().unwrap_or(0.0);
            let date = v["created_at"]
                .as_str()
                .and_then(parse_iso_millis)
                .or_else(|| v["created_at"].as_f64().map(|s| (s * 1000.0) as i64))
                .unwrap_or(1_700_000_000_000 + idx as i64 * 1000);
            let id = v["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| format!("legacy-{s}"))
                .unwrap_or_else(|| format!("legacy-{date:013}-{idx:06}"));
            let app = v["app_name"]
                .as_str()
                .map(crate::capture::friendly_app)
                .filter(|s| !s.is_empty());
            notes.push(BackupNote {
                id,
                date,
                text: text.to_owned(),
                seconds,
                meeting: false,
                model: "Whisper Large v3 Turbo (Imported)".into(),
                raw,
                summary: None,
                video: None,
                app,
            });
        }
    }
    merge_bundles(
        BackupBundle {
            version: 2,
            updated_at: 0,
            notes,
            words,
            ignored,
        },
        None,
    )
}

#[tauri::command]
pub async fn import_legacy_data() -> Result<BackupBundle> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = legacy_root().ok_or("No existing WhisperLM data folder was found.")?;
        Ok(parse_legacy_root(&root))
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_deduplicates_notes_and_words() {
        let a = BackupBundle {
            version: 2,
            updated_at: 10,
            notes: vec![BackupNote {
                id: "1".into(),
                date: 200,
                text: "Local".into(),
                seconds: 4.0,
                meeting: false,
                model: "tiny".into(),
                ..Default::default()
            }],
            words: vec!["WhisperLM".into(), "Tauri".into()],
            ignored: vec!["um".into()],
        };
        let b = BackupBundle {
            version: 2,
            updated_at: 5,
            notes: vec![
                BackupNote {
                    id: "1".into(),
                    date: 100,
                    text: "Older".into(),
                    seconds: 4.0,
                    meeting: false,
                    model: "tiny".into(),
                    ..Default::default()
                },
                BackupNote {
                    id: "2".into(),
                    date: 300,
                    text: "Remote".into(),
                    seconds: 8.0,
                    meeting: true,
                    model: "small".into(),
                    ..Default::default()
                },
            ],
            words: vec!["whisperlm".into(), "Rust".into()],
            ignored: vec![],
        };
        let merged = merge_bundles(a, Some(b));
        assert_eq!(merged.notes.len(), 2);
        assert_eq!(merged.notes[0].id, "2");
        assert_eq!(merged.notes[1].text, "Local");
        assert_eq!(merged.words, vec!["WhisperLM", "Tauri", "Rust"]);
    }
}
