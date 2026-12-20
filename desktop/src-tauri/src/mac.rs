//! What macOS needs and Windows doesn't: permissions, pasting through Core Graphics, shortcuts made of modifier keys
//! only, a floating bar that never takes the focus, and the helper in macos/helper.swift.
use crate::{err, Result};
use block2::RcBlock;
use objc2::{
    class, ffi, msg_send,
    rc::autoreleasepool,
    runtime::{AnyObject, Bool},
};
use std::{
    ffi::{c_void, CStr, OsStr},
    io::{Read, Write},
    os::raw::c_char,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc, Mutex, Once,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> Point;
    fn CGEventSourceCreate(state: i32) -> *mut c_void;
    fn CGEventSourceFlagsState(state: i32) -> u64;
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CFRelease(cf: *const c_void);
}

const SHIFT: u64 = 1 << 17;
const CONTROL: u64 = 1 << 18;
const OPTION: u64 = 1 << 19;
const COMMAND: u64 = 1 << 20;

// ---- Helper --------------------------------------------------------------------------------------------------------

pub fn bundled(name: &str) -> Option<PathBuf> {
    let file = std::env::current_exe().ok()?.parent()?.join(name);
    file.is_file().then_some(file)
}

fn helper() -> Result<Command> {
    bundled("whisperlm-mac")
        .map(Command::new)
        .ok_or_else(|| "A part of WhisperLM is missing. Please install it again.".into())
}

fn run_helper(args: &[&OsStr]) -> Result<Vec<u8>> {
    let out = helper()?
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(err)?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let why = String::from_utf8_lossy(&out.stderr);
    Err(why
        .lines()
        .last()
        .filter(|l| !l.is_empty())
        .unwrap_or("The macOS helper stopped.")
        .to_owned())
}

pub fn list_targets(previews: bool) -> Result<Vec<crate::capture::CaptureTarget>> {
    let mode = if previews { "previews" } else { "plain" };
    let json = run_helper(&["list".as_ref(), mode.as_ref()])?;
    serde_json::from_slice(&json).map_err(err)
}

pub fn decode(media: &Path, wav: &Path) -> Result<()> {
    run_helper(&["decode".as_ref(), media.as_ref(), wav.as_ref()]).map(|_| ())
}

pub fn mux(video: &Path, wav: &Path, mp4: &Path) -> Result<()> {
    run_helper(&["mux".as_ref(), video.as_ref(), wav.as_ref(), mp4.as_ref()]).map(|_| ())
}

type Blocks = Vec<(f64, Vec<f32>)>;

pub struct SystemCapture {
    child: Child,
    reader: thread::JoinHandle<()>,
    blocks: Arc<Mutex<Blocks>>,
    video: Option<PathBuf>,
}

impl SystemCapture {
    /// `resample` turns any rate into `rate`.
    pub fn start(
        origin: Instant,
        audio: bool,
        video: Option<(PathBuf, String)>,
        rate: usize,
        resample: fn(&[f32], usize, usize) -> Vec<f32>,
    ) -> Result<Self> {
        let (path, target) = match video {
            Some((p, t)) => (Some(p), t),
            None => (None, "-".to_owned()),
        };
        let mut cmd = helper()?;
        cmd.arg("record")
            .arg(target)
            .arg(if audio { "audio" } else { "-" });
        match &path {
            Some(p) => cmd.arg(p),
            None => cmd.arg("-"),
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(err)?;
        let mut pipe = child.stdout.take().ok_or("No sound from the helper.")?;
        let blocks = Arc::new(Mutex::new(Blocks::new()));
        let sink = blocks.clone();
        let reader = thread::spawn(move || {
            let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let mut end = f64::NEG_INFINITY;
            let mut head = [0u8; 8];
            while pipe.read_exact(&mut head).is_ok() {
                let from = word(&head) as usize;
                let count = word(&head[4..]) as usize;
                if !(8000..=192_000).contains(&from) || count > 1_000_000 {
                    break;
                }
                let mut raw = vec![0u8; count * 4];
                if pipe.read_exact(&mut raw).is_err() {
                    break;
                }
                let samples: Vec<f32> = raw
                    .chunks_exact(4)
                    .map(|b| f32::from_bits(word(b)))
                    .collect();
                let block = resample(&samples, from, rate);
                // Blocks follow each other without gaps. Only a real break (the Mac slept) moves them.
                let arrived = origin.elapsed().as_secs_f64();
                let next = end + block.len() as f64 / rate as f64;
                end = if (arrived - next).abs() > 0.3 {
                    arrived
                } else {
                    next
                };
                if let Ok(mut guard) = sink.lock() {
                    guard.push((end, block));
                }
            }
        });
        Ok(Self {
            child,
            reader,
            blocks,
            video: path,
        })
    }

    pub fn finish(mut self) -> (Blocks, Option<PathBuf>) {
        if let Some(mut stdin) = self.child.stdin.take() {
            let _ = stdin.write_all(b"q\n");
        }
        let deadline = Instant::now() + Duration::from_secs(12);
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() > deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = self.reader.join();
        let blocks = self
            .blocks
            .lock()
            .map(|mut b| std::mem::take(&mut *b))
            .unwrap_or_default();
        let video = self
            .video
            .filter(|p| p.metadata().is_ok_and(|m| m.len() > 1024));
        (blocks, video)
    }
}

// ---- Permissions ---------------------------------------------------------------------------------------------------

unsafe fn ns_string(text: &CStr) -> *mut AnyObject {
    msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()]
}

