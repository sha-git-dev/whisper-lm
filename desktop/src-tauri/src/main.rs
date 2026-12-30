#![cfg_attr(not(test), windows_subsystem = "windows")]
mod audio;
mod capture;
mod caret;
mod dock;
mod engines;
mod hotkeys;
#[cfg(windows)]
mod instance;
#[cfg(target_os = "linux")]
mod linux;
mod live;
#[cfg(target_os = "macos")]
mod mac;
mod migrate;
mod models;
mod servers;
mod startup;
mod sync;
mod updater;

use serde::Serialize;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex},
};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    AppHandle, Emitter, Manager,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

type Result<T> = std::result::Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn data(app: &AppHandle) -> Result<PathBuf> {
    let path = app.path().app_local_data_dir().map_err(err)?;
    fs::create_dir_all(&path).map_err(err)?;
    Ok(path)
}

struct StagedClip {
    samples: Arc<Vec<f32>>,
    video_temp: Option<PathBuf>,
    live: live::LiveSummary,
}

static CLIP: Mutex<Option<StagedClip>> = Mutex::new(None);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StagedInfo {
    seconds: f64,
    has_video: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pre_transcribed: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    already_typed: String,
}

fn clear_staged_locked(slot: &mut Option<StagedClip>) {
    if let Some(old) = slot.take() {
        if let Some(v) = old.video_temp {
            let _ = fs::remove_file(v);
        }
    }
}

fn stage(
    samples: Vec<f32>,
    video_temp: Option<PathBuf>,
    live: live::LiveSummary,
) -> Result<StagedInfo> {
    if samples.len() < 4000
        || samples.iter().any(|v| !v.is_finite())
        || !samples.iter().any(|v| v.abs() > 0.0005)
    {
        if let Some(v) = video_temp {
            let _ = fs::remove_file(v);
        }
        return Err("No audible speech. Check the microphone and try again.".into());
    }
    let seconds = samples.len() as f64 / 16000.;
    let has_video = video_temp.as_ref().is_some_and(|p| p.is_file());
    let pre_transcribed = live.pre_transcribed.clone();
    let already_typed = live.already_typed.clone();
    let mut guard = CLIP.lock().map_err(err)?;
    clear_staged_locked(&mut guard);
    *guard = Some(StagedClip {
        samples: Arc::new(samples),
        video_temp,
        live,
    });
    Ok(StagedInfo {
        seconds,
        has_video,
        pre_transcribed,
        already_typed,
    })
}

fn clip_snapshot() -> Result<(Arc<Vec<f32>>, live::LiveSummary)> {
    CLIP.lock()
        .map_err(err)?
        .as_ref()
        .map(|c| (c.samples.clone(), c.live.clone()))
        .ok_or_else(|| "Record or import audio first.".into())
}

