use crate::engine::icons::{extract_exe_icon_to_png, extract_window_icon_to_png};
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use parking_lot::RwLock;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumChildWindows, EnumWindows, GetAncestor, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    KillTimer, PostThreadMessageW, SetTimer, TranslateMessage, WindowFromPoint,
    EVENT_SYSTEM_FOREGROUND, GA_ROOT, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
    WM_TIMER,
};

const HOVER_CHECK_MS: u32 = 80;

#[derive(Debug, Clone)]
pub struct ProfileMatchRule {
    pub key: String,
    pub target_exes: Vec<String>,
    pub switch_trigger_enabled: bool,
    pub switch_on_focus: bool,
    pub switch_on_hover: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct RunningAppInfo {
    pub exe_name: String,
    pub stem: String,
    pub title: String,
    pub exe_path: String,
}

pub struct MonitorSharedState {
    pub enabled: AtomicBool,
    pub profile_locked: AtomicBool,
    pub switch_on_hover_all: AtomicBool,
    pub shutdown: AtomicBool,
    pub own_pid: u32,
    pub rules: RwLock<Vec<ProfileMatchRule>>,
    pub active_profile: RwLock<String>,
    pub ui_ctx: RwLock<Option<egui::Context>>,
    pub thread_id: AtomicU32,
}

struct MonitorGlobal {
    shared: Arc<MonitorSharedState>,
    event_tx: Sender<EngineEvent>,
}

static MONITOR_GLOBAL: OnceLock<MonitorGlobal> = OnceLock::new();

pub fn spawn_window_monitor(
    shared: Arc<MonitorSharedState>,
    event_tx: Sender<EngineEvent>,
) -> std::thread::JoinHandle<()> {
    let _ = MONITOR_GLOBAL.set(MonitorGlobal {
        shared: shared.clone(),
        event_tx,
    });

    std::thread::Builder::new()
        .name("ahk-winmon".into())
        .spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            shared.thread_id.store(GetCurrentThreadId(), Ordering::Release);

            // Event-driven foreground tracking (instant on click / Alt+Tab)
            let hook: HWINEVENTHOOK = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            evaluate_window_state();

            let timer_id = SetTimer(None, 0, HOVER_CHECK_MS, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if shared.shutdown.load(Ordering::Relaxed) {
                    break;
                }
                if timer_id != 0 && msg.message == WM_TIMER && msg.wParam.0 == timer_id {
                    evaluate_window_state();
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if timer_id != 0 {
                let _ = KillTimer(None, timer_id);
            }
            if !hook.0.is_null() {
                let _ = UnhookWinEvent(hook);
            }
        })
        .expect("spawn ahk-winmon thread")
}

pub fn stop_window_monitor(shared: &MonitorSharedState) {
    shared.shutdown.store(true, Ordering::Relaxed);
    let tid = shared.thread_id.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && !hwnd.0.is_null() {
        evaluate_window_state();
    }
}

/// Unified window monitor matching OBM-AHK's `evaluate_window_state()`:
/// 1. Native `WindowFromPoint` + `GetAncestor(GA_ROOT)` (Per-Monitor V2 DPI aware).
/// 2. Hovering over our own app window keeps the active profile stable.
/// 3. Hovering over the Taskbar or Desktop wallpaper switches to `Default`.
/// 4. When `switch_on_hover_all` is ON: cursor hover forcefully overrides ALL profiles.
/// 5. When `switch_on_hover_all` is OFF: checks per-profile `switch_on_hover` first, then falls back
///    to the focused foreground window so you never get stuck on a hovered profile.
fn evaluate_window_state() {
    let Some(global) = MONITOR_GLOBAL.get() else {
        return;
    };
    let shared = &global.shared;
    if shared.shutdown.load(Ordering::Relaxed) || shared.profile_locked.load(Ordering::Relaxed) {
        return;
    }

    let rules = shared.rules.read().clone();
    if rules.is_empty() {
        return;
    }

    let force_hover_all = shared.switch_on_hover_all.load(Ordering::Relaxed);
    let has_any_hover = rules
        .iter()
        .any(|r| r.switch_trigger_enabled && r.switch_on_hover);
    let need_hover = force_hover_all || has_any_hover;

    let mut matched: Option<(String, String)> = None;
    let mut hovering_own_app = false;

    // 1. Hover detection
    if need_hover {
        if let Some((hwnd, class_name, proc_name, pid)) = window_under_cursor() {
            if pid == shared.own_pid || is_own_app_proc(&proc_name) {
                // Keep active profile stable while interacting with AutoHotKeyboard UI
                hovering_own_app = true;
            } else if is_taskbar_or_desktop(&proc_name, &class_name) {
                if force_hover_all || default_hover_enabled(&rules) {
                    matched = Some(("Default".to_string(), format!("{class_name} (taskbar/desktop)")));
                }
            } else if !is_ignored_shell_proc(&proc_name) {
                let effective_proc = if proc_name.eq_ignore_ascii_case("applicationframehost.exe") {
                    unwrap_uwp_child_proc(hwnd)
                        .map(|(n, _)| n)
                        .unwrap_or(proc_name)
                } else {
                    proc_name
                };
                if force_hover_all {
                    let prof = match_profile_for_proc(&rules, &effective_proc, MatchMode::Any)
                        .unwrap_or_else(|| "Default".to_string());
                    matched = Some((prof, format!("{effective_proc} (global hover)")));
                } else if let Some(prof) =
                    match_profile_for_proc(&rules, &effective_proc, MatchMode::Hover)
                {
                    matched = Some((prof, format!("{effective_proc} (hover)")));
                } else if default_hover_enabled(&rules)
                    && match_profile_for_proc(&rules, &effective_proc, MatchMode::Any).is_none()
                {
                    matched = Some(("Default".to_string(), format!("{effective_proc} (default hover)")));
                }
            }
        } else if force_hover_all {
            matched = Some(("Default".to_string(), "Desktop (global hover)".to_string()));
        }
    }

    // 2. Focus fallback (when not hovering own app and not forced by global hover)
    if matched.is_none() && !hovering_own_app && !force_hover_all {
        if let Some((hwnd, proc_name, pid)) = foreground_window_info() {
            if pid != shared.own_pid
                && !is_own_app_proc(&proc_name)
                && !is_ignored_shell_proc(&proc_name)
            {
                let effective_proc = if proc_name.eq_ignore_ascii_case("applicationframehost.exe") {
                    unwrap_uwp_child_proc(hwnd)
                        .map(|(n, _)| n)
                        .unwrap_or(proc_name)
                } else {
                    proc_name
                };
                if let Some(prof) =
                    match_profile_for_proc(&rules, &effective_proc, MatchMode::Focus)
                {
                    matched = Some((prof, effective_proc));
                } else if default_focus_enabled(&rules) {
                    matched = Some(("Default".to_string(), effective_proc));
                }
            }
        }
    }

    if let Some((target_prof, trigger_exe)) = matched {
        let current = shared.active_profile.read().clone();
        if target_prof != current && rules.iter().any(|r| r.key == target_prof) {
            let _ = global.event_tx.send(EngineEvent::ProfileSwitchRequested {
                profile_name: target_prof,
                trigger_exe,
            });
            if let Some(ctx) = shared.ui_ctx.read().as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

#[derive(Clone, Copy)]
enum MatchMode {
    Hover,
    Focus,
    Any,
}

fn default_hover_enabled(rules: &[ProfileMatchRule]) -> bool {
    rules
        .iter()
        .find(|r| r.is_default)
        .map(|r| r.switch_trigger_enabled && r.switch_on_hover)
        .unwrap_or(false)
}

fn default_focus_enabled(rules: &[ProfileMatchRule]) -> bool {
    rules
        .iter()
        .find(|r| r.is_default)
        .map(|r| r.switch_trigger_enabled && r.switch_on_focus)
        .unwrap_or(true)
}

fn match_profile_for_proc(
    rules: &[ProfileMatchRule],
    proc_name: &str,
    mode: MatchMode,
) -> Option<String> {
    let low = proc_name.trim().to_ascii_lowercase();
    for r in rules {
        if r.is_default || !r.switch_trigger_enabled {
            continue;
        }
        match mode {
            MatchMode::Hover if !r.switch_on_hover => continue,
            MatchMode::Focus if !r.switch_on_focus => continue,
            _ => {}
        }
        if r.target_exes.is_empty() {
            let mut fallback = r.key.trim().to_ascii_lowercase();
            if !fallback.ends_with(".exe") {
                fallback.push_str(".exe");
            }
            if fallback == low {
                return Some(r.key.clone());
            }
        } else {
            for target in &r.target_exes {
                let mut clean = target.trim().to_ascii_lowercase();
                if let Some(pos) = clean.rfind(['\\', '/']) {
                    clean = clean[pos + 1..].to_string();
                }
                if !clean.is_empty() && !clean.ends_with(".exe") {
                    clean.push_str(".exe");
                }
                if clean == low {
                    return Some(r.key.clone());
                }
            }
        }
    }
    None
}

fn is_taskbar_or_desktop(proc_name: &str, win_class: &str) -> bool {
    if matches!(
        win_class,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    ) {
        return true;
    }
    proc_name.eq_ignore_ascii_case("explorer.exe") && win_class != "CabinetWClass"
}

fn is_own_app_proc(proc_name: &str) -> bool {
    let low = proc_name.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "autohotkeyboard.exe" | "autohotkey64.exe" | "autohotkey32.exe" | "msedgewebview2.exe"
    )
}

fn is_ignored_shell_proc(proc_name: &str) -> bool {
    let low = proc_name.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "searchhost.exe" | "startmenuexperiencehost.exe" | "shellexperiencehost.exe"
    )
}

fn get_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 96];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn get_window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn get_process_path(pid: u32) -> Option<String> {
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
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }
}