fn microphone() -> &'static str {
    let status: isize = autoreleasepool(|_| unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: ns_string(c"soun")]
    });
    match status {
        3 => "granted",
        0 => "ask",
        _ => "denied",
    }
}

fn open_settings(pane: &str) {
    let _ = Command::new("open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ))
        .spawn();
}

pub fn can_type() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

pub fn can_see_screen() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub fn permissions() -> serde_json::Value {
    serde_json::json!({
        "microphone": microphone(),
        "accessibility": can_type(),
        "screen": can_see_screen(),
    })
}

pub fn request(kind: &str) {
    match kind {
        "microphone" if microphone() == "ask" => {
            let done = RcBlock::new(|_granted: Bool| {});
            autoreleasepool(|_| unsafe {
                let _: () = msg_send![
                    class!(AVCaptureDevice),
                    requestAccessForMediaType: ns_string(c"soun"),
                    completionHandler: &*done
                ];
            });
        }
        "microphone" => open_settings("Privacy_Microphone"),
        "accessibility" => {
            autoreleasepool(|_| unsafe {
                let yes: *mut AnyObject = msg_send![class!(NSNumber), numberWithBool: Bool::YES];
                let options: *mut AnyObject = msg_send![
                    class!(NSDictionary),
                    dictionaryWithObject: yes,
                    forKey: ns_string(c"AXTrustedCheckOptionPrompt")
                ];
                AXIsProcessTrustedWithOptions(options as *const c_void);
            });
            open_settings("Privacy_Accessibility");
        }
        "screen" => {
            unsafe { CGRequestScreenCaptureAccess() };
            open_settings("Privacy_ScreenCapture");
        }
        _ => {}
    }
}

/// Even listing microphones makes macOS ask for them, so nothing touches them before this says yes.
pub fn can_hear() -> bool {
    microphone() == "granted"
}

pub fn need_microphone() -> Result<()> {
    if can_hear() {
        return Ok(());
    }
    request("microphone");
    Err("Allow the microphone for WhisperLM, then try again. It's under System Settings > Privacy & Security > Microphone.".into())
}

/// Filming the screen and hearing other apps need the same permission.
pub fn need_screen_access() -> Result<()> {
    if can_see_screen() {
        return Ok(());
    }
    request("screen");
    Err("Turn on WhisperLM in System Settings > Privacy & Security > Screen & System Audio Recording, then quit WhisperLM and open it again. To record only your microphone, untick both boxes.".into())
}

// ---- The app in front, and pasting into it ---------------------------------------------------------------------------

pub fn front_app() -> Option<(i32, String)> {
    autoreleasepool(|_| unsafe {
        let space: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *mut AnyObject = msg_send![space, frontmostApplication];
        if app.is_null() {
            return None;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        let name: *mut AnyObject = msg_send![app, localizedName];
        if name.is_null() {
            return Some((pid, String::new()));
        }
        let utf8: *const c_char = msg_send![name, UTF8String];
        if utf8.is_null() {
            return Some((pid, String::new()));
        }
        Some((pid, CStr::from_ptr(utf8).to_string_lossy().into_owned()))
    })
}

static LAST_APP: AtomicI32 = AtomicI32::new(0);

fn own_pid() -> i32 {
    std::process::id() as i32
}

/// Remembers the app in front, so text still lands there if WhisperLM came forward in between.
pub fn remember_front_app() {
    if let Some((pid, _)) = front_app() {
        if pid != own_pid() {
            LAST_APP.store(pid, Ordering::Relaxed);
        }
    }
}

fn return_to_last_app() {
    let last = LAST_APP.load(Ordering::Relaxed);
    if last == 0 || front_app().is_none_or(|(pid, _)| pid != own_pid()) {
        return;
    }
    autoreleasepool(|_| unsafe {
        let app: *mut AnyObject = msg_send![
            class!(NSRunningApplication),
            runningApplicationWithProcessIdentifier: last
        ];
        if !app.is_null() {
            let _: Bool = msg_send![app, activateWithOptions: 2usize];
        }
    });
    thread::sleep(Duration::from_millis(160));
}

/// Presses Command + V. Key 9 is V on every layout that has Latin letters on Command.
pub fn press_paste() -> Result<()> {
    return_to_last_app();
    unsafe {
        let source = CGEventSourceCreate(-1);
        for down in [true, false] {
            let event = CGEventCreateKeyboardEvent(source, 9, down);
            if event.is_null() {
                return Err("macOS didn't accept the paste.".into());
            }
            CGEventSetFlags(event, COMMAND);
            CGEventPost(0, event);
            CFRelease(event);
            thread::sleep(Duration::from_millis(12));
        }
        if !source.is_null() {
            CFRelease(source);
        }
    }
    Ok(())
}

// ---- Shortcuts made of modifier keys only ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Chord {
    ControlCommand,
    Key(u16),
}

fn parse_chord(spec: &str) -> Option<Chord> {
    match spec.trim().to_ascii_lowercase().as_str() {
        "ctrl+cmd" | "ctrl+win" => Some(Chord::ControlCommand),
        "fn" => Some(Chord::Key(63)),
        "right_alt" => Some(Chord::Key(61)),
        "right_cmd" => Some(Chord::Key(54)),
        _ => None,
    }
}

static CHORD: Mutex<Option<(AppHandle, Chord)>> = Mutex::new(None);
static WATCHING: Once = Once::new();

/// True when macOS can't register the shortcut as a normal one, so this module watches for it.
pub fn watch_hold(app: AppHandle, spec: &str) -> bool {
    let chord = parse_chord(spec);
    if let Ok(mut guard) = CHORD.lock() {
        *guard = chord.map(|c| (app, c));
    }
    if chord.is_some() {
        WATCHING.call_once(|| {
            thread::spawn(watch);
        });
    }
    chord.is_some()
}

fn held(chord: Chord) -> bool {
    const ALL: u64 = SHIFT | CONTROL | OPTION | COMMAND;
    unsafe {
        match chord {
            Chord::ControlCommand => CGEventSourceFlagsState(0) & ALL == CONTROL | COMMAND,
            Chord::Key(code) => CGEventSourceKeyState(0, code),
        }
    }
}

fn watch() {
    const KEY_DOWN: u32 = 10;
    let mut down = false;
    let mut cancelled = false;
    let mut keys = 0;
    let mut since = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(15));
        let Some((app, chord)) = CHORD.lock().ok().and_then(|g| g.clone()) else {
            down = false;
            thread::sleep(Duration::from_millis(200));
            continue;
        };
        let now = held(chord);
        let count = unsafe { CGEventSourceCounterForEventType(0, KEY_DOWN) };
        if now && !down {
            down = true;
            cancelled = false;
            keys = count;
            since = Instant::now();
            let _ = app.emit_to("main", "hold", true);
        } else if down && !now {
            down = false;
            if !cancelled {
                let _ = app.emit_to("main", "hold", false);
            }
        } else if down && !cancelled && count != keys && since.elapsed().as_millis() < 900 {
            // Another key joined in, so this was a shortcut such as Control-Command-Q and not speech.
            cancelled = true;
            let _ = app.emit_to("main", "hold-cancel", ());
        }
    }
}

