use crate::config::{ScreenScannerItem, ScreenScannerSection};
use crate::engine::keys::parse_hotkey;
use crate::engine::mouse_studio::{play_mouse_script_item, stop_all_mouse_studio};
use crate::engine::play_macro_steps;
use crate::engine::sender::{
    move_mouse_abs, play_beep_async, send_hotkey_combo, send_mouse_action, send_unicode_text,
    MouseClickAction,
};
use crate::engine::system_tools::{
    capture_screen_region_bgra, execute_system_action, trigger_sleep_or_hibernate,
    SystemActionContext,
};
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use image::RgbaImage;
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

pub fn rgb_matches(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8, tolerance: u8) -> bool {
    let t = tolerance as i16;
    (r1 as i16 - r2 as i16).abs() <= t
        && (g1 as i16 - g2 as i16).abs() <= t
        && (b1 as i16 - b2 as i16).abs() <= t
}

fn parse_rgb_hex(hex: &str) -> (u8, u8, u8) {
    let clean = hex
        .trim()
        .trim_start_matches('#')
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    if clean.len() >= 6 {
        if let Ok(v) = u32::from_str_radix(&clean[..6], 16) {
            return (
                ((v >> 16) & 0xFF) as u8,
                ((v >> 8) & 0xFF) as u8,
                (v & 0xFF) as u8,
            );
        }
    }
    (255, 0, 0)
}

fn parse_opt_rgb_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex
        .trim()
        .trim_start_matches('#')
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    if clean.len() >= 6 {
        if let Ok(v) = u32::from_str_radix(&clean[..6], 16) {
            return Some((
                ((v >> 16) & 0xFF) as u8,
                ((v >> 8) & 0xFF) as u8,
                (v & 0xFF) as u8,
            ));
        }
    }
    None
}

