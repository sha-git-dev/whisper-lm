use crate::{err, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

#[derive(Clone, Copy, Serialize)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub note: &'static str,
    pub bytes: u64,
    pub ram: u64,
    hash: &'static str,
}

const MODELS: [Model; 4] = [
    Model {
        id: "tiny",
        name: "Whisper Tiny",
        file: "ggml-tiny.bin",
        note: "Fastest · works on older CPUs and 4 GB RAM",
        bytes: 77691713,
        ram: 4,
        hash: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
    },
    Model {
        id: "base",
        name: "Whisper Base",
        file: "ggml-base.bin",
        note: "Balanced everyday dictation for most laptops",
        bytes: 147951465,
        ram: 6,
        hash: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    Model {
        id: "small",
        name: "Whisper Small",
        file: "ggml-small.bin",
        note: "Stronger accuracy for names, accents, and Arabic",
        bytes: 487601967,
        ram: 8,
        hash: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        id: "large-v3-turbo",
        name: "Whisper Large v3 Turbo",
        file: "ggml-large-v3-turbo.bin",
        note: "Highest local multilingual accuracy · needs 16 GB RAM",
        bytes: 1624555275,
        ram: 16,
        hash: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    },
];

/// The text model behind clean-up and summaries on your own computer.
pub const TEXT_MODEL: Model = Model {
    id: "qwen",
    name: "Qwen 3 4B",
    file: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    note: "Tidies up dictations and writes meeting summaries, offline",
    bytes: 2497281120,
    ram: 8,
    hash: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
};

fn source(m: Model) -> String {
    let repo = if m.id == TEXT_MODEL.id {
        "unsloth/Qwen3-4B-Instruct-2507-GGUF"
    } else {
        "ggerganov/whisper.cpp"
    };
    format!("https://huggingface.co/{repo}/resolve/main/{}", m.file)
}

fn model(id: &str) -> Result<Model> {
    MODELS
        .iter()
        .chain([&TEXT_MODEL])
        .copied()
        .find(|m| m.id == id)
        .ok_or_else(|| "Unknown local Whisper model.".into())
}

pub fn path(dir: &Path, m: Model) -> PathBuf {
    dir.join(m.file)
}

pub fn installed_model_path(dir: &Path, id: &str) -> Option<PathBuf> {
    let m = model(id).ok()?;
    installed(dir, m).then(|| path(dir, m))
}

pub fn installed(dir: &Path, m: Model) -> bool {
    path(dir, m)
        .metadata()
        .is_ok_and(|meta| meta.len() == m.bytes)
}

pub fn build_whisper_prompt(language: &str, arabic_mode: &str, words: &[String]) -> String {
    let clean_words: Vec<String> = words
        .iter()
        .map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|w| w.trim().to_owned())
        .filter(|w| !w.is_empty())
        .take(30)
        .collect();
    let base = if language == "en" {
        "Accurate English dictation with proper capitalization and punctuation."
    } else if arabic_mode == "transliterated" {
        "This is English dictation with occasional formal Arabic terms written in Latin letters."
    } else {
        "This is mainly English dictation with occasional formal Modern Standard Arabic words written in Arabic script. مرحبا، كيف حالك اليوم؟ Hello, how are you today?"
    };
    let mut prompt = if clean_words.is_empty() {
        base.to_owned()
    } else {
        format!("{base} Preferred terms: {}.", clean_words.join(", "))
    };
    if prompt.chars().count() > 600 {
        prompt = prompt.chars().take(600).collect();
    }
    prompt
}

#[tauri::command]
pub async fn hardware(app: AppHandle) -> Result<serde_json::Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::data(&app)?;
        let (engines, devices, drives, legacy_avail, startup) = std::thread::scope(|s| {
            let h_eng = s.spawn(crate::engines::available);
            let h_dev = s.spawn(crate::audio::list_input_devices);
            let h_drv = s.spawn(crate::sync::detect_drives);
            let h_leg = s.spawn(crate::sync::legacy_data_available);
            let h_st = s.spawn(crate::startup::current_status);
            (
                h_eng.join().unwrap_or_else(|_| serde_json::json!({})),
                h_dev.join().unwrap_or_default(),
                h_drv.join().unwrap_or_default(),
                h_leg.join().unwrap_or(false),
                h_st.join().ok(),
            )
        });
        let mut sys = sysinfo::System::new();
        sys.refresh_memory();
        let free = fs2::available_space(&dir).map_err(err)?;
        let ram = sys.total_memory();
        let ready: Vec<_> = MODELS
            .iter()
            .filter(|m| installed(&dir, **m))
            .map(|m| m.id)
            .collect();
        Ok(serde_json::json!({
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "version": crate::updater::CURRENT_VERSION,
            "ram": ram,
            "free": free,
            "cores": threads(),
            "engines": engines,
            "devices": devices,
            "drives": drives,
            "legacyAvailable": legacy_avail,
            "startup": startup,
            "models": MODELS,
            "textModel": TEXT_MODEL,
            "textReady": installed(&dir, TEXT_MODEL),
            "ready": ready,
        }))
    })
    .await
    .map_err(err)?
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

