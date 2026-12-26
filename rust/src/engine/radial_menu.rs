use crate::config::RadialMenuConfig;
use crate::engine::system_tools::{action_short_label, execute_system_action, SystemActionContext};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC,
    GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLEARTYPE_QUALITY, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_BOLD,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, PeekMessageW,
    RegisterClassW, ShowWindow, TranslateMessage, UpdateLayeredWindow, MSG, PM_REMOVE, SW_SHOW,
    ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Clone, Copy)]
pub struct RadialThemeColors {
    pub bg: [u8; 3],
    pub accent: [u8; 3],
    pub text: [u8; 3],
    pub radius: f32,
}

static RADIAL_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Pending intercepted input pushed by the LL hooks while the radial menu is open.
/// Values: -1 = none, 0..=7 = slice key index, 100 = center (Space/Enter), 101 = LMB click, 102 = cancel (Esc/RMB).
static RADIAL_CMD: AtomicI32 = AtomicI32::new(-1);

pub fn is_radial_menu_active() -> bool {
    RADIAL_ACTIVE.load(Ordering::Relaxed)
}

/// Called by keyboard hook while radial menu is active. Returns `true` if swallowed.
pub fn handle_radial_kb_intercept(vk: u16, is_down: bool) -> bool {
    if !is_radial_menu_active() {
        return false;
    }
    let cmd = match vk {
        0x57 => Some(0), // W (N)
        0x45 => Some(1), // E (NE)
        0x44 => Some(2), // D (E)
        0x43 => Some(3), // C (SE)
        0x53 | 0x58 => Some(4), // S / X (S)
        0x5A => Some(5), // Z (SW)
        0x41 => Some(6), // A (W)
        0x51 => Some(7), // Q (NW)
        0x20 | 0x0D => Some(100), // Space / Enter -> Center Hub
        0x1B => Some(102), // Escape -> Cancel
        0x46 => Some(100), // F -> Center Hub alias
        _ => None,
    };
    if let Some(c) = cmd {
        if is_down {
            RADIAL_CMD.store(c, Ordering::Release);
        }
        return true;
    }
    false
}

/// Called by mouse hook while radial menu is active. Returns `true` if swallowed.
pub fn handle_radial_mouse_intercept(is_lmb: bool, is_rmb: bool, is_down: bool) -> bool {
    if !is_radial_menu_active() {
        return false;
    }
    if is_lmb {
        if is_down {
            RADIAL_CMD.store(101, Ordering::Release);
        }
        return true;
    }
    if is_rmb {
        if is_down {
            RADIAL_CMD.store(102, Ordering::Release);
        }
        return true;
    }
    false
}

unsafe extern "system" fn radial_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn key_idx_to_slice(key_idx: i32, is_4: bool) -> Option<usize> {
    if !is_4 {
        if (0..8).contains(&key_idx) {
            return Some(key_idx as usize);
        }
        return None;
    }
    match key_idx {
        0 => Some(0), // W -> N
        2 => Some(1), // D -> E
        4 => Some(2), // S/X -> S
        6 => Some(3), // A -> W
        _ => None,
    }
}

