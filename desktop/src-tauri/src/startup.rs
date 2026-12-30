//! Cross-platform Launch at Startup registration and status inspection.
//!
//! - Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\WhisperLM` plus
//!   `Explorer\StartupApproved\Run` verification so disabled Task Manager items are
//!   reported honestly and cleared when the user turns startup back on.
//! - macOS: `~/Library/LaunchAgents/app.whisperlm.plist` (works cleanly with ad-hoc signed builds).
//! - Linux: `$XDG_CONFIG_HOME/autostart/whisperlm.desktop` (respecting `$APPIMAGE` when bundled).
//!
//! Launches with `--startup` so the app opens silently to the tray & floating bar without
//! popping the main window in the user's face on login.

use crate::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartupStatus {
    pub supported: bool,
    pub installed: bool,
    pub enabled: bool,
    pub blocked_by_os: bool,
    pub detail: String,
}

fn current_launch_path() -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(appimage));
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

/// True when running from an installed location rather than a Cargo build folder (`target/debug` or `target/release`).
pub fn is_installed_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase().replace('\\', "/");
    if lower.contains("/target/debug/")
        || lower.contains("/target/release/")
        || lower.contains("/target/x86_64-")
        || lower.contains("/target/aarch64-")
    {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        return lower.contains(".app/contents/macos/");
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

pub fn format_startup_command(exe: &Path) -> String {
    format!("\"{}\" --startup", exe.display())
}

/// Checks whether a Windows Run command line refers to the same executable path.
#[cfg(any(target_os = "windows", test))]
fn command_matches_exe(cmd: &str, exe: &Path) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    let extracted = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        trimmed.split_whitespace().next().unwrap_or("")
    };
    extracted
        .trim()
        .replace('/', "\\")
        .eq_ignore_ascii_case(&exe.to_string_lossy().replace('/', "\\"))
}