fn exe_name_from_path(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn window_under_cursor() -> Option<(HWND, String, String, u32)> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let hit = WindowFromPoint(pt);
        if hit.0.is_null() {
            return None;
        }
        let root = GetAncestor(hit, GA_ROOT);
        let hwnd = if !root.0.is_null() { root } else { hit };
        let cls = get_window_class(hwnd);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let path = get_process_path(pid)?;
        let proc_name = exe_name_from_path(&path);
        Some((hwnd, cls, proc_name, pid))
    }
}

fn foreground_window_info() -> Option<(HWND, String, u32)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let path = get_process_path(pid)?;
        let proc_name = exe_name_from_path(&path);
        Some((hwnd, proc_name, pid))
    }
}

struct UwpSearch {
    parent_pid: u32,
    found: Option<(String, String)>,
}

unsafe extern "system" fn enum_uwp_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut UwpSearch);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid != 0 && pid != state.parent_pid {
        if let Some(path) = get_process_path(pid) {
            let name = exe_name_from_path(&path);
            if !name.eq_ignore_ascii_case("applicationframehost.exe") {
                state.found = Some((name, path));
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

fn unwrap_uwp_child_proc(hwnd: HWND) -> Option<(String, String)> {
    let mut parent_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut parent_pid));
        let mut s = UwpSearch {
            parent_pid,
            found: None,
        };
        let _ = EnumChildWindows(
            hwnd,
            Some(enum_uwp_child),
            LPARAM(&mut s as *mut UwpSearch as isize),
        );
        s.found
    }
}