#[tauri::command]
async fn finish() -> Result<StagedInfo> {
    tauri::async_runtime::spawn_blocking(|| {
        let captured = audio::stop()?;
        stage(captured.samples, captured.video_temp, captured.live)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn import_wav() -> Result<Option<StagedInfo>> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .add_filter(
            "Audio & Video",
            &[
                "wav", "mp4", "mov", "webm", "mkv", "mp3", "m4a", "aac", "aiff", "flac", "ogg",
            ],
        )
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        let (samples, video_temp) = audio::read_media_file(file.path())?;
        stage(samples, video_temp, live::LiveSummary::default()).map(Some)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
fn discard() -> Result<()> {
    let mut guard = CLIP.lock().map_err(err)?;
    clear_staged_locked(&mut guard);
    Ok(())
}

#[tauri::command]
async fn transcribe(
    app: AppHandle,
    model: String,
    language: String,
    arabic_mode: Option<String>,
    words: Vec<String>,
    api_key: Option<String>,
    groq_key: Option<String>,
    custom_api: Option<engines::CustomApiConfig>,
    allow_upload: bool,
) -> Result<String> {
    if !matches!(language.as_str(), "en" | "ar" | "auto") {
        return Err("Unsupported language.".into());
    }
    let (samples, live_summary) = clip_snapshot()?;
    let ar_mode = arabic_mode.unwrap_or_else(|| "arabic_script".into());
    let key = api_key.or(groq_key).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let run_transcribe = |audio_slice: &[f32], extra_context: &str| -> Result<String> {
            match model.as_str() {
                "gemini" | "openai" | "groq" | "groq-large" | "custom" => {
                    if !allow_upload {
                        return Err("Approve this upload first.".into());
                    }
                    engines::hosted(
                        &model,
                        audio::encode(audio_slice)?,
                        &key,
                        &language,
                        &words,
                        custom_api.as_ref(),
                    )
                }
                "vulkan" | "vulkan-large" => {
                    if extra_context.is_empty() {
                        engines::vulkan(&model, audio_slice, &language, &ar_mode, &words)
                    } else {
                        let base = models::build_whisper_prompt(&language, &ar_mode, &words);
                        let tail_ctx: String = extra_context
                            .chars()
                            .rev()
                            .take(180)
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect();
                        let prompt = format!("{base} {tail_ctx}");
                        let wav = audio::encode(audio_slice)?;
                        if let Some(mp) = servers::vulkan_model_path(&model) {
                            servers::transcribe_via_vulkan_server(&mp, wav, &language, &prompt)
                        } else {
                            engines::vulkan(&model, audio_slice, &language, &ar_mode, &words)
                        }
                    }
                }
                _ => {
                    let base = models::build_whisper_prompt(&language, &ar_mode, &words);
                    let prompt = if extra_context.is_empty() {
                        base
                    } else {
                        let tail_ctx: String = extra_context
                            .chars()
                            .rev()
                            .take(180)
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect();
                        format!("{base} {tail_ctx}")
                    };
                    models::local(&data(&app)?, &model, audio_slice, &language, &prompt)
                }
            }
        };

        let is_hosted = matches!(
            model.as_str(),
            "gemini" | "openai" | "groq" | "groq-large" | "custom"
        );
        let text = if !is_hosted
            && live_summary.consumed_samples > 0
            && !live_summary.pre_transcribed.is_empty()
        {
            let tail_start = live_summary.consumed_samples.min(samples.len());
            let tail = &samples[tail_start..];
            let has_tail_speech =
                tail.len() >= 2400 && tail.iter().any(|v| v.abs() > 0.002);
            if has_tail_speech {
                match run_transcribe(tail, &live_summary.pre_transcribed) {
                    Ok(t) => live::join_transcript_parts(&live_summary.pre_transcribed, &t),
                    Err(_) => run_transcribe(&samples, "")?,
                }
            } else {
                live_summary.pre_transcribed.clone()
            }
        } else {
            run_transcribe(&samples, "")?
        };

        if text.trim().is_empty() {
            return Err("No speech detected. Try a different language or model.".into());
        }
        Ok(text)
    })
    .await
    .map_err(err)?
}

fn validate_id(id: &str) -> Result<()> {
    if id.len() != 36 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("Invalid recording ID.".into());
    }
    Ok(())
}

fn recording_wav(app: &AppHandle, id: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(data(app)?.join(format!("{id}.wav")))
}

fn recording_mp4(app: &AppHandle, id: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(data(app)?.join(format!("{id}.mp4")))
}

