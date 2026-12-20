use crate::{err, Result};
#[cfg(target_os = "windows")]
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter};

pub fn paste_text_at_cursor(text: &str, restore_clipboard: bool) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        let previous = restore_clipboard.then(crate::linux::copied).flatten();
        crate::linux::copy(text)?;
        thread::sleep(Duration::from_millis(35));
        crate::linux::press_paste()?;
        if let Some(prev) = previous {
            thread::sleep(Duration::from_millis(450));
            let _ = crate::linux::copy(&prev);
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    paste_with_clipboard(text, restore_clipboard)
}

#[cfg(not(target_os = "linux"))]
fn paste_with_clipboard(text: &str, restore_clipboard: bool) -> Result<()> {
    let mut clipboard = arboard::Clipboard::new().map_err(err)?;
    let previous = if restore_clipboard {
        clipboard.get_text().ok()
    } else {
        None
    };
    clipboard.set_text(text.to_owned()).map_err(err)?;
    thread::sleep(Duration::from_millis(35));

    #[cfg(target_os = "macos")]
    {
        if !crate::mac::can_type() {
            crate::mac::request("accessibility");
            return Err("Your text is copied: press Command + V to paste it. To let WhisperLM paste by itself, turn it on in System Settings > Privacy & Security > Accessibility.".into());
        }
        crate::mac::press_paste()?;
    }
    #[cfg(not(target_os = "macos"))]
    press_paste()?;

    if let Some(prev) = previous {
        thread::sleep(Duration::from_millis(if cfg!(target_os = "macos") { 450 } else { 240 }));
        let _ = clipboard.set_text(prev);
    }
    Ok(())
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
