use crate::config::MacroStep;
use crate::engine::keys::{parse_hotkey, HotkeySpec};
use crate::engine::sender::{
    launch_target, play_beep_async, send_hotkey_combo, send_vk_down, send_vk_tap, send_vk_up,
    toggle_master_mute,
};
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use image::RgbaImage;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, Interface};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC,
    DeleteObject, DrawTextW, GetDC, GetDIBits, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, SelectObject, SetBkMode, SetTextColor, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, DIB_RGB_COLORS, DT_CENTER,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_BOLD, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    SRCCOPY, TRANSPARENT, AC_SRC_ALPHA, AC_SRC_OVER,
};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetLayeredWindowAttributes, GetMessageW, GetSystemMetrics, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsZoomed, LoadCursorW, PeekMessageW, PostQuitMessage,
    RegisterClassW, SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, ShowWindow,
    TranslateMessage, UpdateLayeredWindow, GWL_EXSTYLE, GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST,
    IDC_CROSS, LWA_ALPHA, MSG, PM_REMOVE, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, ULW_ALPHA,
    WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_RBUTTONDOWN, WNDCLASSW, WS_CAPTION, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CF_UNICODETEXT: u32 = 13;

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
    match id {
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
        "Calculator" => "Calc",
        "Screenshot" => "Snip",
        "MaximizeWindow" => "Maximize",
        "MinimizeWindow" => "Minimize",
        "CloseWindow" => "Close Win",
        "PlayPause" => "Play/Pause",
        "NextTrack" => "Next Track",
        "PrevTrack" => "Prev Track",
        "ActionCenter" => "Action Ctr",
        "StartMenu" => "Start",
        "NewTab" => "New Tab",
        "CloseTab" => "Close Tab",
        "ReloadPage" => "Reload",
        "Back" => "Back",
        "Forward" => "Forward",
        "VolumeUp" => "Vol +",
        "VolumeDown" => "Vol -",
        "None" | "" => "Empty",
        _ => "Action",
    }
}

pub fn action_friendly_name(id: &str) -> &str {
    SYSTEM_ACTIONS
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, label)| *label)
        .unwrap_or(if id.is_empty() { "Disabled" } else { id })
}

#[derive(Clone)]
pub struct SystemActionContext {
    pub own_pid: u32,
    pub event_tx: Sender<EngineEvent>,
    pub color_format: String,
    pub sleep_hibernate: bool,
    pub sleep_timer_min: u32,
    pub app_launchers: Vec<(String, String, String)>, // (id, name, target)
    pub macros: Vec<(String, String, Vec<MacroStep>)>, // (id, name, steps)
}

#[link(name = "powrprof")]
extern "system" {
    fn SetSuspendState(hibernate: i32, force_critical: i32, disable_wake_event: i32) -> i32;
    fn LockWorkStation() -> i32;
}

static LAST_GHOST_HWND: AtomicIsize = AtomicIsize::new(0);
static SHADE_HEIGHTS: Mutex<Option<HashMap<isize, i32>>> = Mutex::new(None);
static BORDERLESS_SAVED: Mutex<Option<HashMap<isize, (i32, i32, RECT)>>> = Mutex::new(None);
static LAST_DESKTOP_TICK: Mutex<Option<Instant>> = Mutex::new(None);
static SLEEP_TIMER_ACTIVE: AtomicBool = AtomicBool::new(false);
static SLEEP_TIMER_CANCEL: AtomicBool = AtomicBool::new(false);
static SLEEP_TIMER_SECS: AtomicU32 = AtomicU32::new(0);
static COLOR_PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);
static REGION_PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);

fn active_external_hwnd(own_pid: u32) -> Option<HWND> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == own_pid {
            return None;
        }
        Some(hwnd)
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

pub fn adjust_window_transparency(delta: i16, own_pid: u32) -> Option<String> {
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
        let next = (cur_alpha as i16 + delta).clamp(55, 255) as u8;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), next, LWA_ALPHA);
        let pct = ((next as f32 / 255.0) * 100.0).round() as u8;
        Some(format!("Opacity: {pct}%"))
    }
}

pub fn toggle_ghost_mode(own_pid: u32) -> Option<String> {
    unsafe {
        let prev = LAST_GHOST_HWND.swap(0, Ordering::Relaxed);
        if prev != 0 {
            let hwnd = HWND(prev as *mut _);
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let cleared = ex & !(WS_EX_TRANSPARENT.0 as i32);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, cleared);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            play_beep_async(600, 55);
            return Some("Ghost Mode: Disabled".into());
        }
        let hwnd = active_external_hwnd(own_pid)?;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            ex | (WS_EX_LAYERED.0 as i32) | (WS_EX_TRANSPARENT.0 as i32),
        );
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 170, LWA_ALPHA);
        LAST_GHOST_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        play_beep_async(950, 55);
        Some("Ghost Mode: Click-Through ON".into())
    }
}

