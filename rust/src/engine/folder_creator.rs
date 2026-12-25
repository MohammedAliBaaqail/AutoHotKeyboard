use crate::config::FolderCreatorItem;
use crate::engine::sender::play_beep_async;
use std::path::PathBuf;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetForegroundWindow, GetWindowTextW,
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

struct ToolbarSearch {
    found: Option<PathBuf>,
}

unsafe extern "system" fn enum_explorer_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut ToolbarSearch);
    let mut cls_buf = [0u16; 64];
    let cls_len = GetClassNameW(hwnd, &mut cls_buf);
    if cls_len <= 0 {
        return BOOL(1);
    }
    let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
    if !cls.eq_ignore_ascii_case("ToolbarWindow32") {
        return BOOL(1);
    }
    let mut txt_buf = [0u16; 1024];
    let txt_len = GetWindowTextW(hwnd, &mut txt_buf);
    if txt_len <= 0 {
        return BOOL(1);
    }
    let txt = String::from_utf16_lossy(&txt_buf[..txt_len as usize]);
    if let Some(dir_str) = txt.strip_prefix("Address: ") {
        let candidate = PathBuf::from(dir_str.trim());
        if candidate.is_dir() {
            state.found = Some(candidate);
            return BOOL(0);
        }
    }
    BOOL(1)
}

pub fn get_active_explorer_path() -> PathBuf {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return desktop_dir();
        }
        let mut cls_buf = [0u16; 64];
        let cls_len = GetClassNameW(fg, &mut cls_buf);
        if cls_len <= 0 {
            return desktop_dir();
        }
        let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
        if !cls.eq_ignore_ascii_case("CabinetWClass")
            && !cls.eq_ignore_ascii_case("ExploreWClass")
        {
            return desktop_dir();
        }
        let mut search = ToolbarSearch { found: None };
        let _ = EnumChildWindows(
            fg,
            Some(enum_explorer_child),
            LPARAM(&mut search as *mut ToolbarSearch as isize),
        );
        search.found.unwrap_or_else(desktop_dir)
    }
}

pub fn execute_folder_creation(
    item: &FolderCreatorItem,
    project_name: Option<&str>,
) -> Result<usize, String> {
    let base_dir = if item.target_location.eq_ignore_ascii_case("custom")
        && !item.custom_path.trim().is_empty()
    {
        PathBuf::from(item.custom_path.trim())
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

    let mut first_created: Option<PathBuf> = None;
    for rel in &folders {
        let norm = rel.replace('/', "\\");
        let full = if is_absolute_win_path(&norm) {
            PathBuf::from(norm)
        } else {
            base_dir.join(norm)
        };
        std::fs::create_dir_all(&full)
            .map_err(|e| format!("Failed creating '{}': {e}", full.display()))?;
        if first_created.is_none() {
            first_created = Some(full);
        }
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

    Ok(folders.len())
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
