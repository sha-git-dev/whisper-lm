use crate::{err, Result};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, Sample, SampleFormat, SizedSample,
};
use rubato::{FftFixedInOut, Resampler};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

const RATE: usize = 16000;
const LIMIT: usize = 30 * 60;

pub struct CaptureOutput {
    pub samples: Vec<f32>,
    pub video_temp: Option<PathBuf>,
    pub live: crate::live::LiveSummary,
}

static LIVE_PEAK: AtomicU32 = AtomicU32::new(0);

pub fn live_peak() -> f32 {
    f32::from_bits(LIVE_PEAK.load(Ordering::Relaxed))
}

fn set_live_peak(peak: f32) {
    LIVE_PEAK.store(peak.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

struct Session {
    stop: mpsc::Sender<()>,
    worker: thread::JoinHandle<Result<CaptureOutput>>,
}

static LIVE: Mutex<Option<Session>> = Mutex::new(None);

/// Returns deduplicated, non-empty names of available audio input devices.
/// On macOS, returns an empty list until microphone permission is granted.
pub fn list_input_devices() -> Vec<String> {
    #[cfg(target_os = "macos")]
    if !crate::mac::can_hear() {
        return Vec::new();
    }
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            if !name.trim().is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

fn pick_input_device(device_name: Option<&str>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    if let Some(wanted) = device_name.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(devices) = host.input_devices() {
            for dev in devices {
                if dev.name().ok().as_deref() == Some(wanted) {
                    return Ok(dev);
                }
            }
        }
    }
    host.default_input_device()
        .ok_or_else(|| "No input device. Connect a microphone or import an audio file.".into())
}

fn build_mono_stream<T: SizedSample + Copy>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    tx: mpsc::Sender<Result<Vec<f32>>>,
) -> Result<cpal::Stream>
where
    f32: FromSample<T>,
{
    let error = tx.clone();
    let channels = config.channels as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let frames = data
                    .chunks_exact(channels)
                    .map(|frame| {
                        frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / channels as f32
                    })
                    .collect();
                let _ = tx.send(Ok(frames));
            },
            move |e| {
                let _ = error.send(Err(err(e)));
            },
            None,
        )
        .map_err(err)
}

fn open_input_stream(
    device: &cpal::Device,
    supported: &cpal::SupportedStreamConfig,
    tx: mpsc::Sender<Result<Vec<f32>>>,
) -> Result<cpal::Stream> {
    let config = supported.config();
    match supported.sample_format() {
        SampleFormat::F32 => build_mono_stream::<f32>(device, &config, tx),
        SampleFormat::I16 => build_mono_stream::<i16>(device, &config, tx),
        SampleFormat::I32 => build_mono_stream::<i32>(device, &config, tx),
        SampleFormat::U16 => build_mono_stream::<u16>(device, &config, tx),
        _ => Err("Choose an audio device with standard PCM format.".into()),
    }
}

#[cfg(not(target_os = "linux"))]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
struct LoopbackCapture {
    _stream: cpal::Stream,
    blocks: Arc<Mutex<Vec<(f64, Vec<f32>)>>>,
}

#[cfg(target_os = "windows")]
fn start_system_loopback(origin: Instant) -> Option<LoopbackCapture> {
    let host = cpal::default_host();
    let output_dev = host.default_output_device()?;
    let supported = output_dev.default_output_config().ok()?;
    let rate = supported.sample_rate().0 as usize;
    let channels = supported.channels() as usize;
    if !(8000..=192000).contains(&rate) || channels == 0 {
        return None;
    }
    let blocks: Arc<Mutex<Vec<(f64, Vec<f32>)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = blocks.clone();
    let config = supported.config();
    let push_mono = move |mono: Vec<f32>| {
        if mono.is_empty() {
            return;
        }
        let t_end = origin.elapsed().as_secs_f64();
        let resampled = resample_linear(&mono, rate, RATE);
        if let Ok(mut guard) = sink.lock() {
            guard.push((t_end, resampled));
        }
    };
    let stream = match supported.sample_format() {
        SampleFormat::F32 => output_dev
            .build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let mono: Vec<f32> = data
                        .chunks_exact(channels)
                        .map(|f| f.iter().sum::<f32>() / channels as f32)
                        .collect();
                    push_mono(mono);
                },
                |_| {},
                None,
            )
            .ok()?,
        SampleFormat::I16 => output_dev
            .build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let mono: Vec<f32> = data
                        .chunks_exact(channels)
                        .map(|f| {
                            f.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / channels as f32
                        })
                        .collect();
                    push_mono(mono);
                },
                |_| {},
                None,
            )
            .ok()?,
        _ => return None,
    };
    stream.play().ok()?;
    Some(LoopbackCapture {
        _stream: stream,
        blocks,
    })
}

