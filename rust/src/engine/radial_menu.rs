use crate::config::RadialMenuConfig;
use crate::engine::system_tools::{action_short_label, execute_system_action, SystemActionContext};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLEARTYPE_QUALITY, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DIB_RGB_COLORS, DrawTextW, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_BOLD, GetDC,
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, PeekMessageW,
    RegisterClassW, ShowWindow, TranslateMessage, UpdateLayeredWindow, PM_REMOVE, SW_SHOW,
    ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP, MSG,
};

#[derive(Clone, Copy)]
pub struct RadialThemeColors {
    pub bg: [u8; 3],
    pub accent: [u8; 3],
    pub text: [u8; 3],
    pub radius: f32,
}

static RADIAL_ACTIVE: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn radial_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn is_radial_menu_active() -> bool {
    RADIAL_ACTIVE.load(Ordering::Relaxed)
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

            let is_4 = cfg.slice_count == 4;
            let count = if is_4 { 4usize } else { 8usize };
            let slices_all = cfg.normalized_slices();
            let slice_indices: &[usize] = if is_4 {
                &[0, 2, 4, 6]
            } else {
                &[0, 1, 2, 3, 4, 5, 6, 7]
            };
            let dir_tags: &[&str] = if is_4 {
                &["N", "E", "S", "W"]
            } else {
                &["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
            };
            let key_vks: &[i32] = if is_4 {
                &[b'W' as i32, b'D' as i32, b'S' as i32, b'A' as i32]
            } else {
                &[
                    b'W' as i32,
                    b'E' as i32,
                    b'D' as i32,
                    b'C' as i32,
                    b'S' as i32,
                    b'Z' as i32,
                    b'A' as i32,
                    b'Q' as i32,
                ]
            };

            let r_outer = (cfg.wheel_radius as i32).clamp(140, 260);
            let r_inner = 44i32;
            let diam = (r_outer + 26) * 2;
            let cx = diam / 2;
            let cy = diam / 2;

            // Clamp origin to current monitor work area
            let pt_orig = POINT {
                x: origin_x,
                y: origin_y,
            };
            let hmon = MonitorFromPoint(pt_orig, MONITOR_DEFAULTTONEAREST);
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
                -11,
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
                -12,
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

            let mut msg = MSG::default();
            let mut last_hover: i32 = -99;
            let mut chosen_action: Option<String> = None;
            let wait_click_release = trigger_mouse_vk.is_none();
            let mut saw_lmb_down = false;
            std::thread::sleep(Duration::from_millis(60));

            loop {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                // Cancel on ESC or Right Click (when RMB isn't the hold trigger)
                if (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0 {
                    break;
                }
                if trigger_mouse_vk != Some(0x02) && (GetAsyncKeyState(0x02) as u16 & 0x8000) != 0 {
                    break;
                }

                let mut cur = POINT::default();
                let _ = GetCursorPos(&mut cur);
                let dx = (cur.x - screen_cx) as f32;
                let dy = (cur.y - screen_cy) as f32;
                let dist = (dx * dx + dy * dy).sqrt();

                let hovered: i32 = if dist <= r_inner as f32 {
                    -1 // Center hub
                } else {
                    let mut ang = dx.atan2(-dy).to_degrees();
                    if ang < 0.0 {
                        ang += 360.0;
                    }
                    let step = 360.0 / count as f32;
                    (((ang + step * 0.5) / step).floor() as i32) % count as i32
                };

                // Keyboard shortcut selection (WASD / QEZC)
                let mut key_picked = false;
                for (i, &vk) in key_vks.iter().enumerate() {
                    if (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 {
                        let act = slices_all[slice_indices[i]].clone();
                        if !act.is_empty() && !act.eq_ignore_ascii_case("None") {
                            chosen_action = Some(act);
                        }
                        key_picked = true;
                        break;
                    }
                }
                if key_picked {
                    break;
                }

                // Re-render only when hover changes
                if hovered != last_hover {
                    last_hover = hovered;
                    let pixels = std::slice::from_raw_parts_mut(
                        bits as *mut u8,
                        (diam * diam * 4) as usize,
                    );
                    let sharp = theme.radius < 0.5;
                    let step_deg = 360.0 / count as f32;

                    for y in 0..diam {
                        for x in 0..diam {
                            let px = (x - cx) as f32;
                            let py = (y - cy) as f32;
                            let d = if sharp {
                                px.abs().max(py.abs())
                            } else {
                                (px * px + py * py).sqrt()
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

                            let mut rgb = theme.bg;
                            let mut a = 248u8;
                            if d >= (r_outer - 2) as f32 {
                                rgb = theme.accent;
                            } else if d <= r_inner as f32 {
                                if d >= (r_inner - 2) as f32 {
                                    rgb = theme.accent;
                                } else if hovered == -1 {
                                    rgb = theme.accent;
                                }
                            } else if wedge == hovered {
                                // Subtle accent tint on hovered slice
                                rgb = [
                                    (theme.bg[0] as f32 * 0.72 + theme.accent[0] as f32 * 0.28)
                                        as u8,
                                    (theme.bg[1] as f32 * 0.72 + theme.accent[1] as f32 * 0.28)
                                        as u8,
                                    (theme.bg[2] as f32 * 0.72 + theme.accent[2] as f32 * 0.28)
                                        as u8,
                                ];
                            } else {
                                // Spoke dividers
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

                    // Draw slice labels via GDI
                    let r_nodes = (r_outer + r_inner) as f32 * 0.52;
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
                        let mut tag_w: Vec<u16> = dir_tags[i].encode_utf16().collect();
                        let mut tr = RECT {
                            left: nx - 38,
                            top: ny - 18,
                            right: nx + 38,
                            bottom: ny - 2,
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
                            left: nx - 46,
                            top: ny - 2,
                            right: nx + 46,
                            bottom: ny + 18,
                        };
                        let _ = DrawTextW(
                            mem_dc,
                            &mut lbl_w,
                            &mut lr,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                        SelectObject(mem_dc, old_f);
                        for ty in (ny - 20).max(0)..(ny + 20).min(diam) {
                            for tx in (nx - 48).max(0)..(nx + 48).min(diam) {
                                let ai = ((ty * diam + tx) * 4 + 3) as usize;
                                if pixels[ai] == 0 {
                                    pixels[ai] = 255;
                                }
                            }
                        }
                    }

                    // Center hub text
                    let old_f = SelectObject(mem_dc, font_sm);
                    let hub_txt = if cfg.center_action.trim().is_empty()
                        || cfg.center_action.eq_ignore_ascii_case("None")
                    {
                        "HOVER"
                    } else {
                        action_short_label(&cfg.center_action)
                    };
                    let _ = SetTextColor(
                        mem_dc,
                        if hovered == -1 {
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
                        top: cy - 12,
                        right: cx + r_inner - 4,
                        bottom: cy + 12,
                    };
                    let _ = DrawTextW(
                        mem_dc,
                        &mut hw,
                        &mut hr,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    SelectObject(mem_dc, old_f);
                    for ty in (cy - 14).max(0)..(cy + 14).min(diam) {
                        for tx in (cx - r_inner + 4).max(0)..(cx + r_inner - 4).min(diam) {
                            let ai = ((ty * diam + tx) * 4 + 3) as usize;
                            if pixels[ai] == 0 {
                                pixels[ai] = 255;
                            }
                        }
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
                }

                // Trigger release (mouse-button mode) or Left Click (keyboard/preview mode)
                if let Some(trig_vk) = trigger_mouse_vk {
                    if (GetAsyncKeyState(trig_vk) as u16 & 0x8000) == 0 {
                        if hovered >= 0 {
                            let act = slices_all[slice_indices[hovered as usize]].clone();
                            if !act.is_empty() && !act.eq_ignore_ascii_case("None") {
                                chosen_action = Some(act);
                            }
                        } else if hovered == -1 && !cfg.center_action.is_empty() {
                            chosen_action = Some(cfg.center_action.clone());
                        }
                        break;
                    }
                } else if wait_click_release {
                    let down = (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0;
                    if down {
                        saw_lmb_down = true;
                    } else if saw_lmb_down {
                        if hovered >= 0 {
                            let act = slices_all[slice_indices[hovered as usize]].clone();
                            if !act.is_empty() && !act.eq_ignore_ascii_case("None") {
                                chosen_action = Some(act);
                            }
                        } else if hovered == -1
                            && !cfg.center_action.trim().is_empty()
                            && !cfg.center_action.eq_ignore_ascii_case("None")
                        {
                            chosen_action = Some(cfg.center_action.clone());
                        }
                        break;
                    }
                }

                std::thread::sleep(Duration::from_millis(16));
            }

            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(font_sm);
            let _ = DeleteObject(font_lbl);
            let _ = DeleteObject(hbmp);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            let _ = DestroyWindow(hwnd);
            RADIAL_ACTIVE.store(false, Ordering::Relaxed);

            if let Some(act) = chosen_action {
                execute_system_action(&act, "Radial Menu", &ctx);
            }
        });
}
