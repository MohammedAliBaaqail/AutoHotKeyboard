#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ahk_core::config::AppConfig;
use ahk_core::engine::tray_osd::append_debug_log;
use ahk_core::ui::AutoHotKeyboardApp;
use std::sync::Arc;

fn load_app_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/app-icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(Arc::new(egui::IconData {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    }))
}

#[cfg(windows)]
fn ensure_single_instance() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WPARAM};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW, WM_USER,
    };

    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\AutoHotKeyboard_SingleInstance_v2")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(None, w!("AutoHotKeyboard")) {
                if !hwnd.0.is_null() {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = PostMessageW(hwnd, WM_USER + 101, WPARAM(0), LPARAM(0));
                }
            }
            return None;
        }
        Some(mutex)
    }
}

#[cfg(windows)]
fn compute_initial_viewport(config: &AppConfig) -> ([f32; 2], Option<[f32; 2]>, bool) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    let mut wa = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut wa as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let work_w = (wa.right - wa.left).max(960) as f32;
    let work_h = (wa.bottom - wa.top).max(640) as f32;

    let def_w = (work_w * 0.70).clamp(720.0, work_w);
    let def_h = (work_h * 0.75).clamp(520.0, work_h);

    let w = config
        .window
        .width
        .map(|v| (v as f32).clamp(720.0, work_w.max(720.0)))
        .unwrap_or(def_w);
    let h = config
        .window
        .height
        .map(|v| (v as f32).clamp(520.0, work_h.max(520.0)))
        .unwrap_or(def_h);

    let pos = match (config.window.x, config.window.y) {
        (Some(x), Some(y)) => {
            let cx = x.clamp(wa.left - (w as i32) / 2, wa.right - 120);
            let cy = y.clamp(wa.top, wa.bottom - 80);
            Some([cx as f32, cy as f32])
        }
        _ => None,
    };

    (
        [w, h],
        pos,
        config.window.maximized(),
    )
}

fn main() {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("AutoHotKeyboard.Engine.v2"));
    }

    let start_minimized = std::env::args().any(|a| a.eq_ignore_ascii_case("--minimized"));

    #[cfg(windows)]
    let _single_instance_guard = match ensure_single_instance() {
        Some(h) => h,
        None => return,
    };

    let (asset_root, config_path) = AppConfig::find_config_path();
    let log_path = AppConfig::debug_log_path(&config_path);
    {
        let lp = log_path.clone();
        std::panic::set_hook(Box::new(move |info| {
            append_debug_log(&lp, &format!("[PANIC] {info}"));
        }));
    }

    let config = AppConfig::load(&config_path).unwrap_or_else(|e| {
        append_debug_log(&log_path, &format!("[WARN] Config load failed: {e}; using defaults."));
        AppConfig::default()
    });

    let (init_size, init_pos, init_max) = compute_initial_viewport(&config);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AutoHotKeyboard")
        .with_decorations(false)
        .with_inner_size(init_size)
        .with_min_inner_size([720.0, 520.0])
        .with_visible(!start_minimized);
    if let Some(p) = init_pos {
        viewport = viewport.with_position(p);
    }
    if init_max && !start_minimized {
        viewport = viewport.with_maximized(true);
    }
    if let Some(ico) = load_app_icon() {
        viewport = viewport.with_icon(ico);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "AutoHotKeyboard",
        options,
        Box::new(move |cc| {
            Ok(Box::new(AutoHotKeyboardApp::new(
                cc,
                config,
                config_path,
                asset_root,
                start_minimized,
                log_path,
            )))
        }),
    );
}
