use crate::config::{AutoClickerConfig, MouseRecordedEvent, MouseScriptItem};
use crate::engine::keys::{name_from_vk, parse_hotkey};
use crate::engine::sender::{
    move_mouse_abs, play_beep_async, send_mouse_action, send_vk_down, send_vk_tap, send_vk_up,
    MouseClickAction, TimePeriodGuard,
};
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetForegroundWindow,
    GetWindowRect, RegisterClassW, ShowWindow, UpdateLayeredWindow, SW_SHOW, ULW_ALPHA, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Default)]
struct RecorderBuf {
    events: Vec<MouseRecordedEvent>,
    last_time: Option<Instant>,
    last_x: i32,
    last_y: i32,
    record_keys: bool,
    own_window_rect: Option<(i32, i32, i32, i32)>,
}

static RECORDING_ACTIVE: AtomicBool = AtomicBool::new(false);
static RECORDING_HOOK_MODE: AtomicBool = AtomicBool::new(true);
static COUNTDOWN_ACTIVE: AtomicBool = AtomicBool::new(false);
static COUNTDOWN_CANCEL: AtomicBool = AtomicBool::new(false);
static PLAYBACK_ACTIVE: AtomicBool = AtomicBool::new(false);
static PLAYBACK_STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE_SCRIPT_ID: Mutex<Option<String>> = Mutex::new(None);
static RECORDER_BUF: Mutex<Option<RecorderBuf>> = Mutex::new(None);
static POLL_GEN: AtomicU64 = AtomicU64::new(0);
static UI_CTX: Mutex<Option<egui::Context>> = Mutex::new(None);

pub fn set_ui_context(ctx: egui::Context) {
    *UI_CTX.lock() = Some(ctx);
}

fn wake_ui() {
    if let Some(ctx) = UI_CTX.lock().as_ref() {
        ctx.request_repaint();
    }
}

pub fn is_mouse_recording() -> bool {
    RECORDING_ACTIVE.load(Ordering::Relaxed)
}

pub fn is_mouse_recording_hook() -> bool {
    RECORDING_ACTIVE.load(Ordering::Relaxed) && RECORDING_HOOK_MODE.load(Ordering::Relaxed)
}

pub fn is_mouse_playing() -> bool {
    PLAYBACK_ACTIVE.load(Ordering::Relaxed)
}

pub fn is_mouse_countdown_active() -> bool {
    COUNTDOWN_ACTIVE.load(Ordering::Relaxed)
}

pub fn active_mouse_script_id() -> Option<String> {
    ACTIVE_SCRIPT_ID.lock().clone()
}

pub fn stop_all_mouse_studio(event_tx: Option<&Sender<EngineEvent>>) {
    COUNTDOWN_CANCEL.store(true, Ordering::Relaxed);
    PLAYBACK_STOP.store(true, Ordering::Relaxed);
    if RECORDING_ACTIVE.swap(false, Ordering::Relaxed) {
        POLL_GEN.fetch_add(1, Ordering::Relaxed);
        if let Some(tx) = event_tx {
            finalize_recording(tx);
        }
    }
    if let Some(tx) = event_tx {
        emit_state(tx);
    }
}

fn emit_state(tx: &Sender<EngineEvent>) {
    let _ = tx.send(EngineEvent::MouseStudioState {
        recording: is_mouse_recording(),
        playing: is_mouse_playing(),
        active_script_id: active_mouse_script_id(),
    });
    wake_ui();
}

/// Called by `WH_MOUSE_LL` when hook recording is active.
pub fn record_hook_mouse_event(event_type: &str, btn: &str, x: i32, y: i32) {
    if !is_mouse_recording_hook() {
        return;
    }
    let mut guard = RECORDER_BUF.lock();
    let Some(buf) = guard.as_mut() else { return };
    let now = Instant::now();
    let dt = buf
        .last_time
        .map(|p| now.duration_since(p).as_millis().min(30_000) as u32)
        .unwrap_or(0);
    if event_type == "m" && dt < 4 && (x - buf.last_x).abs() < 2 && (y - buf.last_y).abs() < 2 {
        return;
    }
    buf.last_time = Some(now);
    buf.last_x = x;
    buf.last_y = y;
    buf.events.push(MouseRecordedEvent {
        t: event_type.to_string(),
        dt,
        x,
        y,
        btn: btn.to_string(),
        key: String::new(),
        action: String::new(),
    });
}

