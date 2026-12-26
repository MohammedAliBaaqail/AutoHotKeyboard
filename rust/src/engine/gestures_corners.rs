use crate::config::MouseGesturesConfig;
use crate::engine::system_tools::{execute_system_action, SystemActionContext};
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC,
    GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, RegisterClassW, ShowWindow,
    UpdateLayeredWindow, SW_SHOW, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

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

pub fn corner_friendly_label(key: &str) -> &'static str {
    match key {
        "cornerTopLeft" => "Hot Corner: Top-Left Corner",
        "cornerTopRight" => "Hot Corner: Top-Right Corner",
        "cornerBottomLeft" => "Hot Corner: Bottom-Left Corner",
        "cornerBottomRight" => "Hot Corner: Bottom-Right Corner",
        _ => "Hot Corner",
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

                if cfg.effective_monitor_mode().eq_ignore_ascii_case("primary") && !is_primary {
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
                            if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
                                let ctx = state.action_ctx.read().clone();
                                execute_system_action(&act, corner_friendly_label(name), &ctx);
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

static PREVIEW_GEN: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn corner_preview_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Shows translucent theme-colored hot corner preview boxes at all 4 corners of target monitors,
/// auto-fading after 1800ms (mirrors legacy `HotCornerPreviewHUD`).
pub fn preview_corner_zones(corner_size_px: u8, monitor_mode: &str, accent_rgb: [u8; 3]) {
    let gen = PREVIEW_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let primary_only = monitor_mode.eq_ignore_ascii_case("primary");
    let base_sz = corner_size_px.clamp(1, 40) as f32;

    let _ = std::thread::Builder::new()
        .name("ahk-corner-preview".into())
        .spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let cls = w!("AutoHotKeyboardCornerPreview");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(corner_preview_wnd_proc),
                hInstance: hinst,
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            struct MonEntry {
                rect: RECT,
                scale: f32,
                primary: bool,
            }
            let mut mons: Vec<MonEntry> = Vec::new();
            unsafe extern "system" fn enum_cb(
                hmon: HMONITOR,
                _hdc: HDC,
                _rc: *mut RECT,
                lp: LPARAM,
            ) -> BOOL {
                let list = &mut *(lp.0 as *mut Vec<MonEntry>);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    let mut dx = 96u32;
                    let mut dy = 96u32;
                    let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                    list.push(MonEntry {
                        rect: mi.rcMonitor,
                        scale: (dx as f32 / 96.0).max(1.0),
                        primary: (mi.dwFlags & 1) != 0,
                    });
                }
                BOOL(1)
            }
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(enum_cb),
                LPARAM(&mut mons as *mut _ as isize),
            );

            let screen_dc = GetDC(None);
            let mut hwnds: Vec<(HWND, i32, i32, i32)> = Vec::new();

            for m in &mons {
                if primary_only && !m.primary {
                    continue;
                }
                let sz = ((base_sz * m.scale).round() as i32).max(12);
                let corners = [
                    (m.rect.left, m.rect.top),
                    (m.rect.right - sz, m.rect.top),
                    (m.rect.left, m.rect.bottom - sz),
                    (m.rect.right - sz, m.rect.bottom - sz),
                ];
                for (cx, cy) in corners {
                    if let Ok(hwnd) = CreateWindowExW(
                        WS_EX_LAYERED
                            | WS_EX_TRANSPARENT
                            | WS_EX_TOPMOST
                            | WS_EX_NOACTIVATE
                            | WS_EX_TOOLWINDOW,
                        cls,
                        w!("CornerPreview"),
                        WS_POPUP,
                        cx,
                        cy,
                        sz,
                        sz,
                        None,
                        None,
                        hinst,
                        None,
                    ) {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        hwnds.push((hwnd, cx, cy, sz));
                    }
                }
            }

            let draw_alpha = |alpha_u8: u8| {
                for &(hwnd, cx, cy, sz) in &hwnds {
                    let mem_dc = CreateCompatibleDC(screen_dc);
                    let bi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: sz,
                            biHeight: -sz,
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
                    if let Ok(hbmp) = CreateDIBSection(mem_dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0)
                    {
                        let old = SelectObject(mem_dc, hbmp);
                        let px = std::slice::from_raw_parts_mut(
                            bits as *mut u8,
                            (sz * sz * 4) as usize,
                        );
                        for y in 0..sz {
                            for x in 0..sz {
                                let border = x < 2 || y < 2 || x >= sz - 2 || y >= sz - 2;
                                let a = if border {
                                    alpha_u8
                                } else {
                                    ((alpha_u8 as f32) * 0.45) as u8
                                };
                                let af = a as f32 / 255.0;
                                let i = ((y * sz + x) * 4) as usize;
                                px[i] = (accent_rgb[2] as f32 * af) as u8;
                                px[i + 1] = (accent_rgb[1] as f32 * af) as u8;
                                px[i + 2] = (accent_rgb[0] as f32 * af) as u8;
                                px[i + 3] = a;
                            }
                        }
                        let pt_dst = POINT { x: cx, y: cy };
                        let size = SIZE { cx: sz, cy: sz };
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
                            Some(&size),
                            mem_dc,
                            Some(&pt_src),
                            COLORREF(0),
                            Some(&blend),
                            ULW_ALPHA,
                        );
                        SelectObject(mem_dc, old);
                        let _ = DeleteObject(hbmp);
                    }
                    let _ = DeleteDC(mem_dc);
                }
            };

            draw_alpha(230);
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(1400) {
                if PREVIEW_GEN.load(Ordering::SeqCst) != gen {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            if PREVIEW_GEN.load(Ordering::SeqCst) == gen {
                for step in (0..=8).rev() {
                    if PREVIEW_GEN.load(Ordering::SeqCst) != gen {
                        break;
                    }
                    draw_alpha((step as f32 / 8.0 * 230.0) as u8);
                    std::thread::sleep(Duration::from_millis(45));
                }
            }

            for (hwnd, _, _, _) in hwnds {
                let _ = DestroyWindow(hwnd);
            }
            let _ = ReleaseDC(None, screen_dc);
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
