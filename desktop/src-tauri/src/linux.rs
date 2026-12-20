//! What Linux does differently: shortcuts, pasting, the window list, other apps' sound and a second start.
//!
//! Everything here speaks X11. On Wayland the app runs through XWayland, where apps can't see each other's keys, so there
//! people bind a key of their desktop to `whisperlm-desktop --toggle`.
use crate::{capture::CaptureTarget, Result};
use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, Once, OnceLock},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{AtomEnum, ConnectionExt as _, ImageFormat, Window},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

fn fail(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// One connection for everything. `None` when there is no X11 at all.
fn x11() -> Option<&'static (RustConnection, Window)> {
    static CONNECTION: OnceLock<Option<(RustConnection, Window)>> = OnceLock::new();
    CONNECTION
        .get_or_init(|| {
            let (conn, screen) = x11rb::connect(None).ok()?;
            let root = conn.setup().roots.get(screen)?.root;
            Some((conn, root))
        })
        .as_ref()
}

pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
}

/// Call before any window exists. The floating bar places itself, which only X11 windows may do.
pub fn prepare() {
    if std::env::var_os("GDK_BACKEND").is_none() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
}

/// A program that ships next to this one.
pub fn bundled(name: &str) -> Option<PathBuf> {
    let file = std::env::current_exe().ok()?.parent()?.join(name);
    file.is_file().then_some(file)
}

/// The speech engine is built for processors from about 2014 on, which is what makes it fast.
pub fn processor_ok() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("fma")
        && std::is_x86_feature_detected!("f16c");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

// ---- A second start talks to the first ---------------------------------------------------------------------------------

fn socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("whisperlm-preview.sock")
}

/// True when WhisperLM was already running and got the message: "toggle" or "open".
pub fn tell_running(message: &str) -> bool {
    UnixStream::connect(socket()).is_ok_and(|mut s| s.write_all(message.as_bytes()).is_ok())
}

pub fn listen(app: AppHandle, open: fn(&AppHandle)) {
    let path = socket();
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return;
    };
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut message = String::new();
            let _ = stream.read_to_string(&mut message);
            if message == "toggle" {
                let _ = app.emit_to("main", "dictate", ());
            } else {
                open(&app);
            }
        }
    });
}

/// What to put into the desktop's own shortcut settings, where apps can't listen for keys themselves.
pub fn toggle_command() -> Option<String> {
    if !wayland() {
        return None;
    }
    let file = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())?;
    Some(format!("\"{}\" --toggle", file.display()))
}

// ---- Clipboard and pasting ---------------------------------------------------------------------------------------------

/// On X11 copied text lives inside the app that copied it, so the clipboard has to stay open.
pub fn copy(text: &str) -> Result<()> {
    with_clipboard(|c| c.set_text(text.to_owned()))
}

pub fn copied() -> Option<String> {
    with_clipboard(|c| c.get_text()).ok()
}

fn with_clipboard<T>(
    job: impl FnOnce(&mut arboard::Clipboard) -> std::result::Result<T, arboard::Error>,
) -> Result<T> {
    static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut guard = CLIPBOARD.lock().map_err(fail)?;
    if guard.is_none() {
        *guard = Some(arboard::Clipboard::new().map_err(fail)?);
    }
    job(guard.as_mut().unwrap()).map_err(fail)
}

const CONTROL_L: u8 = 37;
const SHIFT_L: u8 = 50;