pub fn toggle_window_shade(own_pid: u32) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    let key = hwnd.0 as isize;
    let mut map_guard = SHADE_HEIGHTS.lock();
    let map = map_guard.get_or_insert_with(HashMap::new);
    unsafe {
        if let Some(orig_h) = map.remove(&key) {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok() {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    rc.right - rc.left,
                    orig_h,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            play_beep_async(650, 45);
            Some("Window Unrolled".into())
        } else {
            let mut rc = RECT::default();
            GetWindowRect(hwnd, &mut rc).ok()?;
            let h = rc.bottom - rc.top;
            if h > 48 {
                map.insert(key, h);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    rc.right - rc.left,
                    36,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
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
                HWND_NOTOPMOST,
                rc.left,
                rc.top,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
            );
            play_beep_async(650, 50);
            Some("Borderless Fullscreen: OFF".into())
        } else {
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
                HWND_TOPMOST,
                mi.rcMonitor.left,
                mi.rcMonitor.top,
                mi.rcMonitor.right - mi.rcMonitor.left,
                mi.rcMonitor.bottom - mi.rcMonitor.top,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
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
    let vk = if dir > 0 { 0x27 } else { 0x25 }; // Right / Left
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

// ── Per-App WASAPI Audio Control ────────────────────────────────────────────

fn with_active_app_audio_volume(
    own_pid: u32,
    mut f: impl FnMut(&ISimpleAudioVolume) -> Option<String>,
) -> Option<String> {
    let hwnd = active_external_hwnd(own_pid)?;
    let mut target_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut target_pid));
    }
    if target_pid == 0 {
        return None;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let mgr: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None).ok()?;
        let sessions = mgr.GetSessionEnumerator().ok()?;
        let count = sessions.GetCount().ok()?;
        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if let Ok(pid) = ctrl2.GetProcessId() {
                if pid == target_pid {
                    if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                        return f(&vol);
                    }
                }
            }
        }
    }
    None
}

pub fn adjust_active_app_volume(delta: f32, own_pid: u32) -> Option<String> {
    with_active_app_audio_volume(own_pid, |vol| unsafe {
        let cur = vol.GetMasterVolume().ok()?;
        let next = (cur + delta).clamp(0.0, 1.0);
        vol.SetMasterVolume(next, std::ptr::null()).ok()?;
        Some(format!("App Volume: {}%", (next * 100.0).round() as u32))
    })
}