struct ScanState<'a> {
    own_pid: u32,
    seen: HashSet<String>,
    icons_dir: Option<&'a Path>,
    out: Vec<RunningAppInfo>,
}

unsafe extern "system" fn enum_running_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut ScanState<'_>);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let title = get_window_title(hwnd);
    if title.is_empty() || title == "Program Manager" {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == state.own_pid {
        return BOOL(1);
    }
    let Some(mut exe_path) = get_process_path(pid) else {
        return BOOL(1);
    };
    let mut exe_name = exe_name_from_path(&exe_path);
    if exe_name.eq_ignore_ascii_case("applicationframehost.exe") {
        if let Some((child_proc, child_path)) = unwrap_uwp_child_proc(hwnd) {
            exe_name = child_proc;
            exe_path = child_path;
        }
    }
    let low = exe_name.to_ascii_lowercase();
    if is_own_app_proc(&low)
        || is_ignored_shell_proc(&low)
        || matches!(
            low.as_str(),
            "explorer.exe" | "applicationframehost.exe" | "systemsettings.exe" | "lockapp.exe"
        )
    {
        return BOOL(1);
    }
    if !state.seen.insert(low) {
        return BOOL(1);
    }
    let stem = exe_name
        .strip_suffix(".exe")
        .or_else(|| exe_name.strip_suffix(".EXE"))
        .unwrap_or(&exe_name)
        .to_string();

    if let Some(dir) = state.icons_dir {
        let out_png = dir.join(format!("{stem}.png"));
        if !out_png.exists() {
            let ok = Path::new(&exe_path).exists()
                && extract_exe_icon_to_png(Path::new(&exe_path), &out_png);
            if !ok {
                let _ = extract_window_icon_to_png(hwnd, &out_png);
            }
        }
    }

    state.out.push(RunningAppInfo {
        exe_name,
        stem,
        title,
        exe_path,
    });
    BOOL(1)
}

pub fn scan_running_apps(icons_dir: Option<&Path>) -> Vec<RunningAppInfo> {
    let own_pid = std::process::id();
    let mut state = ScanState {
        own_pid,
        seen: HashSet::new(),
        icons_dir,
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_running_windows),
            LPARAM(&mut state as *mut ScanState<'_> as isize),
        );
    }
    state
        .out
        .sort_by(|a, b| a.stem.to_ascii_lowercase().cmp(&b.stem.to_ascii_lowercase()));
    state.out
}

pub fn find_main_window_hwnd(own_pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let s = &mut *(lparam.0 as *mut Search);
        let mut p = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut p));
        if p == s.pid {
            let title = get_window_title(hwnd);
            if title == "AutoHotKeyboard" {
                s.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut s = Search {
        pid: own_pid,
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut s as *mut Search as isize));
    }
    s.found
}