#[derive(Clone)]
struct CachedTemplate {
    mtime: Option<SystemTime>,
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

pub struct TestScanResult {
    pub found: Option<(i32, i32)>,
    pub elapsed_ms: u128,
}

pub fn test_scan_once(item: &ScreenScannerItem) -> Result<TestScanResult, String> {
    if item.mode.eq_ignore_ascii_case("image") && item.image_path.trim().is_empty() {
        return Err("Select a template image first.".into());
    }
    let mut cache = HashMap::new();
    let t0 = Instant::now();
    let found = detect_item(item, &mut cache);
    Ok(TestScanResult {
        found,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

pub fn capture_screen_snip_png(
    rect: (i32, i32, i32, i32),
    dest_dir: &Path,
) -> Result<PathBuf, String> {
    let (x1, y1, x2, y2) = rect;
    let w = (x2 - x1).max(1);
    let h = (y2 - y1).max(1);
    let bgra = capture_screen_region_bgra(x1, y1, w, h)
        .ok_or_else(|| "Failed to capture screen region.".to_string())?;
    let mut rgba = vec![0u8; bgra.len()];
    for (s, d) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = 255;
    }
    let img = RgbaImage::from_raw(w as u32, h as u32, rgba)
        .ok_or_else(|| "Invalid captured image buffer.".to_string())?;
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create snip dir: {e}"))?;
    let ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let out = dest_dir.join(format!("snip_{ms}.png"));
    img.save(&out)
        .map_err(|e| format!("Failed to save snip PNG: {e}"))?;
    Ok(out)
}

pub struct ScreenScannerController {
    enabled: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    section: Arc<RwLock<ScreenScannerSection>>,
    active_ids: Arc<Mutex<HashSet<String>>>,
    reset_ids: Arc<Mutex<HashSet<String>>>,
    action_ctx: Arc<RwLock<SystemActionContext>>,
    event_tx: Sender<EngineEvent>,
}

impl ScreenScannerController {
    pub fn start(
        enabled: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
        section: ScreenScannerSection,
        action_ctx: Arc<RwLock<SystemActionContext>>,
        event_tx: Sender<EngineEvent>,
    ) -> Self {
        let ctrl = Self {
            enabled,
            shutdown,
            section: Arc::new(RwLock::new(section)),
            active_ids: Arc::new(Mutex::new(HashSet::new())),
            reset_ids: Arc::new(Mutex::new(HashSet::new())),
            action_ctx,
            event_tx,
        };
        ctrl.spawn_thread();
        ctrl
    }

    pub fn update_section(&self, section: ScreenScannerSection) {
        let is_on = section.is_enabled();
        *self.section.write() = section;
        if !is_on {
            self.stop_all();
        }
    }

    pub fn shared_active_ids(&self) -> Arc<Mutex<HashSet<String>>> {
        self.active_ids.clone()
    }

    pub fn active_ids(&self) -> Vec<String> {
        self.active_ids.lock().iter().cloned().collect()
    }

    pub fn toggle_item(&self, item_id: &str) {
        let mut set = self.active_ids.lock();
        if set.remove(item_id) {
            self.reset_ids.lock().insert(item_id.to_string());
            stop_all_mouse_studio(Some(&self.event_tx));
            play_beep_async(450, 75);
            let ids: Vec<String> = set.iter().cloned().collect();
            drop(set);
            let _ = self
                .event_tx
                .send(EngineEvent::ScreenScannerState { active_ids: ids });
            let _ = self
                .event_tx
                .send(EngineEvent::StatusToast("Screen Scanner: Rule stopped".into()));
        } else {
            self.reset_ids.lock().insert(item_id.to_string());
            set.insert(item_id.to_string());
            play_beep_async(850, 75);
            let ids: Vec<String> = set.iter().cloned().collect();
            drop(set);
            let _ = self
                .event_tx
                .send(EngineEvent::ScreenScannerState { active_ids: ids });
            let _ = self
                .event_tx
                .send(EngineEvent::StatusToast("Screen Scanner: Rule started".into()));
        }
    }

    pub fn toggle_master(&self) {
        let mut set = self.active_ids.lock();
        if !set.is_empty() {
            let mut r = self.reset_ids.lock();
            for id in set.drain() {
                r.insert(id);
            }
            drop(r);
            stop_all_mouse_studio(Some(&self.event_tx));
            play_beep_async(450, 75);
            drop(set);
            let _ = self
                .event_tx
                .send(EngineEvent::ScreenScannerState { active_ids: Vec::new() });
            let _ = self
                .event_tx
                .send(EngineEvent::StatusToast("Screen Scanner: Stopped all".into()));
            return;
        }
        let sec = self.section.read().clone();
        if !sec.is_enabled() {
            return;
        }
        let mut r = self.reset_ids.lock();
        for item in &sec.items {
            if item.is_enabled() && !item.id.is_empty() {
                r.insert(item.id.clone());
                set.insert(item.id.clone());
            }
        }
        drop(r);
        let count = set.len();
        let ids: Vec<String> = set.iter().cloned().collect();
        drop(set);
        if count > 0 {
            play_beep_async(850, 80);
            let _ = self
                .event_tx
                .send(EngineEvent::ScreenScannerState { active_ids: ids });
            let _ = self.event_tx.send(EngineEvent::StatusToast(format!(
                "Screen Scanner: Started {count} rule(s)"
            )));
        }
    }

    pub fn stop_all(&self) {
        let mut set = self.active_ids.lock();
        if !set.is_empty() {
            let mut r = self.reset_ids.lock();
            for id in set.drain() {
                r.insert(id);
            }
            drop(r);
            drop(set);
            let _ = self
                .event_tx
                .send(EngineEvent::ScreenScannerState { active_ids: Vec::new() });
        }
    }

    fn spawn_thread(&self) {
        let enabled = self.enabled.clone();
        let shutdown = self.shutdown.clone();
        let section = self.section.clone();
        let active_ids = self.active_ids.clone();
        let reset_ids = self.reset_ids.clone();
        let action_ctx = self.action_ctx.clone();
        let event_tx = self.event_tx.clone();

        let _ = std::thread::Builder::new()
            .name("ahk-screen-scanner".into())
            .spawn(move || {
                unsafe {
                    let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                }
                let mut last_found: HashMap<String, bool> = HashMap::new();
                let mut last_trig: HashMap<String, Instant> = HashMap::new();
                let mut img_cache: HashMap<String, CachedTemplate> = HashMap::new();

                while !shutdown.load(Ordering::Relaxed) {
                    let rate_ms = section.read().scan_rate.clamp(30, 2000) as u64;
                    std::thread::sleep(Duration::from_millis(rate_ms));
                    if shutdown.load(Ordering::Relaxed) || !enabled.load(Ordering::Relaxed) {
                        continue;
                    }

                    // Clear stale state for restarted/stopped rules
                    {
                        let mut r = reset_ids.lock();
                        for rid in r.drain() {
                            last_found.remove(&rid);
                            last_trig.remove(&rid);
                        }
                    }

                    let ids: Vec<String> = active_ids.lock().iter().cloned().collect();
                    if ids.is_empty() {
                        continue;
                    }
                    let sec = section.read().clone();
                    if !sec.is_enabled() {
                        continue;
                    }

                    let now = Instant::now();
                    let mut remove_ids = Vec::new();

                    for id in ids {
                        let Some(item) = sec.items.iter().find(|it| it.id == id) else {
                            remove_ids.push(id);
                            continue;
                        };
                        let found = detect_item(item, &mut img_cache);
                        let is_found = found.is_some();
                        let was_found = last_found.insert(id.clone(), is_found).unwrap_or(false);
                        let prev_t = last_trig.get(&id).copied();
                        let debounce = Duration::from_millis(item.debounce_ms.max(50) as u64);

                        let is_disappear = item.condition.eq_ignore_ascii_case("disappear");
                        let cond_ok = if is_disappear {
                            was_found && !is_found
                        } else {
                            is_found
                        };

                        let should_fire = if cond_ok {
                            match item.repeat_rule.to_ascii_lowercase().as_str() {
                                "continuous" => prev_t
                                    .map(|p| now.duration_since(p) >= Duration::from_millis(100))
                                    .unwrap_or(true),
                                "once" => true,
                                _ => {
                                    // Enforce debounce on BOTH appear and disappear transitions!
                                    prev_t
                                        .map(|p| now.duration_since(p) >= debounce)
                                        .unwrap_or(true)
                                }
                            }
                        } else {
                            false
                        };

                        if should_fire {
                            last_trig.insert(id.clone(), now);
                            let (fx, fy) = found.unwrap_or((0, 0));
                            let ctx = action_ctx.read().clone();
                            fire_scanner_action(item, fx, fy, &ctx, &event_tx);
                            if item.repeat_rule.eq_ignore_ascii_case("once") {
                                remove_ids.push(id);
                            }
                        }
                    }

                    if !remove_ids.is_empty() {
                        let mut set = active_ids.lock();
                        for rid in remove_ids {
                            set.remove(&rid);
                            last_found.remove(&rid);
                            last_trig.remove(&rid);
                        }
                        let rem: Vec<String> = set.iter().cloned().collect();
                        drop(set);
                        let _ = event_tx.send(EngineEvent::ScreenScannerState { active_ids: rem });
                    }
                }
            });
    }
}

fn region_bounds(item: &ScreenScannerItem) -> (i32, i32, i32, i32) {
    unsafe {
        match item.region.to_ascii_lowercase().as_str() {
            "activewindow" => {
                let hwnd = GetForegroundWindow();
                if !hwnd.0.is_null() {
                    let mut rc = RECT::default();
                    if GetWindowRect(hwnd, &mut rc).is_ok() {
                        return (
                            rc.left,
                            rc.top,
                            rc.right.max(rc.left + 1),
                            rc.bottom.max(rc.top + 1),
                        );
                    }
                }
            }
            "custom" => {
                let b = &item.region_box;
                return (b.x1, b.y1, b.x2.max(b.x1 + 1), b.y2.max(b.y1 + 1));
            }
            _ => {}
        }
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        (vx, vy, vx + vw, vy + vh)
    }
}

fn load_template_cached(
    path: &str,
    img_cache: &mut HashMap<String, CachedTemplate>,
) -> Option<CachedTemplate> {
    let mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
    if let Some(existing) = img_cache.get(path) {
        if existing.mtime == mtime {
            return Some(existing.clone());
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let tpl = CachedTemplate {
        mtime,
        w: rgba.width() as usize,
        h: rgba.height() as usize,
        rgba: rgba.into_raw(),
    };
    img_cache.insert(path.to_string(), tpl.clone());
    Some(tpl)
}

fn detect_item(
    item: &ScreenScannerItem,
    img_cache: &mut HashMap<String, CachedTemplate>,
) -> Option<(i32, i32)> {
    match item.mode.to_ascii_lowercase().as_str() {
        "point" => {
            let buf = capture_screen_region_bgra(item.point_x, item.point_y, 1, 1)?;
            let (tr, tg, tb) = parse_rgb_hex(&item.point_color);
            if rgb_matches(buf[2], buf[1], buf[0], tr, tg, tb, item.pixel_variation) {
                Some((item.point_x, item.point_y))
            } else {
                None
            }
        }
        "image" => {
            let path = item.image_path.trim();
            if path.is_empty() {
                return None;
            }
            let tpl = load_template_cached(path, img_cache)?;
            if tpl.w == 0 || tpl.h == 0 {
                return None;
            }
            let trans_rgb = parse_opt_rgb_hex(&item.image_trans);
            let is_transparent = |ti: usize| -> bool {
                if tpl.rgba[ti + 3] < 128 {
                    return true;
                }
                if let Some((xr, xg, xb)) = trans_rgb {
                    return tpl.rgba[ti] == xr && tpl.rgba[ti + 1] == xg && tpl.rgba[ti + 2] == xb;
                }
                false
            };

            // Pick up to 2 opaque anchor pixels (works even when corners are transparent!)
            let mut anchors: Vec<(usize, usize, u8, u8, u8)> = Vec::new();
            for ty in 0..tpl.h {
                for tx in 0..tpl.w {
                    let ti = (ty * tpl.w + tx) * 4;
                    if !is_transparent(ti) {
                        anchors.push((tx, ty, tpl.rgba[ti], tpl.rgba[ti + 1], tpl.rgba[ti + 2]));
                        break;
                    }
                }
                if !anchors.is_empty() {
                    break;
                }
            }
            for ty in (0..tpl.h).rev() {
                for tx in (0..tpl.w).rev() {
                    let ti = (ty * tpl.w + tx) * 4;
                    if !is_transparent(ti) {
                        let a2 = (tx, ty, tpl.rgba[ti], tpl.rgba[ti + 1], tpl.rgba[ti + 2]);
                        if anchors.first() != Some(&a2) {
                            anchors.push(a2);
                        }
                        break;
                    }
                }
                if anchors.len() >= 2 {
                    break;
                }
            }

            let (x1, y1, x2, y2) = region_bounds(item);
            let rw = (x2 - x1).max(1);
            let rh = (y2 - y1).max(1);
            if rw < tpl.w as i32 || rh < tpl.h as i32 {
                return None;
            }
            let cap = capture_screen_region_bgra(x1, y1, rw, rh)?;
            let tol = item.image_variation;
            let rw_u = rw as usize;
            let rh_u = rh as usize;

            for y in 0..=(rh_u - tpl.h) {
                for x in 0..=(rw_u - tpl.w) {
                    let mut anchors_ok = true;
                    for &(ax, ay, ar, ag, ab) in &anchors {
                        let ai = ((y + ay) * rw_u + (x + ax)) * 4;
                        if !rgb_matches(cap[ai + 2], cap[ai + 1], cap[ai], ar, ag, ab, tol) {
                            anchors_ok = false;
                            break;
                        }
                    }
                    if !anchors_ok {
                        continue;
                    }
                    let mut all_ok = true;
                    'verify: for ty in 0..tpl.h {
                        for tx in 0..tpl.w {
                            let ti = (ty * tpl.w + tx) * 4;
                            if is_transparent(ti) {
                                continue;
                            }
                            let si = ((y + ty) * rw_u + (x + tx)) * 4;
                            if !rgb_matches(
                                cap[si + 2],
                                cap[si + 1],
                                cap[si],
                                tpl.rgba[ti],
                                tpl.rgba[ti + 1],
                                tpl.rgba[ti + 2],
                                tol,
                            ) {
                                all_ok = false;
                                break 'verify;
                            }
                        }
                    }
                    if all_ok {
                        return Some((x1 + x as i32, y1 + y as i32));
                    }
                }
            }
            None
        }
        _ => {
            // Full pixel-by-pixel search across virtual screen bounds
            let (x1, y1, x2, y2) = region_bounds(item);
            let rw = (x2 - x1).max(1);
            let rh = (y2 - y1).max(1);
            let cap = capture_screen_region_bgra(x1, y1, rw, rh)?;
            let (tr, tg, tb) = parse_rgb_hex(&item.pixel_color);
            let tol = item.pixel_variation;
            let rw_u = rw as usize;
            let rh_u = rh as usize;
            for y in 0..rh_u {
                for x in 0..rw_u {
                    let i = (y * rw_u + x) * 4;
                    if rgb_matches(cap[i + 2], cap[i + 1], cap[i], tr, tg, tb, tol) {
                        return Some((x1 + x as i32, y1 + y as i32));
                    }
                }
            }
            None
        }
    }
}

fn strip_prefix_rep<'a>(s: &'a str, p: &str) -> &'a str {
    let mut cur = s;
    while let Some(r) = cur.strip_prefix(p) {
        cur = r;
    }
    cur
}

fn fire_scanner_action(
    item: &ScreenScannerItem,
    fx: i32,
    fy: i32,
    ctx: &SystemActionContext,
    event_tx: &Sender<EngineEvent>,
) {
    if item.wants_sound() {
        play_beep_async(1200, 80);
    }
    let label = if item.name.trim().is_empty() {
        "Screen Trigger"
    } else {
        item.name.trim()
    };
    if item.wants_osd() {
        let _ = event_tx.send(EngineEvent::StatusToast(format!("Scanner matched: {label}")));
    }

    match item.action_type.to_ascii_lowercase().as_str() {
        "click" => {
            let tx = fx + item.click_offset_x;
            let ty = fy + item.click_offset_y;
            move_mouse_abs(tx, ty);
            match item.click_button.trim().to_ascii_lowercase().as_str() {
                "none" | "hover" => {} // Hover only — do not click!
                "right" => send_mouse_action("Right", MouseClickAction::Click),
                "middle" => send_mouse_action("Middle", MouseClickAction::Click),
                "double" => send_mouse_action("Left", MouseClickAction::DoubleClick),
                _ => send_mouse_action("Left", MouseClickAction::Click),
            }
        }
        "key" => {
            if !item.key_to_send.trim().is_empty() {
                if let Some(spec) = parse_hotkey(&item.key_to_send) {
                    send_hotkey_combo(&spec);
                } else {
                    send_unicode_text(&item.key_to_send);
                }
            }
        }
        "applauncher" => {
            let raw_id = item.app_launcher_id.trim();
            if !raw_id.is_empty() {
                let prefixed = if raw_id.starts_with("al-") {
                    raw_id.to_string()
                } else {
                    format!("al-{raw_id}")
                };
                execute_system_action(&prefixed, label, ctx);
            }
        }
        "macro" => {
            let core_id = strip_prefix_rep(item.macro_id.trim(), "macro-");
            if let Some((_, _, steps)) = ctx
                .macros
                .iter()
                .find(|(id, _, _)| strip_prefix_rep(id, "macro-") == core_id || id == item.macro_id.trim())
            {
                let steps_c = steps.clone();
                let stop = Arc::new(AtomicBool::new(false));
                std::thread::spawn(move || {
                    play_macro_steps(&steps_c, &stop);
                });
            }
        }
        "mousescript" => {
            let core_id = strip_prefix_rep(item.mouse_script_id.trim(), "ms-");
            if let Some(ms) = ctx
                .mouse_scripts
                .iter()
                .find(|s| strip_prefix_rep(&s.id, "ms-") == core_id || s.id == item.mouse_script_id.trim())
            {
                play_mouse_script_item(ms, ctx.accent_rgb, event_tx.clone());
            }
        }
        "system" => match item.system_action.to_ascii_lowercase().as_str() {
            "sleep" => trigger_sleep_or_hibernate(ctx.sleep_hibernate, 0, event_tx.clone()),
            "mute" => execute_system_action("MuteVolume", label, ctx),
            "beep" => play_beep_async(1500, 180),
            "osd" => {}
            other => execute_system_action(other, label, ctx),
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_rgb_within_tolerance() {
        assert!(rgb_matches(100, 150, 200, 110, 145, 205, 10));
        assert!(!rgb_matches(100, 150, 200, 120, 150, 200, 10));
    }
}
