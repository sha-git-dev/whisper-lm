use crate::{err, Result};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};
use std::time::{Duration, Instant};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder,
};
#[cfg(not(target_os = "macos"))]
use tauri::{PhysicalPosition, PhysicalSize};

// Fixed transparent canvas matching FlowPillWidget so morphing never resizes/jitters the OS window.
const CANVAS_H: (f64, f64) = (300.0, 104.0); // bottom dock (w, h)
const CANVAS_V: (f64, f64) = (300.0, 190.0); // right dock (w, h)
const EDGE_MARGIN: f64 = 8.0;
const ACTIVE_THICK: f64 = 34.0;

fn default_idle_opacity() -> u8 {
    100
}

fn default_hover_buttons() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockState {
    pub status: String, // "idle" | "recording" | "busy" | "slow" | "done" | "review" | "error" | "setup" | "loading"
    pub theme: String,  // "Midnight" | "Glass" | "Comic" | "Paper"
    pub position: String, // "bottom" | "right" | "off"
    #[serde(default)]
    pub meeting_active: bool,
    #[serde(default)]
    pub hotkey_label: String,
    #[serde(default)]
    pub message: String,
    #[serde(default = "default_idle_opacity")]
    pub idle_opacity: u8,
    #[serde(default = "default_hover_buttons")]
    pub hover_buttons: bool,
    #[serde(default)]
    pub target_state: String, // "editable" | "not_editable" | "unknown" | ""
    #[serde(default)]
    pub target_app: String,
    #[serde(default)]
    pub live_preview: String,
}

#[derive(Clone, Debug)]
struct DockMeta {
    position: String,
    status: String,
    meeting_active: bool,
    idle_opacity: u8,
    hover_buttons: bool,
    hovered: bool,
    dragging: bool,
    visible: bool,
    // Last physical canvas rect (x, y, w, h) & scale factor for click-through hit-testing
    origin: (i32, i32),
    scale: f64,
    custom_pos: Option<(i32, i32)>,
    last_work_area: Option<(i32, i32, u32, u32)>,
    interactive: bool,
}

impl Default for DockMeta {
    fn default() -> Self {
        Self {
            position: "bottom".to_owned(),
            status: "idle".to_owned(),
            meeting_active: false,
            idle_opacity: 100,
            hover_buttons: true,
            hovered: false,
            dragging: false,
            visible: false,
            origin: (0, 0),
            scale: 1.0,
            custom_pos: None,
            last_work_area: None,
            interactive: false,
        }
    }
}

static META: OnceLock<Mutex<DockMeta>> = OnceLock::new();
fn meta() -> &'static Mutex<DockMeta> {
    META.get_or_init(|| Mutex::new(DockMeta::default()))
}

static POLL_STARTED: AtomicBool = AtomicBool::new(false);

fn canvas_size(right: bool) -> (f64, f64) {
    if right {
        CANVAS_V
    } else {
        CANVAS_H
    }
}

fn anchor_local(right: bool) -> (f64, f64) {
    let (cw, ch) = canvas_size(right);
    if right {
        (cw - EDGE_MARGIN - ACTIVE_THICK / 2.0, ch / 2.0)
    } else {
        (cw / 2.0, ch - EDGE_MARGIN - ACTIVE_THICK / 2.0)
    }
}

/// Interactive hit rectangle in logical canvas coordinates (left, top, right, bottom).
/// Returns an empty rect `(0, 0, 0, 0)` when invisible & click-through at idle (`idle_opacity == 0 && !hover_buttons`).
fn interactive_rect_for(
    right: bool,
    status: &str,
    hovered: bool,
    idle_opacity: u8,
    hover_buttons: bool,
) -> (f64, f64, f64, f64) {
    let (ax, ay) = anchor_local(right);
    if status == "idle" {
        if idle_opacity == 0 && !hover_buttons {
            return (0.0, 0.0, 0.0, 0.0);
        }
        if hovered && hover_buttons {
            if right {
                // Hover controls (vertical mic 34x50 + gap 6 + rec 30x30 = 86 tall) + tooltip to the left
                return (ax - 175.0, ay - 54.0, ax + 24.0, ay + 54.0);
            } else {
                // Hover controls (horizontal mic 50x34 + gap 6 + rec 30x30 = 86 wide) + tooltip above
                return (ax - 110.0, ay - 62.0, ax + 110.0, ay + 24.0);
            }
        }
        // Minimal capsule hit area (tighter when hover buttons are off so it stays unobtrusive)
        let (along, across) = if hover_buttons { (35.0, 18.0) } else { (27.0, 11.0) };
        return if right {
            (ax - across, ay - along, ax + across, ay + along)
        } else {
            (ax - along, ay - across, ax + along, ay + across)
        };
    }
    if status == "recording" || status == "busy" {
        if right {
            (ax - 24.0, ay - 56.0, ax + 24.0, ay + 56.0)
        } else {
            (ax - 56.0, ay - 24.0, ax + 56.0, ay + 24.0)
        }
    } else if status == "copy_prompt" {
        if right {
            (ax - 256.0, ay - 24.0, ax + 24.0, ay + 24.0)
        } else {
            (ax - 144.0, ay - 24.0, ax + 144.0, ay + 24.0)
        }
    } else {
        // Horizontal status text pill ("Done", "Review clip", etc.)
        if right {
            (ax - 170.0, ay - 22.0, ax + 24.0, ay + 22.0)
        } else {
            (ax - 105.0, ay - 22.0, ax + 105.0, ay + 22.0)
        }
    }
}

