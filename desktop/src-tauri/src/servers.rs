use crate::{err, Result};
use reqwest::blocking::{
    multipart::{Form, Part},
    Client,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

const MANAGED_WHISPER_PORT: u16 = 18178;
const MANAGED_LLAMA_PORT: u16 = 18179;
const LEGACY_WHISPER_PORT: u16 = 8178;
const LEGACY_LLAMA_PORT: u16 = 8179;

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub gpu_name: String,
    pub whisper_state: String, // "ready" | "starting" | "off"
    pub whisper_model: String,
    pub llama_state: String,   // "ready" | "starting" | "off"
}

#[cfg(target_os = "windows")]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_op: u64,
        write_op: u64,
        other_op: u64,
        read_bytes: u64,
        write_bytes: u64,
        other_bytes: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimitInfo {
        per_process_user_time: i64,
        per_job_user_time: i64,
        limit_flags: u32,
        min_ws: usize,
        max_ws: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimitInfo {
        basic: BasicLimitInfo,
        io: IoCounters,
        process_mem: usize,
        job_mem: usize,
        peak_process_mem: usize,
        peak_job_mem: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void,
            class: i32,
            info: *const c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    }

    pub struct KillOnCloseJob(usize);

    impl KillOnCloseJob {
        pub fn new() -> Option<Self> {
            unsafe {
                let h = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if h.is_null() {
                    return None;
                }
                let mut info = ExtendedLimitInfo::default();
                info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    h,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    (&info as *const ExtendedLimitInfo).cast::<c_void>(),
                    std::mem::size_of::<ExtendedLimitInfo>() as u32,
                );
                if ok == 0 {
                    return None;
                }
                Some(Self(h as usize))
            }
        }

        pub fn assign(&self, child: &Child) {
            unsafe {
                AssignProcessToJobObject(self.0 as *mut c_void, child.as_raw_handle());
            }
        }
    }
}

struct ManagedProc {
    child: Child,
    model_path: PathBuf,
    port: u16,
}

struct ServerState {
    #[cfg(target_os = "windows")]
    job: Option<job::KillOnCloseJob>,
    whisper: Option<ManagedProc>,
    llama: Option<ManagedProc>,
    whisper_starting: bool,
    llama_starting: bool,
}

impl ServerState {
    fn new() -> Self {
        Self {
            #[cfg(target_os = "windows")]
            job: job::KillOnCloseJob::new(),
            whisper: None,
            llama: None,
            whisper_starting: false,
            llama_starting: false,
        }
    }
}

static SERVERS: OnceLock<Mutex<ServerState>> = OnceLock::new();
fn state() -> &'static Mutex<ServerState> {
    SERVERS.get_or_init(|| Mutex::new(ServerState::new()))
}

static GPU_INFO: OnceLock<(usize, String)> = OnceLock::new();

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Where this app keeps its downloads.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

pub fn search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // This app's own engines come first. The older WhisperLM's are only there while that app is installed.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(local_app_data).join("Programs/WhisperLM"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.clone());
        if let Some(parent) = cwd.parent() {
            roots.push(parent.to_path_buf());
        }
        if let Some(grand) = cwd.parent().and_then(|p| p.parent()) {
            roots.push(grand.to_path_buf());
        }
    }
    roots
}