#[cfg(target_os = "macos")]
fn start_system_loopback(_origin: Instant) -> Option<LoopbackCapture> {
    None
}

fn resample_linear(input: &[f32], from_rate: usize, to_rate: usize) -> Vec<f32> {
    if from_rate == to_rate || input.is_empty() {
        return input.to_vec();
    }
    let out_len = ((input.len() as u64 * to_rate as u64) / from_rate as u64).max(1) as usize;
    let ratio = (input.len() - 1) as f64 / (out_len.saturating_sub(1).max(1)) as f64;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let idx = pos as usize;
            let frac = (pos - idx as f64) as f32;
            let a = input[idx.min(input.len() - 1)];
            let b = input[(idx + 1).min(input.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

fn mix_loopback_into(mic: &mut Vec<f32>, blocks: &[(f64, Vec<f32>)]) {
    for (t_end, samples) in blocks {
        let end_idx = (*t_end * RATE as f64).round() as isize;
        let start_idx = end_idx - samples.len() as isize;
        if end_idx <= 0 {
            continue;
        }
        let target_end = (end_idx as usize).min(RATE * LIMIT);
        if target_end > mic.len() {
            mic.resize(target_end, 0.0);
        }
        for (i, &s) in samples.iter().enumerate() {
            let idx = start_idx + i as isize;
            if idx >= 0 && (idx as usize) < mic.len() {
                let u = idx as usize;
                mic[u] = (mic[u] + s * 0.85).clamp(-1.0, 1.0);
            }
        }
    }
}

struct ScreenProcess {
    child: Child,
    path: PathBuf,
}

fn start_screen_capture(
    temp_dir: &Path,
    target: Option<&crate::capture::CaptureTarget>,
) -> Option<ScreenProcess> {
    if cfg!(target_os = "macos") || !crate::engines::ffmpeg_available() {
        return None;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let path = temp_dir.join(format!("screen-{stamp}.mp4"));
    let mut cmd = crate::engines::ffmpeg();
    cmd.arg("-y");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.args(["-f", "gdigrab", "-framerate", "20", "-draw_mouse", "1"]);
        if let Some(t) = target {
            if t.width >= 64 && t.height >= 64 {
                let w = (t.width & !1).max(64);
                let h = (t.height & !1).max(64);
                cmd.args([
                    "-offset_x",
                    &t.x.to_string(),
                    "-offset_y",
                    &t.y.to_string(),
                    "-video_size",
                    &format!("{w}x{h}"),
                ]);
            }
        }
        cmd.args([
            "-i",
            "desktop",
            "-vf",
            "scale=trunc(iw/2)*2:trunc(ih/2)*2",
        ]);
        cmd.creation_flags(0x08000000);
    }
    #[cfg(target_os = "linux")]
    {
        let area = target.filter(|t| t.width >= 64 && t.height >= 64);
        let (w, h) = area.map_or_else(
            || crate::linux::desktop_size(),
            |t| Some((t.width, t.height)),
        )?;
        let (x, y) = area.map_or((0, 0), |t| (t.x, t.y));
        cmd.args(["-f", "x11grab", "-framerate", "20", "-draw_mouse", "1"]);
        cmd.args(["-video_size", &format!("{}x{}", w & !1, h & !1)]);
        cmd.args(["-i", &format!("{}+{x},{y}", crate::linux::display())]);
    }
    #[cfg(target_os = "macos")]
    let _ = target;
    cmd.args([
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "26",
        "-pix_fmt",
        "yuv420p",
        "-movflags",
        "+faststart",
    ])
    .arg(&path)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    let child = cmd.spawn().ok()?;
    Some(ScreenProcess { child, path })
}

fn finish_screen_capture(mut proc: ScreenProcess) -> Option<PathBuf> {
    if let Some(mut stdin) = proc.child.stdin.take() {
        let _ = stdin.write_all(b"q\n");
        let _ = stdin.flush();
    }
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        match proc.child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(60)),
            _ => {
                let _ = proc.child.kill();
                let _ = proc.child.wait();
                break;
            }
        }
    }
    proc.path
        .metadata()
        .is_ok_and(|m| m.len() > 1024)
        .then_some(proc.path)
}

