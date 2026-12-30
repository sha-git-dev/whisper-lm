//! One-time, read-only migration from the `app.whisperlm.preview` data directory
//! to the live `app.whisperlm` directory before WebView initializes.
//!
//! Large models and meeting recordings are hard-linked when possible (instant, zero
//! extra disk space) with a copy fallback across filesystems. The old preview folder
//! is never modified or deleted.

use std::{
    fs,
    path::{Path, PathBuf},
};

const OLD_ID: &str = "app.whisperlm.preview";
const NEW_ID: &str = "app.whisperlm";
const MARKER: &str = ".migrated-from-preview";

fn local_data_parent() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Library/Application Support"))
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".local/share"))
            })
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if ty.is_file() && !to.exists() {
            let _ = fs::copy(&from, &to);
        }
    }
    Ok(())
}

fn link_or_copy(src: &Path, dst: &Path) {
    if dst.exists() {
        return;
    }
    if fs::hard_link(src, dst).is_err() {
        let _ = fs::copy(src, dst);
    }
}

fn preview_lock_busy(old_dir: &Path) -> bool {
    let lock_path = old_dir.join("preview.lock");
    if !lock_path.is_file() {
        return false;
    }
    let Ok(file) = fs::OpenOptions::new().write(true).open(&lock_path) else {
        return false;
    };
    let busy = fs2::FileExt::try_lock_exclusive(&file).is_err();
    if !busy {
        let _ = fs2::FileExt::unlock(&file);
    }
    busy
}

fn migrate_dirs(old_dir: &Path, new_dir: &Path) -> bool {
    if !old_dir.is_dir() {
        return false;
    }
    let marker = new_dir.join(MARKER);
    if marker.is_file() {
        return false;
    }
    if fs::create_dir_all(new_dir).is_err() {
        return false;
    }

    let mut webview_deferred = false;
    if let Ok(entries) = fs::read_dir(old_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str == "preview.lock" || name_str == "whisperlm.lock" || name_str == MARKER {
                continue;
            }
            let src = entry.path();
            let dst = new_dir.join(&name);
            if src.is_file() {
                // Skip half-finished downloads.
                if src.extension().and_then(|e| e.to_str()) == Some("part") {
                    continue;
                }
                link_or_copy(&src, &dst);
            } else if src.is_dir() {
                if name_str == "EBWebView" && preview_lock_busy(old_dir) {
                    webview_deferred = true;
                    continue;
                }
                if !dst.exists() {
                    let _ = copy_dir_recursive(&src, &dst);
                }
            }
        }
    }

    if !webview_deferred {
        let _ = fs::write(marker, b"1\n");
    }
    true
}

/// Migrates data from `app.whisperlm.preview` to `app.whisperlm` once on first live start.
/// Must be called before `tauri::Builder::default()` creates the WebView profile.
pub fn migrate_preview_if_needed() {
    let Some(base) = local_data_parent() else {
        return;
    };
    let old_dir = base.join(OLD_ID);
    let new_dir = base.join(NEW_ID);
    let _ = migrate_dirs(&old_dir, &new_dir);

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let old_wk = home.join("Library/WebKit").join(OLD_ID);
        let new_wk = home.join("Library/WebKit").join(NEW_ID);
        if old_wk.is_dir() && !new_wk.exists() {
            let _ = copy_dir_recursive(&old_wk, &new_wk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_models_recordings_and_profile_once() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join(OLD_ID);
        let new = root.path().join(NEW_ID);
        fs::create_dir_all(old.join("EBWebView/Default")).unwrap();
        fs::write(old.join("ggml-tiny.bin"), b"model-bytes").unwrap();
        fs::write(old.join("clip.wav"), b"wav-bytes").unwrap();
        fs::write(old.join("partial.part"), b"skip").unwrap();
        fs::write(old.join("preview.lock"), b"").unwrap();
        fs::write(old.join("EBWebView/Default/Prefs"), b"prefs").unwrap();

        assert!(migrate_dirs(&old, &new));
        assert_eq!(fs::read(new.join("ggml-tiny.bin")).unwrap(), b"model-bytes");
        assert_eq!(fs::read(new.join("clip.wav")).unwrap(), b"wav-bytes");
        assert_eq!(
            fs::read(new.join("EBWebView/Default/Prefs")).unwrap(),
            b"prefs"
        );
        assert!(!new.join("partial.part").exists());
        assert!(!new.join("preview.lock").exists());
        assert!(new.join(MARKER).is_file());
        // Second call is a fast no-op.
        assert!(!migrate_dirs(&old, &new));
        // Original preview data remains untouched.
        assert!(old.join("ggml-tiny.bin").is_file());
    }
}
