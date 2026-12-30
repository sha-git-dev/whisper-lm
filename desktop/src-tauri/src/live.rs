//! Live pause-chunked dictation for warm local Vulkan GPU engines.
//!
//! While the user keeps talking, finished phrases separated by natural pauses (~420 ms)
//! are transcribed in the background on the warm GPU server (~100-250 ms each). That way:
//! - Live recognized words can appear smoothly on the floating bar as you talk.
//! - When you stop talking, only the last couple of seconds remain to transcribe, so final
//!   paste lands almost instantly.
//! - Optionally (opt-in), completed phrases can be pasted into the locked text field at
//!   pauses without ever sending backspaces.
//! - If any error occurs or the dictation is short (< 3.5 s), normal single-pass transcription
//!   covers the unconsumed audio so nothing is ever lost.

use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

const SAMPLE_RATE: usize = 16_000;
const FRAME_SAMPLES: usize = 320; // 20 ms at 16 kHz

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveConfig {
    pub model: String,
    pub language: String,
    pub arabic_mode: Option<String>,
    #[serde(default)]
    pub words: Vec<String>,
    #[serde(default)]
    pub live_typing: bool,
    #[serde(default = "default_true")]
    pub restore_clipboard: bool,
    #[serde(default)]
    pub target_hwnd: isize,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Default)]
pub struct LiveSummary {
    pub consumed_samples: usize,
    pub pre_transcribed: String,
    pub already_typed: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveEventPayload {
    text: String,
    chunk: String,
    typed: bool,
}

/// Returns a sample index in the middle of the first natural pause after `min_chunk_s`, or `None`.
///
/// A pause is a consecutive run of low-RMS 20 ms frames at least `pause_ms` long relative to the
/// speech level of `samples`. If no pause occurs before `force_after_s`, returns the center of the
/// quietest 300 ms window in the second half so chunks never grow unbounded.
pub fn find_pause_cut(
    samples: &[f32],
    min_chunk_s: f64,
    pause_ms: usize,
    end_guard_s: f64,
    force_after_s: f64,
) -> Option<usize> {
    let n_frames = samples.len() / FRAME_SAMPLES;
    let min_frames = (min_chunk_s / 0.02).round() as usize;
    let guard_frames = (end_guard_s / 0.02).round() as usize;
    if n_frames < min_frames + guard_frames + 2 {
        return None;
    }

    let mut rms = Vec::with_capacity(n_frames);
    for frame in samples[..n_frames * FRAME_SAMPLES].chunks_exact(FRAME_SAMPLES) {
        let mean_sq = frame.iter().map(|&s| s * s).sum::<f32>() / FRAME_SAMPLES as f32;
        rms.push((mean_sq + 1e-12).sqrt());
    }

    let mut sorted = rms.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p90 = sorted[((sorted.len() - 1) * 90) / 100];
    if p90 < 0.004 {
        return None; // Only room noise so far.
    }
    let p10 = sorted[((sorted.len() - 1) * 10) / 100];
    let threshold = (p10 * 2.2).max(p90 * 0.12).max(0.0025).min(p90 * 0.35);
    let need = (pause_ms / 20).max(3);

    let last = n_frames - guard_frames;
    let mut run_start: Option<usize> = None;
    for idx in min_frames..last {
        if rms[idx] < threshold {
            let start = *run_start.get_or_insert(idx);
            if idx - start + 1 >= need {
                let mut end = idx;
                while end + 1 < last && rms[end + 1] < threshold {
                    end += 1;
                }
                return Some(((start + end + 1) / 2) * FRAME_SAMPLES);
            }
        } else {
            run_start = None;
        }
    }

    if n_frames as f64 * 0.02 >= force_after_s {
        let win = 15usize; // 300 ms
        let lo = n_frames / 2;
        let hi = last.saturating_sub(win);
        if hi > lo {
            let mut best_idx = lo;
            let mut best_sum = f32::INFINITY;
            for start in lo..hi {
                let sum: f32 = rms[start..start + win].iter().sum();
                if sum < best_sum {
                    best_sum = sum;
                    best_idx = start;
                }
            }
            return Some((best_idx + win / 2) * FRAME_SAMPLES);
        }
    }
    None
}

pub fn join_transcript_parts(head: &str, tail: &str) -> String {
    let a = head.trim();
    let b = tail.trim();
    if a.is_empty() {
        b.to_owned()
    } else if b.is_empty() {
        a.to_owned()
    } else {
        format!("{a} {b}")
    }
}

pub struct LiveWorker {
    stop: Arc<AtomicBool>,
    handle: thread::JoinHandle<LiveSummary>,
}

impl LiveWorker {
    /// Starts a live pause-chunked worker only when a warm local Vulkan GPU server is already
    /// loaded for the chosen model. Never runs on slow CPU models or cloud APIs.
    pub fn try_start(
        app: AppHandle,
        buffer: Arc<Mutex<Vec<f32>>>,
        cfg: LiveConfig,
    ) -> Option<Self> {
        if !matches!(cfg.language.as_str(), "en" | "ar" | "auto") {
            return None;
        }
        let app_dir = crate::data(&app).ok()?;
        let model_path: PathBuf = crate::servers::resolve_vulkan_model_path(&app_dir, &cfg.model)?;
        if !crate::servers::is_whisper_server_warm_for(&model_path) {
            return None;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let ar_mode = cfg.arabic_mode.unwrap_or_else(|| "arabic_script".into());
        let base_prompt = crate::models::build_whisper_prompt(&cfg.language, &ar_mode, &cfg.words);

        let handle = thread::spawn(move || {
            let mut summary = LiveSummary::default();
            let mut raw_parts: Vec<String> = Vec::new();
            let mut typed_parts: Vec<String> = Vec::new();
            let mut can_type_live = cfg.live_typing && cfg.target_hwnd != 0;

            while !stop_flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(240));
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }

                let slice = {
                    let Ok(guard) = buffer.lock() else {
                        break;
                    };
                    if guard.len() <= summary.consumed_samples + (SAMPLE_RATE * 35 / 10) {
                        continue;
                    }
                    guard[summary.consumed_samples..].to_vec()
                };

                let Some(cut) = find_pause_cut(&slice, 3.5, 420, 0.25, 18.0) else {
                    continue;
                };
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }

                let chunk = &slice[..cut];
                let Ok(wav) = crate::audio::encode(chunk) else {
                    break;
                };

                // Carry the tail of previous text into the Whisper prompt so punctuation & casing stay continuous.
                let prompt = if raw_parts.is_empty() {
                    base_prompt.clone()
                } else {
                    let prev_joined = raw_parts.join(" ");
                    let tail_ctx: String = prev_joined
                        .chars()
                        .rev()
                        .take(180)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    format!("{base_prompt} {tail_ctx}")
                };

                let text = match crate::servers::transcribe_via_vulkan_server(
                    &model_path,
                    wav,
                    &cfg.language,
                    &prompt,
                ) {
                    Ok(t) => t.trim().to_owned(),
                    Err(_) => break,
                };

                // Advance consumed_samples only after a successful transcription so audio is never dropped.
                summary.consumed_samples += cut;
                if text.is_empty() {
                    continue;
                }
                raw_parts.push(text.clone());
                summary.pre_transcribed = raw_parts.join(" ");

                let mut pasted_now = false;
                if can_type_live && !stop_flag.load(Ordering::Relaxed) {
                    let piece = if typed_parts.is_empty() {
                        format!("{text} ")
                    } else {
                        format!("{text} ")
                    };
                    if crate::hotkeys::paste_live_chunk(
                        &piece,
                        cfg.restore_clipboard,
                        cfg.target_hwnd,
                    ) {
                        typed_parts.push(text.clone());
                        summary.already_typed = typed_parts.join(" ");
                        pasted_now = true;
                    } else {
                        // Focus left the locked field; stop live pasting and let final paste/copy handle the rest.
                        can_type_live = false;
                    }
                }

                let payload = LiveEventPayload {
                    text: summary.pre_transcribed.clone(),
                    chunk: text,
                    typed: pasted_now,
                };
                let _ = app.emit_to("main", "live-transcript", payload.clone());
                let _ = app.emit_to("dock", "live-transcript", payload);
            }

