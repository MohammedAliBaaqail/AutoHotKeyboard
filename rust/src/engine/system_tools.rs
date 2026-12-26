use crate::config::{MacroStep, MouseScriptItem};
use crate::engine::keys::HotkeySpec;
use crate::engine::mouse_studio::play_mouse_script_item;
use crate::engine::sender::{
    launch_target, play_beep_async, send_hotkey_combo, send_vk_tap, toggle_master_mute,
};
use crate::engine::{play_macro_steps, EngineEvent};
use crossbeam_channel::Sender;
use image::RgbaImage;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetDIBits, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow, Rectangle,
    ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, DIB_RGB_COLORS, DT_CENTER,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_BOLD, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetLayeredWindowAttributes, GetMessageW, GetSystemMetrics, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsWindow, IsZoomed, LoadCursorW, PeekMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, SetLayeredWindowAttributes,
    SetWindowLongW, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, GWL_EXSTYLE,
    GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST, IDC_CROSS, LWA_ALPHA, MSG, PM_REMOVE, SM_CXVIRTUALSCREEN,
    SM_CYCAPTION, SM_CYFRAME, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, ULW_ALPHA, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSW, WS_CAPTION, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CF_UNICODETEXT: u32 = 13;

pub const COLOR_FORMATS: &[&str] = &["HEX", "HEX_BARE", "RGB", "RGBA", "HSL", "HSV", "CMYK"];

pub const SYSTEM_ACTIONS: &[(&str, &str)] = &[
    ("None", "Disabled"),
    ("TaskView", "Task View (Win+Tab)"),
    ("ActionCenter", "Action Center (Win+A)"),
    ("StartMenu", "Start Menu"),
    ("ShowDesktop", "Show Desktop (Win+D)"),
    ("LockWorkstation", "Lock Workstation"),
    ("Sleep", "Sleep PC"),
    ("Hibernate", "Hibernate PC"),
    ("MuteVolume", "Mute Master Audio"),
    ("VolumeUp", "Volume Up"),
    ("VolumeDown", "Volume Down"),
    ("PrevTrack", "Previous Track"),
    ("NextTrack", "Next Track"),
    ("PlayPause", "Play / Pause"),
    ("Back", "Browser Back (Alt+Left)"),
    ("Forward", "Browser Forward (Alt+Right)"),
    ("ScrollTop", "Scroll to Top"),
    ("ScrollBottom", "Scroll to Bottom"),
    ("CloseWindow", "Close Window (Alt+F4)"),
    ("MinimizeWindow", "Minimize Window"),
    ("MaximizeWindow", "Maximize / Restore"),
    ("SnapLeft", "Snap Window Left"),
    ("SnapRight", "Snap Window Right"),
    ("MinimizeAll", "Minimize All (Win+M)"),
    ("NewTab", "New Tab (Ctrl+T)"),
    ("CloseTab", "Close Tab (Ctrl+W)"),
    ("ReopenTab", "Reopen Tab (Ctrl+Shift+T)"),
    ("DuplicateTab", "Duplicate Tab (Alt+D, Enter)"),
    ("NextTab", "Next Tab (Ctrl+Tab)"),
    ("PrevTab", "Prev Tab (Ctrl+Shift+Tab)"),
    ("ReloadPage", "Hard Reload (Ctrl+F5)"),
    ("ClipboardHistory", "Clipboard History (Win+V)"),
    ("EmojiPicker", "Emoji Picker (Win+.)"),
    ("PastePlainText", "Paste Plain Text"),
    ("FileExplorer", "File Explorer (Win+E)"),
    ("WindowsSettings", "Windows Settings (Win+I)"),
    ("GameBar", "Game Bar (Win+G)"),
    ("Screenshot", "Screenshot (Win+Shift+S)"),
    ("ScreenOcr", "Instant Screen OCR"),
    ("ColorPicker", "Color Picker"),
    ("NextDesktop", "Next Virtual Desktop"),
    ("PrevDesktop", "Prev Virtual Desktop"),
    ("AlwaysOnTop", "Toggle Always-on-Top"),
    ("GhostMode", "Toggle Ghost Mode"),
    ("CleanText", "Clean Plain Text"),
    ("Calculator", "Calculator"),
];

pub fn action_short_label(id: &str) -> &'static str {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return "Empty";
    }
    match trimmed {
        "ScreenOcr" => "OCR",
        "ColorPicker" => "Color Pick",
        "NextDesktop" => "Next Desk",
        "PrevDesktop" => "Prev Desk",
        "AlwaysOnTop" => "Pin Top",
        "GhostMode" => "Ghost",
        "MuteVolume" => "Mute Audio",
        "CleanText" => "Clean Text",
        "TaskView" => "Task View",
        "ShowDesktop" => "Desktop",
        "LockWorkstation" => "Lock PC",
        "Sleep" | "Suspend" => "Sleep",
        "Hibernate" => "Hibernate",
        "Calculator" => "Calc",
        "Screenshot" => "Snip",
        "MaximizeWindow" => "Maximize",
        "MinimizeWindow" => "Minimize",
        "MinimizeAll" => "Min All",
        "SnapLeft" => "Snap Left",
        "SnapRight" => "Snap Right",
        "CloseWindow" => "Close Win",
        "PlayPause" => "Play/Pause",
        "NextTrack" => "Next Track",
        "PrevTrack" => "Prev Track",
        "ActionCenter" => "Action Ctr",
        "StartMenu" => "Start",
        "NewTab" => "New Tab",
        "CloseTab" => "Close Tab",
        "ReopenTab" => "Reopen Tab",
        "DuplicateTab" => "Dup Tab",
        "NextTab" => "Next Tab",
        "PrevTab" => "Prev Tab",
        "ReloadPage" => "Reload",
        "Back" => "Back",
        "Forward" => "Forward",
        "ScrollTop" => "Top",
        "ScrollBottom" => "Bottom",
        "VolumeUp" => "Vol +",
        "VolumeDown" => "Vol -",
        "ClipboardHistory" => "Clipboard",
        "EmojiPicker" => "Emoji",
        "PastePlainText" => "Paste Raw",
        "FileExplorer" => "Explorer",
        "WindowsSettings" => "Settings",
        "GameBar" => "Game Bar",
        _ => "Action",
    }
}

pub fn action_friendly_name(id: &str) -> &str {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return "Disabled";
    }
    SYSTEM_ACTIONS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(trimmed))
        .map(|(_, label)| *label)
        .unwrap_or(trimmed)
}