#[cfg(target_os = "windows")]
mod output_mute {
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn init_com() -> Option<ComGuard> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Some(ComGuard(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Some(ComGuard(false))
        } else {
            None
        }
    }

    unsafe fn device_id(dev: &IMMDevice) -> Option<String> {
        let raw: PWSTR = dev.GetId().ok()?;
        let s = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        s
    }

    /// Mutes default render endpoints (eConsole & eMultimedia) that are not already muted.
    /// Returns the IDs of devices that we actually muted so restore never unmutes a user-muted device.
    fn mute_default_outputs() -> Vec<String> {
        let Some(_com) = init_com() else {
            return Vec::new();
        };
        let mut muted_ids = Vec::new();
        unsafe {
            let Ok(enumerator): std::result::Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return muted_ids;
            };
            for role in [eConsole, eMultimedia] {
                let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, role) else {
                    continue;
                };
                let Some(id) = device_id(&dev) else {
                    continue;
                };
                if muted_ids.contains(&id) {
                    continue;
                }
                let Ok(vol): std::result::Result<IAudioEndpointVolume, _> =
                    dev.Activate(CLSCTX_ALL, None)
                else {
                    continue;
                };
                if vol.GetMute().map(|b| b.as_bool()).unwrap_or(true) {
                    // Already muted by the user — leave it alone.
                    continue;
                }
                if vol.SetMute(true, std::ptr::null()).is_ok() {
                    muted_ids.push(id);
                }
            }
        }
        muted_ids
    }

    fn unmute_devices(ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let Some(_com) = init_com() else {
            return;
        };
        unsafe {
            let Ok(enumerator): std::result::Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };
            for id in ids {
                let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
                let Ok(dev) = enumerator.GetDevice(PCWSTR(wide.as_ptr())) else {
                    continue;
                };
                let Ok(vol): std::result::Result<IAudioEndpointVolume, _> =
                    dev.Activate(CLSCTX_ALL, None)
                else {
                    continue;
                };
                if vol.GetMute().map(|b| b.as_bool()).unwrap_or(false) {
                    let _ = vol.SetMute(false, std::ptr::null());
                }
            }
        }
    }

    #[derive(Default)]
    struct Inner {
        cancelled: bool,
        muted_ids: Vec<String>,
    }

    #[derive(Clone, Default)]
    pub struct Handle(Arc<Mutex<Inner>>);

    impl Handle {
        pub fn restore(&self) {
            let ids = {
                let Ok(mut g) = self.0.lock() else {
                    return;
                };
                g.cancelled = true;
                std::mem::take(&mut g.muted_ids)
            };
            unmute_devices(&ids);
        }
    }

    static ACTIVE: OnceLock<Mutex<Option<Handle>>> = OnceLock::new();
    fn active() -> &'static Mutex<Option<Handle>> {
        ACTIVE.get_or_init(|| Mutex::new(None))
    }

    pub fn begin(delay_ms: u64) -> Handle {
        restore_active();
        let handle = Handle::default();
        if let Ok(mut g) = active().lock() {
            *g = Some(handle.clone());
        }
        if delay_ms == 0 {
            let ids = mute_default_outputs();
            if let Ok(mut g) = handle.0.lock() {
                if g.cancelled {
                    drop(g);
                    unmute_devices(&ids);
                } else {
                    g.muted_ids = ids;
                }
            }
        } else {
            let h = handle.clone();
            std::thread::spawn(move || {
                let mut left = delay_ms;
                while left > 0 {
                    let step = left.min(20);
                    std::thread::sleep(Duration::from_millis(step));
                    left -= step;
                    if h.0.lock().map(|g| g.cancelled).unwrap_or(true) {
                        return;
                    }
                }
                let ids = mute_default_outputs();
                if let Ok(mut g) = h.0.lock() {
                    if g.cancelled {
                        drop(g);
                        unmute_devices(&ids);
                    } else {
                        g.muted_ids = ids;
                    }
                }
            });
        }
        handle
    }

    pub fn restore_active() {
        let h = active().lock().ok().and_then(|mut g| g.take());
        if let Some(h) = h {
            h.restore();
        }
    }
}

