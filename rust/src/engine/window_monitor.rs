use crate::engine::icons::extract_exe_icon_to_png;
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use parking_lot::RwLock;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, WindowFromPoint, GA_ROOT,
};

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
    pub shutdown: AtomicBool,
    pub own_pid: u32,
    pub rules: RwLock<Vec<ProfileMatchRule>>,
    pub active_profile: RwLock<String>,
}

pub fn spawn_window_monitor(
    shared: Arc<MonitorSharedState>,
    event_tx: Sender<EngineEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("ahk-winmon".into())
        .spawn(move || {
            unsafe {
                let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            while !shared.shutdown.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(90));
                if shared.shutdown.load(Ordering::Relaxed)
                    || !shared.enabled.load(Ordering::Relaxed)
                    || shared.profile_locked.load(Ordering::Relaxed)
                {
                    continue;
                }

                let rules = shared.rules.read().clone();
                if rules.is_empty() {
                    continue;
                }

                let has_hover = rules
                    .iter()
                    .any(|r| r.switch_trigger_enabled && r.switch_on_hover);

                let mut matched: Option<(String, String)> = None;

                // 1. Hover detection (kernel WindowFromPoint + GA_ROOT + UWP unwrap)
                if has_hover {
                    if let Some((hwnd, class_name, proc_name, pid)) = window_under_cursor() {
                        if pid != shared.own_pid && !is_ignored_proc(&proc_name) {
                            if is_shell_surface(&class_name) {
                                if default_hover_enabled(&rules) {
                                    matched = Some(("Default".to_string(), proc_name));
                                }
                            } else {
                                let effective_proc =
                                    if proc_name.eq_ignore_ascii_case("applicationframehost.exe") {
                                        unwrap_uwp_child_proc(hwnd).unwrap_or(proc_name)
                                    } else {
                                        proc_name
                                    };
                                if let Some(prof) =
                                    match_profile_for_proc(&rules, &effective_proc, MatchMode::Hover)
                                {
                                    matched = Some((prof, effective_proc));
                                } else if match_profile_for_proc(
                                    &rules,
                                    &effective_proc,
                                    MatchMode::Any,
                                )
                                .is_none()
                                    && default_hover_enabled(&rules)
                                {
                                    matched = Some(("Default".to_string(), effective_proc));
                                }
                            }
                        }
                    }
                }

                // 2. Focus detection fallback
                if matched.is_none() {
                    if let Some((hwnd, proc_name, pid)) = foreground_window_info() {
                        if pid != shared.own_pid && !is_ignored_proc(&proc_name) {
                            let effective_proc =
                                if proc_name.eq_ignore_ascii_case("applicationframehost.exe") {
                                    unwrap_uwp_child_proc(hwnd).unwrap_or(proc_name)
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
                        *shared.active_profile.write() = target_prof.clone();
                        let _ = event_tx.send(EngineEvent::ProfileSwitchRequested {
                            profile_name: target_prof,
                            trigger_exe,
                        });
                    }
                }
            }
        })
        .expect("spawn ahk-winmon thread")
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

fn is_shell_surface(class_name: &str) -> bool {
    matches!(
        class_name,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
    )
}

fn is_ignored_proc(proc_name: &str) -> bool {
    let low = proc_name.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "autohotkeyboard.exe"
            | "autohotkey64.exe"
            | "autohotkey32.exe"
            | "msedgewebview2.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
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
    found_proc: Option<String>,
}

unsafe extern "system" fn enum_uwp_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut UwpSearch);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid != 0 && pid != state.parent_pid {
        if let Some(path) = get_process_path(pid) {
            let name = exe_name_from_path(&path);
            if !name.eq_ignore_ascii_case("applicationframehost.exe") {
                state.found_proc = Some(name);
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

fn unwrap_uwp_child_proc(hwnd: HWND) -> Option<String> {
    let mut parent_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut parent_pid));
        let mut s = UwpSearch {
            parent_pid,
            found_proc: None,
        };
        let _ = EnumChildWindows(
            hwnd,
            Some(enum_uwp_child),
            LPARAM(&mut s as *mut UwpSearch as isize),
        );
        s.found_proc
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
        if let Some(child_proc) = unwrap_uwp_child_proc(hwnd) {
            exe_name = child_proc;
            exe_path = exe_name.clone();
        }
    }
    let low = exe_name.to_ascii_lowercase();
    if is_ignored_proc(&low)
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
        if !out_png.exists() && Path::new(&exe_path).exists() {
            let _ = extract_exe_icon_to_png(Path::new(&exe_path), &out_png);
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