#[derive(Clone)]
pub struct SystemActionContext {
    pub own_pid: u32,
    pub event_tx: Sender<EngineEvent>,
    pub color_format: String,
    pub sleep_hibernate: bool,
    pub sleep_timer_min: u32,
    pub accent_rgb: [u8; 3],
    pub app_launchers: Vec<(String, String, String)>, // (id, name, target)
    pub macros: Vec<(String, String, Vec<MacroStep>)>, // (id, name, steps)
    pub mouse_scripts: Vec<MouseScriptItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorPickerTarget {
    SystemTools,
    ScreenScannerPixel,
    ScreenScannerPoint,
}

#[link(name = "powrprof")]
extern "system" {
    fn SetSuspendState(hibernate: i32, force_critical: i32, disable_wake_event: i32) -> i32;
    fn LockWorkStation() -> i32;
}

static LAST_EXTERNAL_HWND: AtomicIsize = AtomicIsize::new(0);
static GHOST_MAP: Mutex<Option<HashMap<isize, u8>>> = Mutex::new(None);
static SHADE_SAVED: Mutex<Option<HashMap<isize, RECT>>> = Mutex::new(None);
static BORDERLESS_SAVED: Mutex<Option<HashMap<isize, (i32, i32, RECT)>>> = Mutex::new(None);
static LAST_DESKTOP_TICK: Mutex<Option<Instant>> = Mutex::new(None);
static SLEEP_TIMER_ACTIVE: AtomicBool = AtomicBool::new(false);
static SLEEP_TIMER_CANCEL: AtomicBool = AtomicBool::new(false);
static SLEEP_TIMER_SECS: AtomicU32 = AtomicU32::new(0);
static COLOR_PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Color picker intercepted command: 0 = none, 1 = pick (LMB), 2 = cancel (RMB/Esc), 3 = cycle format (Space)
static COLOR_PICKER_CMD: AtomicI32 = AtomicI32::new(0);
static REGION_PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn is_color_picker_active() -> bool {
    COLOR_PICKER_ACTIVE.load(Ordering::Relaxed)
}

pub fn handle_color_picker_kb_intercept(vk: u16, is_down: bool) -> bool {
    if !is_color_picker_active() {
        return false;
    }
    match vk {
        0x1B => {
            if is_down {
                COLOR_PICKER_CMD.store(2, Ordering::Release);
            }
            true
        }
        0x20 => {
            if is_down {
                COLOR_PICKER_CMD.store(3, Ordering::Release);
            }
            true
        }
        _ => false,
    }
}

pub fn handle_color_picker_mouse_intercept(is_lmb: bool, is_rmb: bool, is_down: bool) -> bool {
    if !is_color_picker_active() {
        return false;
    }
    if is_lmb {
        if is_down {
            COLOR_PICKER_CMD.store(1, Ordering::Release);
        }
        return true;
    }
    if is_rmb {
        if is_down {
            COLOR_PICKER_CMD.store(2, Ordering::Release);
        }
        return true;
    }
    false
}

pub fn update_last_external_hwnd(own_pid: u32) {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != own_pid {
            LAST_EXTERNAL_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        }
    }
}

pub fn active_external_hwnd(own_pid: u32) -> Option<HWND> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if !hwnd.0.is_null() {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 && pid != own_pid {
                LAST_EXTERNAL_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
                return Some(hwnd);
            }
        }
        let cached = LAST_EXTERNAL_HWND.load(Ordering::Relaxed);
        if cached != 0 {
            let h = HWND(cached as *mut _);
            if IsWindow(h).as_bool() {
                return Some(h);
            }
        }
        None
    }
}

pub fn toggle_always_on_top(own_pid: u32) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let is_top = (ex & (WS_EX_TOPMOST.0 as i32)) != 0;
        let insert_after = if is_top { HWND_NOTOPMOST } else { HWND_TOPMOST };
        let _ = SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        play_beep_async(if is_top { 600 } else { 900 }, 55);
        Some(if is_top {
            "Always-on-Top: Disabled".into()
        } else {
            "Always-on-Top: Enabled".into()
        })
    }
}

pub fn center_active_window(own_pid: u32) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    unsafe {
        let mut rc = RECT::default();
        GetWindowRect(hwnd, &mut rc).ok()?;
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return None;
        }
        let nx = mi.rcWork.left + (mi.rcWork.right - mi.rcWork.left - w) / 2;
        let ny = mi.rcWork.top + (mi.rcWork.bottom - mi.rcWork.top - h) / 2;
        let _ = SetWindowPos(hwnd, None, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        play_beep_async(850, 45);
        Some("Active Window Centered".into())
    }
}

pub fn hide_active_window(own_pid: u32) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    unsafe {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
    Some("Window Minimized".into())
}

pub fn adjust_window_transparency(delta: i16, own_pid: u32, ghost_on_wheel: bool) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let mut cur_alpha: u8 = 255;
        if (ex & (WS_EX_LAYERED.0 as i32)) != 0 {
            let mut a = 0u8;
            if GetLayeredWindowAttributes(hwnd, None, Some(&mut a), None).is_ok() && a > 0 {
                cur_alpha = a;
            }
        } else {
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | (WS_EX_LAYERED.0 as i32));
        }
        let next = (cur_alpha as i16 + delta).clamp(40, 255) as u8;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), next, LWA_ALPHA);
        if ghost_on_wheel {
            let cur_ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let new_ex = if next < 255 {
                cur_ex | (WS_EX_TRANSPARENT.0 as i32)
            } else {
                cur_ex & !(WS_EX_TRANSPARENT.0 as i32)
            };
            if new_ex != cur_ex {
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex);
            }
        }
        let pct = ((next as f32 / 255.0) * 100.0).round() as u8;
        Some(format!("Opacity: {pct}%"))
    }
}

pub fn toggle_ghost_mode(own_pid: u32) -> Option<String> {
    unsafe {
        let hwnd = active_external_hwnd(own_pid)?;
        let key = hwnd.0 as isize;
        let mut guard = GHOST_MAP.lock();
        let map = guard.get_or_insert_with(HashMap::new);
        map.retain(|&h, _| IsWindow(HWND(h as *mut _)).as_bool());

        if let Some(orig_alpha) = map.remove(&key) {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let cleared = ex & !(WS_EX_TRANSPARENT.0 as i32);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, cleared);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), orig_alpha, LWA_ALPHA);
            play_beep_async(600, 55);
            return Some("Ghost Mode: Disabled".into());
        }

        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let mut cur_alpha = 255u8;
        if (ex & (WS_EX_LAYERED.0 as i32)) != 0 {
            let mut a = 0u8;
            if GetLayeredWindowAttributes(hwnd, None, Some(&mut a), None).is_ok() && a > 0 {
                cur_alpha = a;
            }
        }
        let ghost_alpha = if cur_alpha < 255 { cur_alpha } else { 180 };
        let _ = SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            ex | (WS_EX_LAYERED.0 as i32) | (WS_EX_TRANSPARENT.0 as i32),
        );
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), ghost_alpha, LWA_ALPHA);
        map.insert(key, cur_alpha);
        play_beep_async(950, 55);
        Some("Ghost Mode: Click-Through ON".into())
    }
}