pub fn show_radial_menu(
    origin_x: i32,
    origin_y: i32,
    cfg: RadialMenuConfig,
    theme: RadialThemeColors,
    trigger_mouse_vk: Option<i32>,
    ctx: SystemActionContext,
) {
    if RADIAL_ACTIVE.swap(true, Ordering::Relaxed) {
        return;
    }
    RADIAL_CMD.store(-1, Ordering::Release);

    let _ = std::thread::Builder::new()
        .name("ahk-radial-menu".into())
        .spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let cls = w!("AutoHotKeyboardRadialWheel");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(radial_wnd_proc),
                hInstance: hinst,
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let pt_orig = POINT {
                x: origin_x,
                y: origin_y,
            };
            let hmon = MonitorFromPoint(pt_orig, MONITOR_DEFAULTTONEAREST);
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let scale = (dpi_x as f32 / 96.0).clamp(1.0, 3.0);

            let is_4 = cfg.slice_count == 4;
            let count = if is_4 { 4usize } else { 8usize };
            let slices_all = cfg.normalized_slices();
            let slice_indices: &[usize] = if is_4 {
                &[0, 2, 4, 6]
            } else {
                &[0, 1, 2, 3, 4, 5, 6, 7]
            };
            let key_hints: &[&str] = if is_4 {
                &["W", "D", "S", "A"]
            } else {
                &["W", "E", "D", "C", "S", "Z", "A", "Q"]
            };

            let r_outer = ((cfg.wheel_radius as f32).clamp(140.0, 260.0) * scale).round() as i32;
            let r_inner = (44.0 * scale).round() as i32;
            let hub_zone = (26.0 * scale).round() as f32;
            let outer_cancel = r_outer as f32 + 40.0 * scale;
            let pad = (24.0 * scale).round() as i32;
            let diam = (r_outer + pad) * 2;
            let cx = diam / 2;
            let cy = diam / 2;

            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (win_x, win_y) = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let x = (origin_x - cx).clamp(mi.rcWork.left, (mi.rcWork.right - diam).max(mi.rcWork.left));
                let y = (origin_y - cy).clamp(mi.rcWork.top, (mi.rcWork.bottom - diam).max(mi.rcWork.top));
                (x, y)
            } else {
                (origin_x - cx, origin_y - cy)
            };
            let screen_cx = win_x + cx;
            let screen_cy = win_y + cy;

            // Wait briefly for Space release if opened with a keyboard combo containing Space
            if trigger_mouse_vk.is_none() {
                let wait_start = Instant::now();
                while (GetAsyncKeyState(0x20) as u16 & 0x8000) != 0
                    && wait_start.elapsed() < Duration::from_millis(250)
                {
                    std::thread::sleep(Duration::from_millis(12));
                }
            }
            RADIAL_CMD.store(-1, Ordering::Release);

            let Ok(hwnd) = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                cls,
                w!("RadialMenu"),
                WS_POPUP,
                win_x,
                win_y,
                diam,
                diam,
                None,
                None,
                hinst,
                None,
            ) else {
                RADIAL_ACTIVE.store(false, Ordering::Relaxed);
                return;
            };
            let _ = ShowWindow(hwnd, SW_SHOW);

            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: diam,
                    biHeight: -diam,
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
                RADIAL_ACTIVE.store(false, Ordering::Relaxed);
                return;
            };
            let old_bmp = SelectObject(mem_dc, hbmp);
            let font_sm = CreateFontW(
                (-11.0 * scale).round() as i32,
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
            let font_lbl = CreateFontW(
                (-12.0 * scale).round() as i32,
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

            let lum = 0.299 * theme.bg[0] as f32
                + 0.587 * theme.bg[1] as f32
                + 0.114 * theme.bg[2] as f32;
            let border_rgb: [u8; 3] = if lum > 130.0 {
                [
                    theme.bg[0].saturating_sub(36),
                    theme.bg[1].saturating_sub(36),
                    theme.bg[2].saturating_sub(36),
                ]
            } else {
                [
                    theme.bg[0].saturating_add(40),
                    theme.bg[1].saturating_add(40),
                    theme.bg[2].saturating_add(40),
                ]
            };

            let render_frame = |hovered: i32| {
                let pixels = std::slice::from_raw_parts_mut(
                    bits as *mut u8,
                    (diam * diam * 4) as usize,
                );
                let sharp = theme.radius < 0.5;
                let step_deg = 360.0 / count as f32;
                let corner_r = if sharp {
                    0.0
                } else {
                    (theme.radius * 7.0 * scale).clamp(0.0, r_outer as f32)
                };

                for y in 0..diam {
                    for x in 0..diam {
                        let px = (x - cx) as f32;
                        let py = (y - cy) as f32;
                        let d = if corner_r >= r_outer as f32 - 1.0 {
                            (px * px + py * py).sqrt()
                        } else {
                            // Rounded-square SDF (supports sharp square at radius=0 and squircles!)
                            let h = r_outer as f32 - corner_r;
                            let qx = px.abs() - h;
                            let qy = py.abs() - h;
                            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                                + qx.max(qy).min(0.0)
                                + corner_r
                        };
                        let idx = ((y * diam + x) * 4) as usize;
                        if d > r_outer as f32 + 1.0 {
                            pixels[idx..idx + 4].fill(0);
                            continue;
                        }

                        let mut ang = px.atan2(-py).to_degrees();
                        if ang < 0.0 {
                            ang += 360.0;
                        }
                        let wedge = (((ang + step_deg * 0.5) / step_deg).floor() as i32)
                            % count as i32;
                        let r_dist = (px * px + py * py).sqrt();

                        let mut rgb = theme.bg;
                        let mut a = 248u8;
                        if d >= (r_outer as f32 - 2.0 * scale) {
                            rgb = theme.accent;
                        } else if r_dist <= r_inner as f32 {
                            if r_dist >= (r_inner as f32 - 2.0 * scale) {
                                rgb = theme.accent;
                            } else if hovered == -2 {
                                rgb = theme.accent;
                            } else if (r_dist - 10.0 * scale).abs() < 1.0 * scale
                                || (r_dist <= 3.0 * scale)
                            {
                                // Bull's-eye target crosshair in hub
                                rgb = theme.accent;
                            }
                        } else if wedge == hovered {
                            rgb = [
                                (theme.bg[0] as f32 * 0.70 + theme.accent[0] as f32 * 0.30) as u8,
                                (theme.bg[1] as f32 * 0.70 + theme.accent[1] as f32 * 0.30) as u8,
                                (theme.bg[2] as f32 * 0.70 + theme.accent[2] as f32 * 0.30) as u8,
                            ];
                        } else {
                            let rel = ((ang + step_deg * 0.5) % step_deg).abs();
                            if rel < 0.9 || rel > step_deg - 0.9 {
                                rgb = border_rgb;
                            }
                        }

                        if d > r_outer as f32 - 0.5 {
                            let cov = (r_outer as f32 + 1.0 - d).clamp(0.0, 1.0);
                            a = (cov * a as f32) as u8;
                        }
                        let af = a as f32 / 255.0;
                        pixels[idx] = (rgb[2] as f32 * af) as u8;
                        pixels[idx + 1] = (rgb[1] as f32 * af) as u8;
                        pixels[idx + 2] = (rgb[0] as f32 * af) as u8;
                        pixels[idx + 3] = a;
                    }
                }

                // Snapshot alpha before GDI text so exterior transparent pixels NEVER turn black!
                let pre_alpha: Vec<u8> = pixels.chunks_exact(4).map(|p| p[3]).collect();
                let pre_rgb: Vec<[u8; 3]> = pixels.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();

                let r_nodes = (r_outer + r_inner) as f32 * 0.54;
                for i in 0..count {
                    let ang_deg = i as f32 * step_deg;
                    let rad = ang_deg.to_radians();
                    let nx = cx + (rad.sin() * r_nodes) as i32;
                    let ny = cy - (rad.cos() * r_nodes) as i32;
                    let act_id = &slices_all[slice_indices[i]];
                    let short = action_short_label(act_id);
                    let is_h = hovered == i as i32;

                    let old_f = SelectObject(mem_dc, font_sm);
                    let _ = SetTextColor(
                        mem_dc,
                        if is_h {
                            COLORREF(0x00FFFFFF)
                        } else {
                            COLORREF(
                                (theme.accent[0] as u32)
                                    | ((theme.accent[1] as u32) << 8)
                                    | ((theme.accent[2] as u32) << 16),
                            )
                        },
                    );
                    let mut tag_w: Vec<u16> = key_hints[i].encode_utf16().collect();
                    let mut tr = RECT {
                        left: nx - (38.0 * scale) as i32,
                        top: ny - (18.0 * scale) as i32,
                        right: nx + (38.0 * scale) as i32,
                        bottom: ny - (2.0 * scale) as i32,
                    };
                    let _ = DrawTextW(
                        mem_dc,
                        &mut tag_w,
                        &mut tr,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );

                    SelectObject(mem_dc, font_lbl);
                    let _ = SetTextColor(
                        mem_dc,
                        COLORREF(
                            (theme.text[0] as u32)
                                | ((theme.text[1] as u32) << 8)
                                | ((theme.text[2] as u32) << 16),
                        ),
                    );
                    let mut lbl_w: Vec<u16> = short.encode_utf16().collect();
                    let mut lr = RECT {
                        left: nx - (46.0 * scale) as i32,
                        top: ny - (2.0 * scale) as i32,
                        right: nx + (46.0 * scale) as i32,
                        bottom: ny + (18.0 * scale) as i32,
                    };
                    let _ = DrawTextW(
                        mem_dc,
                        &mut lbl_w,
                        &mut lr,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    SelectObject(mem_dc, old_f);
                }

                // Dynamic Center Hub readout: hovered slice name, center action, or DISMISS
                let hub_txt: String = if hovered >= 0 && (hovered as usize) < count {
                    action_short_label(&slices_all[slice_indices[hovered as usize]]).to_string()
                } else if hovered == -2 {
                    if cfg.center_action.trim().is_empty()
                        || cfg.center_action.eq_ignore_ascii_case("none")
                    {
                        "DISMISS".to_string()
                    } else {
                        action_short_label(&cfg.center_action).to_string()
                    }
                } else if cfg.center_action.trim().is_empty()
                    || cfg.center_action.eq_ignore_ascii_case("none")
                {
                    "WASD".to_string()
                } else {
                    "SPACE".to_string()
                };

                let old_f = SelectObject(mem_dc, font_sm);
                let _ = SetTextColor(
                    mem_dc,
                    if hovered == -2 {
                        COLORREF(0x00FFFFFF)
                    } else {
                        COLORREF(
                            (theme.accent[0] as u32)
                                | ((theme.accent[1] as u32) << 8)
                                | ((theme.accent[2] as u32) << 16),
                        )
                    },
                );
                let mut hw: Vec<u16> = hub_txt.encode_utf16().collect();
                let mut hr = RECT {
                    left: cx - r_inner + 4,
                    top: cy - (12.0 * scale) as i32,
                    right: cx + r_inner - 4,
                    bottom: cy + (12.0 * scale) as i32,
                };
                let _ = DrawTextW(
                    mem_dc,
                    &mut hw,
                    &mut hr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(mem_dc, old_f);

                // Restore alpha ONLY on pixels actually painted by GDI text inside the shape.
                for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
                    if pre_alpha[i] == 0 {
                        px[3] = 0;
                        continue;
                    }
                    let changed = px[0] != pre_rgb[i][0]
                        || px[1] != pre_rgb[i][1]
                        || px[2] != pre_rgb[i][2];
                    px[3] = if changed { 255 } else { pre_alpha[i] };
                }

                let pt_dst = POINT { x: win_x, y: win_y };
                let sz = SIZE { cx: diam, cy: diam };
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
            };

            let mut msg = MSG::default();
            let mut last_hover: i32 = -99;
            let mut chosen_action: Option<String> = None;
            let mut flash_slice: Option<i32> = None;
            let start_instant = Instant::now();
            let mut init_cur = POINT::default();
            let _ = GetCursorPos(&mut init_cur);
            let mut cursor_moved = false;

            loop {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let mut cur = POINT::default();
                let _ = GetCursorPos(&mut cur);
                if (cur.x - init_cur.x).abs() > 4 || (cur.y - init_cur.y).abs() > 4 {
                    cursor_moved = true;
                }
                let dx = (cur.x - screen_cx) as f32;
                let dy = (cur.y - screen_cy) as f32;
                let dist = (dx * dx + dy * dy).sqrt();

                // 3-zone hit testing: hub (-2), slice ring (0..count), outside (-1 = cancel)
                let hovered: i32 = if !cursor_moved {
                    -2
                } else if dist <= hub_zone {
                    -2
                } else if dist > outer_cancel {
                    -1
                } else {
                    let mut ang = dx.atan2(-dy).to_degrees();
                    if ang < 0.0 {
                        ang += 360.0;
                    }
                    let step = 360.0 / count as f32;
                    (((ang + step * 0.5) / step).floor() as i32) % count as i32
                };

                // Process intercepted keyboard / mouse commands (zero leak to active app!)
                let cmd = RADIAL_CMD.swap(-1, Ordering::AcqRel);
                if cmd == 102 {
                    break;
                } else if cmd == 100 {
                    if !cfg.center_action.trim().is_empty()
                        && !cfg.center_action.eq_ignore_ascii_case("none")
                    {
                        chosen_action = Some(cfg.center_action.clone());
                        flash_slice = Some(-2);
                    }
                    break;
                } else if cmd == 101 {
                    // Left click selects hovered slice or hub, cancels outside
                    if hovered >= 0 {
                        let act = slices_all[slice_indices[hovered as usize]].clone();
                        if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
                            chosen_action = Some(act);
                            flash_slice = Some(hovered);
                        }
                    } else if hovered == -2
                        && !cfg.center_action.trim().is_empty()
                        && !cfg.center_action.eq_ignore_ascii_case("none")
                    {
                        chosen_action = Some(cfg.center_action.clone());
                        flash_slice = Some(-2);
                    }
                    break;
                } else if (0..8).contains(&cmd) {
                    if let Some(si) = key_idx_to_slice(cmd, is_4) {
                        let act = slices_all[slice_indices[si]].clone();
                        if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
                            chosen_action = Some(act);
                            flash_slice = Some(si as i32);
                        }
                        break;
                    }
                }

                if hovered != last_hover {
                    last_hover = hovered;
                    render_frame(hovered);
                }

                // Trigger release confirmation after 150ms hold grace period
                if let Some(trig_vk) = trigger_mouse_vk {
                    if start_instant.elapsed() > Duration::from_millis(150)
                        && (GetAsyncKeyState(trig_vk) as u16 & 0x8000) == 0
                    {
                        if hovered >= 0 {
                            let act = slices_all[slice_indices[hovered as usize]].clone();
                            if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
                                chosen_action = Some(act);
                                flash_slice = Some(hovered);
                            }
                        } else if hovered == -2
                            && !cfg.center_action.trim().is_empty()
                            && !cfg.center_action.eq_ignore_ascii_case("none")
                        {
                            chosen_action = Some(cfg.center_action.clone());
                            flash_slice = Some(-2);
                        }
                        break;
                    }
                }

                std::thread::sleep(Duration::from_millis(16));
            }

            if let Some(fs) = flash_slice {
                render_frame(fs);
                std::thread::sleep(Duration::from_millis(40));
            }

            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(font_sm);
            let _ = DeleteObject(font_lbl);
            let _ = DeleteObject(hbmp);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            let _ = DestroyWindow(hwnd);
            RADIAL_ACTIVE.store(false, Ordering::Relaxed);
            RADIAL_CMD.store(-1, Ordering::Release);

            if let Some(act) = chosen_action {
                execute_system_action(&act, "Radial Menu", &ctx);
            }
        });
}