#[cfg(target_os = "windows")]
struct MuteGuard(output_mute::Handle);

#[cfg(target_os = "windows")]
impl Drop for MuteGuard {
    fn drop(&mut self) {
        self.0.restore();
    }
}

pub fn restore_mute() {
    #[cfg(target_os = "windows")]
    output_mute::restore_active();
}

// CoreAudio streams must remain on their owner thread.
fn capture(
    app: AppHandle,
    device_name: Option<String>,
    include_system: bool,
    record_screen: bool,
    screen_target: Option<crate::capture::CaptureTarget>,
    mute_background: bool,
    mute_delay_ms: u64,
    live_config: Option<crate::live::LiveConfig>,
    stop: mpsc::Receiver<()>,
    started: mpsc::Sender<()>,
) -> Result<CaptureOutput> {
    #[cfg(target_os = "macos")]
    crate::mac::need_microphone()?;
    let device = pick_input_device(device_name.as_deref())?;
    let supported = device.default_input_config().map_err(err)?;
    let rate = supported.sample_rate().0 as usize;
    let (tx, rx) = mpsc::channel();
    let input = open_input_stream(&device, &supported, tx)?;
    input.play().map_err(err)?;

    let origin = Instant::now();
    #[cfg(target_os = "macos")]
    let other_apps = (include_system || record_screen)
        .then(|| {
            let video = record_screen.then(|| {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                (
                    std::env::temp_dir().join(format!("screen-{stamp}.mp4")),
                    screen_target
                        .as_ref()
                        .map_or("screen:0".to_owned(), |t| t.id.clone()),
                )
            });
            crate::mac::SystemCapture::start(origin, include_system, video, RATE, resample_linear)
        })
        .transpose()?;
    #[cfg(not(target_os = "linux"))]
    let loopback = if include_system {
        start_system_loopback(origin)
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let loopback = include_system
        .then(|| crate::linux::SystemSound::start(origin, RATE))
        .flatten();
    let screen = if record_screen {
        start_screen_capture(&std::env::temp_dir(), screen_target.as_ref())
    } else {
        None
    };

    let should_mute = mute_background && !include_system;
    #[cfg(target_os = "windows")]
    let mut _mute_guard: Option<MuteGuard> = if should_mute && mute_delay_ms == 0 {
        Some(MuteGuard(output_mute::begin(0)))
    } else {
        None
    };
    #[cfg(not(target_os = "windows"))]
    let _ = (should_mute, mute_delay_ms);

    let live_buf = (!include_system && !record_screen && live_config.is_some())
        .then(|| Arc::new(Mutex::new(Vec::<f32>::new())));
    let live_worker = match (&live_buf, live_config) {
        (Some(buf), Some(cfg)) => crate::live::LiveWorker::try_start(app.clone(), buf.clone(), cfg),
        _ => None,
    };

    set_live_peak(0.0);
    crate::indicator(&app, true);
    started.send(()).map_err(err)?;

    #[cfg(target_os = "windows")]
    if should_mute && mute_delay_ms > 0 {
        _mute_guard = Some(MuteGuard(output_mute::begin(mute_delay_ms.min(500))));
    }

    let mut converter = Converter::new(rate)?;
    let mut frames = 0;
    let mut level_at = 0;
    let mut synced_16k = 0usize;
    while frames < rate * LIMIT && matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => {
                let chunk = chunk?;
                frames += chunk.len();
                if frames >= level_at {
                    let peak = chunk.iter().map(|s| s.abs()).fold(0f32, f32::max);
                    set_live_peak(peak);
                    let _ = app.emit("level", peak);
                    level_at = frames + rate / 16;
                }
                converter.push(&chunk)?;
                if let (Some(buf), true) = (&live_buf, live_worker.is_some()) {
                    let ready_slice = converter.ready_samples();
                    if ready_slice.len() > synced_16k {
                        if let Ok(mut guard) = buf.lock() {
                            guard.extend_from_slice(&ready_slice[synced_16k..]);
                        }
                        synced_16k = ready_slice.len();
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => {
                set_live_peak(0.0);
                if let Some(w) = live_worker {
                    let _ = w.finish();
                }
                return Err("Microphone disconnected.".into());
            }
        }
    }
    set_live_peak(0.0);
    drop(input);
    let live = live_worker.map(|w| w.finish()).unwrap_or_default();
    let mut samples = converter.finish()?;
    #[cfg(target_os = "linux")]
    if let Some(sound) = loopback {
        mix_loopback_into(&mut samples, &sound.finish());
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(lb) = loopback {
        let blocks = lb.blocks.lock().map(|g| g.clone()).unwrap_or_default();
        drop(lb);
        if !blocks.is_empty() {
            mix_loopback_into(&mut samples, &blocks);
        }
    }
    let video_temp = screen.and_then(finish_screen_capture);
    #[cfg(target_os = "macos")]
    let video_temp = other_apps.and_then(|capture| {
        let (blocks, video) = capture.finish();
        mix_loopback_into(&mut samples, &blocks);
        video
    });
    Ok(CaptureOutput {
        samples,
        video_temp,
        live,
    })
}

#[tauri::command]
pub async fn start(
    app: AppHandle,
    device_name: Option<String>,
    include_system: Option<bool>,
    record_screen: Option<bool>,
    screen_target: Option<crate::capture::CaptureTarget>,
    mute_background: Option<bool>,
    mute_delay_ms: Option<u64>,
    live_config: Option<crate::live::LiveConfig>,
) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        start_worker(
            app,
            device_name,
            include_system.unwrap_or(false),
            record_screen.unwrap_or(false),
            screen_target,
            mute_background.unwrap_or(false),
            mute_delay_ms.unwrap_or(0),
            live_config,
        )
    })
    .await
    .map_err(err)?
}