pub fn toggle_window_shade(own_pid: u32) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    let key = hwnd.0 as isize;
    let mut map_guard = SHADE_SAVED.lock();
    let map = map_guard.get_or_insert_with(HashMap::new);
    unsafe {
        if let Some(orig_rc) = map.remove(&key) {
            let _ = SetWindowPos(
                hwnd,
                None,
                orig_rc.left,
                orig_rc.top,
                orig_rc.right - orig_rc.left,
                orig_rc.bottom - orig_rc.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            play_beep_async(650, 45);
            Some("Window Unrolled".into())
        } else {
            if IsZoomed(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let mut rc = RECT::default();
            GetWindowRect(hwnd, &mut rc).ok()?;
            let h = rc.bottom - rc.top;
            let bar_h = (GetSystemMetrics(SM_CYCAPTION) + 2 * GetSystemMetrics(SM_CYFRAME) + 4).max(32);
            if h > bar_h + 12 {
                map.insert(key, rc);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    bar_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                play_beep_async(900, 45);
                Some("Window Rolled Up".into())
            } else {
                None
            }
        }
    }
}

pub fn toggle_borderless_fullscreen(own_pid: u32) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    let key = hwnd.0 as isize;
    let mut map_guard = BORDERLESS_SAVED.lock();
    let map = map_guard.get_or_insert_with(HashMap::new);
    unsafe {
        if let Some((style, ex_style, rc)) = map.remove(&key) {
            let _ = SetWindowLongW(hwnd, GWL_STYLE, style);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style);
            let _ = SetWindowPos(
                hwnd,
                None,
                rc.left,
                rc.top,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            play_beep_async(650, 50);
            Some("Borderless Fullscreen: OFF".into())
        } else {
            if IsZoomed(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let mut rc = RECT::default();
            GetWindowRect(hwnd, &mut rc).ok()?;
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            map.insert(key, (style, ex_style, rc));

            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
                return None;
            }
            let new_style = style & !(WS_CAPTION.0 as i32 | WS_THICKFRAME.0 as i32);
            let _ = SetWindowLongW(hwnd, GWL_STYLE, new_style);
            let _ = SetWindowPos(
                hwnd,
                None,
                mi.rcMonitor.left,
                mi.rcMonitor.top,
                mi.rcMonitor.right - mi.rcMonitor.left,
                mi.rcMonitor.bottom - mi.rcMonitor.top,
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            play_beep_async(950, 50);
            Some("Borderless Fullscreen: ON".into())
        }
    }
}

pub fn switch_virtual_desktop(dir: i32) -> Option<String> {
    {
        let mut guard = LAST_DESKTOP_TICK.lock();
        if let Some(prev) = *guard {
            if prev.elapsed() < Duration::from_millis(120) {
                return None;
            }
        }
        *guard = Some(Instant::now());
    }
    let vk = if dir > 0 { 0x27 } else { 0x25 };
    send_hotkey_combo(&HotkeySpec {
        ctrl: true,
        alt: false,
        shift: false,
        win: true,
        caps: false,
        vk,
    });
    play_beep_async(750, 35);
    Some(if dir > 0 {
        "Virtual Desktop: Next (→)".into()
    } else {
        "Virtual Desktop: Previous (←)".into()
    })
}

// ── Per-App WASAPI Audio Control (multi-process exe-name fallback) ─────────

fn get_pid_exe_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && size > 0 {
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            Some(full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string())
        } else {
            None
        }
    }
}