static DOWNLOAD: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn import_model(app: AppHandle) -> Result<Option<String>> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .add_filter("Whisper GGML", &["bin"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = DOWNLOAD
            .try_lock()
            .map_err(|_| "Another model is downloading.")?;
        let input = fs::File::open(file.path()).map_err(err)?;
        let size = input.metadata().map_err(err)?.len();
        let m = MODELS.into_iter().find(|m| m.bytes == size).ok_or(
            "Choose an original multilingual Whisper Tiny, Base, Small, or Large v3 Turbo GGML .bin model.",
        )?;
        let dir = crate::data(&app)?;
        let dest = path(&dir, m);
        let tmp = dest.with_extension("part");
        if fs2::available_space(&dir).map_err(err)? < size + 100_000_000 {
            return Err("Not enough free disk space.".into());
        }
        let result = save(input, &tmp, m, |n| {
            let _ = app.emit("progress", n);
        })
        .and_then(|_| fs::rename(&tmp, dest).map_err(err));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result.map(|_| Some(m.id.to_owned()))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn download(app: AppHandle, id: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = DOWNLOAD
            .try_lock()
            .map_err(|_| "Another model is downloading.")?;
        let m = model(&id)?;
        let dir = crate::data(&app)?;
        if fs2::available_space(&dir).map_err(err)? < m.bytes + 100_000_000 {
            return Err("Free up disk space or select a smaller model.".into());
        }
        let dest = path(&dir, m);
        let tmp = dest.with_extension("part");
        let response = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(4 * 3600))
            .https_only(true)
            .build()
            .map_err(err)?
            .get(source(m))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Model download failed. Check your connection and try again.")?;
        let result = save(response, &tmp, m, |percent| {
            let _ = app.emit("progress", percent);
        })
        .and_then(|()| fs::rename(&tmp, dest).map_err(err));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn delete_model(app: AppHandle, id: String) -> Result<()> {
    let m = model(&id)?;
    if m.id == TEXT_MODEL.id {
        crate::servers::stop_all();
    }
    if let Ok(mut guard) = CACHE.lock() {
        if guard.as_ref().is_some_and(|(name, _)| *name == id) {
            *guard = None;
        }
    }
    let dest = path(&crate::data(&app)?, m);
    match fs::remove_file(dest) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(err(e)),
        _ => Ok(()),
    }
}

fn save(mut source: impl Read, tmp: &Path, m: Model, progress: impl Fn(u64)) -> Result<()> {
    let mut out = fs::File::create(tmp).map_err(err)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    let mut done = 0;
    loop {
        let n = source.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        let before = 100 * done / m.bytes;
        done += n as u64;
        if done > m.bytes {
            return Err("Unexpected model size.".into());
        }
        out.write_all(&buf[..n]).map_err(err)?;
        hash.update(&buf[..n]);
        if 100 * done / m.bytes != before {
            progress(100 * done / m.bytes);
        }
    }
    if done != m.bytes || format!("{:x}", hash.finalize()) != m.hash {
        return Err("Incomplete or invalid model. Download it again.".into());
    }
    out.sync_all().map_err(err)
}

static CACHE: Mutex<Option<(String, WhisperContext)>> = Mutex::new(None);

/// Apple's chips have the memory and the graphics part for it. Older Intel Macs and the Windows build use the processor.
pub const METAL: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

fn load(slot: &mut Option<(String, WhisperContext)>, dir: &Path, m: Model) -> Result<()> {
    if slot.as_ref().is_some_and(|(name, _)| name == m.id) {
        return Ok(());
    }
    *slot = None;
    let mut opts = WhisperContextParameters::default();
    opts.use_gpu(METAL);
    let ctx = WhisperContext::new_with_params(path(dir, m), opts).map_err(err)?;
    *slot = Some((m.id.to_string(), ctx));
    Ok(())
}

/// Loads the model before the first dictation, so that one isn't slower than the rest.
#[cfg(not(windows))]
pub fn warm(dir: &Path, id: &str) {
    let Ok(m) = model(id) else { return };
    if m.id == TEXT_MODEL.id || !installed(dir, m) {
        return;
    }
    #[cfg(target_os = "linux")]
    if !crate::linux::processor_ok() {
        return;
    }
    if let Ok(mut guard) = CACHE.lock() {
        let _ = load(&mut guard, dir, m);
    }
}

pub fn local(
    dir: &Path,
    id: &str,
    samples: &[f32],
    language: &str,
    prompt: &str,
) -> Result<String> {
    let m = model(id)?;
    if !installed(dir, m) {
        return Err("Download the selected local Whisper model first.".into());
    }
    let model_file = path(dir, m);

    // If a local Vulkan GPU whisper-server is installed on Windows, run this GGML model on GPU (~100ms) instead of slow portable CPU!
    if crate::servers::whisper_server_bin().is_some() {
        if let Ok(wav) = crate::audio::encode(samples) {
            if let Ok(text) =
                crate::servers::transcribe_via_vulkan_server(&model_file, wav, language, prompt)
            {
                return Ok(text);
            }
        }
    }

    #[cfg(target_os = "linux")]
    if !crate::linux::processor_ok() {
        return Err("This computer's processor is too old for the built-in speech models (it needs AVX2). You can still use your own API key under Settings.".into());
    }
    let mut guard = CACHE.lock().map_err(err)?;
    load(&mut guard, dir, m)?;
    let mut state = guard.as_ref().unwrap().1.create_state().map_err(err)?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(threads().clamp(1, 8) as i32);
    params.set_language(Some(language));
    params.set_translate(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_print_special(false);
    if !prompt.is_empty() {
        params.set_initial_prompt(prompt);
    }
    state.full(params, samples).map_err(err)?;
    let text = state.as_iter().map(|s| s.to_string()).collect::<String>();
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unknown_and_partial() {
        assert!(model("../config").is_err());
        assert!(source(model("qwen").unwrap()).contains("Qwen3-4B-Instruct-2507-Q4_K_M.gguf"));
        assert!(source(model("tiny").unwrap()).ends_with("whisper.cpp/resolve/main/ggml-tiny.bin"));
        let tmp = std::env::temp_dir().join(format!("wl-{}.part", std::process::id()));
        assert!(save(&b"bad"[..], &tmp, MODELS[0], |_| {}).is_err());
        fs::remove_file(tmp).unwrap();
    }

    #[test]
    fn prompt_includes_words_and_mode() {
        let p = build_whisper_prompt("auto", "arabic_script", &["WhisperLM".into(), "Tauri".into()]);
        assert!(p.contains("WhisperLM, Tauri"));
        assert!(p.contains("مرحبا"));
        let p_en = build_whisper_prompt("en", "arabic_script", &["Rust".into()]);
        assert!(p_en.contains("English dictation"));
        assert!(!p_en.contains("مرحبا"));
    }

    #[test]
    #[ignore = "Needs a verified Tiny model and whisper.cpp samples/jfk.wav"]
    fn speech_sample() {
        let dir = PathBuf::from(std::env::var_os("WLM_TEST_DIR").unwrap());
        let samples = crate::audio::read_wav(&dir.join("preview-sample.wav")).unwrap();
        let text = local(&dir, "tiny", &samples, "en", "").unwrap();
        println!("{text}");
        assert!(text.to_lowercase().contains("country"));
    }

    /// Run the built test program from a folder outside the project: from inside it, the project's own engines are found.
    #[test]
    #[ignore = "Needs WLM_TEST_DIR (a folder with the model), WLM_TEST_MODEL and WLM_LIVE_WAV"]
    fn live_dictation_speed() {
        let dir = PathBuf::from(std::env::var_os("WLM_TEST_DIR").unwrap());
        let id = std::env::var("WLM_TEST_MODEL").unwrap();
        let wav = PathBuf::from(std::env::var_os("WLM_LIVE_WAV").unwrap());
        let samples = crate::audio::read_wav(&wav).unwrap();
        println!("engine: {:?}", crate::servers::whisper_server_bin());
        println!("graphics: {:?}", crate::servers::detect_vulkan_gpu());
        let runs = std::env::var("WLM_TEST_RUNS").map_or(2, |n| n.parse().unwrap());
        for _ in 0..runs {
            let t = std::time::Instant::now();
            let text = local(&dir, &id, &samples, "en", "").unwrap();
            println!("{} ms for {:.1} s of speech: {text}", t.elapsed().as_millis(), samples.len() as f64 / 16000.);
        }
        // Nobody speaking is not a broken engine: it must not load the model a second time on the processor.
        if crate::servers::whisper_server_bin().is_some() {
            let silence = vec![0.0; 48000];
            println!("silence heard as: {:?}", local(&dir, &id, &silence, "en", ""));
            assert!(CACHE.lock().unwrap().is_none(), "fell back to the processor");
        }
        crate::servers::stop_all();
    }
}