            summary
        });

        Some(Self { stop, handle })
    }

    pub fn finish(self) -> LiveSummary {
        self.stop.store(true, Ordering::SeqCst);
        self.handle.join().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_natural_pause_after_speech_and_ignores_silence() {
        // Pure room silence never triggers a cut.
        let silence = vec![0.0005f32; SAMPLE_RATE * 6];
        assert_eq!(find_pause_cut(&silence, 3.5, 420, 0.25, 18.0), None);

        // 4.0s speech + 0.6s pause + 1.0s speech -> cuts inside the pause (~4.0s..4.6s).
        let mut wave = Vec::with_capacity(SAMPLE_RATE * 6);
        for i in 0..(SAMPLE_RATE * 4) {
            wave.push(0.2 * ((i as f32) * 0.05).sin());
        }
        wave.extend(std::iter::repeat_n(0.0002f32, SAMPLE_RATE * 6 / 10));
        for i in 0..SAMPLE_RATE {
            wave.push(0.2 * ((i as f32) * 0.05).sin());
        }
        let cut = find_pause_cut(&wave, 3.5, 420, 0.25, 18.0).expect("should find pause");
        assert!(cut >= SAMPLE_RATE * 4 && cut <= SAMPLE_RATE * 46 / 10, "cut={cut}");
    }

    #[test]
    fn force_cuts_long_unbroken_speech() {
        let wave: Vec<f32> = (0..(SAMPLE_RATE * 20))
            .map(|i| 0.25 * ((i as f32) * 0.04).sin())
            .collect();
        let cut = find_pause_cut(&wave, 3.5, 420, 0.25, 18.0).expect("should force-cut");
        assert!(cut >= SAMPLE_RATE * 10 && cut < SAMPLE_RATE * 19);
    }

    #[test]
    fn joins_transcript_parts_cleanly() {
        assert_eq!(join_transcript_parts("", "hello"), "hello");
        assert_eq!(join_transcript_parts("hello", ""), "hello");
        assert_eq!(join_transcript_parts("Hello world.", "How are you?"), "Hello world. How are you?");
    }
}