/// Called by `WH_KEYBOARD_LL` when recording with `record_keys` enabled.
pub fn record_hook_key_event(vk: u16, is_down: bool) {
    if !is_mouse_recording() {
        return;
    }
    let mut guard = RECORDER_BUF.lock();
    let Some(buf) = guard.as_mut() else { return };
    if !buf.record_keys {
        return;
    }
    let now = Instant::now();
    let dt = buf
        .last_time
        .map(|p| now.duration_since(p).as_millis().min(30_000) as u32)
        .unwrap_or(0);
    buf.last_time = Some(now);
    buf.events.push(MouseRecordedEvent {
        t: "k".to_string(),
        dt,
        x: 0,
        y: 0,
        btn: String::new(),
        key: name_from_vk(vk),
        action: if is_down { "Down" } else { "Up" }.to_string(),
    });
}

unsafe extern "system" fn osd_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn show_countdown_osd(label: &str, seconds: u32, accent_rgb: [u8; 3]) -> bool {
    if seconds == 0 {
        return true;
    }
    COUNTDOWN_ACTIVE.store(true, Ordering::Relaxed);
    COUNTDOWN_CANCEL.store(false, Ordering::Relaxed);

    let ok = unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = w!("AutoHotKeyboardMouseCountdown");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(osd_wnd_proc),
            hInstance: hinst,
            lpszClassName: cls,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let w = 220i32;
        let h = 60i32;
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (wx, wy) = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            (
                mi.rcWork.left + (mi.rcWork.right - mi.rcWork.left - w) / 2,
                mi.rcWork.top + 38,
            )
        } else {
            (400, 40)
        };

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW,
            cls,
            w!("MouseCountdown"),
            WS_POPUP,
            wx,
            wy,
            w,
            h,
            None,
            None,
            hinst,
            None,
        ) else {
            COUNTDOWN_ACTIVE.store(false, Ordering::Relaxed);
            return !COUNTDOWN_CANCEL.load(Ordering::Relaxed);
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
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
            COUNTDOWN_ACTIVE.store(false, Ordering::Relaxed);
            return !COUNTDOWN_CANCEL.load(Ordering::Relaxed);
        };
        let old_bmp = SelectObject(mem_dc, hbmp);
        let font = CreateFontW(
            -22,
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
        let old_font = SelectObject(mem_dc, font);
        let _ = SetBkMode(mem_dc, TRANSPARENT);
        let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));

        let mut completed = true;
        for rem in (1..=seconds).rev() {
            if COUNTDOWN_CANCEL.load(Ordering::Relaxed) {
                completed = false;
                break;
            }
            let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let border = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
                    let i = ((y * w + x) * 4) as usize;
                    if border {
                        px[i] = accent_rgb[2];
                        px[i + 1] = accent_rgb[1];
                        px[i + 2] = accent_rgb[0];
                        px[i + 3] = 250;
                    } else {
                        px[i] = 28;
                        px[i + 1] = 26;
                        px[i + 2] = 24;
                        px[i + 3] = 238;
                    }
                }
            }
            let txt = format!("{label} in {rem}...");
            let mut wide: Vec<u16> = txt.encode_utf16().collect();
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            let _ = DrawTextW(
                mem_dc,
                &mut wide,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            for i in 0..(w * h) as usize {
                let p = &mut px[i * 4..i * 4 + 4];
                if p[3] == 0 {
                    p[3] = 255;
                }
            }
            let pt_dst = POINT { x: wx, y: wy };
            let sz = SIZE { cx: w, cy: h };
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
            play_beep_async(780, 45);

            for _ in 0..40 {
                if COUNTDOWN_CANCEL.load(Ordering::Relaxed) {
                    completed = false;
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            if !completed {
                break;
            }
        }

        SelectObject(mem_dc, old_font);
        let _ = DeleteObject(font);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        let _ = DestroyWindow(hwnd);
        completed
    };

    COUNTDOWN_ACTIVE.store(false, Ordering::Relaxed);
    ok
}

