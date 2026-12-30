use crate::{err, Result};
#[cfg(target_os = "windows")]
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use serde::Serialize;
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteOutcome {
    pub status: &'static str, // "pasted" | "not_pasted" | "clipboard"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl PasteOutcome {
    fn pasted() -> Self {
        Self {
            status: "pasted",
            message: None,
        }
    }

    fn not_pasted(reason: impl Into<String>) -> Self {
        Self {
            status: "not_pasted",
            message: Some(reason.into()),
        }
    }

    fn clipboard(reason: impl Into<String>) -> Self {
        Self {
            status: "clipboard",
            message: Some(reason.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaretRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetContext {
    pub app_name: String,
    pub field_state: &'static str, // "editable" | "not_editable" | "unknown"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caret_rect: Option<CaretRect>,
    pub hwnd: isize,
}

#[cfg(any(target_os = "windows", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusState {
    Editable,
    NotEditable,
    Unknown,
}

#[cfg(any(target_os = "windows", test))]
impl FocusState {
    fn as_str(self) -> &'static str {
        match self {
            FocusState::Editable => "editable",
            FocusState::NotEditable => "not_editable",
            FocusState::Unknown => "unknown",
        }
    }
}

/// Validates a candidate caret or compact edit-control bounding rectangle so bogus `(0,0,0,0)` or
/// huge full-screen document panes never place the floating caret indicator in a random corner.
#[cfg(any(target_os = "windows", test))]
fn validate_caret_rect(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    from_control_bounds: bool,
) -> Option<CaretRect> {
    if x == 0 && y == 0 && width <= 0 && height <= 0 {
        return None;
    }
    if x.abs() > 32_000 || y.abs() > 32_000 {
        return None;
    }
    if from_control_bounds {
        if !(14..=140).contains(&height) || !(36..=1800).contains(&width) {
            return None;
        }
        // Anchor neatly near the upper-right inside edge of a compact input box.
        return Some(CaretRect {
            x: x + width - 16,
            y,
            width: 2,
            height,
        });
    }
    if !(6..=160).contains(&height) || !(0..=64).contains(&width) {
        return None;
    }
    Some(CaretRect {
        x,
        y,
        width: width.max(1),
        height,
    })
}

#[cfg(any(target_os = "windows", test))]
fn is_editable_window_class(class_name: &str) -> bool {
    let trimmed = class_name.trim();
    matches!(
        trimmed,
        "Edit"
            | "Scintilla"
            | "TEdit"
            | "TRichEdit"
            | "TMemo"
            | "ConsoleWindowClass"
            | "CASCADIA_HOSTING_WINDOW_CLASS"
            | "mintty"
            | "PuTTY"
            | "VirtualConsoleClass"
    ) || trimmed.starts_with("RichEdit")
        || trimmed.starts_with("RICHEDIT")
}

#[cfg(any(target_os = "windows", test))]
fn classify_uia_element(
    control_type_id: i32,
    is_enabled: bool,
    value_is_read_only: Option<bool>,
    has_text_edit: bool,
) -> FocusState {
    if !is_enabled {
        return FocusState::NotEditable;
    }
    const UIA_COMBOBOX: i32 = 50003;
    const UIA_EDIT: i32 = 50004;
    const UIA_DOCUMENT: i32 = 50030;
    const UIA_SLIDER: i32 = 50015;
    const UIA_SPINNER: i32 = 50016;
    const UIA_SCROLLBAR: i32 = 50014;
    const UIA_PROGRESSBAR: i32 = 50012;
    const UIA_RADIOBUTTON: i32 = 50013;
    const UIA_CHECKBOX: i32 = 50002;
    const UIA_BUTTON: i32 = 50000;
    const UIA_LISTITEM: i32 = 50007;
    const UIA_MENUITEM: i32 = 50011;
    const UIA_TABITEM: i32 = 50019;
    const UIA_TREEITEM: i32 = 50024;
    const UIA_WINDOW: i32 = 50032;
    const UIA_IMAGE: i32 = 50006;
    const UIA_TITLEBAR: i32 = 50037;
    const UIA_STATUSBAR: i32 = 50017;

    if value_is_read_only == Some(true) {
        return FocusState::NotEditable;
    }

    match control_type_id {
        UIA_EDIT => FocusState::Editable,
        UIA_COMBOBOX => {
            if value_is_read_only == Some(false) || has_text_edit {
                FocusState::Editable
            } else {
                FocusState::NotEditable
            }
        }
        UIA_DOCUMENT => {
            // Browsers expose empty page backgrounds as Document without editable Value/TextEdit patterns.
            if value_is_read_only == Some(false) || has_text_edit {
                FocusState::Editable
            } else {
                FocusState::NotEditable
            }
        }
        UIA_SLIDER | UIA_SPINNER | UIA_SCROLLBAR | UIA_PROGRESSBAR | UIA_RADIOBUTTON
        | UIA_CHECKBOX | UIA_BUTTON | UIA_LISTITEM | UIA_MENUITEM | UIA_TABITEM | UIA_TREEITEM
        | UIA_WINDOW | UIA_IMAGE | UIA_TITLEBAR | UIA_STATUSBAR => FocusState::NotEditable,
        _ => {
            if has_text_edit || value_is_read_only == Some(false) {
                FocusState::Editable
            } else {
                FocusState::NotEditable
            }
        }
    }
}

pub fn paste_text_at_cursor(
    text: &str,
    restore_clipboard: bool,
    target_hwnd: Option<isize>,
) -> PasteOutcome {
    if text.is_empty() {
        return PasteOutcome::pasted();
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = target_hwnd.filter(|&h| h != 0) {
            win32::refocus_if_self_foreground(hwnd);
        }
        if win32::focused_field_state() == FocusState::NotEditable {
            return PasteOutcome::not_pasted("No text field selected");
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = target_hwnd;
    #[cfg(target_os = "linux")]
    {
        let previous = restore_clipboard.then(crate::linux::copied).flatten();
        if let Err(e) = crate::linux::copy(text) {
            return PasteOutcome::not_pasted(e);
        }
        thread::sleep(Duration::from_millis(35));
        if let Err(e) = crate::linux::press_paste() {
            return PasteOutcome::clipboard(e);
        }
        if let Some(prev) = previous {
            thread::sleep(Duration::from_millis(450));
            let _ = crate::linux::copy(&prev);
        }
        PasteOutcome::pasted()
    }
    #[cfg(not(target_os = "linux"))]
    paste_with_clipboard(text, restore_clipboard)
}

/// Safely pastes a single completed live phrase only if the exact locked target window is still
/// foreground and focused on an editable text field. Never steals focus or backspaces.
pub fn paste_live_chunk(text: &str, restore_clipboard: bool, target_hwnd: isize) -> bool {
    if text.is_empty() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        if target_hwnd != 0 && !win32::is_hwnd_foreground(target_hwnd) {
            return false;
        }
        if win32::focused_field_state() == FocusState::NotEditable {
            return false;
        }
        paste_with_clipboard(text, restore_clipboard).status == "pasted"
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (restore_clipboard, target_hwnd);
        false
    }
}

pub fn inspect_target_now() -> TargetContext {
    #[cfg(target_os = "windows")]
    {
        win32::inspect_target()
    }
    #[cfg(not(target_os = "windows"))]
    {
        TargetContext {
            app_name: crate::capture::foreground_app(),
            field_state: "unknown",
            caret_rect: None,
            hwnd: 0,
        }
    }
}

#[tauri::command]
pub async fn inspect_target() -> Result<TargetContext> {
    tauri::async_runtime::spawn_blocking(inspect_target_now)
        .await
        .map_err(err)
}

#[cfg(not(target_os = "linux"))]
fn paste_with_clipboard(text: &str, restore_clipboard: bool) -> PasteOutcome {
    let mut clipboard = match arboard::Clipboard::new().map_err(err) {
        Ok(c) => c,
        Err(e) => return PasteOutcome::not_pasted(e),
    };
    let previous = if restore_clipboard {
        clipboard.get_text().ok()
    } else {
        None
    };
    if let Err(e) = clipboard.set_text(text.to_owned()).map_err(err) {
        return PasteOutcome::not_pasted(e);
    }
    thread::sleep(Duration::from_millis(35));

    #[cfg(target_os = "macos")]
    {
        if !crate::mac::can_type() {
            crate::mac::request("accessibility");
            return PasteOutcome::clipboard("Your text is copied: press Command + V to paste it. To let WhisperLM paste by itself, turn it on in System Settings > Privacy & Security > Accessibility.");
        }
        if let Err(e) = crate::mac::press_paste() {
            return PasteOutcome::clipboard(e);
        }
    }
    #[cfg(not(target_os = "macos"))]
    if let Err(e) = press_paste() {
        return PasteOutcome::clipboard(e);
    }

    if let Some(prev) = previous {
        thread::sleep(Duration::from_millis(if cfg!(target_os = "macos") { 450 } else { 240 }));
        let _ = clipboard.set_text(prev);
    }
    PasteOutcome::pasted()
}

#[cfg(target_os = "windows")]
fn press_paste() -> Result<()> {
    win32::release_active_modifiers();

    let mut enigo = Enigo::new(&Settings::default()).map_err(err)?;
    let modifier = Key::Control;

    enigo.key(modifier, Direction::Press).map_err(err)?;
    let v_res = enigo.key(Key::Unicode('v'), Direction::Click);
    let _ = enigo.key(modifier, Direction::Release);
    v_res.map_err(err)
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};

    const WH_KEYBOARD_LL: i32 = 13;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_KEYUP: usize = 0x0101;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_SYSKEYUP: usize = 0x0105;
    const WM_QUIT: u32 = 0x0012;
    const LLKHF_INJECTED: u32 = 0x0000_0010;
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const VK_MASK_NONAME: u16 = 0xE8;

    #[repr(C)]
    struct KbdLlHookStruct {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    union InputUnion {
        mi: MouseInput,
        ki: KeybdInput,
    }

    #[repr(C)]
    struct Input {
        r#type: u32,
        u: InputUnion,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        l_private: u32,
    }

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            lpfn: HookProc,
            hmod: *mut c_void,
            dw_thread_id: u32,
        ) -> *mut c_void;
        fn UnhookWindowsHookEx(hhk: *mut c_void) -> i32;
        fn CallNextHookEx(hhk: *mut c_void, n_code: i32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(lp_msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn PostThreadMessageW(id_thread: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    fn key_input(vk: u16, up: bool, extended: bool) -> Input {
        let mut flags = 0u32;
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn extract_safearray_rect(psa: *mut windows::Win32::System::Com::SAFEARRAY) -> Option<CaretRect> {
        use windows::Win32::System::Ole::{
            SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
            SafeArrayUnaccessData,
        };
        if psa.is_null() {
            return None;
        }
        struct ArrayGuard(*mut windows::Win32::System::Com::SAFEARRAY);
        impl Drop for ArrayGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = SafeArrayDestroy(self.0);
                }
            }
        }
        let _guard = ArrayGuard(psa);
        unsafe {
            let lb = SafeArrayGetLBound(psa, 1).ok()?;
            let ub = SafeArrayGetUBound(psa, 1).ok()?;
            let count = (ub - lb + 1) as usize;
            if count < 4 {
                return None;
            }
            let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            SafeArrayAccessData(psa, &mut ptr).ok()?;
            let res = if !ptr.is_null() {
                let slice = std::slice::from_raw_parts(ptr as *const f64, count);
                // UIA bounding rects come in groups of 4 f64s: [left, top, width, height].
                let (l, t, w, h) = (slice[0], slice[1], slice[2], slice[3]);
                if l.is_finite() && t.is_finite() && w.is_finite() && h.is_finite() {
                    validate_caret_rect(
                        l.round() as i32,
                        t.round() as i32,
                        w.round() as i32,
                        h.round() as i32,
                        false,
                    )
                } else {
                    None
                }
            } else {
                None
            };
            let _ = SafeArrayUnaccessData(psa);
            res
        }
    }

    pub fn is_hwnd_foreground(hwnd: isize) -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GA_ROOT};
        if hwnd == 0 {
            return false;
        }
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            let target = HWND(hwnd as *mut std::ffi::c_void);
            let fg_root = GetAncestor(fg, GA_ROOT);
            let tgt_root = GetAncestor(target, GA_ROOT);
            let a = if fg_root.0.is_null() { fg.0 } else { fg_root.0 };
            let b = if tgt_root.0.is_null() { target.0 } else { tgt_root.0 };
            a == b
        }
    }

    /// Only restores focus to `target_hwnd` if WhisperLM itself (or no window) accidentally holds
    /// foreground focus right before pasting. Never steals focus from another app the user clicked into.
    pub fn refocus_if_self_foreground(target_hwnd: isize) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow,
            SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        if target_hwnd == 0 {
            return;
        }
        unsafe {
            let target = HWND(target_hwnd as *mut std::ffi::c_void);
            if !IsWindow(Some(target)).as_bool() {
                return;
            }
            let fg = GetForegroundWindow();
            if !fg.0.is_null() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(fg, Some(&mut pid));
                if pid != 0 && pid != std::process::id() {
                    return;
                }
            }
            if IsIconic(target).as_bool() {
                let _ = ShowWindow(target, SW_RESTORE);
            }
            let _ = BringWindowToTop(target);
            let _ = SetForegroundWindow(target);
            thread::sleep(Duration::from_millis(55));
        }
    }

    pub fn inspect_target() -> TargetContext {
        use windows::core::{Interface, BOOL};
        use windows::Win32::Foundation::{POINT, RPC_E_CHANGED_MODE};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED,
        };
        use windows::Win32::UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationTextPattern2,
            IUIAutomationValuePattern, UIA_TextEditPatternId, UIA_TextPattern2Id,
            UIA_TextPatternId, UIA_ValuePatternId,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
            GUITHREADINFO,
        };

        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }

        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return TargetContext {
                    app_name: String::new(),
                    field_state: FocusState::NotEditable.as_str(),
                    caret_rect: None,
                    hwnd: 0,
                };
            }
            let mut pid = 0u32;
            let tid = GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid != 0 && pid == std::process::id() {
                return TargetContext {
                    app_name: String::new(),
                    field_state: FocusState::NotEditable.as_str(),
                    caret_rect: None,
                    hwnd: 0,
                };
            }

            let hwnd = fg.0 as isize;
            let app_name = crate::capture::friendly_app_for_hwnd(hwnd);

            let mut focus_hwnd = fg;
            let mut known_editable = false;
            if tid != 0 {
                let mut gui = GUITHREADINFO {
                    cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                if GetGUIThreadInfo(tid, &mut gui).is_ok() {
                    if !gui.hwndCaret.0.is_null() {
                        let mut pt_tl = POINT {
                            x: gui.rcCaret.left,
                            y: gui.rcCaret.top,
                        };
                        let mut pt_br = POINT {
                            x: gui.rcCaret.right,
                            y: gui.rcCaret.bottom,
                        };
                        let caret = if ClientToScreen(gui.hwndCaret, &mut pt_tl).as_bool()
                            && ClientToScreen(gui.hwndCaret, &mut pt_br).as_bool()
                        {
                            validate_caret_rect(
                                pt_tl.x,
                                pt_tl.y,
                                (pt_br.x - pt_tl.x).max(1),
                                pt_br.y - pt_tl.y,
                                false,
                            )
                        } else {
                            None
                        };
                        return TargetContext {
                            app_name,
                            field_state: FocusState::Editable.as_str(),
                            caret_rect: caret,
                            hwnd,
                        };
                    }
                    if !gui.hwndFocus.0.is_null() {
                        focus_hwnd = gui.hwndFocus;
                    }
                }
            }

            let mut cls_buf = [0u16; 128];
            let cls_len = GetClassNameW(focus_hwnd, &mut cls_buf);
            if cls_len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
                if is_editable_window_class(&cls) {
                    known_editable = true;
                }
            }

            // Initialize COM on this worker thread (tolerate an existing STA apartment).
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _com_guard = ComGuard(hr.is_ok());
            if hr.is_err() && hr != RPC_E_CHANGED_MODE {
                return TargetContext {
                    app_name,
                    field_state: if known_editable {
                        FocusState::Editable.as_str()
                    } else {
                        FocusState::Unknown.as_str()
                    },
                    caret_rect: None,
                    hwnd,
                };
            }

            let automation: IUIAutomation =
                match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
                    Ok(a) => a,
                    Err(_) => {
                        return TargetContext {
                            app_name,
                            field_state: if known_editable {
                                FocusState::Editable.as_str()
                            } else {
                                FocusState::Unknown.as_str()
                            },
                            caret_rect: None,
                            hwnd,
                        };
                    }
                };
            let el = match automation.GetFocusedElement() {
                Ok(e) => e,
                Err(_) => {
                    return TargetContext {
                        app_name,
                        field_state: if known_editable {
                            FocusState::Editable.as_str()
                        } else {
                            FocusState::Unknown.as_str()
                        },
                        caret_rect: None,
                        hwnd,
                    };
                }
            };
            let control_type = match el.CurrentControlType() {
                Ok(ct) => ct.0,
                Err(_) => {
                    return TargetContext {
                        app_name,
                        field_state: if known_editable {
                            FocusState::Editable.as_str()
                        } else {
                            FocusState::Unknown.as_str()
                        },
                        caret_rect: None,
                        hwnd,
                    };
                }
            };
            let is_enabled = el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
            let value_is_read_only = el
                .GetCurrentPattern(UIA_ValuePatternId)
                .ok()
                .and_then(|unk| unk.cast::<IUIAutomationValuePattern>().ok())
                .and_then(|vp| vp.CurrentIsReadOnly().ok().map(|b| b.as_bool()));
            let has_text_edit = el.GetCurrentPattern(UIA_TextEditPatternId).is_ok();

            let mut state =
                classify_uia_element(control_type, is_enabled, value_is_read_only, has_text_edit);
            if known_editable {
                state = FocusState::Editable;
            }

            let mut caret_rect = None;
            if state == FocusState::Editable {
                // 1. Best accuracy in modern Chrome / Edge / Word / Win11 Notepad / Electron:
                //    IUIAutomationTextPattern2::GetCaretRange -> GetBoundingRectangles.
                if let Ok(unk) = el.GetCurrentPattern(UIA_TextPattern2Id) {
                    if let Ok(tp2) = unk.cast::<IUIAutomationTextPattern2>() {
                        let mut is_active = BOOL(0);
                        if let Ok(range) = tp2.GetCaretRange(&mut is_active) {
                            if let Ok(psa) = range.GetBoundingRectangles() {
                                caret_rect = extract_safearray_rect(psa);
                            }
                        }
                    }
                }
                // 2. Fallback: active text selection range bounding rect.
                if caret_rect.is_none() {
                    if let Ok(unk) = el.GetCurrentPattern(UIA_TextPatternId) {
                        if let Ok(tp) = unk.cast::<IUIAutomationTextPattern>() {
                            if let Ok(arr) = tp.GetSelection() {
                                if arr.Length().unwrap_or(0) > 0 {
                                    if let Ok(range) = arr.GetElement(0) {
                                        if let Ok(psa) = range.GetBoundingRectangles() {
                                            caret_rect = extract_safearray_rect(psa);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // 3. Fallback: compact input box bounds (UIA_Edit / UIA_ComboBox only).
                if caret_rect.is_none() && matches!(control_type, 50004 | 50003) {
                    if let Ok(r) = el.CurrentBoundingRectangle() {
                        caret_rect = validate_caret_rect(
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            true,
                        );
                    }
                }
            }

            TargetContext {
                app_name,
                field_state: state.as_str(),
                caret_rect,
                hwnd,
            }
        }
    }

    pub fn focused_field_state() -> FocusState {
        match inspect_target().field_state {
            "editable" => FocusState::Editable,
            "not_editable" => FocusState::NotEditable,
            _ => FocusState::Unknown,
        }
    }

    pub fn release_active_modifiers() {
        let mods: &[(u16, bool)] = &[
            (0xA3, true),  // RCTRL
            (0xA2, false), // LCTRL
            (0x11, false), // CTRL
            (0xA5, true),  // RALT
            (0xA4, false), // LALT
            (0x12, false), // ALT
            (0xA1, true),  // RSHIFT
            (0xA0, false), // LSHIFT
            (0x10, false), // SHIFT
            (0x5B, true),  // LWIN
            (0x5C, true),  // RWIN
        ];
        let ups: Vec<Input> = mods
            .iter()
            .filter(|&&(vk, _)| unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 })
            .map(|&(vk, ext)| key_input(vk, true, ext))
            .collect();
        if !ups.is_empty() {
            unsafe {
                SendInput(
                    ups.len() as u32,
                    ups.as_ptr(),
                    std::mem::size_of::<Input>() as i32,
                );
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn send_win_mask_key() {
        let seq = [
            key_input(VK_MASK_NONAME, false, false),
            key_input(VK_MASK_NONAME, true, false),
        ];
        unsafe {
            SendInput(2, seq.as_ptr(), std::mem::size_of::<Input>() as i32);
        }
    }

    #[derive(Clone, Debug)]
    pub struct KeySpec {
        groups: Vec<Vec<u32>>,
        modifier_only: bool,
    }

    fn is_modifier_vk(vk: u32) -> bool {
        matches!(
            vk,
            0x10 | 0xA0 | 0xA1 | 0x11 | 0xA2 | 0xA3 | 0x12 | 0xA4 | 0xA5 | 0x5B | 0x5C
        )
    }

    fn is_win_vk(vk: u32) -> bool {
        matches!(vk, 0x5B | 0x5C)
    }

    fn is_ctrl_vk(vk: u32) -> bool {
        matches!(vk, 0x11 | 0xA2 | 0xA3)
    }

    pub fn parse_spec(raw: &str) -> Option<KeySpec> {
        let cleaned = raw.trim().to_ascii_lowercase();
        if cleaned.is_empty() || cleaned == "off" || cleaned == "none" {
            return None;
        }
        let mut groups = Vec::new();
        for token in cleaned.split('+').map(str::trim).filter(|s| !s.is_empty()) {
            let vks: Vec<u32> = match token {
                "ctrl" | "control" => vec![0x11, 0xA2, 0xA3],
                "lctrl" | "left_ctrl" => vec![0xA2],
                "rctrl" | "right_ctrl" => vec![0xA3],
                "alt" => vec![0x12, 0xA4, 0xA5],
                "lalt" | "left_alt" => vec![0xA4],
                "ralt" | "right_alt" => vec![0xA5],
                "shift" => vec![0x10, 0xA0, 0xA1],
                "lshift" | "left_shift" => vec![0xA0],
                "rshift" | "right_shift" => vec![0xA1],
                "win" | "super" | "meta" | "cmd" => vec![0x5B, 0x5C],
                "lwin" | "left_win" => vec![0x5B],
                "rwin" | "right_win" => vec![0x5C],
                "space" => vec![0x20],
                "pause" => vec![0x13],
                "insert" => vec![0x2D],
                "f8" => vec![0x77],
                "f9" => vec![0x78],
                "f10" => vec![0x79],
                "f11" => vec![0x7A],
                "f12" => vec![0x7B],
                s if s.len() == 1 && s.bytes().next().unwrap().is_ascii_alphanumeric() => {
                    vec![s.bytes().next().unwrap().to_ascii_uppercase() as u32]
                }
                _ => return None,
            };
            groups.push(vks);
        }
        if groups.is_empty() {
            return None;
        }
        let modifier_only = groups
            .iter()
            .all(|g| g.iter().all(|&vk| is_modifier_vk(vk)));
        Some(KeySpec {
            groups,
            modifier_only,
        })
    }

    impl KeySpec {
        fn matches_press(&self, pressed: &HashSet<u32>, newly_vk: u32) -> bool {
            if self.modifier_only {
                if !self.groups.iter().any(|g| g.contains(&newly_vk)) {
                    return false;
                }
                self.groups
                    .iter()
                    .all(|g| g.iter().any(|vk| pressed.contains(vk)))
            } else {
                let Some((trigger, mods)) = self.groups.split_last() else {
                    return false;
                };
                if !trigger.contains(&newly_vk) {
                    return false;
                }
                mods.iter()
                    .all(|g| g.iter().any(|vk| pressed.contains(vk)))
            }
        }

        fn still_held(&self, pressed: &HashSet<u32>, released_vk: u32) -> bool {
            if self.modifier_only {
                self.groups
                    .iter()
                    .all(|g| g.iter().any(|vk| pressed.contains(vk)))
            } else {
                let Some((trigger, mods)) = self.groups.split_last() else {
                    return false;
                };
                if trigger.contains(&released_vk) {
                    return false;
                }
                mods.iter()
                    .all(|g| g.iter().any(|vk| pressed.contains(vk)))
            }
        }

        fn uses_ctrl_win(&self) -> bool {
            let has_ctrl = self
                .groups
                .iter()
                .any(|g| g.iter().any(|&vk| is_ctrl_vk(vk)));
            let has_win = self
                .groups
                .iter()
                .any(|g| g.iter().any(|&vk| is_win_vk(vk)));
            has_ctrl && has_win
        }
    }

    struct HookState {
        app: Option<AppHandle>,
        hold_spec: Option<KeySpec>,
        toggle_spec: Option<KeySpec>,
        pressed: HashSet<u32>,
        suppressed: HashSet<u32>,
        hold_active: bool,
        toggle_latched: bool,
        thread_id: Option<u32>,
    }

    impl HookState {
        fn new() -> Self {
            Self {
                app: None,
                hold_spec: None,
                toggle_spec: None,
                pressed: HashSet::new(),
                suppressed: HashSet::new(),
                hold_active: false,
                toggle_latched: false,
                thread_id: None,
            }
        }

        fn uses_ctrl_win(&self) -> bool {
            self.hold_spec.as_ref().is_some_and(KeySpec::uses_ctrl_win)
                || self
                    .toggle_spec
                    .as_ref()
                    .is_some_and(KeySpec::uses_ctrl_win)
        }
    }

    static STATE: OnceLock<Mutex<HookState>> = OnceLock::new();
    fn state() -> &'static Mutex<HookState> {
        STATE.get_or_init(|| Mutex::new(HookState::new()))
    }

    unsafe extern "system" fn hook_callback(
        n_code: i32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if n_code >= 0 && l_param != 0 {
            let kb = &*(l_param as *const KbdLlHookStruct);
            if (kb.flags & LLKHF_INJECTED) == 0 {
                let vk = kb.vk_code;
                let is_down = w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN;
                let is_up = w_param == WM_KEYUP || w_param == WM_SYSKEYUP;

                if let Ok(mut st) = state().lock() {
                    if is_down {
                        // Drop stale modifier keys whose KEYUP was missed across UAC/elevated prompts.
                        let stale: Vec<u32> = st
                            .pressed
                            .iter()
                            .copied()
                            .filter(|&mvk| {
                                mvk != vk
                                    && is_modifier_vk(mvk)
                                    && (GetAsyncKeyState(mvk as i32) as u16 & 0x8000) == 0
                            })
                            .collect();
                        for mvk in stale {
                            st.pressed.remove(&mvk);
                            st.suppressed.remove(&mvk);
                        }
                        let was_down = !st.pressed.insert(vk);
                        let uses_cw = st.uses_ctrl_win();
                        let ctrl_held = st.pressed.iter().any(|&v| is_ctrl_vk(v));
                        let swallow_win = is_win_vk(vk) && uses_cw && ctrl_held;
                        if swallow_win {
                            st.suppressed.insert(vk);
                        }
                        if !was_down {
                            let hold_hit = !st.hold_active
                                && st
                                    .hold_spec
                                    .as_ref()
                                    .is_some_and(|s| s.matches_press(&st.pressed, vk));
                            let toggle_hit = !hold_hit
                                && !st.toggle_latched
                                && st
                                    .toggle_spec
                                    .as_ref()
                                    .is_some_and(|s| s.matches_press(&st.pressed, vk));
                            if (hold_hit || toggle_hit)
                                && uses_cw
                                && !swallow_win
                                && st.pressed.iter().any(|&v| is_win_vk(v))
                            {
                                thread::spawn(send_win_mask_key);
                            }
                            if hold_hit {
                                st.hold_active = true;
                                if let Some(app) = st.app.clone() {
                                    thread::spawn(move || {
                                        let _ = app.emit_to("main", "hold", true);
                                    });
                                }
                            }
                            if toggle_hit {
                                st.toggle_latched = true;
                                if let Some(app) = st.app.clone() {
                                    thread::spawn(move || {
                                        let _ = app.emit_to("main", "dictate", ());
                                    });
                                }
                            }
                        }
                        if swallow_win || st.suppressed.contains(&vk) {
                            return 1;
                        }
                    } else if is_up {
                        st.pressed.remove(&vk);
                        if st.hold_active
                            && !st
                                .hold_spec
                                .as_ref()
                                .is_some_and(|s| s.still_held(&st.pressed, vk))
                        {
                            st.hold_active = false;
                            if let Some(app) = st.app.clone() {
                                thread::spawn(move || {
                                    let _ = app.emit_to("main", "hold", false);
                                });
                            }
                        }
                        if st.toggle_latched
                            && !st
                                .toggle_spec
                                .as_ref()
                                .is_some_and(|s| s.still_held(&st.pressed, vk))
                        {
                            st.toggle_latched = false;
                        }
                        if st.suppressed.remove(&vk) {
                            return 1;
                        }
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
    }

    pub fn configure(app: AppHandle, hold_hotkey: &str, toggle_hotkey: &str) -> Result<()> {
        let hold_spec = parse_spec(hold_hotkey);
        let toggle_spec = parse_spec(toggle_hotkey);
        let needs_hook = hold_spec.is_some() || toggle_spec.is_some();

        let mut st = state().lock().map_err(err)?;
        st.app = Some(app);
        st.hold_spec = hold_spec;
        st.toggle_spec = toggle_spec;
        st.hold_active = false;
        st.toggle_latched = false;
        st.pressed.clear();
        st.suppressed.clear();

        if needs_hook && st.thread_id.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            thread::spawn(move || unsafe {
                let tid = GetCurrentThreadId();
                let handle = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    hook_callback,
                    std::ptr::null_mut(),
                    0,
                );
                if handle.is_null() {
                    let _ = tx.send(Err("Could not register Windows keyboard hook.".to_owned()));
                    return;
                }
                let _ = tx.send(Ok(tid));
                let mut msg = std::mem::zeroed::<Msg>();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                UnhookWindowsHookEx(handle);
            });
            drop(st);
            let tid = rx.recv().map_err(err)??;
            if let Ok(mut st2) = state().lock() {
                st2.thread_id = Some(tid);
            }
        } else if !needs_hook {
            if let Some(tid) = st.thread_id.take() {
                unsafe {
                    PostThreadMessageW(tid, WM_QUIT, 0, 0);
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parse_and_match_ctrl_win() {
            let spec = parse_spec("ctrl+win").unwrap();
            assert!(spec.uses_ctrl_win());
            let mut held = HashSet::new();
            held.insert(0xA2); // LCTRL
            assert!(!spec.matches_press(&held, 0xA2));
            held.insert(0x5B); // LWIN
            assert!(spec.matches_press(&held, 0x5B));
            held.remove(&0x5B);
            assert!(!spec.still_held(&held, 0x5B));
        }

        #[test]
        fn parse_and_match_toggle_combo() {
            let spec = parse_spec("ctrl+shift+j").unwrap();
            assert!(!spec.uses_ctrl_win());
            let mut held = HashSet::new();
            held.insert(0xA2);
            held.insert(0xA0);
            held.insert(b'J' as u32);
            assert!(spec.matches_press(&held, b'J' as u32));
        }

        #[test]
        fn classifies_editable_and_non_editable_controls() {
            assert_eq!(classify_uia_element(50004, true, Some(false), true), FocusState::Editable);
            assert_eq!(classify_uia_element(50004, true, None, false), FocusState::Editable);
            assert_eq!(classify_uia_element(50004, true, Some(true), false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50004, false, Some(false), true), FocusState::NotEditable);
            // Browser background Document (no ValuePattern write / no TextEditPattern) vs editable Document.
            assert_eq!(classify_uia_element(50030, true, None, false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50030, true, Some(true), false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50030, true, Some(false), false), FocusState::Editable);
            assert_eq!(classify_uia_element(50030, true, None, true), FocusState::Editable);
            // ComboBox: editable vs dropdown-only.
            assert_eq!(classify_uia_element(50003, true, Some(false), false), FocusState::Editable);
            assert_eq!(classify_uia_element(50003, true, Some(true), false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50003, true, None, false), FocusState::NotEditable);
            // Non-text controls (e.g. Blender window, button, slider, desktop pane).
            assert_eq!(classify_uia_element(50032, true, None, false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50000, true, None, false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50015, true, Some(false), false), FocusState::NotEditable);
            assert_eq!(classify_uia_element(50033, true, None, false), FocusState::NotEditable);
            // Custom contenteditable element exposing TextEditPattern.
            assert_eq!(classify_uia_element(50025, true, None, true), FocusState::Editable);
        }

        #[test]
        fn recognizes_known_text_and_terminal_classes() {
            assert!(is_editable_window_class("Edit"));
            assert!(is_editable_window_class("RichEditD2DPT"));
            assert!(is_editable_window_class("RICHEDIT50W"));
            assert!(is_editable_window_class("CASCADIA_HOSTING_WINDOW_CLASS"));
            assert!(is_editable_window_class("ConsoleWindowClass"));
            assert!(!is_editable_window_class("Chrome_WidgetWin_1"));
            assert!(!is_editable_window_class("GHOST_WindowClass"));
            assert!(!is_editable_window_class("Progman"));
        }

        #[test]
        fn validates_caret_and_compact_input_rects() {
            // Valid blinking caret rect
            assert_eq!(
                validate_caret_rect(540, 310, 2, 22, false),
                Some(CaretRect { x: 540, y: 310, width: 2, height: 22 })
            );
            // Zero-width UIA caret is normalized to width 1
            assert_eq!(
                validate_caret_rect(540, 310, 0, 20, false),
                Some(CaretRect { x: 540, y: 310, width: 1, height: 20 })
            );
            // Bogus empty or oversized caret rect rejected
            assert_eq!(validate_caret_rect(0, 0, 0, 0, false), None);
            assert_eq!(validate_caret_rect(100, 100, 600, 400, false), None);
            // Compact edit input box anchored near right inside edge
            assert_eq!(
                validate_caret_rect(200, 80, 400, 36, true),
                Some(CaretRect { x: 584, y: 80, width: 2, height: 36 })
            );
            // Giant document pane rejected for control-bounds fallback
            assert_eq!(validate_caret_rect(0, 0, 1920, 1000, true), None);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod unix {
    use super::*;
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

    fn map_shortcut(raw: &str) -> Option<String> {
        let cleaned = raw.trim().to_ascii_lowercase();
        if cleaned.is_empty() || cleaned == "off" || cleaned == "none" {
            return None;
        }
        let mapped = match cleaned.as_str() {
            "ctrl+win" | "cmd+shift+space" | "ctrl+shift+space" => "CommandOrControl+Shift+Space",
            "ctrl+shift+j" | "cmd+shift+j" => "CommandOrControl+Shift+J",
            "ctrl+alt+space" | "cmd+alt+space" => "CommandOrControl+Alt+Space",
            "f8" => "F8",
            "f9" => "F9",
            "f10" => "F10",
            _ => return None,
        };
        Some(mapped.to_owned())
    }

    pub fn configure(app: AppHandle, hold_hotkey: &str, toggle_hotkey: &str) -> Result<()> {
        let manager = app.global_shortcut();
        let _ = manager.unregister_all();
        #[cfg(target_os = "macos")]
        let watched = crate::mac::watch_hold(app.clone(), hold_hotkey);
        #[cfg(target_os = "linux")]
        let watched = crate::linux::watch_hold(app.clone(), hold_hotkey);
        if let Some(hold_key) = map_shortcut(hold_hotkey).filter(|_| !watched) {
            manager
                .on_shortcut(hold_key.as_str(), move |app, _, event| {
                    let pressed = event.state == ShortcutState::Pressed;
                    let _ = app.emit_to("main", "hold", pressed);
                })
                .map_err(|_| "Hold shortcut unavailable. Another app may be using it.")?;
        }
        if let Some(toggle_key) = map_shortcut(toggle_hotkey) {
            if Some(toggle_key.as_str()) != map_shortcut(hold_hotkey).as_deref() {
                manager
                    .on_shortcut(toggle_key.as_str(), move |app, _, event| {
                        if event.state == ShortcutState::Pressed {
                            let _ = app.emit_to("main", "dictate", ());
                        }
                    })
                    .map_err(|_| "Toggle shortcut unavailable. Another app may be using it.")?;
            }
        }
        Ok(())
    }
}

#[tauri::command]
pub fn configure_hotkeys(
    app: AppHandle,
    hold_hotkey: String,
    toggle_hotkey: String,
) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        win32::configure(app, &hold_hotkey, &toggle_hotkey)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix::configure(app, &hold_hotkey, &toggle_hotkey)
    }
}