fn start_worker(
    app: AppHandle,
    device_name: Option<String>,
    include_system: bool,
    record_screen: bool,
    screen_target: Option<crate::capture::CaptureTarget>,
    mute_background: bool,
    mute_delay_ms: u64,
    live_config: Option<crate::live::LiveConfig>,
) -> Result<()> {
    let mut live = LIVE.lock().map_err(err)?;
    if live.is_some() {
        return Err("Already recording.".into());
    }
    #[cfg(target_os = "macos")]
    if include_system || record_screen {
        crate::mac::need_screen_access()?;
    }
    let (stop, rx) = mpsc::channel();
    let (tx, ready) = mpsc::channel();
    let worker = thread::spawn(move || {
        let result = capture(
            app.clone(),
            device_name,
            include_system,
            record_screen,
            screen_target,
            mute_background,
            mute_delay_ms,
            live_config,
            rx,
            tx,
        );
        set_live_peak(0.0);
        crate::indicator(&app, false);
        let _ = app.emit("capture-ended", ());
        result
    });
    if ready.recv().is_err() {
        return worker
            .join()
            .map_err(|_| "Audio worker stopped.")?
            .map(|_| ());
    }
    *live = Some(Session { stop, worker });
    Ok(())
}

pub fn stop() -> Result<CaptureOutput> {
    restore_mute();
    let session = LIVE
        .lock()
        .map_err(err)?
        .take()
        .ok_or("No recording in progress.")?;
    let _ = session.stop.send(());
    session.worker.join().map_err(|_| "Audio worker stopped.")?
}