pub fn toggle_recording(cfg: &AutoClickerConfig, accent_rgb: [u8; 3], event_tx: Sender<EngineEvent>) {
    if COUNTDOWN_ACTIVE.load(Ordering::Relaxed) {
        COUNTDOWN_CANCEL.store(true, Ordering::Relaxed);
        return;
    }
    if RECORDING_ACTIVE.load(Ordering::Relaxed) {
        RECORDING_ACTIVE.store(false, Ordering::Relaxed);
        POLL_GEN.fetch_add(1, Ordering::Relaxed);
        finalize_recording(&event_tx);
        emit_state(&event_tx);
        return;
    }
    if PLAYBACK_ACTIVE.load(Ordering::Relaxed) {
        PLAYBACK_STOP.store(true, Ordering::Relaxed);
        emit_state(&event_tx);
        return;
    }

    let technique = cfg.record_technique.clone();
    let poll_ms = cfg.polling_rate.clamp(10, 100);
    let rec_keys = cfg.is_record_keys();
    let countdown = cfg.record_countdown.min(10);
    let own_rect = crate::engine::window_monitor::find_main_window_hwnd(std::process::id()).and_then(|h| unsafe {
        let mut rc = RECT::default();
        GetWindowRect(h, &mut rc).ok().map(|_| (rc.left, rc.top, rc.right, rc.bottom))
    });

    let _ = std::thread::Builder::new()
        .name("ahk-mouse-rec".into())
        .spawn(move || {
            if countdown > 0 {
                if !show_countdown_osd("Recording", countdown, accent_rgb) {
                    let _ = event_tx.send(EngineEvent::StatusToast("Recording cancelled".into()));
                    wake_ui();
                    return;
                }
            } else {
                // Allow the UI RECORD PATH button click/release to finish before arming capture
                std::thread::sleep(Duration::from_millis(80));
            }
            let use_hook = !technique.eq_ignore_ascii_case("polling");
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            *RECORDER_BUF.lock() = Some(RecorderBuf {
                events: vec![MouseRecordedEvent {
                    t: "m".into(),
                    dt: 0,
                    x: pt.x,
                    y: pt.y,
                    btn: String::new(),
                    key: String::new(),
                    action: String::new(),
                }],
                last_time: Some(Instant::now()),
                last_x: pt.x,
                last_y: pt.y,
                record_keys: rec_keys,
                own_window_rect: own_rect,
            });
            RECORDING_HOOK_MODE.store(use_hook, Ordering::Relaxed);
            RECORDING_ACTIVE.store(true, Ordering::Relaxed);
            play_beep_async(1050, 75);
            let _ = event_tx.send(EngineEvent::StatusToast("Mouse path recording started".into()));
            emit_state(&event_tx);

            if !use_hook {
                let my_gen = POLL_GEN.fetch_add(1, Ordering::Relaxed) + 1;
                let _tp = TimePeriodGuard::new(1);
                const BTN_VKS: [(i32, &str); 5] = [
                    (0x01, "Left"),
                    (0x02, "Right"),
                    (0x04, "Middle"),
                    (0x05, "XButton1"),
                    (0x06, "XButton2"),
                ];
                let mut prev_btns = [false; 5];
                for (idx, &(vk, _)) in BTN_VKS.iter().enumerate() {
                    prev_btns[idx] = unsafe {
                        (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16
                            & 0x8000)
                            != 0
                    };
                }
                while RECORDING_ACTIVE.load(Ordering::Relaxed)
                    && POLL_GEN.load(Ordering::Relaxed) == my_gen
                {
                    let mut p = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut p);
                    }
                    {
                        let mut guard = RECORDER_BUF.lock();
                        if let Some(buf) = guard.as_mut() {
                            let now = Instant::now();
                            let dt = buf
                                .last_time
                                .map(|t| now.duration_since(t).as_millis().min(30_000) as u32)
                                .unwrap_or(0);
                            if p.x != buf.last_x || p.y != buf.last_y {
                                buf.last_time = Some(now);
                                buf.last_x = p.x;
                                buf.last_y = p.y;
                                buf.events.push(MouseRecordedEvent {
                                    t: "m".into(),
                                    dt,
                                    x: p.x,
                                    y: p.y,
                                    btn: String::new(),
                                    key: String::new(),
                                    action: String::new(),
                                });
                            }
                            for (idx, &(vk, name)) in BTN_VKS.iter().enumerate() {
                                let down = unsafe {
                                    (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000) != 0
                                };
                                if down != prev_btns[idx] {
                                    prev_btns[idx] = down;
                                    let now2 = Instant::now();
                                    let dt2 = buf
                                        .last_time
                                        .map(|t| now2.duration_since(t).as_millis().min(30_000) as u32)
                                        .unwrap_or(0);
                                    buf.last_time = Some(now2);
                                    buf.events.push(MouseRecordedEvent {
                                        t: if down { "d" } else { "u" }.into(),
                                        dt: dt2,
                                        x: p.x,
                                        y: p.y,
                                        btn: name.into(),
                                        key: String::new(),
                                        action: String::new(),
                                    });
                                }
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(poll_ms as u64));
                }
            }
        });
}

