//! Opening WhisperLM again while it runs in the background brings back the window of the copy that is already running.
use std::ffi::c_void;
use tauri::AppHandle;

const INFINITE: u32 = u32::MAX;
const ANY_PROCESS: u32 = u32::MAX;
const EVENT_MODIFY_STATE: u32 = 0x0002;

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(attrs: *mut c_void, manual: i32, initial: i32, name: *const u16) -> *mut c_void;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}

fn name() -> Vec<u16> {
    "Local\\app.whisperlm.preview.open\0".encode_utf16().collect()
}

/// True if another copy is running and was asked to show its window.
pub fn tell_running() -> bool {
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, name().as_ptr());
        if event.is_null() {
            return false;
        }
        // Only the program the person just opened may hand over the focus.
        AllowSetForegroundWindow(ANY_PROCESS);
        SetEvent(event) != 0
    }
}

pub fn listen(app: AppHandle, open: fn(&AppHandle)) {
    let event = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, name().as_ptr()) } as usize;
    if event == 0 {
        return;
    }
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(event as *mut c_void, INFINITE) } == 0 {
            open(&app);
        }
    });
}