pub fn press_paste() -> Result<()> {
    const COPIED: &str = "Your text is copied: press Ctrl + V to paste it.";
    if wayland() {
        // Works on the desktops that let a program type (Sway, Hyprland and others).
        let typed = Command::new("wtype")
            .args(["-M", "ctrl", "v", "-m", "ctrl"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        return if typed { Ok(()) } else { Err(COPIED.into()) };
    }
    let (conn, _) = x11().ok_or(COPIED)?;
    // The shortcut's own keys may still be down for a moment.
    let deadline = Instant::now() + Duration::from_millis(700);
    while Instant::now() < deadline && keys().is_some_and(|k| MODIFIERS.iter().any(|m| down(&k, *m))) {
        thread::sleep(Duration::from_millis(15));
    }
    let v = keycode_of(conn, 0x76).unwrap_or(55);
    // Terminals paste with Shift as well.
    let shift = is_terminal(&front_app());
    let mut steps = vec![(2u8, CONTROL_L)];
    if shift {
        steps.push((2, SHIFT_L));
    }
    steps.extend([(2, v), (3, v)]);
    if shift {
        steps.push((3, SHIFT_L));
    }
    steps.push((3, CONTROL_L));
    for (kind, key) in steps {
        conn.xtest_fake_input(kind, key, 0, x11rb::NONE, 0, 0, 0)
            .map_err(fail)?;
        conn.flush().map_err(fail)?;
        thread::sleep(Duration::from_millis(6));
    }
    Ok(())
}

fn is_terminal(app: &str) -> bool {
    let app = app.to_ascii_lowercase();
    ["term", "konsole", "kitty", "alacritty", "tilix", "ghostty", "wezterm"]
        .iter()
        .any(|t| app.contains(t))
}

fn keycode_of(conn: &RustConnection, keysym: u32) -> Option<u8> {
    let (first, last) = (conn.setup().min_keycode, conn.setup().max_keycode);
    let map = conn
        .get_keyboard_mapping(first, last - first + 1)
        .ok()?
        .reply()
        .ok()?;
    map.keysyms
        .chunks(map.keysyms_per_keycode as usize)
        .position(|k| k.first() == Some(&keysym))
        .map(|i| first + i as u8)
}

// ---- Shortcuts that are held down --------------------------------------------------------------------------------------

/// Both Control, Shift, Alt and Super keys.
const MODIFIERS: [u8; 8] = [37, 105, 50, 62, 64, 108, 133, 134];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Chord {
    ControlSuper,
    Key(u8),
}

fn parse_chord(spec: &str) -> Option<Chord> {
    match spec.trim().to_ascii_lowercase().as_str() {
        "ctrl+win" | "ctrl+cmd" => Some(Chord::ControlSuper),
        "right_ctrl" => Some(Chord::Key(105)),
        "pause" => Some(Chord::Key(127)),
        _ => None,
    }
}

fn keys() -> Option<[u8; 32]> {
    let (conn, _) = x11()?;
    Some(conn.query_keymap().ok()?.reply().ok()?.keys)
}

fn down(keys: &[u8; 32], code: u8) -> bool {
    keys[code as usize / 8] & (1 << (code % 8)) != 0
}

/// Whether the shortcut is held, and whether any other key is down with it.
fn held(keys: &[u8; 32], chord: Chord) -> (bool, bool) {
    let (on, own): (bool, &[u8]) = match chord {
        Chord::ControlSuper => (
            (down(keys, 37) || down(keys, 105)) && (down(keys, 133) || down(keys, 134)),
            &[37, 105, 133, 134],
        ),
        Chord::Key(k) => (down(keys, k), if k == 105 { &[105] } else { &[127] }),
    };
    let others = (8..=255u8).any(|k| down(keys, k) && !own.contains(&k));
    (on, others)
}

static CHORD: Mutex<Option<(AppHandle, Chord)>> = Mutex::new(None);
static WATCHING: Once = Once::new();

/// True when the shortcut is made of keys a desktop can't register, so this module watches for it.
pub fn watch_hold(app: AppHandle, spec: &str) -> bool {
    let chord = parse_chord(spec);
    if let Ok(mut guard) = CHORD.lock() {
        *guard = chord.map(|c| (app, c));
    }
    if chord.is_some() && x11().is_some() {
        WATCHING.call_once(|| {
            thread::spawn(watch);
        });
    }
    chord.is_some()
}

fn watch() {
    let mut on = false;
    let mut cancelled = false;
    let mut since = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(15));
        let current = CHORD.lock().ok().and_then(|g| g.clone());
        let (Some((app, chord)), Some(state)) = (current, keys()) else {
            on = false;
            thread::sleep(Duration::from_millis(200));
            continue;
        };
        let (now, others) = held(&state, chord);
        if now && !on {
            // Ctrl + Super + another key is somebody else's shortcut.
            if others {
                continue;
            }
            on = true;
            cancelled = false;
            since = Instant::now();
            let _ = app.emit_to("main", "hold", true);
        } else if on && !now {
            on = false;
            if !cancelled {
                let _ = app.emit_to("main", "hold", false);
            }
        } else if on && others && !cancelled && since.elapsed().as_millis() < 900 {
            cancelled = true;
            let _ = app.emit_to("main", "hold-cancel", ());
        }
    }
}

// ---- Cursor, windows and screens ----------------------------------------------------------------------------------------

pub fn cursor() -> Option<(f64, f64)> {
    let (conn, root) = x11()?;
    let p = conn.query_pointer(*root).ok()?.reply().ok()?;
    Some((p.root_x as f64, p.root_y as f64))
}

fn property(window: Window, name: &str, length: u32) -> Option<Vec<u8>> {
    let (conn, _) = x11()?;
    let atom = conn.intern_atom(true, name.as_bytes()).ok()?.reply().ok()?.atom;
    if atom == x11rb::NONE {
        return None;
    }
    let reply = conn
        .get_property(false, window, atom, AtomEnum::ANY, 0, length)
        .ok()?
        .reply()
        .ok()?;
    (!reply.value.is_empty()).then_some(reply.value)
}

