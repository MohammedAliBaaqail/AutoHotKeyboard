use crate::config::FolderCreatorItem;
use crate::engine::sender::play_beep_async;
use std::path::PathBuf;
use windows::core::{Interface, VARIANT};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IServiceProvider, CLSCTX_LOCAL_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellWindows, IWebBrowserApp, ShellWindows, SID_STopLevelBrowser,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowTextW, GA_ROOT,
};

#[repr(C)]
struct LocalTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

extern "system" {
    fn GetLocalTime(lp_system_time: *mut LocalTime);
}

fn current_datetime_tokens() -> (String, String, String, String, String) {
    let mut lt = LocalTime {
        year: 2026,
        month: 1,
        day_of_week: 0,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut lt);
    }
    let yyyy = format!("{:04}", lt.year);
    let mm = format!("{:02}", lt.month);
    let dd = format!("{:02}", lt.day);
    let date = format!("{yyyy}-{mm}-{dd}");
    let time = format!("{:02}-{:02}-{:02}", lt.hour, lt.minute, lt.second);
    (yyyy, mm, dd, date, time)
}

pub fn needs_name_prompt(item: &FolderCreatorItem) -> bool {
    item.folder_paths.contains("{Name}") || item.folder_paths.contains("{name}")
}

/// Expands `{Name}`, `{YYYY}`, `{MM}`, `{DD}`, `{Date}`, `{Time}` and `[start-end]` sequences.
pub fn expand_folder_template(raw_paths: &str, project_name: Option<&str>) -> Vec<String> {
    let (yyyy, mm, dd, date, time) = current_datetime_tokens();
    let mut expanded = raw_paths.to_string();
    if let Some(name) = project_name {
        let clean = name.trim();
        expanded = expanded.replace("{Name}", clean).replace("{name}", clean);
    }
    expanded = expanded
        .replace("{YYYY}", &yyyy)
        .replace("{MM}", &mm)
        .replace("{DD}", &dd)
        .replace("{Date}", &date)
        .replace("{Time}", &time);

    let mut out = Vec::new();
    for raw_line in expanded.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((start_idx, end_idx, start_s, end_s)) = find_numeric_range_token(line) {
            if let (Ok(n_start), Ok(n_end)) = (start_s.parse::<i32>(), end_s.parse::<i32>()) {
                let pad = start_s.len();
                let step = if n_start <= n_end { 1 } else { -1 };
                let mut cur = n_start;
                let mut guard = 0usize;
                loop {
                    let formatted = format!("{cur:0pad$}");
                    let mut s = String::with_capacity(line.len() + 4);
                    s.push_str(&line[..start_idx]);
                    s.push_str(&formatted);
                    s.push_str(&line[end_idx + 1..]);
                    out.push(s);
                    guard += 1;
                    if cur == n_end || guard >= 500 {
                        break;
                    }
                    cur += step;
                }
                continue;
            }
        }
        out.push(line.to_string());
    }
    out
}