pub fn find_binary(rel: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    for root in search_roots() {
        let p = root.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn find_model_file(rel: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    for root in search_roots() {
        let p = root.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn whisper_server_bin() -> Option<PathBuf> {
    find_binary("bin/whisper/Release/whisper-server.exe")
}

pub fn llama_server_bin() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return crate::mac::bundled("llama-server");
    #[cfg(target_os = "linux")]
    return crate::linux::bundled("llama-server");
    #[cfg(windows)]
    find_binary("bin/llama/llama-server.exe")
}

pub fn qwen_model_path() -> Option<PathBuf> {
    find_model_file("models/Qwen3-4B-Instruct-2507-Q4_K_M.gguf").or_else(|| {
        let dir = DATA_DIR.get()?;
        let m = crate::models::TEXT_MODEL;
        crate::models::installed(dir, m).then(|| crate::models::path(dir, m))
    })
}

pub fn resolve_vulkan_model_path(app_dir: &Path, model: &str) -> Option<PathBuf> {
    match model {
        "vulkan" | "vulkan-large" => vulkan_model_path(model),
        "tiny" | "base" | "small" | "large-v3-turbo" => {
            if whisper_server_bin().is_some() {
                crate::models::installed_model_path(app_dir, model)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// True only when a local Vulkan GPU `whisper-server` is already loaded and warm in VRAM for `model_path`.
pub fn is_whisper_server_warm_for(model_path: &Path) -> bool {
    let (_, gpu) = detect_vulkan_gpu();
    if gpu.is_empty() {
        return false;
    }
    if let Ok(mut st) = state().lock() {
        if !st.whisper_starting {
            if let Some(mp) = st.whisper.as_mut() {
                if mp.model_path == model_path && child_alive(mp) {
                    return true;
                }
            }
        }
    }
    model_path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "ggml-large-v3-turbo.bin")
        && probe_http(&format!("http://127.0.0.1:{LEGACY_WHISPER_PORT}/"), 80)
}

pub fn vulkan_model_path(kind: &str) -> Option<PathBuf> {
    match kind {
        "vulkan" => find_model_file("models/ggml-large-v3-turbo.bin"),
        "vulkan-large" => find_model_file("models/ggml-large-v3.bin"),
        _ => None,
    }
}

pub fn parse_vulkan_devices(output: &str) -> Option<(usize, String)> {
    let mut devices: Vec<(usize, String)> = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Vulkan") {
            if let Some((idx_str, name_raw)) = rest.split_once(':') {
                if let Ok(idx) = idx_str.trim().parse::<usize>() {
                    let clean_name = name_raw
                        .split('(')
                        .next()
                        .unwrap_or(name_raw)
                        .trim()
                        .to_owned();
                    if !clean_name.is_empty() {
                        devices.push((idx, clean_name));
                    }
                }
            }
        }
    }
    if devices.is_empty() {
        return None;
    }
    // Prefer a discrete GPU (AMD Radeon / NVIDIA) over integrated graphics when multiple Vulkan devices exist.
    let discrete = devices.iter().find(|(_, name)| {
        let low = name.to_ascii_lowercase();
        (low.contains("radeon") || low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("rx "))
            && !low.contains("uhd")
            && !low.contains("iris")
            && !low.contains("llvmpipe")
    });
    discrete.or_else(|| devices.first()).cloned()
}

pub fn detect_vulkan_gpu() -> (usize, String) {
    GPU_INFO
        .get_or_init(|| {
            #[cfg(target_os = "macos")]
            return if crate::models::METAL {
                (0, crate::mac::chip_name())
            } else {
                (0, String::new())
            };
            #[cfg(target_os = "linux")]
            return (0, String::new());
            #[cfg(windows)]
            {
            if let Some(exe) = llama_server_bin() {
                let mut cmd = Command::new(&exe);
                cmd.current_dir(exe.parent().unwrap())
                    .arg("--list-devices")
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                if let Ok(out) = cmd.output() {
                    let combined = format!(
                        "{}\n{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    if let Some(found) = parse_vulkan_devices(&combined) {
                        return found;
                    }
                    if out.status.success() {
                        return (0, String::new());
                    }
                }
            }
            if whisper_server_bin().is_some() {
                (0, "Vulkan GPU".to_owned())
            } else {
                (0, String::new())
            }
            }
        })
        .clone()
}

fn probe_http(url: &str, timeout_ms: u64) -> bool {
    Client::builder()
        .connect_timeout(Duration::from_millis(timeout_ms))
        .timeout(Duration::from_millis(timeout_ms.max(250)))
        .build()
        .ok()
        .and_then(|c| c.get(url).send().ok())
        .is_some_and(|r| r.status().is_success())
}

fn kill_managed(slot: &mut Option<ManagedProc>) {
    if let Some(mut mp) = slot.take() {
        let _ = mp.child.kill();
        let _ = mp.child.wait();
    }
}

fn child_alive(mp: &mut ManagedProc) -> bool {
    matches!(mp.child.try_wait(), Ok(None))
}

fn wait_ready(port: u16, path: &str, timeout: Duration, check_whisper: bool) -> Result<()> {
    let url = format!("http://127.0.0.1:{port}{path}");
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if probe_http(&url, 300) {
            return Ok(());
        }
        if let Ok(mut st) = state().lock() {
            let slot = if check_whisper {
                &mut st.whisper
            } else {
                &mut st.llama
            };
            if let Some(mp) = slot.as_mut() {
                if !child_alive(mp) {
                    return Err(format!(
                        "Local {} server exited before becoming ready.",
                        if check_whisper { "Whisper" } else { "Qwen" }
                    ));
                }
            }
        }
        thread::sleep(Duration::from_millis(160));
    }
    Err(format!(
        "Timed out starting the local {} server.",
        if check_whisper { "Whisper" } else { "Qwen" }
    ))
}

/// Half the processor, so the rest of the computer keeps working.
fn cpu_threads() -> usize {
    (thread::available_parallelism().map_or(2, usize::from) / 2).clamp(1, 8)
}

pub fn ensure_whisper_server(model_path: &Path) -> Result<u16> {
    // Reuse existing WhisperLM server on 8178 if it is already running and matches large-v3-turbo.
    if model_path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "ggml-large-v3-turbo.bin")
        && probe_http(&format!("http://127.0.0.1:{LEGACY_WHISPER_PORT}/"), 120)
    {
        return Ok(LEGACY_WHISPER_PORT);
    }

    let exe = whisper_server_bin()
        .ok_or("Local Vulkan whisper-server.exe was not found.")?;
    if !model_path.is_file() {
        return Err("Selected Whisper model file was not found.".into());
    }

    let (dev_idx, gpu) = detect_vulkan_gpu();

    {
        let mut st = state().lock().map_err(err)?;
        if let Some(mp) = st.whisper.as_mut() {
            if mp.model_path == model_path
                && child_alive(mp)
                && probe_http(&format!("http://127.0.0.1:{}/", mp.port), 200)
            {
                return Ok(mp.port);
            }
        }
        kill_managed(&mut st.whisper);
        st.whisper_starting = true;

        let mut cmd = Command::new(&exe);
        cmd.current_dir(exe.parent().unwrap())
            .args([
                "--model",
                &model_path.to_string_lossy(),
                "--host",
                "127.0.0.1",
                "--port",
                &MANAGED_WHISPER_PORT.to_string(),
                "--device",
                &dev_idx.to_string(),
                "--language",
                "auto",
                "--suppress-nst",
                "--flash-attn",
                "--no-timestamps",
            ])
            .args(if gpu.is_empty() {
                vec!["--no-gpu".to_owned(), "--threads".to_owned(), cpu_threads().to_string()]
            } else {
                vec![]
            })
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // On the processor it runs below normal priority, so other apps stay smooth.
            cmd.creation_flags(if gpu.is_empty() { 0x0800_4000 } else { 0x0800_0000 });
        }
        let child = cmd.spawn().map_err(err)?;
        #[cfg(target_os = "windows")]
        if let Some(ref j) = st.job {
            j.assign(&child);
        }
        st.whisper = Some(ManagedProc {
            child,
            model_path: model_path.to_path_buf(),
            port: MANAGED_WHISPER_PORT,
        });
    }

    let res = wait_ready(MANAGED_WHISPER_PORT, "/", Duration::from_secs(45), true);
    if let Ok(mut st) = state().lock() {
        st.whisper_starting = false;
        if res.is_err() {
            kill_managed(&mut st.whisper);
        }
    }
    res?;
    Ok(MANAGED_WHISPER_PORT)
}

pub fn ensure_llama_server() -> Result<u16> {
    if probe_http(&format!("http://127.0.0.1:{LEGACY_LLAMA_PORT}/health"), 120) {
        return Ok(LEGACY_LLAMA_PORT);
    }

    let exe = llama_server_bin().ok_or("The local text engine was not found.")?;
    let model_path =
        qwen_model_path().ok_or("Local Qwen 3 4B model file was not found.")?;
    let (dev_idx, _) = detect_vulkan_gpu();

    {
        let mut st = state().lock().map_err(err)?;
        if let Some(mp) = st.llama.as_mut() {
            if child_alive(mp)
                && probe_http(&format!("http://127.0.0.1:{}/health", mp.port), 200)
            {
                return Ok(mp.port);
            }
        }
        kill_managed(&mut st.llama);
        st.llama_starting = true;

        let mut cmd = Command::new(&exe);
        cmd.current_dir(exe.parent().unwrap())
            .args([
                "--model",
                &model_path.to_string_lossy(),
                "--host",
                "127.0.0.1",
                "--port",
                &MANAGED_LLAMA_PORT.to_string(),
                "--gpu-layers",
                if !cfg!(windows) && !crate::models::METAL {
                    "0"
                } else {
                    "all"
                },
                "--ctx-size",
                "4096",
                "--flash-attn",
                "auto",
                "--reasoning",
                "off",
            ])
            .args(if !cfg!(windows) {
                vec![]
            } else {
                vec!["--device".to_owned(), format!("Vulkan{dev_idx}")]
            })
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let child = cmd.spawn().map_err(err)?;
        #[cfg(target_os = "windows")]
        if let Some(ref j) = st.job {
            j.assign(&child);
        }
        st.llama = Some(ManagedProc {
            child,
            model_path,
            port: MANAGED_LLAMA_PORT,
        });
    }

    let res = wait_ready(MANAGED_LLAMA_PORT, "/health", Duration::from_secs(60), false);
    if let Ok(mut st) = state().lock() {
        st.llama_starting = false;
        if res.is_err() {
            kill_managed(&mut st.llama);
        }
    }
    res?;
    Ok(MANAGED_LLAMA_PORT)
}

/// Returns an empty text when nobody spoke. That isn't a failure, so it must not start the slower engine.
pub fn transcribe_via_vulkan_server(
    model_path: &Path,
    wav: Vec<u8>,
    language: &str,
    prompt: &str,
) -> Result<String> {
    let port = ensure_whisper_server(model_path)?;
    let seconds = wav.len() as u64 / 32_000;
    let part = Part::bytes(wav)
        .file_name("speech.wav")
        .mime_str("audio/wav")
        .map_err(err)?;
    let mut form = Form::new()
        .part("file", part)
        .text("response_format", "json")
        .text("temperature", "0.0")
        .text("language", language.to_owned());
    if !prompt.is_empty() {
        form = form.text("prompt", prompt.to_owned());
    }
    let resp = Client::builder()
        .timeout(Duration::from_secs(180 + seconds * 10))
        .build()
        .map_err(err)?
        .post(format!("http://127.0.0.1:{port}/inference"))
        .multipart(form)
        .send()
        .map_err(|_| "Local Vulkan Whisper server did not respond.")?;
    if !resp.status().is_success() {
        return Err(format!(
            "Local Vulkan Whisper server error ({}).",
            resp.status()
        ));
    }
    let json: serde_json::Value = resp
        .json()
        .map_err(|_| "Unexpected response from local Vulkan Whisper server.")?;
    json["text"]
        .as_str()
        .map(|s| s.trim().to_owned())
        .ok_or_else(|| "Unexpected response from local Vulkan Whisper server.".into())
}

pub fn complete_via_llama_server(system: &str, user: &str, summary: bool) -> Result<String> {
    let port = ensure_llama_server()?;
    let payload = serde_json::json!({
        "model": "local-cleanup",
        "temperature": if summary { 0.1 } else { 0.0 },
        "max_tokens": if summary { 720 } else { 1024 },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": format!("<transcript>\n{user}\n</transcript>") }
        ]
    });
    let resp = Client::builder()
        .timeout(Duration::from_secs(if summary { 120 } else { 45 }))
        .build()
        .map_err(err)?
        .post(format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .json(&payload)
        .send()
        .map_err(|_| "The local text model did not respond.")?;
    if !resp.status().is_success() {
        return Err(format!("Local text model error ({}).", resp.status()));
    }
    let body: serde_json::Value = resp
        .json()
        .map_err(|_| "Unexpected response from the local text model.")?;
    body["choices"][0]["message"]["content"]
        .as_str()
        .map(crate::engines::clean_llm_reply)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "The local text model returned no text.".into())
}

