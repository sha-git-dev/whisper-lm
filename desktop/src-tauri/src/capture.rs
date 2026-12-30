use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureTarget {
    pub id: String,
    pub kind: String, // "all_screens" | "screen" | "window"
    pub label: String,
    pub subtitle: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub window_title: Option<String>,
    pub preview: Option<String>, // data:image/bmp;base64,...
}

/// Encode an RGB (24-bit, top-down) image buffer into a valid Windows BMP file.
/// Zero external crates, displays natively in WebView2 / WKWebView via data URI.
pub fn encode_bmp_24(width: u32, height: u32, rgb_top_down: &[u8]) -> Vec<u8> {
    let row_stride = (width * 3).div_ceil(4) * 4;
    let pixel_bytes = row_stride * height;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size as usize);

    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());

    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    // Negative height = top-down DIB
    out.extend_from_slice(&(-(height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&24u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&pixel_bytes.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let pad = (row_stride - width * 3) as usize;
    for row in 0..height as usize {
        let start = row * (width as usize) * 3;
        let end = start + (width as usize) * 3;
        if end <= rgb_top_down.len() {
            // Convert RGB -> BGR
            for px in rgb_top_down[start..end].chunks_exact(3) {
                out.push(px[2]);
                out.push(px[1]);
                out.push(px[0]);
            }
        } else {
            out.resize(out.len() + (width as usize) * 3, 0);
        }
        out.resize(out.len() + pad, 0);
    }
    out
}

pub fn is_excluded_window(class_name: &str, title: &str, exe_name: &str) -> bool {
    let cls = class_name.trim().to_ascii_lowercase();
    let ttl = title.trim().to_ascii_lowercase();
    let exe = exe_name.trim().to_ascii_lowercase();

    if ttl.is_empty() {
        return true;
    }
    if matches!(
        cls.as_str(),
        "progman"
            | "workerw"
            | "shell_traywnd"
            | "shell_secondarytraywnd"
            | "windows.ui.core.corewindow"
            | "applicationmanager_desktopshellwindow"
            | "foregroundstaging"
            | "multitaskingviewframe"
            | "edgeuiinputtopwndclass"
            | "ime"
            | "msctfime ui"
    ) {
        return true;
    }
    if matches!(
        ttl.as_str(),
        "program manager"
            | "microsoft text input application"
            | "windows input experience"
            | "default ime"
            | "msctfime ui"
            | "nvidia geforce overlay"
            | "amd software: adrenalin edition overlay"
            | "settings"
            | "whisperlm"
            | "whisperlm preview"
            | "whisperlm dock"
    ) {
        return true;
    }
    if matches!(
        exe.as_str(),
        "textinputhost.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "lockapp.exe"
            | "systemsettings.exe"
            | "applicationframehost.exe"
    ) && (ttl == "settings" || ttl.contains("input experience") || ttl.contains("search"))
    {
        return true;
    }
    false
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::path::Path;

    const GWL_EXSTYLE: i32 = -20;
    const GWL_STYLE: i32 = -16;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_VISIBLE: isize = 0x1000_0000;
    const WS_CHILD: isize = 0x4000_0000;
    const GW_OWNER: u32 = 4;
    const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
    const DWMWA_CLOAKED: u32 = 14;
    const MONITORINFOF_PRIMARY: u32 = 1;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SRCCOPY: u32 = 0x00CC_0020;
    const CAPTUREBLT: u32 = 0x4000_0000;
    const HALFTONE: i32 = 4;
    const PW_RENDERFULLCONTENT: u32 = 2;
    const THUMB_W: i32 = 208;
    const THUMB_H: i32 = 117;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels: i32,
        bi_y_pels: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 3],
    }

    type MonitorEnumProc =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut Rect, isize) -> i32;
    type EnumWindowsProc = unsafe extern "system" fn(isize, isize) -> i32;

    #[link(name = "user32")]
    extern "system" {
        fn EnumDisplayMonitors(
            hdc: *mut c_void,
            clip: *const Rect,
            lpfn: MonitorEnumProc,
            data: isize,
        ) -> i32;
        fn GetMonitorInfoW(hmon: *mut c_void, lpmi: *mut MonitorInfo) -> i32;
        fn EnumWindows(lpfn: EnumWindowsProc, lparam: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, max_count: i32) -> i32;
        fn GetClassNameW(hwnd: isize, buf: *mut u16, max_count: i32) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetForegroundWindow() -> isize;
        fn GetDC(hwnd: isize) -> *mut c_void;
        fn GetWindowDC(hwnd: isize) -> *mut c_void;
        fn ReleaseDC(hwnd: isize, hdc: *mut c_void) -> i32;
        fn PrintWindow(hwnd: isize, hdc: *mut c_void, flags: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn CreateCompatibleBitmap(hdc: *mut c_void, w: i32, h: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        fn DeleteObject(obj: *mut c_void) -> i32;
        fn SetStretchBltMode(hdc: *mut c_void, mode: i32) -> i32;
        fn StretchBlt(
            dst: *mut c_void,
            dx: i32,
            dy: i32,
            dw: i32,
            dh: i32,
            src: *mut c_void,
            sx: i32,
            sy: i32,
            sw: i32,
            sh: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbmp: *mut c_void,
            start: u32,
            lines: u32,
            bits: *mut u8,
            bi: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: isize,
            attr: u32,
            val: *mut c_void,
            size: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn QueryFullProcessImageNameW(
            proc_handle: *mut c_void,
            flags: u32,
            buf: *mut u16,
            size: *mut u32,
        ) -> i32;
    }

    fn process_exe_name(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok == 0 || len == 0 {
                return String::new();
            }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            Path::new(&full)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_owned()
        }
    }

    pub fn friendly_app_name(exe: &str) -> String {
        let stem = exe
            .trim()
            .strip_suffix(".exe")
            .or_else(|| exe.trim().strip_suffix(".EXE"))
            .unwrap_or(exe.trim());
        let stem = stem.strip_suffix(".Root").or_else(|| stem.strip_suffix(".root")).unwrap_or(stem);
        match stem.to_ascii_lowercase().as_str() {
            "chrome" => "Chrome".into(),
            "msedge" => "Edge".into(),
            "firefox" => "Firefox".into(),
            "brave" => "Brave".into(),
            "code" => "VS Code".into(),
            "code - insiders" => "VS Code Insiders".into(),
            "windowsterminal" => "Terminal".into(),
            "explorer" => "File Explorer".into(),
            "discord" => "Discord".into(),
            "slack" => "Slack".into(),
            "zoom" => "Zoom".into(),
            "ms-teams" | "msteams" | "teams" => "Teams".into(),
            "outlook" | "olk" => "Outlook".into(),
            "onenote" => "OneNote".into(),
            "obsidian" => "Obsidian".into(),
            "notion" => "Notion".into(),
            "spotify" => "Spotify".into(),
            "vlc" => "VLC".into(),
            "blender" => "Blender".into(),
            "winword" => "Word".into(),
            "excel" => "Excel".into(),
            "powerpnt" => "PowerPoint".into(),
            "taskmgr" => "Task Manager".into(),
            "whatsapp" => "WhatsApp".into(),
            other if !other.is_empty() => {
                let mut ch = stem.chars();
                match ch.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
                    None => String::new(),
                }
            }
            _ => String::new(),
        }
    }

    pub fn friendly_app_for_hwnd(hwnd: isize) -> String {
        if hwnd == 0 {
            return String::new();
        }
        unsafe {
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == std::process::id() {
                return String::new();
            }
            friendly_app_name(&process_exe_name(pid))
        }
    }

    pub fn foreground_app_name() -> String {
        unsafe { friendly_app_for_hwnd(GetForegroundWindow()) }
    }

    fn bitmap_to_data_uri(hdc: *mut c_void, hbmp: *mut c_void, w: i32, h: i32) -> Option<String> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut bi = BitmapInfo::default();
        bi.header.bi_size = std::mem::size_of::<BitmapInfoHeader>() as u32;
        bi.header.bi_width = w;
        bi.header.bi_height = -h; // top-down
        bi.header.bi_planes = 1;
        bi.header.bi_bit_count = 32;
        bi.header.bi_compression = 0;

        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let lines = unsafe {
            GetDIBits(
                hdc,
                hbmp,
                0,
                h as u32,
                bgra.as_mut_ptr(),
                &mut bi,
                0,
            )
        };
        if lines == 0 {
            return None;
        }
        // Convert BGRA -> RGB and verify it isn't a completely blank solid-zero surface.
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        let mut non_zero = 0usize;
        for px in bgra.chunks_exact(4) {
            if px[0] > 4 || px[1] > 4 || px[2] > 4 {
                non_zero += 1;
            }
            rgb.push(px[2]);
            rgb.push(px[1]);
            rgb.push(px[0]);
        }
        if non_zero < 25 {
            return None;
        }
        let bmp = encode_bmp_24(w as u32, h as u32, &rgb);
        Some(format!(
            "data:image/bmp;base64,{}",
            crate::engines::base64_encode(&bmp)
        ))
    }

    fn capture_desktop_thumb(x: i32, y: i32, sw: i32, sh: i32) -> Option<String> {
        if sw <= 0 || sh <= 0 {
            return None;
        }
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            let hbmp = CreateCompatibleBitmap(screen_dc, THUMB_W, THUMB_H);
            let old = SelectObject(mem_dc, hbmp);
            SetStretchBltMode(mem_dc, HALFTONE);
            let ok = StretchBlt(
                mem_dc,
                0,
                0,
                THUMB_W,
                THUMB_H,
                screen_dc,
                x,
                y,
                sw,
                sh,
                SRCCOPY | CAPTUREBLT,
            );
            let uri = if ok != 0 {
                bitmap_to_data_uri(mem_dc, hbmp, THUMB_W, THUMB_H)
            } else {
                None
            };
            SelectObject(mem_dc, old);
            DeleteObject(hbmp);
            DeleteDC(mem_dc);
            ReleaseDC(0, screen_dc);
            uri
        }
    }

    fn capture_window_thumb(hwnd: isize, w: i32, h: i32) -> Option<String> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let win_dc = GetWindowDC(hwnd);
            if win_dc.is_null() {
                return None;
            }
            let full_dc = CreateCompatibleDC(win_dc);
            let full_bmp = CreateCompatibleBitmap(win_dc, w, h);
            let old_full = SelectObject(full_dc, full_bmp);
            let printed = PrintWindow(hwnd, full_dc, PW_RENDERFULLCONTENT);

            let uri = if printed != 0 {
                let thumb_dc = CreateCompatibleDC(win_dc);
                let thumb_bmp = CreateCompatibleBitmap(win_dc, THUMB_W, THUMB_H);
                let old_thumb = SelectObject(thumb_dc, thumb_bmp);
                SetStretchBltMode(thumb_dc, HALFTONE);
                StretchBlt(
                    thumb_dc,
                    0,
                    0,
                    THUMB_W,
                    THUMB_H,
                    full_dc,
                    0,
                    0,
                    w,
                    h,
                    SRCCOPY,
                );
                let res = bitmap_to_data_uri(thumb_dc, thumb_bmp, THUMB_W, THUMB_H);
                SelectObject(thumb_dc, old_thumb);
                DeleteObject(thumb_bmp);
                DeleteDC(thumb_dc);
                res
            } else {
                None
            };

            SelectObject(full_dc, old_full);
            DeleteObject(full_bmp);
            DeleteDC(full_dc);
            ReleaseDC(hwnd, win_dc);
            uri
        }
    }

    fn list_monitors() -> Vec<(Rect, bool)> {
        let mut mons: Vec<(Rect, bool)> = Vec::new();
        unsafe extern "system" fn cb(
            hmon: *mut c_void,
            _hdc: *mut c_void,
            _rect: *mut Rect,
            data: isize,
        ) -> i32 {
            let list = &mut *(data as *mut Vec<(Rect, bool)>);
            let mut info = MonitorInfo {
                cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: Rect::default(),
                rc_work: Rect::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(hmon, &mut info) != 0 {
                list.push((
                    info.rc_monitor,
                    (info.dw_flags & MONITORINFOF_PRIMARY) != 0,
                ));
            }
            1
        }
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                cb,
                (&mut mons as *mut Vec<(Rect, bool)>) as isize,
            );
        }
        // Put primary monitor first.
        mons.sort_by_key(|(_, primary)| !*primary);
        mons
    }

    pub fn list_targets(with_previews: bool) -> Vec<CaptureTarget> {
        let mut targets = Vec::new();
        let mons = list_monitors();

        // 1. All Screens (when > 1 monitor) + each individual monitor
        if mons.len() > 1 {
            let left = mons.iter().map(|(r, _)| r.left).min().unwrap_or(0);
            let top = mons.iter().map(|(r, _)| r.top).min().unwrap_or(0);
            let right = mons.iter().map(|(r, _)| r.right).max().unwrap_or(1920);
            let bottom = mons.iter().map(|(r, _)| r.bottom).max().unwrap_or(1080);
            let w = right - left;
            let h = bottom - top;
            targets.push(CaptureTarget {
                id: "all_screens".into(),
                kind: "all_screens".into(),
                label: "All Screens".into(),
                subtitle: format!("{} displays · {}×{}", mons.len(), w, h),
                x: left,
                y: top,
                width: w,
                height: h,
                window_title: None,
                preview: if with_previews {
                    capture_desktop_thumb(left, top, w, h)
                } else {
                    None
                },
            });
        }

        for (i, (r, primary)) in mons.iter().enumerate() {
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            let label = if mons.len() == 1 {
                "Whole Screen".to_owned()
            } else if *primary {
                format!("Screen {} (Main)", i + 1)
            } else {
                format!("Screen {}", i + 1)
            };
            targets.push(CaptureTarget {
                id: format!("screen-{}", i + 1),
                kind: "screen".into(),
                label,
                subtitle: format!("{w}×{h}"),
                x: r.left,
                y: r.top,
                width: w,
                height: h,
                window_title: None,
                preview: if with_previews {
                    capture_desktop_thumb(r.left, r.top, w, h)
                } else {
                    None
                },
            });
        }

        // 2. Active application windows that have real visible panels (Alt-Tab grade filter!)
        let self_pid = std::process::id();
        struct RawWin {
            hwnd: isize,
            title: String,
            exe: String,
            rect: Rect,
        }
        let mut raw_wins: Vec<RawWin> = Vec::new();

        unsafe extern "system" fn enum_win(hwnd: isize, lparam: isize) -> i32 {
            let (self_pid, out) = &mut *(lparam as *mut (u32, Vec<RawWin>));
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return 1;
            }
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (style & WS_VISIBLE) == 0 || (style & WS_CHILD) != 0 {
                return 1;
            }
            if (ex & WS_EX_TOOLWINDOW) != 0 || (ex & WS_EX_NOACTIVATE) != 0 {
                return 1;
            }
            // Exclude owned popups/dialogs unless explicitly marked as an app window.
            if GetWindow(hwnd, GW_OWNER) != 0 && (ex & WS_EX_APPWINDOW) == 0 {
                return 1;
            }
            // Exclude DWM-cloaked UWP/background Windows apps (Settings, TextInputHost, Mail, etc.).
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                return 1;
            }

            let tlen = GetWindowTextLengthW(hwnd);
            if tlen <= 0 {
                return 1;
            }
            let mut tbuf = vec![0u16; (tlen + 1) as usize];
            let got = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), tlen + 1);
            if got <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&tbuf[..got as usize])
                .trim()
                .to_owned();

            let mut cbuf = [0u16; 128];
            let clen = GetClassNameW(hwnd, cbuf.as_mut_ptr(), cbuf.len() as i32);
            let class_name = if clen > 0 {
                String::from_utf16_lossy(&cbuf[..clen as usize])
            } else {
                String::new()
            };

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == *self_pid {
                return 1;
            }
            let exe = process_exe_name(pid);
            if is_excluded_window(&class_name, &title, &exe) {
                return 1;
            }

            let mut rect = Rect::default();
            let dwm_ok = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut Rect).cast::<c_void>(),
                std::mem::size_of::<Rect>() as u32,
            );
            if dwm_ok != 0 {
                let _ = GetWindowRect(hwnd, &mut rect);
            }
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            // Must be a real visible app panel, not a tiny bar or hidden widget.
            if w < 220 || h < 130 {
                return 1;
            }

            out.push(RawWin {
                hwnd,
                title,
                exe,
                rect,
            });
            1
        }

        let mut ctx = (self_pid, raw_wins);
        unsafe {
            EnumWindows(
                enum_win,
                (&mut ctx as *mut (u32, Vec<RawWin>)) as isize,
            );
        }
        raw_wins = ctx.1;

        for w in raw_wins.into_iter().take(18) {
            let width = w.rect.right - w.rect.left;
            let height = w.rect.bottom - w.rect.top;
            let preview = if with_previews {
                // Capture actual window pixels; fallback to desktop region if PrintWindow returns blank.
                capture_window_thumb(w.hwnd, width, height)
                    .or_else(|| capture_desktop_thumb(w.rect.left, w.rect.top, width, height))
            } else {
                None
            };
            let app_name = friendly_app_name(&w.exe);
            let label = if app_name.is_empty()
                || w.title.to_ascii_lowercase().starts_with(&app_name.to_ascii_lowercase())
            {
                w.title.clone()
            } else {
                format!("{app_name} — {}", w.title)
            };
            targets.push(CaptureTarget {
                id: format!("win-{}", w.hwnd),
                kind: "window".into(),
                label,
                subtitle: format!("{width}×{height}"),
                x: w.rect.left,
                y: w.rect.top,
                width,
                height,
                window_title: Some(w.title),
                preview,
            });
        }

        targets
    }
}