// ---- Floating bar ------------------------------------------------------------------------------------------------------

/// Cursor in points, counted from the top left of the main screen.
pub fn cursor() -> Option<(f64, f64)> {
    unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let p = CGEventGetLocation(event);
        CFRelease(event);
        Some((p.x, p.y))
    }
}

/// Turns the bar's window into a panel, so clicking it leaves the app you're typing in in front.
pub fn make_panel(window: *mut c_void) {
    const NONACTIVATING: usize = 1 << 7;
    const ALL_SPACES: usize = 1;
    const STATIONARY: usize = 1 << 4;
    const OVER_FULL_SCREEN: usize = 1 << 8;
    const STATUS_LEVEL: isize = 25;
    let window = window as *mut AnyObject;
    if window.is_null() {
        return;
    }
    unsafe {
        ffi::object_setClass(window, class!(NSPanel));
        let mask: usize = msg_send![window, styleMask];
        let _: () = msg_send![window, setStyleMask: mask | NONACTIVATING];
        let _: () = msg_send![window, setFloatingPanel: Bool::YES];
        let _: () = msg_send![window, setBecomesKeyOnlyIfNeeded: Bool::YES];
        let _: () = msg_send![window, setHidesOnDeactivate: Bool::NO];
        let _: () =
            msg_send![window, setCollectionBehavior: ALL_SPACES | STATIONARY | OVER_FULL_SCREEN];
        let _: () = msg_send![window, setLevel: STATUS_LEVEL];
    }
}

pub fn chip_name() -> String {
    Command::new("/usr/sbin/sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_shortcuts() {
        assert_eq!(parse_chord("ctrl+cmd"), Some(Chord::ControlCommand));
        assert_eq!(parse_chord("Fn"), Some(Chord::Key(63)));
        assert_eq!(parse_chord("cmd+shift+space"), None);
        assert!(!held(Chord::ControlCommand));
    }

    #[test]
    fn reads_system_state_without_permissions() {
        assert!(cursor().is_some());
        assert!(!chip_name().is_empty());
        assert!(["granted", "denied", "ask"].contains(&microphone()));
        let _ = front_app();
    }
}