fn collect_active_app_sessions(own_pid: u32) -> Option<(String, Vec<ISimpleAudioVolume>)> {
    let hwnd = active_external_hwnd(own_pid)?;
    let mut target_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut target_pid));
    }
    if target_pid == 0 {
        return None;
    }
    let target_exe = get_pid_exe_name(target_pid).unwrap_or_else(|| format!("PID {target_pid}"));
    let target_exe_low = target_exe.to_ascii_lowercase();

    let (exact, by_name) = unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let mut exact = Vec::new();
        let mut by_name = Vec::new();
        if let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(
            &MMDeviceEnumerator,
            None,
            CLSCTX_ALL,
        ) {
            if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                if let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                    if let Ok(sessions) = mgr.GetSessionEnumerator() {
                        let count = sessions.GetCount().unwrap_or(0);
                        for i in 0..count {
                            let Ok(ctrl) = sessions.GetSession(i) else { continue };
                            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
                            let Ok(pid) = ctrl2.GetProcessId() else { continue };
                            let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else { continue };
                            if pid == target_pid {
                                exact.push(vol);
                            } else if !target_exe_low.is_empty() {
                                if let Some(name) = get_pid_exe_name(pid) {
                                    if name.to_ascii_lowercase() == target_exe_low {
                                        by_name.push(vol);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if did_init {
            CoUninitialize();
        }
        (exact, by_name)
    };

    let matched = if !exact.is_empty() { exact } else { by_name };
    Some((target_exe, matched))
}

pub fn adjust_active_app_volume(delta: f32, own_pid: u32) -> Option<String> {
    let (proc_name, sessions) = collect_active_app_sessions(own_pid)?;
    if sessions.is_empty() {
        return Some(format!("{proc_name} (No active audio session)"));
    }
    let mut last_pct = 0u32;
    for vol in sessions {
        unsafe {
            if let Ok(cur) = vol.GetMasterVolume() {
                let next = (cur + delta).clamp(0.0, 1.0);
                let _ = vol.SetMasterVolume(next, std::ptr::null());
                // Auto-unmute when increasing volume above 0
                if delta > 0.0 && next > 0.0 {
                    if let Ok(muted) = vol.GetMute() {
                        if muted.as_bool() {
                            let _ = vol.SetMute(false, std::ptr::null());
                        }
                    }
                }
                last_pct = (next * 100.0).round() as u32;
            }
        }
    }
    Some(format!("{proc_name} Volume: {last_pct}%"))
}

pub fn toggle_active_app_mute(own_pid: u32) -> Option<String> {
    let (proc_name, sessions) = collect_active_app_sessions(own_pid)?;
    if sessions.is_empty() {
        return Some(format!("{proc_name} (No active audio session)"));
    }
    let any_unmuted = sessions.iter().any(|v| unsafe {
        v.GetMute().map(|m| !m.as_bool()).unwrap_or(false)
    });
    let new_muted = any_unmuted;
    for vol in sessions {
        unsafe {
            let _ = vol.SetMute(new_muted, std::ptr::null());
        }
    }
    play_beep_async(if new_muted { 550 } else { 900 }, 45);
    Some(if new_muted {
        format!("{proc_name}: Muted")
    } else {
        format!("{proc_name}: Unmuted")
    })
}

// ── Win32 Clipboard & Text Transformer ──────────────────────────────────────

pub fn get_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hmem = windows::Win32::Foundation::HGLOBAL(handle.0);
            let ptr = GlobalLock(hmem) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 1_000_000 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(hmem);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

pub fn set_clipboard_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(
                    CF_UNICODETEXT,
                    windows::Win32::Foundation::HANDLE(hmem.0),
                )
                .is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

pub fn transform_text(input: &str, mode: &str) -> String {
    match mode {
        "upper" => input.to_uppercase(),
        "lower" => input.to_lowercase(),
        "title" => {
            let mut out = String::with_capacity(input.len());
            let mut cap_next = true;
            for ch in input.chars() {
                if ch.is_whitespace() || matches!(ch, '-' | '_' | '/' | '(' | '[') {
                    cap_next = true;
                    out.push(ch);
                } else if cap_next {
                    for uc in ch.to_uppercase() {
                        out.push(uc);
                    }
                    cap_next = false;
                } else {
                    for lc in ch.to_lowercase() {
                        out.push(lc);
                    }
                }
            }
            out
        }
        "clean" => input
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .lines()
            .map(|l| l.trim_end_matches([' ', '\t']))
            .collect::<Vec<_>>()
            .join("\n"),
        "paste_plain" => input
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .trim()
            .replace('\n', "\r\n"),
        _ => input.to_string(),
    }
}

pub fn transform_selected_text(mode: &str) -> Option<String> {
    let own_pid = std::process::id();
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, Some(&mut pid));
        }
        if pid == own_pid {
            if let Some(ext) = active_external_hwnd(own_pid) {
                let _ = SetForegroundWindow(ext);
                std::thread::sleep(Duration::from_millis(60));
            }
        }
    }

    let saved = get_clipboard_text();
    let seq_before = unsafe { GetClipboardSequenceNumber() };
    send_hotkey_combo(&HotkeySpec {
        ctrl: true,
        alt: false,
        shift: false,
        win: false,
        caps: false,
        vk: b'C' as u16,
    });
    let wait_start = Instant::now();
    while unsafe { GetClipboardSequenceNumber() } == seq_before
        && wait_start.elapsed() < Duration::from_millis(350)
    {
        std::thread::sleep(Duration::from_millis(15));
    }
    let txt = get_clipboard_text().unwrap_or_default();
    if txt.is_empty() || unsafe { GetClipboardSequenceNumber() } == seq_before {
        if let Some(prev) = saved {
            let _ = set_clipboard_text(&prev);
        }
        return None;
    }
    let transformed = transform_text(&txt, mode);
    let _ = set_clipboard_text(&transformed);
    std::thread::sleep(Duration::from_millis(25));
    send_hotkey_combo(&HotkeySpec {
        ctrl: true,
        alt: false,
        shift: false,
        win: false,
        caps: false,
        vk: b'V' as u16,
    });
    play_beep_async(900, 40);
    Some(match mode {
        "upper" => "Text: UPPERCASE".into(),
        "lower" => "Text: lowercase".into(),
        "title" => "Text: Title Case".into(),
        _ => "Text: Clean Plain Text".into(),
    })
}

// ── Color Formatting & Live Magnifier Loupe Color Picker ────────────────────

pub fn format_color_rgb(r: u8, g: u8, b: u8, fmt: &str) -> String {
    match fmt.trim().to_ascii_uppercase().as_str() {
        "HEX_BARE" => format!("{r:02X}{g:02X}{b:02X}"),
        "RGB" => format!("rgb({r}, {g}, {b})"),
        "RGBA" => format!("rgba({r}, {g}, {b}, 1.0)"),
        "HSL" => {
            let rf = r as f32 / 255.0;
            let gf = g as f32 / 255.0;
            let bf = b as f32 / 255.0;
            let cmax = rf.max(gf).max(bf);
            let cmin = rf.min(gf).min(bf);
            let delta = cmax - cmin;
            let l = (cmax + cmin) * 0.5;
            let (h, s) = if delta == 0.0 {
                (0.0, 0.0)
            } else {
                let s = if l > 0.5 {
                    delta / (2.0 - cmax - cmin)
                } else {
                    delta / (cmax + cmin)
                };
                let h = if (cmax - rf).abs() < f32::EPSILON {
                    (((gf - bf) / delta) + 6.0) % 6.0 * 60.0
                } else if (cmax - gf).abs() < f32::EPSILON {
                    (((bf - rf) / delta) + 2.0) * 60.0
                } else {
                    (((rf - gf) / delta) + 4.0) * 60.0
                };
                (h, s)
            };
            format!(
                "hsl({}, {}%, {}%)",
                h.round() as i32,
                (s * 100.0).round() as i32,
                (l * 100.0).round() as i32
            )
        }
        "HSV" => {
            let rf = r as f32 / 255.0;
            let gf = g as f32 / 255.0;
            let bf = b as f32 / 255.0;
            let cmax = rf.max(gf).max(bf);
            let cmin = rf.min(gf).min(bf);
            let delta = cmax - cmin;
            let v = cmax;
            let s = if cmax == 0.0 { 0.0 } else { delta / cmax };
            let h = if delta == 0.0 {
                0.0
            } else if (cmax - rf).abs() < f32::EPSILON {
                (((gf - bf) / delta) + 6.0) % 6.0 * 60.0
            } else if (cmax - gf).abs() < f32::EPSILON {
                (((bf - rf) / delta) + 2.0) * 60.0
            } else {
                (((rf - gf) / delta) + 4.0) * 60.0
            };
            format!(
                "hsv({}, {}%, {}%)",
                h.round() as i32,
                (s * 100.0).round() as i32,
                (v * 100.0).round() as i32
            )
        }
        "CMYK" => {
            let rf = r as f32 / 255.0;
            let gf = g as f32 / 255.0;
            let bf = b as f32 / 255.0;
            let k = 1.0 - rf.max(gf).max(bf);
            if k >= 0.999 {
                "cmyk(0%, 0%, 0%, 100%)".to_string()
            } else {
                let c = (1.0 - rf - k) / (1.0 - k);
                let m = (1.0 - gf - k) / (1.0 - k);
                let y = (1.0 - bf - k) / (1.0 - k);
                format!(
                    "cmyk({}%, {}%, {}%, {}%)",
                    (c * 100.0).round() as i32,
                    (m * 100.0).round() as i32,
                    (y * 100.0).round() as i32,
                    (k * 100.0).round() as i32
                )
            }
        }
        _ => format!("#{r:02X}{g:02X}{b:02X}"),
    }
}

pub fn capture_screen_region_bgra(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);
        let hbmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, hbmp);
        let ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY).is_ok();
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let got = if ok {
            GetDIBits(
                mem_dc,
                hbmp,
                0,
                h as u32,
                Some(buf.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        if got > 0 { Some(buf) } else { None }
    }
}

pub fn start_color_picker(format: String, event_tx: Sender<EngineEvent>) {
    start_color_picker_for(format, ColorPickerTarget::SystemTools, event_tx);
}

pub fn start_color_picker_for(
    initial_format: String,
    target: ColorPickerTarget,
    event_tx: Sender<EngineEvent>,
) {
    if COLOR_PICKER_ACTIVE.swap(true, Ordering::Relaxed) {
        COLOR_PICKER_CMD.store(2, Ordering::Release);
        return;
    }
    COLOR_PICKER_CMD.store(0, Ordering::Release);

    let _ = std::thread::Builder::new()
        .name("ahk-color-picker".into())
        .spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let cls = w!("AutoHotKeyboardColorLoupe");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(def_wnd_proc),
                hInstance: hinst,
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let mut fmt_idx = COLOR_FORMATS
                .iter()
                .position(|f| f.eq_ignore_ascii_case(initial_format.trim()))
                .unwrap_or(0);

            let win_w = 186i32;
            let win_h = 224i32;
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                cls,
                w!("ColorPickerLoupe"),
                WS_POPUP,
                0,
                0,
                win_w,
                win_h,
                None,
                None,
                hinst,
                None,
            ) else {
                COLOR_PICKER_ACTIVE.store(false, Ordering::Relaxed);
                return;
            };
            let _ = ShowWindow(hwnd, SW_SHOW);

            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: win_w,
                    biHeight: -win_h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(mem_dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                let _ = DestroyWindow(hwnd);
                COLOR_PICKER_ACTIVE.store(false, Ordering::Relaxed);
                return;
            };
            let old_bmp = SelectObject(mem_dc, hbmp);
            let font_main = CreateFontW(
                -12,
                0,
                0,
                0,
                FW_BOLD.0 as i32,
                0,
                0,
                0,
                0,
                0,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                w!("Consolas"),
            );
            let font_sm = CreateFontW(
                -10,
                0,
                0,
                0,
                FW_BOLD.0 as i32,
                0,
                0,
                0,
                0,
                0,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                w!("Segoe UI"),
            );
            let _ = SetBkMode(mem_dc, TRANSPARENT);

            let mut msg = MSG::default();
            std::thread::sleep(Duration::from_millis(80));
            COLOR_PICKER_CMD.store(0, Ordering::Release);

            while COLOR_PICKER_ACTIVE.load(Ordering::Relaxed) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let cap = capture_screen_region_bgra(pt.x - 7, pt.y - 7, 15, 15);
                let (cr, cg, cb) = if let Some(ref c) = cap {
                    let ci = (7 * 15 + 7) * 4;
                    (c[ci + 2], c[ci + 1], c[ci])
                } else {
                    (0, 0, 0)
                };

                let cmd = COLOR_PICKER_CMD.swap(0, Ordering::AcqRel);
                if cmd == 2 {
                    break;
                } else if cmd == 3 {
                    fmt_idx = (fmt_idx + 1) % COLOR_FORMATS.len();
                    let new_fmt = COLOR_FORMATS[fmt_idx].to_string();
                    play_beep_async(820, 30);
                    let _ = event_tx.send(EngineEvent::ColorFormatChanged(new_fmt));
                } else if cmd == 1 {
                    let hex = format!("#{cr:02X}{cg:02X}{cb:02X}");
                    let fmt_name = COLOR_FORMATS[fmt_idx];
                    let formatted = format_color_rgb(cr, cg, cb, fmt_name);
                    let _ = set_clipboard_text(&formatted);
                    play_beep_async(1050, 55);
                    let _ = event_tx.send(EngineEvent::ColorPicked {
                        hex,
                        formatted: formatted.clone(),
                        x: pt.x,
                        y: pt.y,
                        target,
                    });
                    let _ = event_tx.send(EngineEvent::StatusToast(format!(
                        "Copied color: {formatted}"
                    )));
                    break;
                }

                let pixels = std::slice::from_raw_parts_mut(
                    bits as *mut u8,
                    (win_w * win_h * 4) as usize,
                );
                for px in pixels.chunks_exact_mut(4) {
                    px[0] = 28;
                    px[1] = 26;
                    px[2] = 24;
                    px[3] = 248;
                }

                // 15x15 magnified grid (10px cells) with subtle grid lines & dual black+white center reticle
                let grid_ox = 18i32;
                let grid_oy = 8i32;
                if let Some(ref c) = cap {
                    for gy in 0..15i32 {
                        for gx in 0..15i32 {
                            let si = ((gy * 15 + gx) * 4) as usize;
                            let (b, g, r) = (c[si], c[si + 1], c[si + 2]);
                            for py in 0..10i32 {
                                for px in 0..10i32 {
                                    let dx = grid_ox + gx * 10 + px;
                                    let dy = grid_oy + gy * 10 + py;
                                    let di = ((dy * win_w + dx) * 4) as usize;
                                    let outer_ret = gx == 7
                                        && gy == 7
                                        && (px == 0 || px == 9 || py == 0 || py == 9);
                                    let inner_ret = gx == 7
                                        && gy == 7
                                        && !outer_ret
                                        && (px == 1 || px == 8 || py == 1 || py == 8);
                                    let grid_line = px == 0 || py == 0;
                                    if outer_ret {
                                        pixels[di] = 0;
                                        pixels[di + 1] = 0;
                                        pixels[di + 2] = 0;
                                    } else if inner_ret {
                                        pixels[di] = 255;
                                        pixels[di + 1] = 255;
                                        pixels[di + 2] = 255;
                                    } else if grid_line {
                                        pixels[di] = ((b as u16 * 3 + 40) / 4) as u8;
                                        pixels[di + 1] = ((g as u16 * 3 + 40) / 4) as u8;
                                        pixels[di + 2] = ((r as u16 * 3 + 40) / 4) as u8;
                                    } else {
                                        pixels[di] = b;
                                        pixels[di + 1] = g;
                                        pixels[di + 2] = r;
                                    }
                                    pixels[di + 3] = 255;
                                }
                            }
                        }
                    }
                }

                // Swatch bar
                for y in 166..196i32 {
                    for x in 10..34i32 {
                        let di = ((y * win_w + x) * 4) as usize;
                        pixels[di] = cb;
                        pixels[di + 1] = cg;
                        pixels[di + 2] = cr;
                        pixels[di + 3] = 255;
                    }
                }

                let cur_fmt = COLOR_FORMATS[fmt_idx];
                let primary_lbl = format_color_rgb(cr, cg, cb, cur_fmt);
                let secondary_lbl = if cur_fmt == "HEX" {
                    format!("RGB: {cr},{cg},{cb}")
                } else {
                    format!("HEX: #{cr:02X}{cg:02X}{cb:02X}")
                };

                let old_f = SelectObject(mem_dc, font_main);
                let _ = SetTextColor(mem_dc, COLORREF(0x00F8F8F8));
                let mut w1: Vec<u16> = primary_lbl.encode_utf16().collect();
                let mut r1 = RECT {
                    left: 38,
                    top: 164,
                    right: win_w - 6,
                    bottom: 184,
                };
                let _ = DrawTextW(
                    mem_dc,
                    &mut w1,
                    &mut r1,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );

                SelectObject(mem_dc, font_sm);
                let _ = SetTextColor(mem_dc, COLORREF(0x00BDBDBD));
                let mut w2: Vec<u16> = secondary_lbl.encode_utf16().collect();
                let mut r2 = RECT {
                    left: 38,
                    top: 182,
                    right: win_w - 6,
                    bottom: 198,
                };
                let _ = DrawTextW(
                    mem_dc,
                    &mut w2,
                    &mut r2,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );

                let hint = format!("[Space] {cur_fmt}  •  [Esc] Cancel");
                let mut w3: Vec<u16> = hint.encode_utf16().collect();
                let mut r3 = RECT {
                    left: 4,
                    top: 200,
                    right: win_w - 4,
                    bottom: 220,
                };
                let _ = DrawTextW(
                    mem_dc,
                    &mut w3,
                    &mut r3,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(mem_dc, old_f);

                for y in 164..win_h {
                    for x in 0..win_w {
                        pixels[((y * win_w + x) * 4 + 3) as usize] = 255;
                    }
                }

                // Clamp / flip loupe inside current monitor work area so it never clips off-screen
                let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let (mut lx, mut ly) = (pt.x + 22, pt.y + 22);
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    if lx + win_w > mi.rcWork.right {
                        lx = pt.x - win_w - 18;
                    }
                    if ly + win_h > mi.rcWork.bottom {
                        ly = pt.y - win_h - 18;
                    }
                    lx = lx.clamp(mi.rcWork.left, (mi.rcWork.right - win_w).max(mi.rcWork.left));
                    ly = ly.clamp(mi.rcWork.top, (mi.rcWork.bottom - win_h).max(mi.rcWork.top));
                }

                let pt_dst = POINT { x: lx, y: ly };
                let sz = SIZE {
                    cx: win_w,
                    cy: win_h,
                };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    hwnd,
                    screen_dc,
                    Some(&pt_dst),
                    Some(&sz),
                    mem_dc,
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );

                std::thread::sleep(Duration::from_millis(16));
            }

            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(font_main);
            let _ = DeleteObject(font_sm);
            let _ = DeleteObject(hbmp);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            let _ = DestroyWindow(hwnd);
            COLOR_PICKER_ACTIVE.store(false, Ordering::Relaxed);
            COLOR_PICKER_CMD.store(0, Ordering::Release);
        });
}