pub fn current_status() -> EngineStatus {
    let (_, gpu_name) = detect_vulkan_gpu();
    let mut whisper_state = "off".to_owned();
    let mut whisper_model = String::new();
    let mut llama_state = "off".to_owned();

    if let Ok(mut st) = state().lock() {
        if st.whisper_starting {
            whisper_state = "starting".to_owned();
        } else if let Some(mp) = st.whisper.as_mut() {
            if child_alive(mp) {
                whisper_state = "ready".to_owned();
                whisper_model = mp
                    .model_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_owned();
            }
        }
        if st.llama_starting {
            llama_state = "starting".to_owned();
        } else if let Some(mp) = st.llama.as_mut() {
            if child_alive(mp) {
                llama_state = "ready".to_owned();
            }
        }
    }
    if whisper_state == "off"
        && probe_http(&format!("http://127.0.0.1:{LEGACY_WHISPER_PORT}/"), 60)
    {
        whisper_state = "ready".to_owned();
        whisper_model = "ggml-large-v3-turbo.bin".to_owned();
    }
    if llama_state == "off"
        && probe_http(&format!("http://127.0.0.1:{LEGACY_LLAMA_PORT}/health"), 60)
    {
        llama_state = "ready".to_owned();
    }

    EngineStatus {
        gpu_name,
        whisper_state,
        whisper_model,
        llama_state,
    }
}

pub fn stop_all() {
    if let Ok(mut st) = state().lock() {
        kill_managed(&mut st.whisper);
        kill_managed(&mut st.llama);
        st.whisper_starting = false;
        st.llama_starting = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_discrete_gpu_over_igpu() {
        let out = "\
Available devices:
  Vulkan0: Intel(R) UHD Graphics 770 (16244 MiB, 15476 MiB free)
  Vulkan1: AMD Radeon RX 9070 XT (16304 MiB, 15419 MiB free)
";
        let (idx, name) = parse_vulkan_devices(out).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(name, "AMD Radeon RX 9070 XT");

        let out2 = "  Vulkan0: AMD Radeon RX 9070 XT (16304 MiB)\n";
        let (idx2, name2) = parse_vulkan_devices(out2).unwrap();
        assert_eq!(idx2, 0);
        assert_eq!(name2, "AMD Radeon RX 9070 XT");
    }
}