fn numbers(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

fn text(window: Window, name: &str) -> Option<String> {
    let raw = property(window, name, 512)?;
    let value = String::from_utf8_lossy(&raw).trim().to_owned();
    (!value.is_empty()).then_some(value)
}

/// "org.gnome.TextEditor" reads better as "TextEditor".
fn app_name(class: &[u8]) -> String {
    let parts: Vec<String> = class
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    let name = parts.last().cloned().unwrap_or_default();
    let short = name.rsplit('.').next().unwrap_or(&name).replace(['-', '_'], " ");
    let mut letters = short.chars();
    letters
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + letters.as_str())
        .unwrap_or_default()
}

pub fn front_app() -> String {
    let Some((_, root)) = x11() else {
        return String::new();
    };
    property(*root, "_NET_ACTIVE_WINDOW", 1)
        .and_then(|b| numbers(&b).first().copied())
        .filter(|w| *w != 0)
        .and_then(|w| property(w, "WM_CLASS", 256))
        .map(|c| app_name(&c))
        .unwrap_or_default()
}

/// A small picture of a part of the screen.
fn picture(x: i32, y: i32, width: u32, height: u32) -> Option<String> {
    let (conn, root) = x11()?;
    let image = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            *root,
            x.try_into().ok()?,
            y.try_into().ok()?,
            width.try_into().ok()?,
            height.try_into().ok()?,
            !0,
        )
        .ok()?
        .reply()
        .ok()?;
    if image.data.len() < (width * height * 4) as usize {
        return None;
    }
    let small_w = width.min(320);
    let small_h = (height * small_w / width).max(1);
    let mut rgb = Vec::with_capacity((small_w * small_h * 3) as usize);
    for row in 0..small_h {
        for col in 0..small_w {
            let at = ((row * height / small_h) * width + col * width / small_w) as usize * 4;
            rgb.extend([image.data[at + 2], image.data[at + 1], image.data[at]]);
        }
    }
    let bmp = crate::capture::encode_bmp_24(small_w, small_h, &rgb);
    Some(format!(
        "data:image/bmp;base64,{}",
        crate::engines::base64_encode(&bmp)
    ))
}

pub fn list_targets(previews: bool) -> Vec<CaptureTarget> {
    let Some((conn, root)) = x11().filter(|_| !wayland()) else {
        return Vec::new();
    };
    let Some(desk) = conn.get_geometry(*root).ok().and_then(|c| c.reply().ok()) else {
        return Vec::new();
    };
    let (desk_w, desk_h) = (desk.width as i32, desk.height as i32);
    let shot = |x, y, w: i32, h: i32| previews.then(|| picture(x, y, w as u32, h as u32)).flatten();
    let mut screens = Vec::new();
    if let Some(list) = conn
        .randr_get_monitors(*root, true)
        .ok()
        .and_then(|c| c.reply().ok())
    {
        for (i, m) in list.monitors.iter().enumerate() {
            let (x, y, w, h) = (m.x as i32, m.y as i32, m.width as i32, m.height as i32);
            screens.push(CaptureTarget {
                id: format!("screen-{}", i + 1),
                kind: "screen".into(),
                label: if m.primary && list.monitors.len() > 1 {
                    format!("Screen {} (Main)", i + 1)
                } else {
                    format!("Screen {}", i + 1)
                },
                subtitle: format!("{w}×{h}"),
                x,
                y,
                width: w,
                height: h,
                window_title: None,
                preview: shot(x, y, w, h),
            });
        }
    }
    let mut targets = Vec::new();
    if screens.len() != 1 {
        targets.push(CaptureTarget {
            id: "all_screens".into(),
            kind: "all_screens".into(),
            label: "All Screens".into(),
            subtitle: format!("{} displays · {desk_w}×{desk_h}", screens.len().max(1)),
            x: 0,
            y: 0,
            width: desk_w,
            height: desk_h,
            window_title: None,
            preview: shot(0, 0, desk_w, desk_h),
        });
    }
    targets.append(&mut screens);

    let windows = property(*root, "_NET_CLIENT_LIST_STACKING", 1024)
        .or_else(|| property(*root, "_NET_CLIENT_LIST", 1024))
        .map(|b| numbers(&b))
        .unwrap_or_default();
    let atom = |name: &str| {
        conn.intern_atom(true, name.as_bytes())
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(0, |r| r.atom)
    };
    let hidden = [atom("_NET_WM_STATE_HIDDEN"), atom("_NET_WM_STATE_SKIP_TASKBAR")];
    let panels = [atom("_NET_WM_WINDOW_TYPE_DOCK"), atom("_NET_WM_WINDOW_TYPE_DESKTOP")];
    for window in windows.into_iter().rev() {
        let has = |name: &str, unwanted: &[u32]| {
            property(window, name, 64)
                .is_some_and(|b| numbers(&b).iter().any(|a| *a != 0 && unwanted.contains(a)))
        };
        if has("_NET_WM_STATE", &hidden) || has("_NET_WM_WINDOW_TYPE", &panels) {
            continue;
        }
        let Some(title) = text(window, "_NET_WM_NAME").or_else(|| text(window, "WM_NAME")) else {
            continue;
        };
        if title.starts_with("WhisperLM") {
            continue;
        }
        let Some(size) = conn.get_geometry(window).ok().and_then(|c| c.reply().ok()) else {
            continue;
        };
        let Some(at) = conn
            .translate_coordinates(window, *root, 0, 0)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            continue;
        };
        // Only the part that is on the screen can be filmed.
        let left = (at.dst_x as i32).max(0);
        let top = (at.dst_y as i32).max(0);
        let w = (at.dst_x as i32 + size.width as i32).min(desk_w) - left;
        let h = (at.dst_y as i32 + size.height as i32).min(desk_h) - top;
        if w < 120 || h < 80 {
            continue;
        }
        let app = property(window, "WM_CLASS", 256)
            .map(|c| app_name(&c))
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| title.clone());
        targets.push(CaptureTarget {
            id: format!("win-{window}"),
            kind: "window".into(),
            label: app,
            subtitle: format!("{w}×{h}"),
            x: left,
            y: top,
            width: w,
            height: h,
            window_title: Some(title),
            preview: shot(left, top, w, h),
        });
    }
    targets
}