#[cfg(test)]
fn interactive_rect(right: bool, status: &str, hovered: bool) -> (f64, f64, f64, f64) {
    interactive_rect_for(right, status, hovered, 100, true)
}

fn geometry(origin: (i32, i32), size: (u32, u32), scale: f64, right: bool) -> (i32, i32, u32, u32) {
    let (cw, ch) = canvas_size(right);
    let w = (cw * scale).round() as i32;
    let h = (ch * scale).round() as i32;
    let x = if right {
        origin.0 + size.0 as i32 - w
    } else {
        origin.0 + (size.0 as i32 - w) / 2
    };
    let y = if right {
        origin.1 + (size.1 as i32 - h) / 2
    } else {
        origin.1 + size.1 as i32 - h
    };
    (x, y, w as u32, h as u32)
}

fn clamp_to_work_area(
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    area_origin: (i32, i32),
    area_size: (u32, u32),
) -> (i32, i32) {
    let min_x = area_origin.0;
    let min_y = area_origin.1;
    let max_x = area_origin.0 + area_size.0 as i32 - w as i32;
    let max_y = area_origin.1 + area_size.1 as i32 - h as i32;
    let cx = if max_x >= min_x {
        x.clamp(min_x, max_x)
    } else {
        min_x
    };
    let cy = if max_y >= min_y {
        y.clamp(min_y, max_y)
    } else {
        min_y
    };
    (cx, cy)
}

#[cfg(any(target_os = "windows", test))]
fn rects_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

#[cfg(any(target_os = "windows", test))]
fn is_taskbar_class(class_name: &str) -> bool {
    matches!(class_name, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

#[cfg(any(target_os = "windows", test))]
fn is_transient_overlay_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "#32768"
            | "tooltips_class32"
            | "MultitaskingViewFrame"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
    )
}

#[cfg(target_os = "windows")]
mod win32_dock {
    use super::{is_taskbar_class, is_transient_overlay_class, rects_overlap};

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    /// Puts a window on the taskbar whatever its other flags say, so the bar must not have it.
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    const HWND_TOPMOST: isize = -1;
    const GW_HWNDPREV: u32 = 3;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOOWNERZORDER: u32 = 0x0200;
    const SW_SHOWNOACTIVATE: i32 = 4;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn ShowWindow(hwnd: isize, cmd_show: i32) -> i32;
        fn GetCursorPos(pt: *mut Point) -> i32;
        fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn GetClassNameW(hwnd: isize, class_name: *mut u16, max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: isize) -> i32;
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut pt = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    unsafe fn window_class(hwnd: isize) -> String {
        let mut buf = [0u16; 128];
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }

    unsafe fn is_obscured_or_not_topmost(handle: isize) -> bool {
        if IsWindowVisible(handle) == 0 {
            return true;
        }
        let ex = GetWindowLongPtrW(handle, GWL_EXSTYLE);
        if (ex & WS_EX_TOPMOST) == 0 {
            return true;
        }
        let mut dock_rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(handle, &mut dock_rect) == 0 {
            return false;
        }
        let drect = (
            dock_rect.left,
            dock_rect.top,
            dock_rect.right,
            dock_rect.bottom,
        );
        let own_pid = std::process::id();
        let mut cur = GetWindow(handle, GW_HWNDPREV);
        while cur != 0 {
            if IsWindowVisible(cur) != 0 {
                let mut pid = 0u32;
                GetWindowThreadProcessId(cur, &mut pid);
                if pid != own_pid {
                    let cls = window_class(cur);
                    if !is_transient_overlay_class(&cls) {
                        if is_taskbar_class(&cls) {
                            return true;
                        }
                        let cur_ex = GetWindowLongPtrW(cur, GWL_EXSTYLE);
                        if (cur_ex & WS_EX_TOPMOST) != 0 {
                            let mut r = Rect {
                                left: 0,
                                top: 0,
                                right: 0,
                                bottom: 0,
                            };
                            if GetWindowRect(cur, &mut r) != 0
                                && rects_overlap(drect, (r.left, r.top, r.right, r.bottom))
                            {
                                return true;
                            }
                        }
                    }
                }
            }
            cur = GetWindow(cur, GW_HWNDPREV);
        }
        false
    }

