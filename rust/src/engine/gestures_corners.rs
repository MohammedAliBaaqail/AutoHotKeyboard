use crate::config::MouseGesturesConfig;
use crate::engine::system_tools::{execute_system_action, SystemActionContext};
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Classifies a `(dx, dy)` mouse stroke (screen coords, `+y` down) into one of 8 action keys.
pub fn classify_stroke_octant(dx: f32, dy: f32) -> &'static str {
    let mut angle = dx.atan2(-dy).to_degrees();
    if angle < 0.0 {
        angle += 360.0;
    }
    let octant = ((angle / 45.0).round() as i32) % 8;
    match octant {
        0 => "actionUp",
        1 => "actionUpRight",
        2 => "actionRight",
        3 => "actionDownRight",
        4 => "actionDown",
        5 => "actionDownLeft",
        6 => "actionLeft",
        _ => "actionUpLeft",
    }
}

pub fn gesture_action_for_octant(cfg: &MouseGesturesConfig, key: &str) -> String {
    match key {
        "actionUp" => cfg.action_up.clone(),
        "actionUpRight" => cfg.action_up_right.clone(),
        "actionRight" => cfg.action_right.clone(),
        "actionDownRight" => cfg.action_down_right.clone(),
        "actionDown" => cfg.action_down.clone(),
        "actionDownLeft" => cfg.action_down_left.clone(),
        "actionLeft" => cfg.action_left.clone(),
        "actionUpLeft" => cfg.action_up_left.clone(),
        _ => String::new(),
    }
}

pub struct HotCornerState {
    pub enabled: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
    pub config: Arc<RwLock<MouseGesturesConfig>>,
    pub action_ctx: Arc<RwLock<SystemActionContext>>,
}

pub fn spawn_hot_corners_thread(state: Arc<HotCornerState>) {
    let _ = std::thread::Builder::new()
        .name("ahk-hot-corners".into())
        .spawn(move || {
            unsafe {
                let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            let mut active_corner: Option<&'static str> = None;
            let mut entered_at = Instant::now();
            let mut triggered = false;

            while !state.shutdown.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                if state.shutdown.load(Ordering::Relaxed)
                    || !state.enabled.load(Ordering::Relaxed)
                {
                    active_corner = None;
                    triggered = false;
                    continue;
                }

                let cfg = state.config.read().clone();
                if !cfg.are_corners_enabled() {
                    active_corner = None;
                    triggered = false;
                    continue;
                }

                let dwell = Duration::from_millis(cfg.dwell_duration.max(20) as u64);
                let base_tol = (cfg.corner_size.clamp(1, 40)) as f32;

                let mut pt = POINT::default();
                let (m_l, m_t, m_r, m_b, is_primary, dpi_scale) = unsafe {
                    if GetCursorPos(&mut pt).is_err() {
                        continue;
                    }
                    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                    if hmon.0.is_null() {
                        continue;
                    }
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
                        continue;
                    }
                    let mut dx = 96u32;
                    let mut dy = 96u32;
                    let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                    let scale = (dx as f32 / 96.0).max(1.0);
                    (
                        mi.rcMonitor.left,
                        mi.rcMonitor.top,
                        mi.rcMonitor.right,
                        mi.rcMonitor.bottom,
                        (mi.dwFlags & 1) != 0,
                        scale,
                    )
                };

                if cfg.monitor_mode.eq_ignore_ascii_case("primary") && !is_primary {
                    active_corner = None;
                    triggered = false;
                    continue;
                }

                let tol = (base_tol * dpi_scale).round() as i32;
                let left = pt.x <= m_l + tol;
                let right = pt.x >= m_r - 1 - tol;
                let top = pt.y <= m_t + tol;
                let bottom = pt.y >= m_b - 1 - tol;

                let hit = if left && top {
                    Some("cornerTopLeft")
                } else if right && top {
                    Some("cornerTopRight")
                } else if left && bottom {
                    Some("cornerBottomLeft")
                } else if right && bottom {
                    Some("cornerBottomRight")
                } else {
                    None
                };

                match hit {
                    Some(name) => {
                        if active_corner != Some(name) {
                            active_corner = Some(name);
                            entered_at = Instant::now();
                            triggered = false;
                        } else if !triggered && entered_at.elapsed() >= dwell {
                            triggered = true;
                            let act = match name {
                                "cornerTopLeft" => cfg.corner_top_left.clone(),
                                "cornerTopRight" => cfg.corner_top_right.clone(),
                                "cornerBottomLeft" => cfg.corner_bottom_left.clone(),
                                _ => cfg.corner_bottom_right.clone(),
                            };
                            if !act.trim().is_empty() && !act.eq_ignore_ascii_case("None") {
                                let ctx = state.action_ctx.read().clone();
                                execute_system_action(&act, name, &ctx);
                            }
                        }
                    }
                    None => {
                        active_corner = None;
                        triggered = false;
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_8_stroke_octants() {
        assert_eq!(classify_stroke_octant(0.0, -100.0), "actionUp");
        assert_eq!(classify_stroke_octant(70.0, -70.0), "actionUpRight");
        assert_eq!(classify_stroke_octant(100.0, 0.0), "actionRight");
        assert_eq!(classify_stroke_octant(70.0, 70.0), "actionDownRight");
        assert_eq!(classify_stroke_octant(0.0, 100.0), "actionDown");
        assert_eq!(classify_stroke_octant(-70.0, 70.0), "actionDownLeft");
        assert_eq!(classify_stroke_octant(-100.0, 0.0), "actionLeft");
        assert_eq!(classify_stroke_octant(-70.0, -70.0), "actionUpLeft");
    }
}