/// FFmpeg's name for this X11 screen, such as ":0.0".
pub fn display() -> String {
    std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into())
}

pub fn desktop_size() -> Option<(i32, i32)> {
    let (conn, root) = x11()?;
    let g = conn.get_geometry(*root).ok()?.reply().ok()?;
    Some((g.width as i32, g.height as i32))
}

// ---- The sound of other apps --------------------------------------------------------------------------------------------

pub type Blocks = Vec<(f64, Vec<f32>)>;

/// What the computer itself plays, read through PulseAudio or PipeWire.
pub struct SystemSound {
    child: Child,
    reader: thread::JoinHandle<()>,
    blocks: Arc<Mutex<Blocks>>,
}

impl SystemSound {
    pub fn start(origin: Instant, rate: usize) -> Option<Self> {
        let mut child = Command::new("parec")
            .args(["--device=@DEFAULT_MONITOR@", "--format=float32le", "--channels=1"])
            .args([&format!("--rate={rate}"), "--latency-msec=40", "--client-name=WhisperLM"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut pipe = child.stdout.take()?;
        let blocks = Arc::new(Mutex::new(Blocks::new()));
        let sink = blocks.clone();
        let reader = thread::spawn(move || {
            let mut raw = vec![0u8; rate / 25 * 4];
            let mut end = f64::NEG_INFINITY;
            while pipe.read_exact(&mut raw).is_ok() {
                let block: Vec<f32> = raw
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let arrived = origin.elapsed().as_secs_f64();
                let next = end + block.len() as f64 / rate as f64;
                end = if (arrived - next).abs() > 0.3 { arrived } else { next };
                if let Ok(mut guard) = sink.lock() {
                    guard.push((end, block));
                }
            }
        });
        Some(Self { child, reader, blocks })
    }

    pub fn finish(mut self) -> Blocks {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = self.reader.join();
        self.blocks
            .lock()
            .map(|mut b| std::mem::take(&mut *b))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(codes: &[u8]) -> [u8; 32] {
        let mut keys = [0u8; 32];
        for c in codes {
            keys[*c as usize / 8] |= 1 << (c % 8);
        }
        keys
    }

    #[test]
    fn held_shortcuts() {
        let chord = parse_chord("ctrl+win").unwrap();
        assert_eq!(held(&pressed(&[37, 133]), chord), (true, false));
        assert_eq!(held(&pressed(&[105, 134]), chord), (true, false));
        assert_eq!(held(&pressed(&[37]), chord).0, false);
        assert_eq!(held(&pressed(&[37, 133, 24]), chord), (true, true));
        assert_eq!(parse_chord("f9"), None);
    }

    #[test]
    fn readable_app_names() {
        assert_eq!(app_name(b"org.gnome.TextEditor\0org.gnome.TextEditor\0"), "TextEditor");
        assert_eq!(app_name(b"navigator\0firefox\0"), "Firefox");
        assert_eq!(app_name(b""), "");
        assert!(is_terminal("Gnome terminal"));
        assert!(!is_terminal("Firefox"));
    }
}