pub fn toggle_active_app_mute(own_pid: u32) -> Option<String> {
    with_active_app_audio_volume(own_pid, |vol| unsafe {
        let muted = vol.GetMute().ok()?.as_bool();
        vol.SetMute(!muted, std::ptr::null()).ok()?;
        play_beep_async(if muted { 900 } else { 550 }, 45);
        Some(if muted {
            "Active App Unmuted".into()
        } else {
            "Active App Muted".into()
        })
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
        _ => input.to_string(),
    }
}

pub fn transform_selected_text(mode: &str) -> Option<String> {
    let saved = get_clipboard_text();
    let _ = set_clipboard_text("");
    send_hotkey_combo(&HotkeySpec {
        ctrl: true,
        alt: false,
        shift: false,
        win: false,
        caps: false,
        vk: b'C' as u16,
    });
    std::thread::sleep(Duration::from_millis(120));
    let txt = get_clipboard_text().unwrap_or_default();
    if txt.is_empty() {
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
    if COLOR_PICKER_ACTIVE.swap(true, Ordering::Relaxed) {
        COLOR_PICKER_ACTIVE.store(false, Ordering::Relaxed);
        return;
    }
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

            let win_w = 166i32;
            let win_h = 200i32;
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
            let font = CreateFontW(
                -13,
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
            let old_font = SelectObject(mem_dc, font);
            let _ = SetBkMode(mem_dc, TRANSPARENT);
            let _ = SetTextColor(mem_dc, COLORREF(0x00F5F5F5));

            let mut msg = MSG::default();
            // Wait for trigger key/button release briefly so we don't immediately pick on entry
            std::thread::sleep(Duration::from_millis(120));

            while COLOR_PICKER_ACTIVE.load(Ordering::Relaxed) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                if (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0
                    || (GetAsyncKeyState(0x02) as u16 & 0x8000) != 0
                {
                    break;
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

                let pixels = std::slice::from_raw_parts_mut(
                    bits as *mut u8,
                    (win_w * win_h * 4) as usize,
                );
                // Dark frame background
                for px in pixels.chunks_exact_mut(4) {
                    px[0] = 28;
                    px[1] = 26;
                    px[2] = 24;
                    px[3] = 248;
                }
                // 15x15 magnified grid (10px cells)
                if let Some(ref c) = cap {
                    for gy in 0..15i32 {
                        for gx in 0..15i32 {
                            let si = ((gy * 15 + gx) * 4) as usize;
                            let (b, g, r) = (c[si], c[si + 1], c[si + 2]);
                            for py in 0..10i32 {
                                for px in 0..10i32 {
                                    let dx = 8 + gx * 10 + px;
                                    let dy = 8 + gy * 10 + py;
                                    let di = ((dy * win_w + dx) * 4) as usize;
                                    let is_center = gx == 7
                                        && gy == 7
                                        && (px == 0 || px == 9 || py == 0 || py == 9);
                                    if is_center {
                                        pixels[di] = 255;
                                        pixels[di + 1] = 255;
                                        pixels[di + 2] = 255;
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
                for y in 166..190i32 {
                    for x in 8..32i32 {
                        let di = ((y * win_w + x) * 4) as usize;
                        pixels[di] = cb;
                        pixels[di + 1] = cg;
                        pixels[di + 2] = cr;
                        pixels[di + 3] = 255;
                    }
                }

                let label = format!("#{cr:02X}{cg:02X}{cb:02X}");
                let mut wide: Vec<u16> = label.encode_utf16().collect();
                let mut rc = RECT {
                    left: 38,
                    top: 164,
                    right: win_w - 6,
                    bottom: 192,
                };
                let _ = DrawTextW(
                    mem_dc,
                    &mut wide,
                    &mut rc,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                // Force opaque alpha on text area
                for y in 164..192i32 {
                    for x in 38..(win_w - 6) {
                        pixels[((y * win_w + x) * 4 + 3) as usize] = 255;
                    }
                }

                let pt_dst = POINT {
                    x: pt.x + 22,
                    y: pt.y + 22,
                };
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

                if (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 {
                    let hex = format!("#{cr:02X}{cg:02X}{cb:02X}");
                    let formatted = format_color_rgb(cr, cg, cb, &format);
                    let _ = set_clipboard_text(&formatted);
                    play_beep_async(1050, 55);
                    let _ = event_tx.send(EngineEvent::ColorPicked {
                        hex,
                        formatted: formatted.clone(),
                        x: pt.x,
                        y: pt.y,
                    });
                    let _ = event_tx.send(EngineEvent::StatusToast(format!(
                        "Copied color: {formatted}"
                    )));
                    break;
                }

                std::thread::sleep(Duration::from_millis(16));
            }

            SelectObject(mem_dc, old_font);
            let _ = DeleteObject(font);
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(hbmp);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            let _ = DestroyWindow(hwnd);
            COLOR_PICKER_ACTIVE.store(false, Ordering::Relaxed);
        });
}

// ── Interactive Screen Region Selector & Instant Screen OCR ─────────────────

struct RegionSelectState {
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    done: bool,
    cancelled: bool,
}

static REGION_SEL: Mutex<RegionSelectState> = Mutex::new(RegionSelectState {
    dragging: false,
    start_x: 0,
    start_y: 0,
    cur_x: 0,
    cur_y: 0,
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
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut st = REGION_SEL.lock();
            if st.dragging {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                st.cur_x = pt.x;
                st.cur_y = pt.y;
            }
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
    *REGION_SEL.lock() = RegionSelectState {
        dragging: false,
        start_x: 0,
        start_y: 0,
        cur_x: 0,
        cur_y: 0,
        done: false,
        cancelled: false,
    };

    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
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

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);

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
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 75, LWA_ALPHA);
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
                if left <= 5 || (left <= 30 && left % 10 == 0) {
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

pub fn execute_system_action(action_id: &str, source_label: &str, ctx: &SystemActionContext) {
    let act = action_id.trim();
    if act.is_empty() || act.eq_ignore_ascii_case("None") {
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
        "Sleep" => trigger_sleep_or_hibernate(false, 0, ctx.event_tx.clone()),
        "Hibernate" => trigger_sleep_or_hibernate(true, 0, ctx.event_tx.clone()),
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
        "NextTab" => send_combo(true, false, false, false, 0x09),
        "PrevTab" => send_combo(true, false, true, false, 0x09),
        "ReloadPage" => send_combo(true, false, false, false, 0x74),
        "ClipboardHistory" => send_combo(false, false, false, true, b'V' as u16),
        "EmojiPicker" => send_combo(false, false, false, true, 0xBE),
        "PastePlainText" => {
            if let Some(txt) = get_clipboard_text() {
                let cleaned = transform_text(&txt, "clean");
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
                if let Some((_, name, target)) = ctx
                    .app_launchers
                    .iter()
                    .find(|(id, _, _)| id == other || other.ends_with(id))
                {
                    let _ = launch_target(target);
                    toast = Some(format!("{source_label} → {name}"));
                }
            } else if other.starts_with("macro-") {
                if let Some((_, name, steps)) = ctx
                    .macros
                    .iter()
                    .find(|(id, _, _)| id == other || other.ends_with(id))
                {
                    let steps_c = steps.clone();
                    std::thread::spawn(move || {
                        for s in steps_c {
                            if s.action.eq_ignore_ascii_case("Delay") {
                                std::thread::sleep(Duration::from_millis(s.delay.max(5) as u64));
                            } else if let Some(spec) = parse_hotkey(&s.key) {
                                if s.action.eq_ignore_ascii_case("Down") {
                                    send_vk_down(spec.vk);
                                } else if s.action.eq_ignore_ascii_case("Up") {
                                    send_vk_up(spec.vk);
                                } else {
                                    send_vk_tap(spec.vk);
                                }
                                std::thread::sleep(Duration::from_millis(s.delay.max(5) as u64));
                            }
                        }
                    });
                    toast = Some(format!("{source_label} → {name}"));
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
    }
}