#[tauri::command]
async fn save_recording(app: AppHandle, id: String) -> Result<bool> {
    let wav_path = recording_wav(&app, &id)?;
    let mp4_path = recording_mp4(&app, &id)?;
    let (samples, video_temp) = {
        let mut guard = CLIP.lock().map_err(err)?;
        let staged = guard
            .as_mut()
            .ok_or_else(|| "Record or import audio first.".to_owned())?;
        (staged.samples.clone(), staged.video_temp.take())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let wav = audio::encode(&samples)?;
        fs::write(&wav_path, wav).map_err(err)?;
        if let Some(vid) = video_temp {
            let ext = vid
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "mp4" | "mov") && audio::mux_video_with_audio(&vid, &wav_path, &mp4_path)? {
                return Ok(true);
            }
            if fs::rename(&vid, &mp4_path).is_ok() || fs::copy(&vid, &mp4_path).is_ok() {
                let _ = fs::remove_file(&vid);
                return Ok(true);
            }
        }
        Ok(false)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn playback(app: AppHandle, id: String) -> Result<tauri::ipc::Response> {
    let path = recording_wav(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        fs::read(path).map(tauri::ipc::Response::new).map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn playback_video(app: AppHandle, id: String) -> Result<tauri::ipc::Response> {
    let path = recording_mp4(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        fs::read(path).map(tauri::ipc::Response::new).map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn waveform(app: AppHandle, id: String) -> Result<Vec<f32>> {
    let path = recording_wav(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || audio::waveform_peaks(&path, 88))
        .await
        .map_err(err)?
}

#[tauri::command]
fn reveal_recording(app: AppHandle, id: String) -> Result<()> {
    let mp4 = recording_mp4(&app, &id)?;
    let wav = recording_wav(&app, &id)?;
    let target = if mp4.is_file() { mp4 } else { wav };
    if !target.is_file() {
        return Err("Recording file was not found on disk.".into());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", target.display()))
            .spawn()
            .map_err(err)?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R"])
            .arg(&target)
            .spawn()
            .map_err(err)?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(parent) = target.parent() {
            Command::new("xdg-open").arg(parent).spawn().map_err(err)?;
        }
    }
    Ok(())
}

#[tauri::command]
fn remove_audio(app: AppHandle, id: String) -> Result<()> {
    for path in [recording_wav(&app, &id)?, recording_mp4(&app, &id)?] {
        match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(err(e)),
            _ => {}
        }
    }
    Ok(())
}

#[tauri::command]
fn copy_text(text: String) -> Result<()> {
    #[cfg(target_os = "linux")]
    return linux::copy(&text);
    #[cfg(not(target_os = "linux"))]
    arboard::Clipboard::new()
        .map_err(err)?
        .set_text(text)
        .map_err(err)
}

/// macOS asks people to allow each of these by hand. Windows doesn't, so it answers null.
#[tauri::command]
fn permissions() -> serde_json::Value {
    #[cfg(target_os = "macos")]
    return mac::permissions();
    #[cfg(not(target_os = "macos"))]
    serde_json::Value::Null
}

#[tauri::command]
fn request_permission(kind: String) {
    #[cfg(target_os = "macos")]
    mac::request(&kind);
    #[cfg(not(target_os = "macos"))]
    let _ = kind;
}

#[tauri::command]
async fn paste_text(
    text: String,
    restore_clipboard: Option<bool>,
    target_hwnd: Option<isize>,
) -> Result<hotkeys::PasteOutcome> {
    tauri::async_runtime::spawn_blocking(move || {
        hotkeys::paste_text_at_cursor(&text, restore_clipboard.unwrap_or(true), target_hwnd)
    })
    .await
    .map_err(err)
}

const HOTKEY: &str = "CommandOrControl+Shift+J";
const HOLD: &str = "CommandOrControl+Shift+Space";

#[tauri::command]
fn shortcut(app: AppHandle, enabled: bool, hold: Option<bool>) -> Result<()> {
    let is_hold = hold.unwrap_or(false);
    let manager = app.global_shortcut();
    let key = if is_hold { HOLD } else { HOTKEY };
    if enabled && !manager.is_registered(key) {
        manager
            .on_shortcut(key, move |app, _, event| {
                let pressed = event.state == ShortcutState::Pressed;
                if is_hold {
                    let _ = app.emit_to("main", "hold", pressed);
                } else if pressed {
                    let _ = app.emit_to("main", "dictate", ());
                }
            })
            .map_err(|_| "Shortcut unavailable. Another app may be using it.")?;
    } else if !enabled && manager.is_registered(key) {
        manager.unregister(key).map_err(err)?;
    }
    Ok(())
}

pub fn indicator(app: &AppHandle, active: bool) {
    if let Some(tray) = app.tray_by_id("mic") {
        let icon = if active {
            let mut pixels = Vec::with_capacity(32 * 32 * 4);
            for y in 0..32i32 {
                for x in 0..32i32 {
                    let d = (2 * x - 31).pow(2) + (2 * y - 31).pow(2);
                    pixels.extend_from_slice(if d < 500 {
                        &[232, 48, 72, 255]
                    } else if d < 820 {
                        &[255, 255, 255, 255]
                    } else {
                        &[0, 0, 0, 0]
                    });
                }
            }
            Some(tauri::image::Image::new_owned(pixels, 32, 32))
        } else {
            app.default_window_icon().cloned()
        };
        let _ = tray.set_icon(icon);
        let _ = tray.set_tooltip(Some(if active {
            "WhisperLM is recording"
        } else {
            "WhisperLM"
        }));
    }
}

#[tauri::command]
fn engine_status() -> servers::EngineStatus {
    servers::current_status()
}

#[tauri::command]
fn warmup_engines(app: AppHandle, model: String, cleanup_provider: Option<String>) {
    let want_qwen = cleanup_provider.as_deref() == Some("qwen");
    let whisper_path = match model.as_str() {
        "vulkan" | "vulkan-large" => servers::vulkan_model_path(&model),
        "tiny" | "base" | "small" | "large-v3-turbo" => {
            if servers::whisper_server_bin().is_some() {
                data(&app)
                    .ok()
                    .and_then(|dir| models::installed_model_path(&dir, &model))
            } else {
                None
            }
        }
        _ => None,
    };

    #[cfg(not(windows))]
    if let Ok(dir) = data(&app) {
        let id = model.clone();
        std::thread::spawn(move || models::warm(&dir, &id));
    }

    if let Some(path) = whisper_path {
        let app_w = app.clone();
        std::thread::spawn(move || {
            let _ = app_w.emit("engine-status", servers::current_status());
            let _ = servers::ensure_whisper_server(&path);
            let _ = app_w.emit("engine-status", servers::current_status());
        });
    }

    if want_qwen && servers::llama_server_bin().is_some() && servers::qwen_model_path().is_some() {
        let app_l = app.clone();
        std::thread::spawn(move || {
            let _ = app_l.emit("engine-status", servers::current_status());
            let _ = servers::ensure_llama_server();
            let _ = app_l.emit("engine-status", servers::current_status());
        });
    }
}

fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn main() {
    let silent_startup = std::env::args().any(|a| a == "--startup");
    #[cfg(target_os = "linux")]
    {
        let toggle = std::env::args().any(|a| a == "--toggle");
        if linux::tell_running(if toggle { "toggle" } else { "open" }) {
            return;
        }
        linux::prepare();
    }
    #[cfg(windows)]
    if instance::tell_running() {
        return;
    }
    // Migrate existing Preview models, recordings, and WebView storage before Tauri initializes WebView.
    migrate::migrate_preview_if_needed();

    tauri::Builder::default()
        .setup(move |app| {
            let folder = data(app.handle()).map_err(std::io::Error::other)?;
            let lock = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(folder.join("whisperlm.lock"))?;
            if fs2::FileExt::try_lock_exclusive(&lock).is_err() {
                app.handle().exit(0);
                return Ok(());
            }
            app.manage(lock);
            servers::set_data_dir(folder);
            // Begin GPU probing immediately in the background so engine warmup never waits on boot.
            std::thread::spawn(|| {
                let _ = servers::detect_vulkan_gpu();
            });
            #[cfg(target_os = "linux")]
            linux::listen(app.handle().clone(), show_main);
            #[cfg(windows)]
            instance::listen(app.handle().clone(), show_main);
            dock::create(app.handle())?;

            if !silent_startup {
                show_main(app.handle());
            }

            let open_item = MenuItemBuilder::with_id("open", "Open WhisperLM").build(app)?;
            let dictate_item =
                MenuItemBuilder::with_id("dictate", "Start / Stop Dictation").build(app)?;
            let dock_item = MenuItemBuilder::with_id("move_dock", "Switch Dock Edge").build(app)?;
            let startup_on = startup::current_status().enabled;
            let startup_item = MenuItemBuilder::with_id(
                "startup_toggle",
                if startup_on {
                    "Launch at Startup ✓"
                } else {
                    "Launch at Startup"
                },
            )
            .build(app)?;
            let startup_item_cb = startup_item.clone();
            let update_item =
                MenuItemBuilder::with_id("check_updates", "Check for Updates").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit WhisperLM").build(app)?;
            let tray_menu = MenuBuilder::new(app)
                .items(&[
                    &open_item,
                    &dictate_item,
                    &dock_item,
                    &startup_item,
                    &update_item,
                    &quit_item,
                ])
                .build()?;

            if let Some(icon) = app.default_window_icon() {
                tauri::tray::TrayIconBuilder::with_id("mic")
                    .icon(icon.clone())
                    .tooltip("WhisperLM")
                    .menu(&tray_menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(move |app, event| match event.id().as_ref() {
                        "open" => show_main(app),
                        "dictate" => {
                            let _ = app.emit_to("main", "dock-action", "dictate");
                        }
                        "move_dock" => {
                            let _ = app.emit_to("main", "dock-action", "move");
                        }
                        "startup_toggle" => {
                            let next = !startup::current_status().enabled;
                            if let Ok(st) = startup::set_startup_enabled(next) {
                                let _ = startup_item_cb.set_text(if st.enabled {
                                    "Launch at Startup ✓"
                                } else {
                                    "Launch at Startup"
                                });
                                let _ = app.emit_to("main", "startup-changed", st);
                            }
                        }
                        "check_updates" => {
                            show_main(app);
                            let _ = app.emit_to("main", "check-updates", ());
                        }
                        "quit" => {
                            caret::hide();
                            audio::restore_mute();
                            servers::stop_all();
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            button_state: tauri::tray::MouseButtonState::Up,
                            ..
                        } = event
                        {
                            show_main(tray.app_handle());
                        }
                    })
                    .build(app)?;
            }
            Ok(())
        })
        .on_menu_event(|app, event| {
            let _ = dock::handle_menu_id(app, event.id().as_ref());
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Closing only hides the window. WhisperLM keeps running by the clock until "Quit" is chosen there.
                api.prevent_close();
                if window.label() == "main" {
                    let _ = window.hide();
                }
            }
        })
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            dock::configure_dock,
            dock::dock_action,
            dock::dock_status,
            dock::dock_state,
            dock::dock_hover,
            dock::dock_drag,
            dock::dock_reset_position,
            dock::dock_menu,
            dock::quit_app,
            capture::list_capture_targets,
            capture::foreground_app,
            caret::caret_indicator,
            engine_status,
            warmup_engines,
            hotkeys::configure_hotkeys,
            hotkeys::inspect_target,
            startup::startup_status,
            startup::set_startup_enabled,
            startup::open_startup_settings,
            updater::app_version,
            updater::check_for_update,
            updater::install_update,
            updater::open_release_page,
            engines::edit_text,
            models::hardware,
            models::download,
            models::import_model,
            models::delete_model,
            audio::start,
            finish,
            import_wav,
            transcribe,
            discard,
            save_recording,
            remove_audio,
            playback,
            playback_video,
            waveform,
            reveal_recording,
            copy_text,
            permissions,
            request_permission,
            paste_text,
            shortcut,
            sync::choose_backup_folder,
            sync::sync_backup,
            sync::import_legacy_data,
        ])
        .build(tauri::generate_context!())
        .expect("Unable to start WhisperLM")
        .run(|_app, event| match event {
            tauri::RunEvent::Exit => {
                caret::hide();
                audio::restore_mute();
                servers::stop_all();
            }
            // Clicking the icon in the Dock brings the closed window back.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => show_main(_app),
            _ => {}
        });
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    #[ignore = "Live end-to-end hardware test on local PC"]
    fn live_gpu_audio_and_qwen_e2e() {
        let wav_path = PathBuf::from(
            std::env::var("WLM_LIVE_WAV").expect("Set WLM_LIVE_WAV to a 16kHz test WAV"),
        );
        let samples = audio::read_wav(&wav_path).expect("read test wav");
        assert!(samples.len() > 16000);

        // 1. GPU detection
        let (dev_idx, gpu_name) = servers::detect_vulkan_gpu();
        println!("GPU: Vulkan{dev_idx} = {gpu_name}");
        assert!(!gpu_name.is_empty(), "Expected Vulkan GPU to be detected");

        // 2. Vulkan Large v3 Turbo warm server transcription
        let t_cold = Instant::now();
        let text1 = engines::vulkan(
            "vulkan",
            &samples,
            "en",
            "arabic_script",
            &["WhisperLM".into(), "Vulkan".into()],
        )
        .expect("vulkan transcribe #1");
        let ms_cold = t_cold.elapsed().as_millis();

        let t_warm = Instant::now();
        let text2 = engines::vulkan(
            "vulkan",
            &samples,
            "en",
            "arabic_script",
            &["WhisperLM".into(), "Vulkan".into()],
        )
        .expect("vulkan transcribe #2");
        let ms_warm = t_warm.elapsed().as_millis();
        println!("Vulkan large-v3-turbo: first={ms_cold}ms, warm={ms_warm}ms -> {text2}");
        assert!(!text1.is_empty() && !text2.is_empty());
        assert!(
            ms_warm < 1500,
            "Warm Vulkan GPU transcription should be <1.5s, got {ms_warm}ms"
        );

        // 3. Downloaded ggml-small.bin also accelerated via Vulkan GPU if present
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
            let data_dir = PathBuf::from(&local_app).join("app.whisperlm");
            let model_dir = if data_dir.join("ggml-small.bin").is_file() {
                data_dir
            } else {
                PathBuf::from(&local_app).join("app.whisperlm.preview")
            };
            if model_dir.join("ggml-small.bin").is_file() {
                let t_s1 = Instant::now();
                let _ = models::local(&model_dir, "small", &samples, "en", "WhisperLM, Vulkan")
                    .expect("small via vulkan #1");
                let ms_s1 = t_s1.elapsed().as_millis();
                let t_s2 = Instant::now();
                let txt_s =
                    models::local(&model_dir, "small", &samples, "en", "WhisperLM, Vulkan")
                        .expect("small via vulkan #2");
                let ms_s2 = t_s2.elapsed().as_millis();
                println!("ggml-small on Vulkan GPU: first={ms_s1}ms, warm={ms_s2}ms -> {txt_s}");
                assert!(ms_s2 < 1000, "ggml-small on Vulkan should be <1s, got {ms_s2}ms");
            }
        }

        // 4. Qwen 3 4B Vulkan cleanup & summary
        let t_q1 = Instant::now();
        let cleaned = tauri::async_runtime::block_on(engines::edit_text(
            text2.clone(),
            false,
            Some("en".into()),
            Some("arabic_script".into()),
            Some(vec!["WhisperLM".into(), "Vulkan".into()]),
            None,
        ))
        .expect("qwen cleanup");
        let ms_q1 = t_q1.elapsed().as_millis();

        let t_q2 = Instant::now();
        let summary = tauri::async_runtime::block_on(engines::edit_text(
            cleaned.clone(),
            true,
            Some("en".into()),
            Some("arabic_script".into()),
            None,
            None,
        ))
        .expect("qwen summary");
        let ms_q2 = t_q2.elapsed().as_millis();
        println!("Qwen cleanup ({ms_q1}ms): {cleaned}");
        println!("Qwen summary ({ms_q2}ms): {summary}");
        assert!(!cleaned.is_empty());
        assert!(!summary.is_empty());

        // 5. Real input devices + waveform peaks
        let mics = audio::list_input_devices();
        println!("Microphones ({}): {:?}", mics.len(), mics);
        let peaks = audio::waveform_peaks(&wav_path, 88).expect("waveform peaks");
        assert_eq!(peaks.len(), 88);

        // 6. Clean server shutdown
        servers::stop_all();
        let st = servers::current_status();
        println!("After stop_all: {:?}", st);
    }

    #[test]
    #[ignore = "Live end-to-end media, loopback, sync, and custom API test"]
    fn live_media_sync_and_custom_api_e2e() {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let wav_path = PathBuf::from(
            std::env::var("WLM_LIVE_WAV").expect("Set WLM_LIVE_WAV to a 16kHz test WAV"),
        );

        // 1. Live microphone + WASAPI output loopback stream open test
        let host = cpal::default_host();
        let in_dev = host.default_input_device().expect("default input device");
        let in_cfg = in_dev.default_input_config().expect("default input config");
        let in_stream = in_dev
            .build_input_stream(&in_cfg.config(), |_: &[f32], _| {}, |_| {}, None)
            .or_else(|_| {
                in_dev.build_input_stream(&in_cfg.config(), |_: &[i16], _| {}, |_| {}, None)
            })
            .expect("open mic stream");
        in_stream.play().expect("play mic stream");
        println!(
            "Mic stream opened OK: {:?} ({} Hz, {} ch)",
            in_dev.name().ok(),
            in_cfg.sample_rate().0,
            in_cfg.channels()
        );
        drop(in_stream);

        let out_dev = host.default_output_device().expect("default output device");
        let out_cfg = out_dev
            .default_output_config()
            .expect("default output config");
        let lb_stream = out_dev
            .build_input_stream(&out_cfg.config(), |_: &[f32], _| {}, |_| {}, None)
            .or_else(|_| {
                out_dev.build_input_stream(&out_cfg.config(), |_: &[i16], _| {}, |_| {}, None)
            })
            .expect("open WASAPI loopback stream");
        lb_stream.play().expect("play loopback stream");
        println!(
            "WASAPI loopback stream opened OK: {:?} ({} Hz, {} ch)",
            out_dev.name().ok(),
            out_cfg.sample_rate().0,
            out_cfg.channels()
        );
        drop(lb_stream);

        // 2. Real FFmpeg screen capture (1.2s) + audio mux -> MP4 -> read_media_file round-trip
        assert!(engines::ffmpeg_available(), "ffmpeg should be available");
        let tmp_dir = tempfile::tempdir().unwrap();
        let raw_vid = tmp_dir.path().join("raw_screen.mp4");
        let mut ff = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "gdigrab",
                "-framerate",
                "15",
                "-draw_mouse",
                "1",
                "-i",
                "desktop",
                "-vf",
                "scale=trunc(iw/2)*2:trunc(ih/2)*2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "28",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ])
            .arg(&raw_vid)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn ffmpeg gdigrab");
        std::thread::sleep(std::time::Duration::from_millis(1200));
        if let Some(mut stdin) = ff.stdin.take() {
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }
        let status = ff.wait().expect("wait ffmpeg");
        assert!(status.success(), "ffmpeg gdigrab exited with {status}");
        assert!(raw_vid.metadata().unwrap().len() > 2000);

        let muxed = tmp_dir.path().join("meeting.mp4");
        let ok = audio::mux_video_with_audio(&raw_vid, &wav_path, &muxed).expect("mux mp4");
        assert!(ok && muxed.metadata().unwrap().len() > 4000);
        println!(
            "FFmpeg screen capture + mux OK: {} bytes",
            muxed.metadata().unwrap().len()
        );

        let (imported_samples, imported_vid) =
            audio::read_media_file(&muxed).expect("import mp4 back");
        assert!(imported_samples.len() > 16000);
        assert!(imported_vid.as_ref().is_some_and(|p| p.is_file()));
        if let Some(p) = imported_vid {
            let _ = fs::remove_file(p);
        }
        println!(
            "MP4 import OK: extracted {} PCM samples",
            imported_samples.len()
        );

        // 3. Custom API HTTP round-trip for ALL 3 formats (openai, gemini, deepgram)
        let samples = audio::read_wav(&wav_path).unwrap();
        let wav_bytes = audio::encode(&samples).unwrap();
        for (fmt, body, expected) in [
            ("openai", r#"{"text":"OpenAI custom ok"}"#, "OpenAI custom ok"),
            (
                "gemini",
                r#"{"candidates":[{"content":{"parts":[{"text":"Gemini custom ok"}]}}]}"#,
                "Gemini custom ok",
            ),
            (
                "deepgram",
                r#"{"results":{"channels":[{"alternatives":[{"transcript":"Deepgram custom ok"}]}]}}"#,
                "Deepgram custom ok",
            ),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let resp_body = body.to_owned();
            let srv = std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
                    let mut req_buf = Vec::new();
                    let mut tmp = [0u8; 8192];
                    let mut header_end = None;
                    let mut content_len = 0usize;
                    while let Ok(n) = stream.read(&mut tmp) {
                        if n == 0 {
                            break;
                        }
                        req_buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let hdr = String::from_utf8_lossy(&req_buf[..pos]);
                                for line in hdr.lines() {
                                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                                        content_len = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                        }
                        if let Some(end) = header_end {
                            if req_buf.len() >= end + content_len {
                                break;
                            }
                        }
                    }
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = stream.write_all(reply.as_bytes());
                    let _ = stream.flush();
                }
            });
            let cfg = engines::CustomApiConfig {
                format: fmt.to_owned(),
                endpoint: format!("http://{addr}/v1/test"),
                model: "test-model".to_owned(),
                api_key: Some("test-key".to_owned()),
                header_name: None,
            };
            let text =
                engines::hosted("custom", wav_bytes.clone(), "test-key", "en", &[], Some(&cfg))
                    .expect("custom api request");
            let _ = srv.join();
            assert_eq!(text, expected);
            println!("Custom API ({fmt}) HTTP round-trip OK -> {text}");
        }

        // 4. Cloud drives + backup sync + legacy read-only import counts
        let drives = sync::detect_drives();
        println!("Detected cloud drives: {}", drives.len());
        let backup_dir = tmp_dir.path().join("backup");
        let merged = tauri::async_runtime::block_on(sync::sync_backup(
            backup_dir.to_string_lossy().to_string(),
            sync::BackupBundle {
                version: 2,
                updated_at: 1,
                notes: vec![],
                words: vec!["WhisperLM".into()],
                ignored: vec![],
            },
        ))
        .expect("sync backup");
        assert_eq!(merged.words, vec!["WhisperLM"]);
        assert!(backup_dir.join("whisperlm_backup.json").is_file());
        println!("Backup sync OK");

        println!("Legacy WhisperLM data available: {}", sync::legacy_data_available());
        if sync::legacy_data_available() {
            let leg = tauri::async_runtime::block_on(sync::import_legacy_data())
                .expect("read legacy data");
            println!(
                "Legacy read-only import OK: {} notes, {} words",
                leg.notes.len(),
                leg.words.len()
            );
        }

        // 5. Filtered Screen + Active App Capture Picker with live BMP previews
        let t_cap = std::time::Instant::now();
        let targets = capture::list_targets_sync(true);
        println!(
            "Capture targets ({} found in {}ms):",
            targets.len(),
            t_cap.elapsed().as_millis()
        );
        for t in &targets {
            println!(
                "  [{}] {} ({}) preview={}",
                t.kind,
                t.label,
                t.subtitle,
                t.preview.as_ref().map_or(0, |s| s.len())
            );
            assert!(
                !capture::is_excluded_window("", &t.label, ""),
                "Excluded ghost window leaked: {}",
                t.label
            );
        }
        assert!(
            targets.iter().any(|t| t.kind == "screen" || t.kind == "all_screens"),
            "Expected at least one screen target"
        );
        assert!(
            targets.iter().any(|t| t.preview.is_some()),
            "Expected live BMP thumbnail previews"
        );
    }
}
