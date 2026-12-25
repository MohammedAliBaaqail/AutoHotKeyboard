use crate::config::{MacroStep, ScreenScannerItem, ScreenScannerSection};
use crate::engine::keys::parse_hotkey;
use crate::engine::sender::{
    play_beep_async, send_hotkey_combo, send_mouse_action, send_unicode_text, send_vk_down,
    send_vk_tap, send_vk_up, MouseClickAction,
};
use crate::engine::system_tools::{
    capture_screen_region_bgra, execute_system_action, trigger_sleep_or_hibernate,
    SystemActionContext,
};
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, GetWindowRect, SetCursorPos, SM_CXSCREEN, SM_CYSCREEN,
};

pub fn rgb_matches(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8, tolerance: u8) -> bool {
    let t = tolerance as i16;
    (r1 as i16 - r2 as i16).abs() <= t
        && (g1 as i16 - g2 as i16).abs() <= t
        && (b1 as i16 - b2 as i16).abs() <= t
}

fn parse_rgb_hex(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#').trim_start_matches("0x").trim_start_matches("0X");
    if clean.len() >= 6 {
        if let Ok(v) = u32::from_str_radix(&clean[..6], 16) {
            return (((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8);
        }
    }
    (255, 0, 0)
}

#[derive(Clone)]
struct CachedTemplate {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

pub struct ScreenScannerController {
    enabled: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    section: Arc<RwLock<ScreenScannerSection>>,
    active_ids: Arc<Mutex<HashSet<String>>>,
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
            play_beep_async(450, 75);
            let ids: Vec<String> = set.iter().cloned().collect();
            drop(set);
            let _ = self.event_tx.send(EngineEvent::ScreenScannerState { active_ids: ids });
            let _ = self
                .event_tx
                .send(EngineEvent::StatusToast("Screen Scanner: Rule stopped".into()));
        } else {
            set.insert(item_id.to_string());
            play_beep_async(850, 75);
            let ids: Vec<String> = set.iter().cloned().collect();
            drop(set);
            let _ = self.event_tx.send(EngineEvent::ScreenScannerState { active_ids: ids });
            let _ = self
                .event_tx
                .send(EngineEvent::StatusToast("Screen Scanner: Rule started".into()));
        }
    }

    pub fn toggle_master(&self) {
        let mut set = self.active_ids.lock();
        if !set.is_empty() {
            set.clear();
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
        for item in &sec.items {
            if item.is_enabled() && !item.id.is_empty() {
                set.insert(item.id.clone());
            }
        }
        let count = set.len();
        let ids: Vec<String> = set.iter().cloned().collect();
        drop(set);
        if count > 0 {
            play_beep_async(850, 80);
            let _ = self.event_tx.send(EngineEvent::ScreenScannerState { active_ids: ids });
            let _ = self.event_tx.send(EngineEvent::StatusToast(format!(
                "Screen Scanner: Started {count} rule(s)"
            )));
        }
    }

    pub fn stop_all(&self) {
        let mut set = self.active_ids.lock();
        if !set.is_empty() {
            set.clear();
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

                        let cond_ok = if item.condition.eq_ignore_ascii_case("disappear") {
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
                                    if !was_found || item.condition.eq_ignore_ascii_case("disappear")
                                    {
                                        true
                                    } else {
                                        prev_t
                                            .map(|p| now.duration_since(p) >= debounce)
                                            .unwrap_or(true)
                                    }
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
                        return (rc.left, rc.top, rc.right.max(rc.left + 1), rc.bottom.max(rc.top + 1));
                    }
                }
                (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
            }
            "custom" => {
                let b = &item.region_box;
                (b.x1, b.y1, b.x2.max(b.x1 + 1), b.y2.max(b.y1 + 1))
            }
            _ => (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)),
        }
    }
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
            if !img_cache.contains_key(path) {
                if let Ok(bytes) = std::fs::read(path) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let rgba = img.to_rgba8();
                        img_cache.insert(
                            path.to_string(),
                            CachedTemplate {
                                w: rgba.width() as usize,
                                h: rgba.height() as usize,
                                rgba: rgba.into_raw(),
                            },
                        );
                    }
                }
            }
            let tpl = img_cache.get(path)?;
            let (x1, y1, x2, y2) = region_bounds(item);
            let rw = (x2 - x1).min(2560);
            let rh = (y2 - y1).min(1440);
            if rw < tpl.w as i32 || rh < tpl.h as i32 {
                return None;
            }
            let cap = capture_screen_region_bgra(x1, y1, rw, rh)?;
            let tol = item.image_variation;
            let rw_u = rw as usize;
            let rh_u = rh as usize;
            // Coarse anchor check on (0,0) and center pixel before full verification
            let cx = tpl.w / 2;
            let cy = tpl.h / 2;
            let c_idx = (cy * tpl.w + cx) * 4;
            let (cr, cg, cb) = (tpl.rgba[c_idx], tpl.rgba[c_idx + 1], tpl.rgba[c_idx + 2]);
            let (ar, ag, ab) = (tpl.rgba[0], tpl.rgba[1], tpl.rgba[2]);
            for y in 0..=(rh_u - tpl.h) {
                for x in 0..=(rw_u - tpl.w) {
                    let ai = (y * rw_u + x) * 4;
                    if !rgb_matches(cap[ai + 2], cap[ai + 1], cap[ai], ar, ag, ab, tol) {
                        continue;
                    }
                    let ci = ((y + cy) * rw_u + (x + cx)) * 4;
                    if !rgb_matches(cap[ci + 2], cap[ci + 1], cap[ci], cr, cg, cb, tol) {
                        continue;
                    }
                    let mut all_ok = true;
                    'verify: for ty in (0..tpl.h).step_by(2) {
                        for tx in (0..tpl.w).step_by(2) {
                            let ti = (ty * tpl.w + tx) * 4;
                            if tpl.rgba[ti + 3] < 128 {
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
            // pixel search
            let (x1, y1, x2, y2) = region_bounds(item);
            let rw = (x2 - x1).min(2560);
            let rh = (y2 - y1).min(1440);
            let cap = capture_screen_region_bgra(x1, y1, rw, rh)?;
            let (tr, tg, tb) = parse_rgb_hex(&item.pixel_color);
            let tol = item.pixel_variation;
            let rw_u = rw as usize;
            let rh_u = rh as usize;
            for y in (0..rh_u).step_by(2) {
                for x in (0..rw_u).step_by(2) {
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
            unsafe {
                let _ = SetCursorPos(fx + item.click_offset_x, fy + item.click_offset_y);
            }
            let (btn, act) = match item.click_button.to_ascii_lowercase().as_str() {
                "right" => ("Right", MouseClickAction::Click),
                "middle" => ("Middle", MouseClickAction::Click),
                "double" => ("Left", MouseClickAction::DoubleClick),
                _ => ("Left", MouseClickAction::Click),
            };
            send_mouse_action(btn, act);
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
            execute_system_action(&item.app_launcher_id, label, ctx);
        }
        "macro" => {
            let mid = item.macro_id.trim();
            if let Some((_, _, steps)) = ctx.macros.iter().find(|(id, _, _)| id == mid) {
                let steps_c: Vec<MacroStep> = steps.clone();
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
