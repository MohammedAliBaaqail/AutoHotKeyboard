#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ahk_core::config::AppConfig;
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

fn main() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let (asset_root, config_path) = AppConfig::find_config_path();
    let config = AppConfig::load(&config_path).unwrap_or_else(|e| {
        eprintln!("Warning: {e}; using defaults.");
        AppConfig::default()
    });

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AutoHotKeyboard")
        .with_decorations(false)
        .with_inner_size([1180.0, 740.0])
        .with_min_inner_size([880.0, 580.0]);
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
            )))
        }),
    );
}