#[cfg(target_os = "macos")]
mod win32 {
    use super::*;

    pub fn friendly_app_name(app: &str) -> String {
        app.trim().to_owned()
    }

    pub fn foreground_app_name() -> String {
        crate::mac::remember_front_app();
        crate::mac::front_app().map(|(_, name)| name).unwrap_or_default()
    }

    pub fn list_targets(with_previews: bool) -> Vec<CaptureTarget> {
        crate::mac::list_targets(with_previews).unwrap_or_default()
    }
}

#[cfg(target_os = "linux")]
mod win32 {
    use super::*;

    pub fn friendly_app_name(exe: &str) -> String {
        exe.trim().strip_suffix(".exe").unwrap_or(exe.trim()).to_owned()
    }

    pub fn foreground_app_name() -> String {
        crate::linux::front_app()
    }

    pub fn list_targets(with_previews: bool) -> Vec<CaptureTarget> {
        crate::linux::list_targets(with_previews)
    }
}

pub fn friendly_app(exe: &str) -> String {
    win32::friendly_app_name(exe)
}

#[cfg(target_os = "windows")]
pub fn friendly_app_for_hwnd(hwnd: isize) -> String {
    win32::friendly_app_for_hwnd(hwnd)
}

#[tauri::command]
pub fn foreground_app() -> String {
    win32::foreground_app_name()
}

pub fn list_targets_sync(with_previews: bool) -> Vec<CaptureTarget> {
    win32::list_targets(with_previews)
}

#[tauri::command]
pub async fn list_capture_targets(with_previews: Option<bool>) -> Result<Vec<CaptureTarget>> {
    let previews = with_previews.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || Ok(list_targets_sync(previews)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_ghost_windows_and_encodes_valid_bmp() {
        assert!(is_excluded_window("Progman", "Program Manager", "explorer.exe"));
        assert!(is_excluded_window("Windows.UI.Core.CoreWindow", "Search", "SearchHost.exe"));
        assert!(is_excluded_window("Chrome_WidgetWin_1", "WhisperLM Dock", "whisperlm-desktop.exe"));
        assert!(!is_excluded_window("Chrome_WidgetWin_1", "GitHub - Google Chrome", "chrome.exe"));

        let bmp = encode_bmp_24(4, 2, &[255u8; 4 * 2 * 3]);
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 12 * 2);
    }
}