    /// Re-raises the dock above the Windows taskbar and any overlapping topmost bar without stealing focus.
    pub fn ensure_topmost(win: &tauri::WebviewWindow) {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let handle = hwnd.0 as isize;
                if !is_obscured_or_not_topmost(handle) {
                    return;
                }
                if IsWindowVisible(handle) == 0 {
                    ShowWindow(handle, SW_SHOWNOACTIVATE);
                }
                SetWindowPos(
                    handle,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                );
            }
        }
    }

    pub fn set_click_through(win: &tauri::WebviewWindow, pass_through: bool) {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let h = hwnd.0 as isize;
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                let base = (ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
                let next = if pass_through {
                    base | WS_EX_TRANSPARENT
                } else {
                    base & !WS_EX_TRANSPARENT
                };
                if next != ex {
                    SetWindowLongPtrW(h, GWL_EXSTYLE, next);
                }
            }
        }
    }

    pub fn place_and_show(
        win: &tauri::WebviewWindow,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        pass_through: bool,
    ) {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let handle = hwnd.0 as isize;
                let ex = GetWindowLongPtrW(handle, GWL_EXSTYLE);
                let mut next = (ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
                if pass_through {
                    next |= WS_EX_TRANSPARENT;
                } else {
                    next &= !WS_EX_TRANSPARENT;
                }
                SetWindowLongPtrW(handle, GWL_EXSTYLE, next);
                SetWindowPos(
                    handle,
                    HWND_TOPMOST,
                    x,
                    y,
                    w as i32,
                    h as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                ShowWindow(handle, SW_SHOWNOACTIVATE);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn start_cursor_watcher(app: AppHandle) {
    if POLL_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut last_screen_check = Instant::now();
        let mut last_z_check = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(28));
            let snap = match meta().lock() {
                Ok(g) => g.clone(),
                Err(_) => continue,
            };
            if !snap.visible || snap.position == "off" {
                continue;
            }
            let Some((cx, cy)) = win32_dock::cursor_pos() else {
                continue;
            };
            let Some(dock) = app.get_webview_window("dock") else {
                continue;
            };

            let right = snap.position == "right";
            let lx = (cx - snap.origin.0) as f64 / snap.scale.max(0.5);
            let ly = (cy - snap.origin.1) as f64 / snap.scale.max(0.5);
            let (x0, y0, x1, y1) = interactive_rect_for(
                right,
                &snap.status,
                snap.hovered,
                snap.idle_opacity,
                snap.hover_buttons,
            );
            let has_hit_zone = x1 > x0 && y1 > y0;
            let inside = snap.dragging
                || (has_hit_zone && lx >= x0 && lx <= x1 && ly >= y0 && ly <= y1);

            if inside != snap.interactive {
                win32_dock::set_click_through(&dock, !inside);
                if let Ok(mut g) = meta().lock() {
                    g.interactive = inside;
                }
            }

            // Keep the floating dock above the Windows taskbar and any overlapping topmost bar.
            if !snap.dragging && last_z_check.elapsed() >= Duration::from_millis(250) {
                last_z_check = Instant::now();
                win32_dock::ensure_topmost(&dock);
            }

            // Follow active monitor and work-area changes every ~450 ms (taskbar resize/auto-hide/DPI).
            if !snap.dragging
                && !snap.hovered
                && snap.custom_pos.is_none()
                && last_screen_check.elapsed() >= Duration::from_millis(450)
            {
                last_screen_check = Instant::now();
                if let Ok(Some(mon)) = dock.monitor_from_point(cx as f64, cy as f64) {
                    let area = mon.work_area();
                    let scale = mon.scale_factor();
                    let work_rect = (
                        area.position.x,
                        area.position.y,
                        area.size.width,
                        area.size.height,
                    );
                    if snap.last_work_area != Some(work_rect) || (snap.scale - scale).abs() > 0.001 {
                        let (x, y, w, h) = geometry(
                            (area.position.x, area.position.y),
                            (area.size.width, area.size.height),
                            scale,
                            right,
                        );
                        let _ = dock.set_position(PhysicalPosition::new(x, y));
                        let _ = dock.set_size(PhysicalSize::new(w, h));
                        win32_dock::place_and_show(&dock, x, y, w, h, !inside);
                        if let Ok(mut g) = meta().lock() {
                            g.origin = (x, y);
                            g.scale = scale;
                            g.last_work_area = Some(work_rect);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(target_os = "macos")]
use crate::mac::cursor;
#[cfg(target_os = "linux")]
use crate::linux::cursor;

/// macOS counts in points, and every screen has its own number of pixels per point. X11 counts in pixels.
#[cfg(not(target_os = "windows"))]
fn screen_at(window: &tauri::WebviewWindow, (x, y): (f64, f64)) -> Option<tauri::Monitor> {
    window.available_monitors().ok()?.into_iter().find(|m| {
        let k = if cfg!(target_os = "macos") { m.scale_factor() } else { 1.0 };
        let left = m.position().x as f64 / k;
        let top = m.position().y as f64 / k;
        x >= left
            && x < left + m.size().width as f64 / k
            && y >= top
            && y < top + m.size().height as f64 / k
    })
}

/// Clicks and hovering only reach the visible part of the bar. Everything around it belongs to the app below.
#[cfg(target_os = "linux")]
fn shape(app: &AppHandle) {
    use gtk::{cairo, prelude::{GtkWindowExt, WidgetExt}};
    let Ok(snap) = meta().lock().map(|g| g.clone()) else {
        return;
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(window) = handle
            .get_webview_window("dock")
            .and_then(|w| w.gtk_window().ok())
        else {
            return;
        };
        // GTK shrinks a window of fixed size to what its content asks for, and a web page asks for nothing.
        let (w, h) = canvas_size(snap.position == "right");
        if window.size_request() != (w as i32, h as i32) {
            window.set_size_request(w as i32, h as i32);
            let (x, y) = snap.origin;
            window.move_((x as f64 / snap.scale) as i32, (y as f64 / snap.scale) as i32);
        }
        let (x0, y0, x1, y1) = interactive_rect_for(
            snap.position == "right",
            &snap.status,
            snap.hovered,
            snap.idle_opacity,
            snap.hover_buttons,
        );
        let area = cairo::RectangleInt::new(
            x0 as i32,
            y0 as i32,
            (x1 - x0).max(0.0) as i32,
            (y1 - y0).max(0.0) as i32,
        );
        window.input_shape_combine_region(Some(&cairo::Region::create_rectangle(&area)));
    });
}

#[cfg(target_os = "linux")]
fn place(dock: &tauri::WebviewWindow, x: i32, y: i32, w: u32, h: u32, _scale: f64) -> Result<()> {
    dock.set_position(PhysicalPosition::new(x, y)).map_err(err)?;
    dock.set_size(PhysicalSize::new(w, h)).map_err(err)
}

#[cfg(target_os = "macos")]
fn place(dock: &tauri::WebviewWindow, x: i32, y: i32, w: u32, h: u32, scale: f64) -> Result<()> {
    dock.set_position(tauri::LogicalPosition::new(x as f64 / scale, y as f64 / scale))
        .map_err(err)?;
    dock.set_size(tauri::LogicalSize::new(w as f64 / scale, h as f64 / scale))
        .map_err(err)
}

/// Which part of the bar the cursor is on: "mic", "rec" or "" for none. A window that never takes the focus doesn't get
/// hover events from macOS, so the bar is told from here.
#[cfg(any(not(target_os = "windows"), test))]
fn hover_part(right: bool, status: &str, hovered: bool, x: f64, y: f64) -> &'static str {
    if status != "idle" {
        return "";
    }
    let (ax, ay) = anchor_local(right);
    let (along, across) = if right { (y - ay, x - ax) } else { (x - ax, y - ay) };
    let reach = if hovered { 50.0 } else { 35.0 };
    if along.abs() > reach || across.abs() > if hovered { 24.0 } else { 18.0 } {
        ""
    } else if along > 10.0 {
        "rec"
    } else {
        "mic"
    }
}

#[cfg(not(target_os = "windows"))]
fn start_cursor_watcher(app: AppHandle) {
    if POLL_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut last_screen_check = Instant::now();
        let mut last_part = "";
        loop {
            std::thread::sleep(Duration::from_millis(28));
            let snap = match meta().lock() {
                Ok(g) => g.clone(),
                Err(_) => continue,
            };
            if !snap.visible || snap.position == "off" {
                continue;
            }
            let Some((cx, cy)) = cursor() else {
                continue;
            };
            let Some(dock) = app.get_webview_window("dock") else {
                continue;
            };
            let right = snap.position == "right";
            let (lx, ly) = if cfg!(target_os = "macos") {
                (cx - snap.origin.0 as f64 / snap.scale, cy - snap.origin.1 as f64 / snap.scale)
            } else {
                ((cx - snap.origin.0 as f64) / snap.scale, (cy - snap.origin.1 as f64) / snap.scale)
            };
            let (x0, y0, x1, y1) = interactive_rect_for(
                right,
                &snap.status,
                snap.hovered,
                snap.idle_opacity,
                snap.hover_buttons,
            );
            let has_hit_zone = x1 > x0 && y1 > y0;
            let inside = snap.dragging
                || (has_hit_zone && lx >= x0 && lx <= x1 && ly >= y0 && ly <= y1);
            if inside != snap.interactive {
                #[cfg(target_os = "macos")]
                let _ = dock.set_ignore_cursor_events(!inside);
                if let Ok(mut g) = meta().lock() {
                    g.interactive = inside;
                }
            }
            let part = if snap.hover_buttons {
                hover_part(right, &snap.status, snap.hovered, lx, ly)
            } else {
                ""
            };
            if part != last_part && !snap.dragging {
                last_part = part;
                let _ = app.emit_to("dock", "dock-hover", part);
            }

            if last_screen_check.elapsed() < Duration::from_millis(450) {
                continue;
            }
            last_screen_check = Instant::now();
            #[cfg(target_os = "macos")]
            crate::mac::remember_front_app();
            if snap.dragging || snap.hovered || snap.custom_pos.is_some() {
                continue;
            }
            // Follow the screen in use, and make room when the Dock or the menu bar comes and goes.
            if let Some(mon) = screen_at(&dock, (cx, cy)) {
                let area = mon.work_area();
                let scale = mon.scale_factor();
                let (x, y, w, h) = geometry(
                    (area.position.x, area.position.y),
                    (area.size.width, area.size.height),
                    scale,
                    right,
                );
                if (x, y) != snap.origin || scale != snap.scale {
                    let _ = place(&dock, x, y, w, h, scale);
                    if let Ok(mut g) = meta().lock() {
                        g.origin = (x, y);
                        g.scale = scale;
                        g.last_work_area = Some((
                            area.position.x,
                            area.position.y,
                            area.size.width,
                            area.size.height,
                        ));
                    }
                }
            }
        }
    });
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let builder =
        WebviewWindowBuilder::new(app, "dock", WebviewUrl::App("index.html?view=dock".into()))
            .title("WhisperLM Dock")
            .inner_size(CANVAS_H.0, CANVAS_H.1)
            .visible(false)
            .decorations(false)
            .resizable(false)
            .shadow(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .focused(false)
            .focusable(false);
    let builder = builder.transparent(true);
    #[cfg(target_os = "macos")]
    let builder = builder
        .accept_first_mouse(true)
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled);
    let win = builder.build()?;
    #[cfg(target_os = "windows")]
    win32_dock::set_click_through(&win, true);
    #[cfg(target_os = "macos")]
    {
        crate::mac::make_panel(win.ns_window()?);
        win.set_ignore_cursor_events(true)?;
    }
    let _ = configure_dock(app.clone(), "bottom".to_owned());
    start_cursor_watcher(app.clone());
    let _ = win;
    Ok(())
}

#[tauri::command]
pub fn configure_dock(app: AppHandle, position: String) -> Result<()> {
    let dock = app.get_webview_window("dock").ok_or("Dock unavailable")?;
    if position == "off" {
        if let Ok(mut g) = meta().lock() {
            g.position = "off".to_owned();
            g.visible = false;
            g.hovered = false;
            g.dragging = false;
        }
        return dock.hide().map_err(err);
    }

    let right = position == "right";
    let screen = {
        #[cfg(target_os = "windows")]
        let cursor_mon = win32_dock::cursor_pos()
            .and_then(|(cx, cy)| dock.monitor_from_point(cx as f64, cy as f64).ok().flatten());
        #[cfg(not(target_os = "windows"))]
        let cursor_mon = cursor().and_then(|p| screen_at(&dock, p));

        cursor_mon
            .or_else(|| {
                app.get_webview_window("main").and_then(|m| {
                    m.current_monitor()
                        .ok()
                        .flatten()
                        .or_else(|| m.primary_monitor().ok().flatten())
                })
            })
            .or_else(|| dock.primary_monitor().ok().flatten())
            .or_else(|| {
                dock.available_monitors()
                    .ok()
                    .and_then(|v| v.into_iter().next())
            })
            .ok_or("Display unavailable")?
    };

    let area = screen.work_area();
    let scale = screen.scale_factor();
    let (mut x, mut y, w, h) = geometry(
        (area.position.x, area.position.y),
        (area.size.width, area.size.height),
        scale,
        right,
    );

    if let Ok(mut g) = meta().lock() {
        if g.position != position {
            g.custom_pos = None;
        } else if let Some((cx, cy)) = g.custom_pos {
            let (clamped_x, clamped_y) = clamp_to_work_area(
                cx,
                cy,
                w,
                h,
                (area.position.x, area.position.y),
                (area.size.width, area.size.height),
            );
            x = clamped_x;
            y = clamped_y;
            g.custom_pos = Some((x, y));
        }
        g.position = position;
        g.visible = true;
        g.origin = (x, y);
        g.scale = scale;
        g.last_work_area = Some((
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height,
        ));
        g.interactive = false;
    }

    #[cfg(target_os = "macos")]
    place(&dock, x, y, w, h, scale)?;
    #[cfg(not(target_os = "macos"))]
    {
        dock.set_position(PhysicalPosition::new(x, y))
            .map_err(err)?;
        dock.set_size(PhysicalSize::new(w, h)).map_err(err)?;
    }
    #[cfg(target_os = "windows")]
    {
        win32_dock::place_and_show(&dock, x, y, w, h, true);
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        dock.show().map_err(err)?;
        #[cfg(target_os = "linux")]
        shape(&app);
        Ok(())
    }
}

#[tauri::command]
pub fn dock_hover(app: AppHandle, hovered: bool) -> Result<()> {
    if let Ok(mut g) = meta().lock() {
        g.hovered = hovered;
        if hovered {
            g.interactive = true;
            #[cfg(target_os = "windows")]
            if let Some(dock) = app.get_webview_window("dock") {
                win32_dock::set_click_through(&dock, false);
                win32_dock::ensure_topmost(&dock);
            }
        }
    }
    #[cfg(target_os = "linux")]
    shape(&app);
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn dock_drag(app: AppHandle, dx: f64, dy: f64, dragging: bool) -> Result<()> {
    let dock = app.get_webview_window("dock").ok_or("Dock unavailable")?;
    let mut next_pos = None;
    #[cfg(target_os = "macos")]
    let mut scale = 1.0;
    if let Ok(mut g) = meta().lock() {
        g.dragging = dragging;
        #[cfg(target_os = "macos")]
        {
            scale = g.scale;
        }
        if dragging && (dx.abs() > 0.0 || dy.abs() > 0.0) {
            let mut x = g.origin.0 + (dx * g.scale).round() as i32;
            let mut y = g.origin.1 + (dy * g.scale).round() as i32;
            let (cw, ch) = canvas_size(g.position == "right");
            let w = (cw * g.scale).round() as u32;
            let h = (ch * g.scale).round() as u32;
            let center_x = x as f64 + w as f64 / 2.0;
            let center_y = y as f64 + h as f64 / 2.0;
            if let Ok(Some(mon)) = dock.monitor_from_point(center_x, center_y) {
                let area = mon.work_area();
                (x, y) = clamp_to_work_area(
                    x,
                    y,
                    w,
                    h,
                    (area.position.x, area.position.y),
                    (area.size.width, area.size.height),
                );
            }
            g.origin = (x, y);
            g.custom_pos = Some((x, y));
            next_pos = Some((x, y));
        }
    }
    if let Some((x, y)) = next_pos {
        #[cfg(target_os = "macos")]
        dock.set_position(tauri::LogicalPosition::new(x as f64 / scale, y as f64 / scale))
            .map_err(err)?;
        #[cfg(not(target_os = "macos"))]
        dock.set_position(PhysicalPosition::new(x, y))
            .map_err(err)?;
    }
    #[cfg(target_os = "windows")]
    if !dragging {
        win32_dock::ensure_topmost(&dock);
    }
    Ok(())
}

#[tauri::command]
pub fn dock_reset_position(app: AppHandle) -> Result<()> {
    let pos = if let Ok(mut g) = meta().lock() {
        g.custom_pos = None;
        g.position.clone()
    } else {
        "bottom".to_owned()
    };
    configure_dock(app, pos)
}

#[tauri::command]
pub fn dock_menu(app: AppHandle) -> Result<()> {
    let dock = app.get_webview_window("dock").ok_or("Dock unavailable")?;
    let snap = meta().lock().map(|g| g.clone()).unwrap_or_default();
    let dict_label = if snap.status == "recording" && !snap.meeting_active {
        "Stop Dictation"
    } else {
        "Start Dictation"
    };
    let rec_label = if snap.meeting_active {
        "Stop Recording"
    } else {
        "Start Recording"
    };
    let edge_label = if snap.position == "right" {
        "Dock to Bottom"
    } else {
        "Dock to Right Edge"
    };

    let i_dict = MenuItemBuilder::with_id("dock_dictate", dict_label).build(&app).map_err(err)?;
    let i_rec = MenuItemBuilder::with_id("dock_meeting", rec_label).build(&app).map_err(err)?;
    let i_open = MenuItemBuilder::with_id("dock_open", "Open WhisperLM").build(&app).map_err(err)?;
    let sep = PredefinedMenuItem::separator(&app).map_err(err)?;
    let i_edge = MenuItemBuilder::with_id("dock_move", edge_label).build(&app).map_err(err)?;
    let i_hide = MenuItemBuilder::with_id("dock_hide", "Hide Floating Bar").build(&app).map_err(err)?;

    let mut builder = MenuBuilder::new(&app)
        .item(&i_dict)
        .item(&i_rec)
        .item(&i_open)
        .item(&sep)
        .item(&i_edge);
    if snap.custom_pos.is_some() {
        let i_reset = MenuItemBuilder::with_id("dock_reset", "Reset Position")
            .build(&app)
            .map_err(err)?;
        builder = builder.item(&i_reset);
    }
    let menu = builder.item(&i_hide).build().map_err(err)?;
    dock.popup_menu(&menu).map_err(err)
}

pub fn handle_menu_id(app: &AppHandle, id: &str) -> bool {
    match id {
        "dock_dictate" => {
            let _ = app.emit_to("main", "dock-action", "dictate");
            true
        }
        "dock_meeting" => {
            let _ = app.emit_to("main", "dock-action", "meeting");
            true
        }
        "dock_open" => {
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.show();
                let _ = main.unminimize();
                let _ = main.set_focus();
            }
            true
        }
        "dock_move" => {
            let _ = app.emit_to("main", "dock-action", "move");
            true
        }
        "dock_reset" => {
            let _ = dock_reset_position(app.clone());
            true
        }
        "dock_hide" => {
            let _ = app.emit_to("main", "dock-action", "hide");
            true
        }
        _ => false,
    }
}

#[tauri::command]
pub fn dock_action(app: AppHandle, action: String) -> Result<()> {
    match action.as_str() {
        "open" => {
            let main = app.get_webview_window("main").ok_or("Window unavailable")?;
            main.show().map_err(err)?;
            main.unminimize().map_err(err)?;
            main.set_focus().map_err(err)
        }
        "dictate" | "meeting" | "ready" | "move" | "hide" | "copy_last" | "dismiss_copy" => {
            app.emit_to("main", "dock-action", action).map_err(err)
        }
        _ => Err("Unknown dock command".into()),
    }
}

#[tauri::command]
pub fn dock_status(app: AppHandle, status: String) -> Result<()> {
    if let Ok(mut g) = meta().lock() {
        g.status = status.clone();
    }
    app.emit_to("dock", "dock-status", status).map_err(err)
}

#[tauri::command]
pub fn dock_state(app: AppHandle, state: DockState) -> Result<()> {
    let mut became_active = false;
    let mut force_pass_through = false;
    if let Ok(mut g) = meta().lock() {
        became_active = g.visible && g.position != "off" && g.status != state.status;
        g.status = state.status.clone();
        g.meeting_active = state.meeting_active;
        g.idle_opacity = state.idle_opacity.min(100);
        g.hover_buttons = state.hover_buttons;
        if !g.hover_buttons {
            g.hovered = false;
        }
        if g.status == "idle" && g.idle_opacity == 0 && !g.hover_buttons && !g.dragging {
            g.interactive = false;
            force_pass_through = true;
        }
    }
    #[cfg(target_os = "windows")]
    if let Some(dock) = app.get_webview_window("dock") {
        if force_pass_through {
            win32_dock::set_click_through(&dock, true);
        }
        if became_active {
            win32_dock::ensure_topmost(&dock);
        }
    }
    #[cfg(target_os = "macos")]
    if force_pass_through {
        if let Some(dock) = app.get_webview_window("dock") {
            let _ = dock.set_ignore_cursor_events(true);
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = (became_active, force_pass_through);
    #[cfg(target_os = "macos")]
    let _ = became_active;
    #[cfg(target_os = "linux")]
    shape(&app);
    app.emit_to("dock", "dock-state", state).map_err(err)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    crate::caret::hide();
    crate::audio::restore_mute();
    crate::servers::stop_all();
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_uses_work_area_and_scale() {
        assert_eq!(
            geometry((-1920, 0), (1920, 1040), 1., false),
            (-1110, 936, 300, 104)
        );
        assert_eq!(
            geometry((1920, -500), (2560, 1400), 1.5, true),
            (4030, 57, 450, 285)
        );
    }

    #[test]
    fn hover_finds_the_button_under_the_cursor() {
        let (ax, ay) = anchor_local(false);
        assert_eq!(hover_part(false, "idle", false, ax, ay), "mic");
        assert_eq!(hover_part(false, "idle", true, ax + 28.0, ay), "rec");
        assert_eq!(hover_part(false, "idle", true, ax, ay - 60.0), "");
        assert_eq!(hover_part(false, "recording", true, ax, ay), "");
        let (ax, ay) = anchor_local(true);
        assert_eq!(hover_part(true, "idle", true, ax, ay + 28.0), "rec");
    }

    #[test]
    fn interactive_hit_zone_expands_on_hover() {
        let (ix0, iy0, ix1, iy1) = interactive_rect(false, "idle", false);
        let (hx0, hy0, hx1, hy1) = interactive_rect(false, "idle", true);
        assert!((ix1 - ix0) < (hx1 - hx0));
        assert!((iy1 - iy0) < (hy1 - hy0));
    }

    #[test]
    fn zero_opacity_without_hover_buttons_is_fully_click_through_at_idle() {
        assert_eq!(interactive_rect_for(false, "idle", false, 0, false), (0.0, 0.0, 0.0, 0.0));
        assert_eq!(interactive_rect_for(false, "idle", true, 0, false), (0.0, 0.0, 0.0, 0.0));
        // Still becomes interactive when recording or showing copy prompt.
        let (rx0, ry0, rx1, ry1) = interactive_rect_for(false, "recording", false, 0, false);
        assert!(rx1 > rx0 && ry1 > ry0);
        // Without hover buttons, hovering at non-zero opacity does not expand the rect.
        assert_eq!(
            interactive_rect_for(false, "idle", false, 50, false),
            interactive_rect_for(false, "idle", true, 50, false)
        );
    }

    #[test]
    fn copy_prompt_hit_zone_fits_canvas() {
        for right in [false, true] {
            let (cw, ch) = canvas_size(right);
            let (x0, y0, x1, y1) = interactive_rect(right, "copy_prompt", false);
            assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= cw && y1 <= ch);
            assert!(x1 - x0 >= 250.0);
        }
    }

    #[test]
    fn clamp_keeps_dock_above_taskbar_and_on_screen() {
        // Primary 2560x1440 with 48px bottom taskbar -> work area height 1392.
        assert_eq!(
            clamp_to_work_area(1130, 1340, 300, 104, (0, 0), (2560, 1392)),
            (1130, 1288)
        );
        // Dragged slightly higher stays where placed.
        assert_eq!(
            clamp_to_work_area(3140, 1233, 300, 104, (2560, -479), (1080, 1872)),
            (3140, 1233)
        );
        // Dragged off left/top edges snaps back inside work area.
        assert_eq!(
            clamp_to_work_area(2400, -600, 300, 104, (2560, -479), (1080, 1872)),
            (2560, -479)
        );
    }

    #[test]
    fn overlay_and_taskbar_classification() {
        assert!(rects_overlap((1130, 1288, 1430, 1392), (949, 1347, 1611, 1448)));
        assert!(!rects_overlap((3140, 1233, 3440, 1337), (2801, 1348, 3463, 1449)));
        assert!(is_taskbar_class("Shell_TrayWnd"));
        assert!(is_taskbar_class("Shell_SecondaryTrayWnd"));
        assert!(!is_taskbar_class("GPUI::Window"));
        assert!(is_transient_overlay_class("#32768"));
        assert!(is_transient_overlay_class("XamlExplorerHostIslandWindow"));
        assert!(!is_transient_overlay_class("GPUI::Window"));
        assert!(!is_transient_overlay_class("rustyfiles.DockBackdropLayered"));
    }
}
