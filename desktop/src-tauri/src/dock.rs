use crate::{err, Result};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};
use std::time::{Duration, Instant};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

// Fixed transparent canvas matching FlowPillWidget so morphing never resizes/jitters the OS window.
const CANVAS_H: (f64, f64) = (300.0, 104.0); // bottom dock (w, h)
const CANVAS_V: (f64, f64) = (300.0, 190.0); // right dock (w, h)
const EDGE_MARGIN: f64 = 8.0;
const ACTIVE_THICK: f64 = 34.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockState {
    pub status: String, // "idle" | "recording" | "busy" | "done" | "review" | "error" | "setup" | "loading"
    pub theme: String,  // "Midnight" | "Glass" | "Comic" | "Paper"
    pub position: String, // "bottom" | "right" | "off"
    #[serde(default)]
    pub meeting_active: bool,
    #[serde(default)]
    pub hotkey_label: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Debug)]
struct DockMeta {
    position: String,
    status: String,
    meeting_active: bool,
    hovered: bool,
    dragging: bool,
    visible: bool,
    // Last physical canvas rect (x, y, w, h) & scale factor for click-through hit-testing
    origin: (i32, i32),
    scale: f64,
    custom_pos: Option<(i32, i32)>,
    last_monitor_origin: Option<(i32, i32)>,
    interactive: bool,
}

impl Default for DockMeta {
    fn default() -> Self {
        Self {
            position: "bottom".to_owned(),
            status: "idle".to_owned(),
            meeting_active: false,
            hovered: false,
            dragging: false,
            visible: false,
            origin: (0, 0),
            scale: 1.0,
            custom_pos: None,
            last_monitor_origin: None,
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
/// Matches FlowPillWidget's idle capsule + 10px hit pad, expanded when hovered/active/busy.
fn interactive_rect(right: bool, status: &str, hovered: bool) -> (f64, f64, f64, f64) {
    let (ax, ay) = anchor_local(right);
    if hovered && status == "idle" {
        if right {
            // Hover controls (vertical mic 34x50 + gap 6 + rec 30x30 = 86 tall) + tooltip to the left
            (ax - 175.0, ay - 54.0, ax + 24.0, ay + 54.0)
        } else {
            // Hover controls (horizontal mic 50x34 + gap 6 + rec 30x30 = 86 wide) + tooltip above
            (ax - 110.0, ay - 62.0, ax + 110.0, ay + 24.0)
        }
    } else if status == "idle" {
        // Tiny 46x10 capsule with generous 12px hit pad so it's effortless to hover
        if right {
            (ax - 18.0, ay - 35.0, ax + 18.0, ay + 35.0)
        } else {
            (ax - 35.0, ay - 18.0, ax + 35.0, ay + 18.0)
        }
    } else if status == "recording" || status == "busy" {
        if right {
            (ax - 24.0, ay - 56.0, ax + 24.0, ay + 56.0)
        } else {
            (ax - 56.0, ay - 24.0, ax + 56.0, ay + 24.0)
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

#[cfg(target_os = "windows")]
mod win32_dock {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    const HWND_TOPMOST: isize = -1;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SW_SHOWNOACTIVATE: i32 = 4;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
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
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut pt = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    pub fn set_click_through(win: &tauri::WebviewWindow, pass_through: bool) {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let h = hwnd.0 as isize;
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                let base = ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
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
                let mut next = ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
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
            let (x0, y0, x1, y1) = interactive_rect(right, &snap.status, snap.hovered);
            let inside = snap.dragging || (lx >= x0 && lx <= x1 && ly >= y0 && ly <= y1);

            if inside != snap.interactive {
                win32_dock::set_click_through(&dock, !inside);
                if let Ok(mut g) = meta().lock() {
                    g.interactive = inside;
                }
            }

            // Follow active monitor every ~450 ms (just like FlowPillWidget._follow_active_screen)
            if !snap.dragging
                && !snap.hovered
                && snap.custom_pos.is_none()
                && last_screen_check.elapsed() >= Duration::from_millis(450)
            {
                last_screen_check = Instant::now();
                if let Ok(Some(mon)) = dock.monitor_from_point(cx as f64, cy as f64) {
                    let area = mon.work_area();
                    let mon_origin = (area.position.x, area.position.y);
                    if snap.last_monitor_origin != Some(mon_origin) {
                        let scale = mon.scale_factor();
                        let (x, y, w, h) = geometry(
                            mon_origin,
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
                            g.last_monitor_origin = Some(mon_origin);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn start_cursor_watcher(_app: AppHandle) {}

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
    #[cfg(target_os = "windows")]
    let builder = builder.transparent(true);
    let win = builder.build()?;
    #[cfg(target_os = "windows")]
    win32_dock::set_click_through(&win, true);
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
        let cursor_mon: Option<tauri::Monitor> = None;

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
            x = cx;
            y = cy;
        }
        g.position = position;
        g.visible = true;
        g.origin = (x, y);
        g.scale = scale;
        g.last_monitor_origin = Some((area.position.x, area.position.y));
        g.interactive = false;
    }

    dock.set_position(PhysicalPosition::new(x, y))
        .map_err(err)?;
    dock.set_size(PhysicalSize::new(w, h)).map_err(err)?;
    #[cfg(target_os = "windows")]
    {
        win32_dock::place_and_show(&dock, x, y, w, h, true);
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        dock.show().map_err(err)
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
            }
        }
    }
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn dock_drag(app: AppHandle, dx: f64, dy: f64, dragging: bool) -> Result<()> {
    let dock = app.get_webview_window("dock").ok_or("Dock unavailable")?;
    let mut next_pos = None;
    if let Ok(mut g) = meta().lock() {
        g.dragging = dragging;
        if dragging && (dx.abs() > 0.0 || dy.abs() > 0.0) {
            let x = g.origin.0 + (dx * g.scale).round() as i32;
            let y = g.origin.1 + (dy * g.scale).round() as i32;
            g.origin = (x, y);
            g.custom_pos = Some((x, y));
            next_pos = Some((x, y));
        }
    }
    if let Some((x, y)) = next_pos {
        dock.set_position(PhysicalPosition::new(x, y))
            .map_err(err)?;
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
        "dictate" | "meeting" | "ready" | "move" | "hide" => {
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
    if let Ok(mut g) = meta().lock() {
        g.status = state.status.clone();
        g.meeting_active = state.meeting_active;
    }
    app.emit_to("dock", "dock-state", state).map_err(err)
}

#[tauri::command]
pub fn quit_preview(app: AppHandle) {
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
    fn interactive_hit_zone_expands_on_hover() {
        let (ix0, iy0, ix1, iy1) = interactive_rect(false, "idle", false);
        let (hx0, hy0, hx1, hy1) = interactive_rect(false, "idle", true);
        assert!((ix1 - ix0) < (hx1 - hx0));
        assert!((iy1 - iy0) < (hy1 - hy0));
    }
}