/// Parses the 12-byte `Explorer\StartupApproved\Run` binary value.
/// Byte 0 == 0x02 (or even values in Windows 10/11) means approved/enabled;
/// odd values (such as 0x03 or 0x01) mean disabled in Task Manager / Windows Startup Apps.
#[cfg(any(target_os = "windows", test))]
fn is_startup_approved_disabled(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|&b| b != 0x02 && (b & 1) == 1)
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use crate::err;
    use std::process::Command;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_SZ,
        REG_VALUE_TYPE,
    };

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED_KEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
    const VALUE_NAME: &str = "WhisperLM";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct RegKey(HKEY);
    impl Drop for RegKey {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn read_reg_string(subkey: &str, name: &str) -> Option<String> {
        unsafe {
            let mut key = HKEY::default();
            let sub = wide(subkey);
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut key)
                .is_err()
            {
                return None;
            }
            let _guard = RegKey(key);
            let val_name = wide(name);
            let mut ty = REG_VALUE_TYPE::default();
            let mut bytes = 0u32;
            if RegQueryValueExW(
                key,
                PCWSTR(val_name.as_ptr()),
                None,
                Some(&mut ty),
                None,
                Some(&mut bytes),
            )
            .is_err()
                || bytes < 2
            {
                return None;
            }
            let mut buf = vec![0u8; bytes as usize];
            if RegQueryValueExW(
                key,
                PCWSTR(val_name.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr()),
                Some(&mut bytes),
            )
            .is_err()
            {
                return None;
            }
            let u16s: Vec<u16> = buf[..bytes as usize]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
            Some(String::from_utf16_lossy(&u16s[..end]))
        }
    }

    fn read_reg_binary(subkey: &str, name: &str) -> Option<Vec<u8>> {
        unsafe {
            let mut key = HKEY::default();
            let sub = wide(subkey);
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut key)
                .is_err()
            {
                return None;
            }
            let _guard = RegKey(key);
            let val_name = wide(name);
            let mut ty = REG_VALUE_TYPE::default();
            let mut bytes = 0u32;
            if RegQueryValueExW(
                key,
                PCWSTR(val_name.as_ptr()),
                None,
                Some(&mut ty),
                None,
                Some(&mut bytes),
            )
            .is_err()
                || bytes == 0
            {
                return None;
            }
            let mut buf = vec![0u8; bytes as usize];
            if RegQueryValueExW(
                key,
                PCWSTR(val_name.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr()),
                Some(&mut bytes),
            )
            .is_err()
            {
                return None;
            }
            buf.truncate(bytes as usize);
            Some(buf)
        }
    }

    fn write_reg_string(subkey: &str, name: &str, value: &str) -> Result<()> {
        unsafe {
            let mut key = HKEY::default();
            let sub = wide(subkey);
            RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), &mut key)
                .ok()
                .map_err(err)?;
            let _guard = RegKey(key);
            let val_name = wide(name);
            let data_u16 = wide(value);
            let data_bytes: Vec<u8> = data_u16.iter().flat_map(|w| w.to_le_bytes()).collect();
            RegSetValueExW(
                key,
                PCWSTR(val_name.as_ptr()),
                Some(0),
                REG_SZ,
                Some(&data_bytes),
            )
            .ok()
            .map_err(err)
        }
    }

    fn write_reg_approved_enabled(name: &str) {
        unsafe {
            let mut key = HKEY::default();
            let sub = wide(APPROVED_KEY);
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut key,
            )
            .is_err()
            {
                return;
            }
            let _guard = RegKey(key);
            let val_name = wide(name);
            let enabled_blob: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let _ = RegSetValueExW(
                key,
                PCWSTR(val_name.as_ptr()),
                Some(0),
                REG_BINARY,
                Some(&enabled_blob),
            );
        }
    }

    fn delete_reg_value(subkey: &str, name: &str) -> Result<()> {
        unsafe {
            let mut key = HKEY::default();
            let sub = wide(subkey);
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut key,
            )
            .is_err()
            {
                return Ok(());
            }
            let _guard = RegKey(key);
            let val_name = wide(name);
            let _ = RegDeleteValueW(key, PCWSTR(val_name.as_ptr()));
            Ok(())
        }
    }

    pub fn status(exe: &Path) -> StartupStatus {
        let installed = is_installed_path(exe);
        let entry = read_reg_string(RUN_KEY, VALUE_NAME);
        let blocked = read_reg_binary(APPROVED_KEY, VALUE_NAME)
            .is_some_and(|b| is_startup_approved_disabled(&b));
        match entry {
            Some(cmd) if command_matches_exe(&cmd, exe) => {
                if blocked {
                    StartupStatus {
                        supported: true,
                        installed,
                        enabled: false,
                        blocked_by_os: true,
                        detail: "Disabled in Windows Startup Apps. Click Turn on to re-enable it."
                            .into(),
                    }
                } else {
                    StartupStatus {
                        supported: true,
                        installed,
                        enabled: true,
                        blocked_by_os: false,
                        detail: "Starts silently in the background when you sign in to Windows."
                            .into(),
                    }
                }
            }
            Some(_) => StartupStatus {
                supported: true,
                installed,
                enabled: false,
                blocked_by_os: false,
                detail: "Startup currently points to a different WhisperLM copy. Turn on to update it to this app."
                    .into(),
            },
            None => StartupStatus {
                supported: true,
                installed,
                enabled: false,
                blocked_by_os: false,
                detail: if installed {
                    "Not set to launch at sign-in yet. Turn on so WhisperLM is always ready."
                        .into()
                } else {
                    "Running from a local build folder. Install WhisperLM or turn on to register this copy."
                        .into()
                },
            },
        }
    }

    pub fn set_enabled(exe: &Path, enabled: bool) -> Result<StartupStatus> {
        if enabled {
            write_reg_string(RUN_KEY, VALUE_NAME, &format_startup_command(exe))?;
            write_reg_approved_enabled(VALUE_NAME);
        } else {
            delete_reg_value(RUN_KEY, VALUE_NAME)?;
        }
        Ok(status(exe))
    }

    pub fn open_os_settings() -> Result<()> {
        Command::new("explorer")
            .arg("ms-settings:startupapps")
            .spawn()
            .map(|_| ())
            .map_err(err)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use crate::err;
    use std::fs;
    use std::process::Command;

    const LABEL: &str = "app.whisperlm";

    fn plist_path() -> Result<PathBuf> {
        let home = std::env::var_os("HOME").ok_or("Home directory not found.")?;
        Ok(PathBuf::from(home).join(format!("Library/LaunchAgents/{LABEL}.plist")))
    }

    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    pub fn build_plist(exe: &Path) -> String {
        let escaped = xml_escape(&exe.to_string_lossy());
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" ",
                "\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
                "<plist version=\"1.0\">\n",
                "<dict>\n",
                "  <key>Label</key>\n",
                "  <string>{LABEL}</string>\n",
                "  <key>ProgramArguments</key>\n",
                "  <array>\n",
                "    <string>{exe}</string>\n",
                "    <string>--startup</string>\n",
                "  </array>\n",
                "  <key>RunAtLoad</key>\n",
                "  <true/>\n",
                "  <key>ProcessType</key>\n",
                "  <string>Interactive</string>\n",
                "</dict>\n",
                "</plist>\n"
            ),
            LABEL = LABEL,
            exe = escaped
        )
    }

    pub fn status(exe: &Path) -> StartupStatus {
        let installed = is_installed_path(exe);
        let enabled = plist_path()
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|txt| txt.contains(&xml_escape(&exe.to_string_lossy())));
        StartupStatus {
            supported: true,
            installed,
            enabled,
            blocked_by_os: false,
            detail: if enabled {
                "Starts silently in the background when you log in to your Mac.".into()
            } else {
                "Turn on to launch WhisperLM automatically when you log in.".into()
            },
        }
    }

    pub fn set_enabled(exe: &Path, enabled: bool) -> Result<StartupStatus> {
        let path = plist_path()?;
        if enabled {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            fs::write(&path, build_plist(exe)).map_err(err)?;
        } else if path.exists() {
            fs::remove_file(&path).map_err(err)?;
        }
        Ok(status(exe))
    }

    pub fn open_os_settings() -> Result<()> {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
            .spawn()
            .map(|_| ())
            .map_err(err)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use crate::err;
    use std::fs;

    fn desktop_path() -> Result<PathBuf> {
        let cfg = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".config"))
            })
            .ok_or("Config directory not found.")?;
        Ok(cfg.join("autostart/whisperlm.desktop"))
    }

    fn build_desktop_entry(exe: &Path) -> String {
        format!(
            concat!(
                "[Desktop Entry]\n",
                "Type=Application\n",
                "Name=WhisperLM\n",
                "Comment=Private local voice dictation and meeting notes\n",
                "Exec=\"{exe}\" --startup\n",
                "Terminal=false\n",
                "X-GNOME-Autostart-enabled=true\n"
            ),
            exe = exe.display()
        )
    }

    pub fn status(exe: &Path) -> StartupStatus {
        let installed = is_installed_path(exe);
        let enabled = desktop_path()
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|txt| txt.contains(&exe.to_string_lossy().to_string()));
        StartupStatus {
            supported: true,
            installed,
            enabled,
            blocked_by_os: false,
            detail: if enabled {
                "Starts silently in the background when you sign in.".into()
            } else {
                "Turn on to launch WhisperLM automatically when your desktop starts.".into()
            },
        }
    }

    pub fn set_enabled(exe: &Path, enabled: bool) -> Result<StartupStatus> {
        let path = desktop_path()?;
        if enabled {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            fs::write(&path, build_desktop_entry(exe)).map_err(err)?;
        } else if path.exists() {
            fs::remove_file(&path).map_err(err)?;
        }
        Ok(status(exe))
    }

    pub fn open_os_settings() -> Result<()> {
        Ok(())
    }
}

