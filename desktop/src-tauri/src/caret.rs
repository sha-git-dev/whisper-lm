//! Ultra-lightweight native pulsing blue caret indicator (Windows).
//!
//! Draws a tiny click-through, non-focusable layered window (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`)
//! right next to the active text cursor while dictating, so the user knows immediately that
//! WhisperLM is writing into that exact field. Uses zero WebView overhead and 0% CPU when hidden.

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, MonitorFromPoint,
        GetMonitorInfoW, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB,
        BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO,
        MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, RegisterClassW,
        SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, HWND_TOPMOST, MSG,
        PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::PCWSTR;

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct BeaconState {
        visible: bool,
        x: i32,
        y: i32,
        height: i32,
        busy: bool,
    }

    struct Shared {
        state: Mutex<BeaconState>,
        cv: Condvar,
    }

    static SHARED: OnceLock<Shared> = OnceLock::new();
    fn shared() -> &'static Shared {
        SHARED.get_or_init(|| {
            let s = Shared {
                state: Mutex::new(BeaconState::default()),
                cv: Condvar::new(),
            };
            std::thread::spawn(run_loop);
            s
        })
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn clamp_to_monitor(x: i32, y: i32, size: i32) -> (i32, i32) {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                let r: RECT = info.rcWork;
                let max_x = (r.right - size - 4).max(r.left + 4);
                let max_y = (r.bottom - size - 4).max(r.top + 4);
                return (x.clamp(r.left + 4, max_x), y.clamp(r.top + 4, max_y));
            }
        }
        (x, y)
    }

    /// Renders a crisp anti-aliased pulsing blue dictation orb with a minimal white mic glyph
    /// into premultiplied BGRA pixels.
    fn render_frame(buf: &mut [u8], size: usize, phase: f32, voice: f32, busy: bool) {
        let s = size as f32;
        let cx = s * 0.5;
        let cy = s * 0.5;
        let pulse = 0.5 + 0.5 * phase.sin();
        let boost = if busy { 0.35 } else { (voice * 1.4).min(1.0) };
        let halo_r = s * (0.37 + 0.08 * pulse + 0.05 * boost);
        let core_r = s * (0.265 + 0.015 * boost);

        // Color palette: iOS-inspired vibrant blue (#2563EB / #3B82F6), shifting slightly cooler when busy.
        let (cr, cg, cb) = if busy {
            (99.0f32, 102.0f32, 241.0f32) // indigo-500
        } else {
            (37.0f32, 122.0f32, 255.0f32) // electric dictation blue
        };
        let (hr, hg, hb) = if busy {
            (129.0f32, 140.0f32, 248.0f32)
        } else {
            (59.0f32, 148.0f32, 255.0f32)
        };

        for py in 0..size {
            let dy = py as f32 + 0.5 - cy;
            for px in 0..size {
                let dx = px as f32 + 0.5 - cx;
                let dist = (dx * dx + dy * dy).sqrt();

                let mut r = 0.0f32;
                let mut g = 0.0f32;
                let mut b = 0.0f32;
                let mut a = 0.0f32;

                // Soft pulsing outer halo ring
                if dist < halo_r + 2.0 {
                    let t = (1.0 - (dist - core_r * 0.85) / (halo_r - core_r * 0.85).max(1.0))
                        .clamp(0.0, 1.0);
                    let halo_a = t * t * (0.28 + 0.24 * pulse + 0.2 * boost);
                    r = hr;
                    g = hg;
                    b = hb;
                    a = halo_a;
                }

                // Crisp solid inner blue pill/circle with subtle white rim
                let core_cov = (core_r + 0.7 - dist).clamp(0.0, 1.0);
                if core_cov > 0.0 {
                    // Subtle top-left highlight gradient for depth
                    let shade = (1.0 - (dy / core_r) * 0.14).clamp(0.86, 1.12);
                    let rr = (cr * shade).min(255.0);
                    let gg = (cg * shade).min(255.0);
                    let bb = (cb * shade).min(255.0);
                    let oa = core_cov * 0.96;
                    r = rr * oa + r * a * (1.0 - oa);
                    g = gg * oa + g * a * (1.0 - oa);
                    b = bb * oa + b * a * (1.0 - oa);
                    a = oa + a * (1.0 - oa);
                    if a > 0.001 {
                        r /= a;
                        g /= a;
                        b /= a;
                    }
                }

                // Minimal white microphone glyph (or 3 pulsing dots when busy) centered inside core
                let nx = dx / core_r;
                let ny = dy / core_r;
                let mut glyph_a = 0.0f32;
                if busy {
                    for (idx, ox) in [-0.38f32, 0.0, 0.38].iter().enumerate() {
                        let dot_p = 0.45 + 0.55 * (phase * 1.4 - idx as f32 * 0.9).sin().max(0.0);
                        let dd = ((nx - ox).powi(2) + ny.powi(2)).sqrt();
                        let cov = (0.145 - dd) * core_r;
                        glyph_a = glyph_a.max(cov.clamp(0.0, 1.0) * dot_p);
                    }
                } else {
                    // Mic capsule: rounded rect x in [-0.17, 0.17], y in [-0.46, 0.12]
                    let qx = (nx.abs() - 0.03).max(0.0);
                    let qy = ((ny + 0.17).abs() - 0.15).max(0.0);
                    let cap_d = (qx * qx + qy * qy).sqrt() - 0.14;
                    glyph_a = glyph_a.max(((-cap_d) * core_r + 0.5).clamp(0.0, 1.0));

                    // Mic cradle arc below capsule: radius 0.31 centered at (0, -0.06), ny >= -0.06
                    if ny >= -0.08 {
                        let arc_d = ((nx * nx + (ny + 0.06).powi(2)).sqrt() - 0.31).abs() - 0.048;
                        glyph_a = glyph_a.max(((-arc_d) * core_r + 0.5).clamp(0.0, 1.0));
                    }
                    // Mic stem: x in [-0.048, 0.048], y in [0.25, 0.48]
                    if nx.abs() <= 0.08 && ny >= 0.24 && ny <= 0.48 {
                        let stem_d = (nx.abs() - 0.048).max((ny - 0.36).abs() - 0.12);
                        glyph_a = glyph_a.max(((-stem_d) * core_r + 0.5).clamp(0.0, 1.0));
                    }
                }

                if glyph_a > 0.0 {
                    let ga = glyph_a * 0.98;
                    r = 255.0 * ga + r * a * (1.0 - ga);
                    g = 255.0 * ga + g * a * (1.0 - ga);
                    b = 255.0 * ga + b * a * (1.0 - ga);
                    a = ga + a * (1.0 - ga);
                    if a > 0.001 {
                        r /= a;
                        g /= a;
                        b /= a;
                    }
                }

                // Write premultiplied BGRA
                let off = (py * size + px) * 4;
                let alpha = a.clamp(0.0, 1.0);
                buf[off] = (b * alpha).round().clamp(0.0, 255.0) as u8;
                buf[off + 1] = (g * alpha).round().clamp(0.0, 255.0) as u8;
                buf[off + 2] = (r * alpha).round().clamp(0.0, 255.0) as u8;
                buf[off + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    fn run_loop() {
        let size: usize = 42;
        let class_name: Vec<u16> = "WhisperLMCaretBeacon\0".encode_utf16().collect();
        let hwnd = unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let ex = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST;
            match CreateWindowExW(
                ex,
                PCWSTR(class_name.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                size as i32,
                size as i32,
                None,
                None,
                None,
                None,
            ) {
                Ok(h) => h,
                Err(_) => return,
            }
        };

        let mut pixels = vec![0u8; size * size * 4];
        let mut shown = false;
        let mut started = Instant::now();
        let mut smooth_voice = 0.0f32;

        loop {
            let snap = {
                let s = shared();
                let mut guard = match s.state.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                while !guard.visible {
                    if shown {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                        shown = false;
                    }
                    guard = match s.cv.wait(guard) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
                guard.clone()
            };

            // Pump any pending Win32 messages on this window's thread.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            if !shown {
                started = Instant::now();
                smooth_voice = 0.0;
            }

            let raw_voice = crate::audio::live_peak();
            smooth_voice += (raw_voice - smooth_voice) * if raw_voice > smooth_voice { 0.45 } else { 0.18 };
            let phase = started.elapsed().as_secs_f32() * 4.2;
            render_frame(&mut pixels, size, phase, smooth_voice, snap.busy);

            // Position gracefully right above-right of the text caret so it never hides typed characters.
            let desired_x = snap.x + 8;
            let desired_y = snap.y - (size as i32 / 2) + (snap.height.clamp(12, 36) / 2) - 18;
            let (wx, wy) = clamp_to_monitor(desired_x, desired_y, size as i32);

            unsafe {
                let screen_dc = GetDC(None);
                if !screen_dc.is_invalid() {
                    let mem_dc = CreateCompatibleDC(Some(screen_dc));
                    if !mem_dc.is_invalid() {
                        let bmi = BITMAPINFO {
                            bmiHeader: BITMAPINFOHEADER {
                                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                biWidth: size as i32,
                                biHeight: -(size as i32), // top-down
                                biPlanes: 1,
                                biBitCount: 32,
                                biCompression: BI_RGB.0,
                                ..Default::default()
                            },
                            ..Default::default()
                        };
                        let mut bits: *mut c_void = std::ptr::null_mut();
                        if let Ok(hbmp) =
                            CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                        {
                            if !bits.is_null() {
                                std::ptr::copy_nonoverlapping(
                                    pixels.as_ptr(),
                                    bits as *mut u8,
                                    pixels.len(),
                                );
                                let old = SelectObject(mem_dc, hbmp.into());
                                let dst_pt = POINT { x: wx, y: wy };
                                let win_sz = SIZE {
                                    cx: size as i32,
                                    cy: size as i32,
                                };
                                let src_pt = POINT { x: 0, y: 0 };
                                let blend = BLENDFUNCTION {
                                    BlendOp: AC_SRC_OVER as u8,
                                    BlendFlags: 0,
                                    SourceConstantAlpha: 255,
                                    AlphaFormat: AC_SRC_ALPHA as u8,
                                };
                                let _ = UpdateLayeredWindow(
                                    hwnd,
                                    Some(screen_dc),
                                    Some(&dst_pt),
                                    Some(&win_sz),
                                    Some(mem_dc),
                                    Some(&src_pt),
                                    COLORREF(0),
                                    Some(&blend),
                                    ULW_ALPHA,
                                );
                                SelectObject(mem_dc, old);
                            }
                            let _ = DeleteObject(hbmp.into());
                        }
                        let _ = DeleteDC(mem_dc);
                    }
                    let _ = ReleaseDC(None, screen_dc);
                }
                if !shown {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    );
                    shown = true;
                }
            }

            std::thread::sleep(Duration::from_millis(33));
        }
    }

    pub fn show(x: i32, y: i32, height: i32, busy: bool) {
        let s = shared();
        if let Ok(mut g) = s.state.lock() {
            *g = BeaconState {
                visible: true,
                x,
                y,
                height,
                busy,
            };
            s.cv.notify_one();
        }
    }

    pub fn hide() {
        let Some(s) = SHARED.get() else {
            return;
        };
        if let Ok(mut g) = s.state.lock() {
            g.visible = false;
            s.cv.notify_one();
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn show(_x: i32, _y: i32, _height: i32, _busy: bool) {}
    pub fn hide() {}
}

pub fn show(x: i32, y: i32, height: i32, busy: bool) {
    imp::show(x, y, height, busy);
}

pub fn hide() {
    imp::hide();
}

#[tauri::command]
pub fn caret_indicator(
    visible: bool,
    x: Option<i32>,
    y: Option<i32>,
    height: Option<i32>,
    mode: Option<String>,
) {
    if visible {
        if let (Some(cx), Some(cy)) = (x, y) {
            let busy = mode.as_deref() == Some("busy");
            show(cx, cy, height.unwrap_or(20), busy);
            return;
        }
    }
    hide();
}