fn finalize_recording(event_tx: &Sender<EngineEvent>) {
    let mut events = Vec::new();
    let own_rect;
    if let Some(buf) = RECORDER_BUF.lock().take() {
        events = buf.events;
        own_rect = buf.own_window_rect;
    } else {
        own_rect = None;
    }

    // Trim trailing stray stop-click if it landed inside AutoHotKeyboard's window rect
    if let Some((l, t, r, b)) = own_rect {
        while let Some(last) = events.last() {
            if matches!(last.t.as_str(), "d" | "u")
                && last.x >= l
                && last.x <= r
                && last.y >= t
                && last.y <= b
            {
                events.pop();
            } else {
                break;
            }
        }
    }

    let count = events.len();
    play_beep_async(550, 75);
    let _ = event_tx.send(EngineEvent::MousePathUpdated(events));
    let _ = event_tx.send(EngineEvent::StatusToast(format!(
        "Recorded {count} path event(s)"
    )));
    wake_ui();
}

#[derive(Clone)]
pub struct PlaybackParams {
    pub events: Vec<MouseRecordedEvent>,
    pub speed: f32,
    pub origin_mode: String,
    pub repeat_count: u32,
    pub infinite: bool,
    pub clicks_only: bool,
    pub humanize: bool,
    pub emergency_stop: bool,
    pub countdown: u32,
    pub script_id: Option<String>,
    pub accent_rgb: [u8; 3],
}