pub fn mux_video_with_audio(video_in: &Path, wav_in: &Path, mp4_out: &Path) -> Result<bool> {
    #[cfg(target_os = "macos")]
    if video_in.is_file() {
        let joined = crate::mac::mux(video_in, wav_in, mp4_out).is_ok() && mp4_out.is_file();
        if joined {
            let _ = fs::remove_file(video_in);
        }
        return Ok(joined);
    }
    if !video_in.is_file() || !crate::engines::ffmpeg_available() {
        return Ok(false);
    }
    let mut cmd = crate::engines::ffmpeg();
    cmd.args(["-y", "-i"])
        .arg(video_in)
        .arg("-i")
        .arg(wav_in)
        .args([
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-movflags",
            "+faststart",
        ])
        .arg(mp4_out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let ok = cmd.status().is_ok_and(|s| s.success()) && mp4_out.is_file();
    let _ = fs::remove_file(video_in);
    Ok(ok)
}

pub fn read_media_file(path: &Path) -> Result<(Vec<f32>, Option<PathBuf>)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "wav" {
        return Ok((read_wav(path)?, None));
    }
    let tmp_wav = tempfile::Builder::new()
        .suffix(".wav")
        .tempfile()
        .map_err(err)?;
    let video_copy = || {
        if !matches!(ext.as_str(), "mp4" | "webm" | "mov") {
            return None;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let dest = std::env::temp_dir().join(format!("import-{stamp}.{ext}"));
        fs::copy(path, &dest).ok().map(|_| dest)
    };
    // macOS reads the common formats by itself. FFmpeg is only needed for WebM, MKV and OGG there.
    #[cfg(target_os = "macos")]
    if crate::mac::decode(path, tmp_wav.path()).is_ok() {
        return Ok((read_wav(tmp_wav.path())?, video_copy()));
    }
    if !crate::engines::ffmpeg_available() {
        return Err(if cfg!(target_os = "macos") {
            "macOS can't read this file. Try WAV, MP3, M4A, MP4 or MOV, or install FFmpeg."
        } else {
            "Install FFmpeg to import MP4, WebM, MP3, or M4A files (WAV files work without FFmpeg)."
        }
        .into());
    }
    let mut cmd = crate::engines::ffmpeg();
    cmd.args(["-y", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "wav"])
        .arg(tmp_wav.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let status = cmd.status().map_err(err)?;
    if !status.success() {
        return Err("Could not decode audio from this media file.".into());
    }
    let samples = read_wav(tmp_wav.path())?;
    Ok((samples, video_copy()))
}

pub fn waveform_peaks(path: &Path, bars: usize) -> Result<Vec<f32>> {
    let count = bars.clamp(16, 200);
    let mut reader = hound::WavReader::open(path).map_err(err)?;
    let spec = reader.spec();
    let scale = 2f32.powi(spec.bits_per_sample as i32 - 1);
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => reader
            .samples::<i32>()
            .filter_map(|s| s.ok())
            .map(|v| (v as f32 / scale).abs())
            .collect(),
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .filter_map(|s| s.ok())
            .map(|v| v.abs())
            .collect(),
    };
    if samples.is_empty() {
        return Ok(vec![0.05; count]);
    }
    let chunk = (samples.len() / count).max(1);
    let mut peaks: Vec<f32> = samples
        .chunks(chunk)
        .take(count)
        .map(|c| c.iter().copied().fold(0f32, f32::max))
        .collect();
    while peaks.len() < count {
        peaks.push(0.0);
    }
    let max_peak = peaks.iter().copied().fold(0.01f32, f32::max);
    for p in &mut peaks {
        *p = (*p / max_peak).clamp(0.04, 1.0);
    }
    Ok(peaks)
}

struct Converter {
    engine: FftFixedInOut<f32>,
    rate: usize,
    pending: Vec<f32>,
    samples: Vec<f32>,
    length: usize,
}

impl Converter {
    fn new(rate: usize) -> Result<Self> {
        if !(8000..=192000).contains(&rate) {
            return Err("Expected an 8–192 kHz recording.".into());
        }
        Ok(Self {
            engine: FftFixedInOut::new(rate, RATE, 2048, 1).map_err(err)?,
            rate,
            pending: vec![],
            samples: vec![],
            length: 0,
        })
    }
    fn push(&mut self, input: &[f32]) -> Result<()> {
        self.length += input.len();
        if self.rate == RATE {
            self.samples.extend_from_slice(input);
            return Ok(());
        }
        self.pending.extend_from_slice(input);
        let n = self.engine.input_frames_next();
        for block in self.pending.chunks_exact(n) {
            self.samples
                .extend_from_slice(&self.engine.process(&[block], None).map_err(err)?[0]);
        }
        self.pending.drain(..(self.pending.len() / n * n));
        Ok(())
    }
    fn ready_samples(&self) -> &[f32] {
        &self.samples
    }

    fn finish(mut self) -> Result<Vec<f32>> {
        if self.rate != RATE {
            let target = self.length * RATE / self.rate;
            let delay = self.engine.output_delay();
            while self.samples.len() < target + delay {
                self.push(&vec![0.; self.engine.input_frames_next()])?;
            }
            self.samples.drain(..delay);
            self.samples.truncate(target);
        }
        Ok(self.samples)
    }
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut file = hound::WavReader::open(path).map_err(err)?;
    let spec = file.spec();
    let mut converter = Converter::new(spec.sample_rate as usize)?;
    if file.duration() as usize > LIMIT * converter.rate {
        return Err("Select a recording of 30 minutes or less.".into());
    }
    if spec.channels == 0 || spec.channels > 8 {
        return Err("Unsupported channel count.".into());
    }
    let scale = 2f32.powi(spec.bits_per_sample as i32 - 1);
    let mut push_frames = |reader: &mut dyn Iterator<Item = hound::Result<f32>>| -> Result<()> {
        let mut chunk = Vec::with_capacity(4096);
        let mut sum = 0.;
        for (i, s) in reader.enumerate() {
            sum += s.map_err(err)?;
            if (i + 1) % spec.channels as usize == 0 {
                chunk.push(sum / spec.channels as f32);
                sum = 0.;
                if chunk.len() == 4096 {
                    converter.push(&chunk)?;
                    chunk.clear();
                }
            }
        }
        converter.push(&chunk)
    };
    match spec.sample_format {
        hound::SampleFormat::Int => {
            push_frames(&mut file.samples::<i32>().map(|r| r.map(|s| s as f32 / scale)))?
        }
        hound::SampleFormat::Float => push_frames(&mut file.samples::<f32>())?,
    }
    converter.finish()
}

pub fn encode(samples: &[f32]) -> Result<Vec<u8>> {
    let mut data = std::io::Cursor::new(Vec::new());
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::new(&mut data, spec).map_err(err)?;
    for &v in samples {
        writer
            .write_sample((v.clamp(-1., 1.) * 32767.) as i16)
            .map_err(err)?;
    }
    writer.finalize().map_err(err)?;
    Ok(data.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a desktop with an open editor and something playing: see test/linux/e2e.sh.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn real_desktop() {
        let targets = crate::linux::list_targets(true);
        for t in &targets {
            println!("{} | {} | {} | picture {}", t.id, t.label, t.subtitle, t.preview.is_some());
        }
        assert!(targets.iter().any(|t| t.kind == "screen" && t.preview.is_some()));
        let editor = targets
            .iter()
            .find(|t| t.label == "Mousepad")
            .expect("the editor is in the list");

        let origin = Instant::now();
        let sound = crate::linux::SystemSound::start(origin, RATE).expect("parec starts");
        let film = start_screen_capture(&std::env::temp_dir(), Some(editor)).expect("ffmpeg starts");
        thread::sleep(Duration::from_secs(4));
        let blocks = sound.finish();
        let peak = blocks.iter().flat_map(|b| &b.1).fold(0f32, |m, s| m.max(s.abs()));
        let seconds = blocks.iter().map(|b| b.1.len()).sum::<usize>() as f64 / RATE as f64;
        println!("{seconds:.1} s of the computer's sound, peak {peak:.2}");
        assert!(seconds > 1.5 && peak > 0.05);
        let film = finish_screen_capture(film).expect("the film is saved");
        println!("film of {} bytes", film.metadata().unwrap().len());
        fs::remove_file(film).unwrap();
    }

    #[test]
    fn capture_rates() {
        for rate in [8000, 16000, 44100, 48000, 96000] {
            let mut c = Converter::new(rate).unwrap();
            for block in vec![0.4; rate].chunks(331) {
                c.push(block).unwrap();
            }
            let out = c.finish().unwrap();
            assert_eq!(out.len(), RATE);
            assert!((out[RATE / 2] - 0.4).abs() < 0.001);
        }
    }

    #[test]
    fn waveform_and_loopback_mixing() {
        let mut mic = vec![0.1; 16000];
        mix_loopback_into(&mut mic, &[(0.5, vec![0.5; 4000])]);
        assert!((mic[5000] - (0.1 + 0.5 * 0.85)).abs() < 0.001);

        let wav = encode(&mic).unwrap();
        let tmp = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
        fs::write(tmp.path(), wav).unwrap();
        let peaks = waveform_peaks(tmp.path(), 48).unwrap();
        assert_eq!(peaks.len(), 48);
        assert!(peaks.iter().all(|&p| p >= 0.04 && p <= 1.0));
    }
}