pub fn current_status() -> StartupStatus {
    match current_launch_path() {
        Ok(exe) => platform::status(&exe),
        Err(e) => StartupStatus {
            supported: false,
            installed: false,
            enabled: false,
            blocked_by_os: false,
            detail: e,
        },
    }
}

#[tauri::command]
pub fn startup_status() -> StartupStatus {
    current_status()
}

#[tauri::command]
pub fn set_startup_enabled(enabled: bool) -> Result<StartupStatus> {
    let exe = current_launch_path()?;
    platform::set_enabled(&exe, enabled)
}

#[tauri::command]
pub fn open_startup_settings() -> Result<()> {
    platform::open_os_settings()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_installed_vs_dev_paths() {
        assert!(!is_installed_path(Path::new(
            r"S:\Coding Projects\WhisperLM\desktop\src-tauri\target\release\whisperlm-desktop.exe"
        )));
        assert!(!is_installed_path(Path::new(
            "/home/dev/whisperlm/desktop/src-tauri/target/debug/whisperlm-desktop"
        )));
        #[cfg(not(target_os = "macos"))]
        assert!(is_installed_path(Path::new(
            r"C:\Users\alice\AppData\Local\WhisperLM\whisperlm-desktop.exe"
        )));
    }

    #[test]
    fn parses_windows_run_command_and_startup_approved_bytes() {
        let exe = Path::new(r"C:\Users\alice\AppData\Local\WhisperLM\whisperlm-desktop.exe");
        let cmd = format_startup_command(exe);
        assert_eq!(
            cmd,
            r#""C:\Users\alice\AppData\Local\WhisperLM\whisperlm-desktop.exe" --startup"#
        );
        assert!(command_matches_exe(&cmd, exe));
        assert!(!command_matches_exe(
            r#""C:\Users\alice\AppData\Local\Programs\WhisperLM\WhisperLM.exe" --startup"#,
            exe
        ));

        assert!(!is_startup_approved_disabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_startup_approved_disabled(&[0x03, 0, 0, 0, 0x10, 0x20, 0, 0, 0, 0, 0, 0]));
        assert!(is_startup_approved_disabled(&[0x01, 0, 0, 0]));
        assert!(!is_startup_approved_disabled(&[]));
    }
}