// ── Interactive Screen Region Selector (with live amber drag box!) ──────────

struct RegionSelectState {
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    origin_x: i32,
    origin_y: i32,
    done: bool,
    cancelled: bool,
}

static REGION_SEL: Mutex<RegionSelectState> = Mutex::new(RegionSelectState {
    dragging: false,
    start_x: 0,
    start_y: 0,
    cur_x: 0,
    cur_y: 0,
    origin_x: 0,
    origin_y: 0,
    done: false,
    cancelled: false,
});

unsafe extern "system" fn def_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn region_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut st = REGION_SEL.lock();
            st.dragging = true;
            st.start_x = pt.x;
            st.start_y = pt.y;
            st.cur_x = pt.x;
            st.cur_y = pt.y;
            drop(st);
            let _ = InvalidateRect(hwnd, None, true);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut st = REGION_SEL.lock();
            if st.dragging {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                st.cur_x = pt.x;
                st.cur_y = pt.y;
                drop(st);
                let _ = InvalidateRect(hwnd, None, true);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let bg_brush = CreateSolidBrush(COLORREF(0x00181818));
            let _ = FillRect(hdc, &ps.rcPaint, bg_brush);
            let _ = DeleteObject(bg_brush);

            let st = REGION_SEL.lock();
            if st.dragging {
                let x1 = st.start_x.min(st.cur_x) - st.origin_x;
                let y1 = st.start_y.min(st.cur_y) - st.origin_y;
                let x2 = st.start_x.max(st.cur_x) - st.origin_x;
                let y2 = st.start_y.max(st.cur_y) - st.origin_y;
                let w = (x2 - x1).max(0);
                let h = (y2 - y1).max(0);

                // Amber selection fill & crisp border
                let sel_brush = CreateSolidBrush(COLORREF(0x000677D9)); // BGR for #D97706
                let pen = CreatePen(PS_SOLID, 3, COLORREF(0x0033B5FF));
                let old_b = SelectObject(hdc, sel_brush);
                let old_p = SelectObject(hdc, pen);
                let _ = Rectangle(hdc, x1, y1, x2, y2);
                SelectObject(hdc, old_b);
                SelectObject(hdc, old_p);
                let _ = DeleteObject(sel_brush);
                let _ = DeleteObject(pen);

                let font = CreateFontW(
                    -16,
                    0,
                    0,
                    0,
                    FW_BOLD.0 as i32,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    CLEARTYPE_QUALITY.0 as u32,
                    0,
                    w!("Segoe UI"),
                );
                let old_f = SelectObject(hdc, font);
                let _ = SetBkMode(hdc, TRANSPARENT);
                let _ = SetTextColor(hdc, COLORREF(0x00FFFFFF));
                let lbl = format!("{w} × {h}");
                let mut wide: Vec<u16> = lbl.encode_utf16().collect();
                let mut tr = RECT {
                    left: x1,
                    top: (y1 - 24).max(0),
                    right: (x1 + 140).max(x2),
                    bottom: y1.max(24),
                };
                let _ = DrawTextW(
                    hdc,
                    &mut wide,
                    &mut tr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(hdc, old_f);
                let _ = DeleteObject(font);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mut st = REGION_SEL.lock();
            if st.dragging {
                st.dragging = false;
                st.done = true;
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            REGION_SEL.lock().cancelled = true;
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                REGION_SEL.lock().cancelled = true;
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn select_screen_region_blocking() -> Option<(i32, i32, i32, i32)> {
    if REGION_PICKER_ACTIVE.swap(true, Ordering::Relaxed) {
        return None;
    }

    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);

        *REGION_SEL.lock() = RegionSelectState {
            dragging: false,
            start_x: 0,
            start_y: 0,
            cur_x: 0,
            cur_y: 0,
            origin_x: vx,
            origin_y: vy,
            done: false,
            cancelled: false,
        };

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = w!("AutoHotKeyboardRegionOverlay");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(region_wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: cls,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            cls,
            w!("SelectRegion"),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            hinst,
            None,
        ) else {
            REGION_PICKER_ACTIVE.store(false, Ordering::Relaxed);
            return None;
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 105, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(hwnd);
    }

    REGION_PICKER_ACTIVE.store(false, Ordering::Relaxed);
    let st = REGION_SEL.lock();
    if st.cancelled || !st.done {
        return None;
    }
    let x1 = st.start_x.min(st.cur_x);
    let y1 = st.start_y.min(st.cur_y);
    let x2 = st.start_x.max(st.cur_x);
    let y2 = st.start_y.max(st.cur_y);
    if x2 - x1 < 4 || y2 - y1 < 4 {
        return None;
    }
    Some((x1, y1, x2, y2))
}

pub fn start_screen_ocr(event_tx: Sender<EngineEvent>) {
    let _ = std::thread::Builder::new()
        .name("ahk-ocr".into())
        .spawn(move || {
            let Some((x1, y1, x2, y2)) = select_screen_region_blocking() else {
                return;
            };
            let w = x2 - x1;
            let h = y2 - y1;
            let Some(bgra) = capture_screen_region_bgra(x1, y1, w, h) else {
                let _ = event_tx.send(EngineEvent::StatusToast("OCR capture failed".into()));
                return;
            };
            let mut rgba = vec![0u8; bgra.len()];
            for (s, d) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            }
            let Some(img) = RgbaImage::from_raw(w as u32, h as u32, rgba) else {
                return;
            };
            let tmp_png: PathBuf = std::env::temp_dir().join("ahk_ocr_capture.png");
            if img.save(&tmp_png).is_err() {
                let _ = event_tx.send(EngineEvent::StatusToast("Failed saving OCR image".into()));
                return;
            }

            let escaped_path = tmp_png.to_string_lossy().replace('\'', "''");
            let ps_script = format!(
                r#"Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null = [Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
function Await($op, $t) {{ $asTask.MakeGenericMethod($t).Invoke($null, @($op)).GetAwaiter().GetResult() }}
$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{escaped_path}')) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bmp = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
$result = Await ($engine.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Write-Output $result.Text"#
            );

            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            let _ = std::fs::remove_file(&tmp_png);

            match output {
                Ok(out) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if text.is_empty() {
                        play_beep_async(500, 70);
                        let _ = event_tx.send(EngineEvent::StatusToast("OCR: No text found".into()));
                    } else {
                        let _ = set_clipboard_text(&text);
                        play_beep_async(1100, 55);
                        let preview: String = text.chars().take(36).collect();
                        let _ = event_tx.send(EngineEvent::StatusToast(format!(
                            "OCR copied: {preview}"
                        )));
                    }
                }
                _ => {
                    play_beep_async(400, 90);
                    let _ = event_tx.send(EngineEvent::StatusToast("OCR engine unavailable".into()));
                }
            }
        });
}

// ── Sleep / Hibernate Countdown Timer ───────────────────────────────────────

pub fn is_sleep_timer_active() -> bool {
    SLEEP_TIMER_ACTIVE.load(Ordering::Relaxed)
}

pub fn cancel_sleep_timer(event_tx: &Sender<EngineEvent>) {
    if SLEEP_TIMER_ACTIVE.swap(false, Ordering::Relaxed) {
        SLEEP_TIMER_CANCEL.store(true, Ordering::Relaxed);
        SLEEP_TIMER_SECS.store(0, Ordering::Relaxed);
        play_beep_async(450, 70);
        let _ = event_tx.send(EngineEvent::SleepTimerState {
            active: false,
            seconds_left: 0,
            mode: String::new(),
        });
        let _ = event_tx.send(EngineEvent::StatusToast("Sleep timer cancelled".into()));
    }
}

pub fn trigger_sleep_or_hibernate(hibernate: bool, delay_minutes: u32, event_tx: Sender<EngineEvent>) {
    if SLEEP_TIMER_ACTIVE.load(Ordering::Relaxed) {
        cancel_sleep_timer(&event_tx);
        return;
    }
    let mode = if hibernate { "Hibernate" } else { "Sleep" }.to_string();
    let total_secs = delay_minutes * 60;
    if total_secs == 0 {
        let _ = event_tx.send(EngineEvent::StatusToast(format!("Entering {mode}...")));
        execute_suspend_now(hibernate);
        return;
    }

    SLEEP_TIMER_ACTIVE.store(true, Ordering::Relaxed);
    SLEEP_TIMER_CANCEL.store(false, Ordering::Relaxed);
    SLEEP_TIMER_SECS.store(total_secs, Ordering::Relaxed);
    play_beep_async(850, 70);
    let _ = event_tx.send(EngineEvent::SleepTimerState {
        active: true,
        seconds_left: total_secs,
        mode: mode.clone(),
    });

    let _ = std::thread::Builder::new()
        .name("ahk-sleep-timer".into())
        .spawn(move || {
            let mut left = total_secs;
            while left > 0 {
                std::thread::sleep(Duration::from_secs(1));
                if SLEEP_TIMER_CANCEL.load(Ordering::Relaxed)
                    || !SLEEP_TIMER_ACTIVE.load(Ordering::Relaxed)
                {
                    return;
                }
                left -= 1;
                SLEEP_TIMER_SECS.store(left, Ordering::Relaxed);
                let _ = event_tx.send(EngineEvent::SleepTimerState {
                    active: true,
                    seconds_left: left,
                    mode: mode.clone(),
                });
                if left <= 5 || (left <= 30 && left % 10 == 0) || (left > 30 && left % 60 == 0) {
                    play_beep_async(950, 35);
                }
            }
            SLEEP_TIMER_ACTIVE.store(false, Ordering::Relaxed);
            let _ = event_tx.send(EngineEvent::SleepTimerState {
                active: false,
                seconds_left: 0,
                mode: String::new(),
            });
            execute_suspend_now(hibernate);
        });
}

fn execute_suspend_now(hibernate: bool) {
    unsafe {
        let ok = SetSuspendState(if hibernate { 1 } else { 0 }, 0, 0);
        if ok == 0 && hibernate {
            let _ = std::process::Command::new("shutdown")
                .args(["/h"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
}

// ── Shared Action Dispatcher (Gestures, Hot Corners, Radial Menu, Scanner) ─

fn strip_repeated_prefix<'a>(s: &'a str, prefix: &str) -> &'a str {
    let mut cur = s;
    while let Some(rest) = cur.strip_prefix(prefix) {
        cur = rest;
    }
    cur
}

pub fn execute_system_action(action_id: &str, source_label: &str, ctx: &SystemActionContext) {
    let act = action_id.trim();
    if act.is_empty() || act.eq_ignore_ascii_case("none") {
        return;
    }

    let send_combo = |ctrl: bool, alt: bool, shift: bool, win: bool, vk: u16| {
        send_hotkey_combo(&HotkeySpec {
            ctrl,
            alt,
            shift,
            win,
            caps: false,
            vk,
        });
    };

    let mut toast: Option<String> = None;

    match act {
        "TaskView" => send_combo(false, false, false, true, 0x09),
        "ActionCenter" => send_combo(false, false, false, true, b'A' as u16),
        "StartMenu" => send_combo(true, false, false, false, 0x1B),
        "ShowDesktop" => send_combo(false, false, false, true, b'D' as u16),
        "LockWorkstation" => unsafe {
            let _ = LockWorkStation();
        },
        "Sleep" | "Suspend" => {
            trigger_sleep_or_hibernate(false, ctx.sleep_timer_min, ctx.event_tx.clone())
        }
        "Hibernate" => {
            trigger_sleep_or_hibernate(true, ctx.sleep_timer_min, ctx.event_tx.clone())
        }
        "MuteVolume" => toggle_master_mute(),
        "VolumeUp" => {
            send_vk_tap(0xAF);
            send_vk_tap(0xAF);
        }
        "VolumeDown" => {
            send_vk_tap(0xAE);
            send_vk_tap(0xAE);
        }
        "PrevTrack" => send_vk_tap(0xB1),
        "NextTrack" => send_vk_tap(0xB0),
        "PlayPause" => send_vk_tap(0xB3),
        "Back" => send_combo(false, true, false, false, 0x25),
        "Forward" => send_combo(false, true, false, false, 0x27),
        "ScrollTop" => send_combo(true, false, false, false, 0x24),
        "ScrollBottom" => send_combo(true, false, false, false, 0x23),
        "CloseWindow" => send_combo(false, true, false, false, 0x73),
        "MinimizeWindow" => {
            toast = hide_active_window(ctx.own_pid);
        }
        "MaximizeWindow" => {
            if let Some(hwnd) = active_external_hwnd(ctx.own_pid) {
                unsafe {
                    if IsZoomed(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    } else {
                        let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                    }
                }
            }
        }
        "SnapLeft" => send_combo(false, false, false, true, 0x25),
        "SnapRight" => send_combo(false, false, false, true, 0x27),
        "MinimizeAll" => send_combo(false, false, false, true, b'M' as u16),
        "NewTab" => send_combo(true, false, false, false, b'T' as u16),
        "CloseTab" => send_combo(true, false, false, false, b'W' as u16),
        "ReopenTab" => send_combo(true, false, true, false, b'T' as u16),
        "DuplicateTab" => {
            send_combo(false, true, false, false, b'D' as u16);
            std::thread::sleep(Duration::from_millis(35));
            send_combo(false, true, false, false, 0x0D);
        }
        "NextTab" => send_combo(true, false, false, false, 0x09),
        "PrevTab" => send_combo(true, false, true, false, 0x09),
        "ReloadPage" => send_combo(true, false, false, false, 0x74),
        "ClipboardHistory" => send_combo(false, false, false, true, b'V' as u16),
        "EmojiPicker" => send_combo(false, false, false, true, 0xBE),
        "PastePlainText" => {
            if let Some(txt) = get_clipboard_text() {
                let cleaned = transform_text(&txt, "paste_plain");
                let _ = set_clipboard_text(&cleaned);
                send_combo(true, false, false, false, b'V' as u16);
            }
        }
        "FileExplorer" => send_combo(false, false, false, true, b'E' as u16),
        "WindowsSettings" => send_combo(false, false, false, true, b'I' as u16),
        "GameBar" => send_combo(false, false, false, true, b'G' as u16),
        "Screenshot" => send_combo(false, false, true, true, b'S' as u16),
        "ScreenOcr" => start_screen_ocr(ctx.event_tx.clone()),
        "ColorPicker" => start_color_picker(ctx.color_format.clone(), ctx.event_tx.clone()),
        "NextDesktop" => {
            toast = switch_virtual_desktop(1);
        }
        "PrevDesktop" => {
            toast = switch_virtual_desktop(-1);
        }
        "AlwaysOnTop" => {
            toast = toggle_always_on_top(ctx.own_pid);
        }
        "GhostMode" => {
            toast = toggle_ghost_mode(ctx.own_pid);
        }
        "CleanText" => {
            toast = transform_selected_text("clean");
        }
        "Calculator" => {
            let _ = launch_target("calc.exe");
        }
        other => {
            if other.starts_with("al-") {
                let core_id = strip_repeated_prefix(other, "al-");
                if let Some((_, name, target)) = ctx.app_launchers.iter().find(|(id, _, _)| {
                    strip_repeated_prefix(id, "al-") == core_id || id == other
                }) {
                    let _ = launch_target(target);
                    toast = Some(format!("{source_label} → {name}"));
                }
            } else if other.starts_with("macro-") {
                let core_id = strip_repeated_prefix(other, "macro-");
                if let Some((_, name, steps)) = ctx.macros.iter().find(|(id, _, _)| {
                    strip_repeated_prefix(id, "macro-") == core_id || id == other
                }) {
                    let steps_c = steps.clone();
                    let stop = Arc::new(AtomicBool::new(false));
                    std::thread::spawn(move || {
                        play_macro_steps(&steps_c, &stop);
                    });
                    toast = Some(format!("{source_label} → {name}"));
                }
            } else if other.starts_with("ms-") {
                let core_id = strip_repeated_prefix(other, "ms-");
                if let Some(script) = ctx.mouse_scripts.iter().find(|s| {
                    strip_repeated_prefix(&s.id, "ms-") == core_id || s.id == other
                }) {
                    play_mouse_script_item(script, ctx.accent_rgb, ctx.event_tx.clone());
                    toast = Some(format!("{source_label} → {}", script.name));
                }
            }
        }
    }

    if let Some(msg) = toast {
        let _ = ctx.event_tx.send(EngineEvent::StatusToast(msg));
    } else if !source_label.is_empty() {
        let _ = ctx.event_tx.send(EngineEvent::StatusToast(format!(
            "{source_label} → {}",
            action_friendly_name(act)
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_colors_accurately() {
        assert_eq!(format_color_rgb(217, 119, 6, "HEX"), "#D97706");
        assert_eq!(format_color_rgb(217, 119, 6, "HEX_BARE"), "D97706");
        assert_eq!(format_color_rgb(217, 119, 6, "RGB"), "rgb(217, 119, 6)");
        assert_eq!(
            format_color_rgb(217, 119, 6, "RGBA"),
            "rgba(217, 119, 6, 1.0)"
        );
        assert_eq!(format_color_rgb(255, 0, 0, "HSL"), "hsl(0, 100%, 50%)");
        assert_eq!(format_color_rgb(255, 0, 0, "HSV"), "hsv(0, 100%, 100%)");
        assert_eq!(format_color_rgb(0, 0, 0, "CMYK"), "cmyk(0%, 0%, 0%, 100%)");
    }

    #[test]
    fn transforms_text_modes() {
        assert_eq!(transform_text("hello world", "upper"), "HELLO WORLD");
        assert_eq!(transform_text("HeLLo", "lower"), "hello");
        assert_eq!(transform_text("hello world-test", "title"), "Hello World-Test");
        assert_eq!(transform_text("a   \r\nb\t \n", "clean"), "a\nb");
        assert_eq!(transform_text("  a\nb  ", "paste_plain"), "a\r\nb");
    }

    #[test]
    fn action_labels_handle_case_and_new_actions() {
        assert_eq!(action_short_label("none"), "Empty");
        assert_eq!(action_short_label("None"), "Empty");
        assert_eq!(action_friendly_name("none"), "Disabled");
        assert_eq!(action_short_label("DuplicateTab"), "Dup Tab");
        assert_eq!(action_short_label("EmojiPicker"), "Emoji");
        assert_eq!(action_short_label("Sleep"), "Sleep");
        assert_eq!(action_short_label("Hibernate"), "Hibernate");
    }
}