pub fn play_mouse_events(params: PlaybackParams, event_tx: Sender<EngineEvent>) {
    if params.events.is_empty() {
        let _ = event_tx.send(EngineEvent::StatusToast("No recorded mouse path to play".into()));
        return;
    }
    if COUNTDOWN_ACTIVE.load(Ordering::Relaxed) {
        COUNTDOWN_CANCEL.store(true, Ordering::Relaxed);
        return;
    }
    if PLAYBACK_ACTIVE.load(Ordering::Relaxed) {
        PLAYBACK_STOP.store(true, Ordering::Relaxed);
        return;
    }

    let _ = std::thread::Builder::new()
        .name("ahk-mouse-play".into())
        .spawn(move || {
            if !show_countdown_osd("Playback", params.countdown.min(60), params.accent_rgb) {
                let _ = event_tx.send(EngineEvent::StatusToast("Playback cancelled".into()));
                return;
            }
            PLAYBACK_STOP.store(false, Ordering::Relaxed);
            PLAYBACK_ACTIVE.store(true, Ordering::Relaxed);
            *ACTIVE_SCRIPT_ID.lock() = params.script_id.clone();
            emit_state(&event_tx);
            play_beep_async(1000, 60);

            let _tp = TimePeriodGuard::new(1);
            let speed = params.speed.clamp(0.1, 100.0) as f64;
            let origin = params.origin_mode.to_ascii_lowercase();
            let first_pt = params
                .events
                .iter()
                .find(|e| e.t != "k")
                .map(|e| (e.x, e.y))
                .unwrap_or((0, 0));

            let (off_x, off_y) = if origin == "relative" {
                let mut cur = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut cur);
                }
                (cur.x - first_pt.0, cur.y - first_pt.1)
            } else if origin == "window" {
                let mut wx = 0i32;
                let mut wy = 0i32;
                unsafe {
                    let fg = GetForegroundWindow();
                    if !fg.0.is_null() {
                        let mut rc = RECT::default();
                        if GetWindowRect(fg, &mut rc).is_ok() {
                            wx = rc.left;
                            wy = rc.top;
                        }
                    }
                }
                (wx, wy)
            } else {
                (0, 0)
            };

            let mut held_buttons: HashSet<String> = HashSet::new();
            let mut held_keys: HashSet<u16> = HashSet::new();
            let mut last_synth_pos: Option<(i32, i32)> = None;
            let mut rng_state: u64 = 0x9E37_79B9_7F4A_7C15 ^ std::process::id() as u64;
            let mut next_rand = || -> f64 {
                rng_state = rng_state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((rng_state >> 33) as f64) / (u32::MAX as f64)
            };

            let total_loops = if params.infinite {
                u32::MAX
            } else {
                params.repeat_count.max(1)
            };

            'outer: for _loop_idx in 0..total_loops {
                let mut delay_accum: f64 = 0.0;
                for ev in &params.events {
                    if PLAYBACK_STOP.load(Ordering::Relaxed) {
                        break 'outer;
                    }

                    // Emergency hand-move stop
                    if params.emergency_stop {
                        if let Some((lx, ly)) = last_synth_pos {
                            let mut cur = POINT::default();
                            unsafe {
                                let _ = GetCursorPos(&mut cur);
                            }
                            if (cur.x - lx).abs() > 20 || (cur.y - ly).abs() > 20 {
                                let _ = event_tx.send(EngineEvent::StatusToast(
                                    "Playback aborted (mouse moved)".into(),
                                ));
                                break 'outer;
                            }
                        }
                    }

                    // Skip non-drag moves in Clicks-Only mode
                    if params.clicks_only && ev.t == "m" && held_buttons.is_empty() {
                        continue;
                    }

                    let mut scaled_dt = (ev.dt as f64) / speed;
                    if params.humanize && scaled_dt > 4.0 {
                        let jitter = 0.85 + next_rand() * 0.30;
                        scaled_dt *= jitter;
                    }
                    delay_accum += scaled_dt;
                    let sleep_ms = delay_accum.floor() as u64;
                    if sleep_ms > 0 {
                        delay_accum -= sleep_ms as f64;
                        let mut left = sleep_ms;
                        while left > 0 {
                            if PLAYBACK_STOP.load(Ordering::Relaxed) {
                                break 'outer;
                            }
                            let chunk = left.min(15);
                            std::thread::sleep(Duration::from_millis(chunk));
                            left -= chunk;
                        }
                    }

                    match ev.t.as_str() {
                        "m" => {
                            let (jx, jy) = if params.humanize {
                                (((next_rand() * 3.0) as i32) - 1, ((next_rand() * 3.0) as i32) - 1)
                            } else {
                                (0, 0)
                            };
                            let tx = ev.x + off_x + jx;
                            let ty = ev.y + off_y + jy;
                            move_mouse_abs(tx, ty);
                            last_synth_pos = Some((tx, ty));
                        }
                        "d" => {
                            let tx = ev.x + off_x;
                            let ty = ev.y + off_y;
                            move_mouse_abs(tx, ty);
                            last_synth_pos = Some((tx, ty));
                            let b = if ev.btn.is_empty() { "Left" } else { &ev.btn };
                            send_mouse_action(b, MouseClickAction::Down);
                            held_buttons.insert(b.to_string());
                        }
                        "u" => {
                            let tx = ev.x + off_x;
                            let ty = ev.y + off_y;
                            move_mouse_abs(tx, ty);
                            last_synth_pos = Some((tx, ty));
                            let b = if ev.btn.is_empty() { "Left" } else { &ev.btn };
                            send_mouse_action(b, MouseClickAction::Up);
                            held_buttons.remove(b);
                        }
                        "w" => {
                            let b = if ev.btn.is_empty() { "WheelUp" } else { &ev.btn };
                            send_mouse_action(b, MouseClickAction::Click);
                        }
                        "k" => {
                            if let Some(spec) = parse_hotkey(&ev.key) {
                                if ev.action.eq_ignore_ascii_case("Down") {
                                    send_vk_down(spec.vk);
                                    held_keys.insert(spec.vk);
                                } else if ev.action.eq_ignore_ascii_case("Up") {
                                    send_vk_up(spec.vk);
                                    held_keys.remove(&spec.vk);
                                } else {
                                    send_vk_tap(spec.vk);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }

            // Safety release of any still-held buttons or keys
            for b in held_buttons {
                send_mouse_action(&b, MouseClickAction::Up);
            }
            for vk in held_keys {
                send_vk_up(vk);
            }

            PLAYBACK_ACTIVE.store(false, Ordering::Relaxed);
            PLAYBACK_STOP.store(false, Ordering::Relaxed);
            *ACTIVE_SCRIPT_ID.lock() = None;
            play_beep_async(520, 55);
            emit_state(&event_tx);
        });
}

pub fn play_mouse_script_item(
    item: &MouseScriptItem,
    accent_rgb: [u8; 3],
    event_tx: Sender<EngineEvent>,
) {
    play_mouse_events(
        PlaybackParams {
            events: item.events.clone(),
            speed: item.speed,
            origin_mode: item.origin_mode.clone(),
            repeat_count: item.repeat_count,
            infinite: item.is_infinite(),
            clicks_only: item.is_clicks_only(),
            humanize: item.is_humanize(),
            emergency_stop: item.is_emergency_stop(),
            countdown: item.countdown,
            script_id: Some(item.id.clone()),
            accent_rgb,
        },
        event_tx,
    );
}