fn find_numeric_range_token(line: &str) -> Option<(usize, usize, &str, &str)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel_end) = line[i + 1..].find(']') {
                let end = i + 1 + rel_end;
                let inside = &line[i + 1..end];
                if let Some(dash) = inside.find('-') {
                    let a = &inside[..dash];
                    let b = &inside[dash + 1..];
                    if !a.is_empty()
                        && !b.is_empty()
                        && a.bytes().all(|c| c.is_ascii_digit())
                        && b.bytes().all(|c| c.is_ascii_digit())
                    {
                        return Some((i, end, a, b));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn desktop_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(profile).join("Desktop");
        if p.is_dir() {
            return p;
        }
    }
    PathBuf::from(".")
}

fn get_win_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 96];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn get_win_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn decode_file_url(url: &str) -> Option<PathBuf> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.contains("::{") {
        return None;
    }
    let stripped = trimmed
        .strip_prefix("file:///")
        .or_else(|| trimmed.strip_prefix("FILE:///"))?;
    let mut bytes = Vec::with_capacity(stripped.len());
    let raw = stripped.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let (Some(hi), Some(lo)) = (hex_val(raw[i + 1]), hex_val(raw[i + 2])) {
                bytes.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        if raw[i] == b'/' {
            bytes.push(b'\\');
        } else {
            bytes.push(raw[i]);
        }
        i += 1;
    }
    let s = String::from_utf8(bytes).ok()?;
    let pb = PathBuf::from(s);
    if pb.is_dir() {
        Some(pb)
    } else {
        None
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

struct TabSearch {
    tabs: Vec<isize>,
}

unsafe extern "system" fn enum_explorer_tabs(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let st = &mut *(lparam.0 as *mut TabSearch);
    let cls = get_win_class(hwnd);
    if cls.eq_ignore_ascii_case("ShellTabWindowClass")
        || cls.eq_ignore_ascii_case("TabWindowClass")
    {
        st.tabs.push(hwnd.0 as isize);
    }
    BOOL(1)
}

struct TextChildSearch {
    found: Option<PathBuf>,
}

unsafe extern "system" fn enum_explorer_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut TextChildSearch);
    let cls = get_win_class(hwnd);
    let is_toolbar = cls.eq_ignore_ascii_case("ToolbarWindow32");
    let is_edit = cls.eq_ignore_ascii_case("Edit") || cls.eq_ignore_ascii_case("ComboBox");
    if !is_toolbar && !is_edit {
        return BOOL(1);
    }
    let txt = get_win_text(hwnd);
    if txt.is_empty() {
        return BOOL(1);
    }
    if is_toolbar {
        // Strip localized prefix "<Label>: <path>" (handles English "Address: " and non-English locales).
        if let Some(colon) = txt.find(": ") {
            let candidate = PathBuf::from(txt[colon + 2..].trim());
            if candidate.is_dir() {
                state.found = Some(candidate);
                return BOOL(0);
            }
        }
    } else {
        let candidate = PathBuf::from(txt.trim());
        if is_absolute_win_path(txt.trim()) && candidate.is_dir() {
            state.found = Some(candidate);
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Resolves the active File Explorer directory using a 7-tier strategy matching legacy
/// `modules/FolderCreator.ahk:47-184`, including Windows 11 multi-tab `IShellBrowser` support.
pub fn get_active_explorer_path() -> PathBuf {
    unsafe {
        let fg_raw = GetForegroundWindow();
        if fg_raw.0.is_null() {
            return desktop_dir();
        }
        let root = GetAncestor(fg_raw, GA_ROOT);
        let fg = if !root.0.is_null() { root } else { fg_raw };
        let cls = get_win_class(fg);
        // Tier 1: Desktop (Progman / WorkerW)
        if cls.eq_ignore_ascii_case("Progman") || cls.eq_ignore_ascii_case("WorkerW") {
            return desktop_dir();
        }

        let is_explorer =
            cls.eq_ignore_ascii_case("CabinetWClass") || cls.eq_ignore_ascii_case("ExploreWClass");

        if is_explorer {
            let fg_title = get_win_text(fg);
            let mut tab_search = TabSearch { tabs: Vec::new() };
            let _ = EnumChildWindows(
                fg,
                Some(enum_explorer_tabs),
                LPARAM(&mut tab_search as *mut TabSearch as isize),
            );
            let active_tab = tab_search.tabs.first().copied();

            // Tiers 2-4 & 7: COM Shell.Application (`IShellWindows`)
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let did_init = hr.is_ok();
            let mut by_tab: Option<PathBuf> = None;
            let mut by_hwnd: Option<PathBuf> = None;
            let mut by_title: Option<PathBuf> = None;
            let mut any_valid: Option<PathBuf> = None;

            if let Ok(sw) = CoCreateInstance::<_, IShellWindows>(
                &ShellWindows,
                None,
                CLSCTX_LOCAL_SERVER,
            ) {
                let count = sw.Count().unwrap_or(0);
                for i in 0..count {
                    let v = VARIANT::from(i);
                    let Ok(disp) = sw.Item(&v) else { continue };
                    let Ok(wba) = disp.cast::<IWebBrowserApp>() else {
                        continue;
                    };
                    let Ok(url_bstr) = wba.LocationURL() else {
                        continue;
                    };
                    let Some(path) = decode_file_url(&url_bstr.to_string()) else {
                        continue;
                    };
                    if any_valid.is_none() {
                        any_valid = Some(path.clone());
                    }

                    let win_hwnd = wba.HWND().map(|h| h.0).unwrap_or(0);
                    if win_hwnd != fg.0 as isize {
                        continue;
                    }
                    if by_hwnd.is_none() {
                        by_hwnd = Some(path.clone());
                    }
                    // Tier 2: Windows 11 active tab match via IServiceProvider -> IShellBrowser::GetWindow
                    if let Some(tab_hwnd) = active_tab {
                        if let Ok(sp) = disp.cast::<IServiceProvider>() {
                            if let Ok(sb) =
                                sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser)
                            {
                                if let Ok(sb_hwnd) = sb.GetWindow() {
                                    if sb_hwnd.0 as isize == tab_hwnd {
                                        by_tab = Some(path.clone());
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    // Tier 4: LocationName title match
                    if !fg_title.is_empty() {
                        if let Ok(loc) = wba.LocationName() {
                            let loc_s = loc.to_string();
                            if !loc_s.is_empty()
                                && fg_title
                                    .to_ascii_lowercase()
                                    .contains(&loc_s.to_ascii_lowercase())
                            {
                                by_title = Some(path.clone());
                            }
                        }
                    }
                }
            }
            if did_init {
                CoUninitialize();
            }

            if let Some(p) = by_tab.or(by_title).or(by_hwnd) {
                return p;
            }

            // Tiers 5-6: ToolbarWindow32 / Edit / ComboBox fallback
            let mut search = TextChildSearch { found: None };
            let _ = EnumChildWindows(
                fg,
                Some(enum_explorer_child),
                LPARAM(&mut search as *mut TextChildSearch as isize),
            );
            if let Some(p) = search.found {
                return p;
            }
            if let Some(p) = any_valid {
                return p;
            }
        }

        desktop_dir()
    }
}

pub fn execute_folder_creation(
    item: &FolderCreatorItem,
    project_name: Option<&str>,
) -> Result<usize, String> {
    execute_folder_creation_with_base(item, project_name, None)
}

pub fn execute_folder_creation_with_base(
    item: &FolderCreatorItem,
    project_name: Option<&str>,
    captured_base: Option<PathBuf>,
) -> Result<usize, String> {
    let base_dir = if item.target_location.eq_ignore_ascii_case("custom")
        && !item.custom_path.trim().is_empty()
    {
        PathBuf::from(item.custom_path.trim())
    } else if let Some(b) = captured_base {
        b
    } else {
        get_active_explorer_path()
    };

    if !base_dir.exists() {
        std::fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Cannot create base folder '{}': {e}", base_dir.display()))?;
    }

    let folders = expand_folder_template(&item.folder_paths, project_name);
    if folders.is_empty() {
        return Err("No folder paths configured.".to_string());
    }

    // Best-effort creation: one invalid line won't abort remaining folders or seed files.
    let mut first_created: Option<PathBuf> = None;
    let mut created_count = 0usize;
    let mut last_err: Option<String> = None;
    for rel in &folders {
        let norm = rel.replace('/', "\\");
        let full = if is_absolute_win_path(&norm) {
            PathBuf::from(norm)
        } else {
            base_dir.join(norm)
        };
        match std::fs::create_dir_all(&full) {
            Ok(()) => {
                created_count += 1;
                if first_created.is_none() {
                    first_created = Some(full);
                }
            }
            Err(e) => {
                last_err = Some(format!("Failed creating '{}': {e}", full.display()));
            }
        }
    }

    if created_count == 0 {
        return Err(last_err.unwrap_or_else(|| "Failed to create any folders.".to_string()));
    }

    if !item.seed_files.trim().is_empty() {
        let seed_dir = if let Some(name) = project_name {
            let candidate = base_dir.join(name.trim());
            if candidate.is_dir() {
                candidate
            } else {
                first_created.clone().unwrap_or_else(|| base_dir.clone())
            }
        } else {
            first_created.clone().unwrap_or_else(|| base_dir.clone())
        };

        for raw in item
            .seed_files
            .split(|c| c == '\n' || c == '\r' || c == ',')
        {
            let name = raw.trim();
            if name.is_empty() {
                continue;
            }
            let fp = seed_dir.join(name);
            if let Some(parent) = fp.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if !fp.exists() {
                let _ = std::fs::write(&fp, "");
            }
        }
    }

    play_beep_async(1200, 70);

    if item.is_auto_open() && item.target_location.eq_ignore_ascii_case("custom") {
        let open_dir: PathBuf = if let Some(name) = project_name {
            let p = base_dir.join(name.trim());
            if p.is_dir() {
                p
            } else if let Some(fc) = first_created.filter(|f| f.is_dir()) {
                fc
            } else {
                base_dir
            }
        } else {
            first_created.unwrap_or(base_dir)
        };
        let _ = std::process::Command::new("explorer.exe")
            .arg(open_dir.as_os_str())
            .spawn();
    }

    Ok(created_count)
}

fn is_absolute_win_path(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 2 && b[1] == b':') || p.starts_with("\\\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_tokens_and_sequences() {
        let tpl = "{Name}\n{Name}\\src\nChapter [1-3]\nEpisode [01-03]";
        let res = expand_folder_template(tpl, Some("DemoApp"));
        assert_eq!(
            res,
            vec![
                "DemoApp",
                "DemoApp\\src",
                "Chapter 1",
                "Chapter 2",
                "Chapter 3",
                "Episode 01",
                "Episode 02",
                "Episode 03",
            ]
        );
        let desc = expand_folder_template("Part [3-1]", None);
        assert_eq!(desc, vec!["Part 3", "Part 2", "Part 1"]);

        let dated = expand_folder_template("Backup-{Date}", None);
        assert_eq!(dated.len(), 1);
        assert!(dated[0].starts_with("Backup-"));
        assert_eq!(dated[0].len(), "Backup-YYYY-MM-DD".len());
    }
}
