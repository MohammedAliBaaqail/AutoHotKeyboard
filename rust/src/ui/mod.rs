pub mod app_launcher;
pub mod auto_clicker;
pub mod folder_creator;
pub mod gestures_corners;
pub mod key_remapper;
pub mod macro_recorder;
pub mod options_modal;
pub mod profiles_modal;
pub mod radial_menu;
pub mod screen_scanner;
pub mod system_tools;
pub mod text_expander;
pub mod theme_studio;
pub mod widgets;

use crate::config::{AppConfig, FolderCreatorItem, MacroStep};
use crate::engine::icons::ensure_all_profile_icons;
use crate::engine::screen_scanner::capture_screen_snip_png;
use crate::engine::system_tools::ColorPickerTarget;
use crate::engine::{AutomationEngine, EngineEvent};
use crate::theme::neu::{
    draw_accent_glow, draw_neu_inset, draw_neu_outset, neu_button, neu_icon_button,
    neu_text_input, neu_toggle_switch, NeuElevation,
};
use crate::theme::{apply_egui_visuals, install_fonts, parse_hex, with_alpha, NeuTheme};
use app_launcher::{render_app_launcher, AppLauncherAction, AppLauncherUiState};
use auto_clicker::{render_auto_clicker, AutoClickerAction, AutoClickerUiState};
use egui::{
    viewport::ResizeDirection, Align2, Color32, ColorImage, Context, CornerRadius, CursorIcon,
    FontId, Key, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand,
};
use folder_creator::{render_folder_creator, FolderCreatorAction, FolderCreatorUiState};
use gestures_corners::{render_gestures_corners, GesturesCornersAction};
use key_remapper::{render_key_remapper, KeyRemapperAction, KeyRemapperUiState, RemapCaptureTarget};
use macro_recorder::{render_macro_recorder, MacroRecorderAction, MacroRecorderUiState};
use options_modal::{render_options_modal, OptionsModalAction};
use profiles_modal::{
    render_create_profile, render_profile_settings, CreateProfileState, ProfileModalAction,
    ProfileSettingsState,
};
use radial_menu::{render_radial_menu, RadialMenuAction, RadialMenuUiState};
use screen_scanner::{render_screen_scanner, ScreenScannerAction, ScreenScannerUiState};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use system_tools::{render_system_tools, SysToolHotkeyField, SystemToolsAction, SystemToolsUiState};
use text_expander::{render_text_expander, TextExpanderAction, TextExpanderUiState};
use theme_studio::{render_theme_studio, ThemeStudioAction, ThemeStudioState};
use widgets::{draw_lock_icon, draw_monitor_icon, draw_trash_icon, neu_badge};

const CATEGORY_TABS: &[(&str, &str)] = &[
    ("textExpander", "Text Expander"),
    ("keyRemapper", "Key Remapper"),
    ("systemTools", "System Tools"),
    ("mouseGestures", "Gestures & Corners"),
    ("radialMenu", "Radial Menu"),
    ("appLauncher", "App Launcher"),
    ("folderCreator", "Folder Creator"),
    ("autoClicker", "Auto Clicker"),
    ("macroRecorder", "Macro Recorder"),
    ("screenScanner", "Screen Scanner"),
];

enum ActiveCapture {
    None,
    KeyRemap(RemapCaptureTarget),
    AppLauncher,
    FolderCreator,
    AutoClicker,
    AutoClickerScript(String),
    MacroRecorder,
    SystemTool(SysToolHotkeyField),
    RadialMenu,
    ScreenScanner,
}

enum ModalView {
    None,
    ThemeStudio,
    Options,
    CreateProfile(CreateProfileState),
    ProfileSettings(ProfileSettingsState),
}

pub struct AutoHotKeyboardApp {
    config: AppConfig,
    config_path: PathBuf,
    asset_root: Option<PathBuf>,
    log_path: PathBuf,
    engine: AutomationEngine,
    modal: ModalView,
    theme_studio: ThemeStudioState,
    text_expander_ui: TextExpanderUiState,
    key_remapper_ui: KeyRemapperUiState,
    app_launcher_ui: AppLauncherUiState,
    folder_creator_ui: FolderCreatorUiState,
    auto_clicker_ui: AutoClickerUiState,
    macro_recorder_ui: MacroRecorderUiState,
    system_tools_ui: SystemToolsUiState,
    radial_menu_ui: RadialMenuUiState,
    screen_scanner_ui: ScreenScannerUiState,
    active_capture: ActiveCapture,
    sleep_countdown: Option<(u32, String)>,
    scanner_active_ids: Vec<String>,
    profile_search: String,
    maximized: bool,
    window_hidden_to_tray: bool,
    start_minimized_pending: bool,
    force_exit: bool,
    window_state_dirty: bool,
    last_window_sync: Instant,
    icon_cache: HashMap<String, Option<TextureHandle>>,
    toast: Option<(String, Instant)>,
    pending_delete_profile: Option<String>,
    pending_folder_prompt: Option<(FolderCreatorItem, String, Option<PathBuf>, bool)>,
    folder_prompt_needs_focus: bool,
    show_active_overview: bool,
    active_clipboard_snapshot: Option<Value>,
    startup_time: Instant,
    startup_hook_healed: bool,
    fallback_macro_down_times: HashMap<String, Instant>,
    fallback_macro_last_time: Option<Instant>,
}

impl AutoHotKeyboardApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: AppConfig,
        config_path: PathBuf,
        asset_root: Option<PathBuf>,
        start_minimized: bool,
        log_path: PathBuf,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        let theme = NeuTheme::from_config(&config.theme);
        apply_egui_visuals(&cc.egui_ctx, &theme);

        let engine = AutomationEngine::start(&config, &theme, Some(log_path.clone()));
        engine.set_ui_context(cc.egui_ctx.clone());
        engine.set_debug_log_path(log_path.clone());

        if let Some(root) = &asset_root {
            let icons_dir = root.join("ui").join("icons");
            let cfg_clone = config.clone();
            let _ = std::thread::Builder::new()
                .name("ahk-icon-ensure".into())
                .spawn(move || {
                    ensure_all_profile_icons(&cfg_clone, &icons_dir);
                });
        }

        let theme_studio = ThemeStudioState::from_config(&config.theme);
        let mut macro_recorder_ui = MacroRecorderUiState::default();
        macro_recorder_ui.fixed_delay = config.macro_recorder.uses_standard_delays();
        let maximized = config.window.maximized();

        Self {
            config,
            config_path,
            asset_root,
            log_path,
            engine,
            modal: ModalView::None,
            theme_studio,
            text_expander_ui: TextExpanderUiState::default(),
            key_remapper_ui: KeyRemapperUiState::default(),
            app_launcher_ui: AppLauncherUiState::default(),
            folder_creator_ui: FolderCreatorUiState::default(),
            auto_clicker_ui: AutoClickerUiState::default(),
            macro_recorder_ui,
            system_tools_ui: SystemToolsUiState::default(),
            radial_menu_ui: RadialMenuUiState::default(),
            screen_scanner_ui: ScreenScannerUiState::default(),
            active_capture: ActiveCapture::None,
            sleep_countdown: None,
            scanner_active_ids: Vec::new(),
            profile_search: String::new(),
            maximized,
            window_hidden_to_tray: start_minimized,
            start_minimized_pending: start_minimized,
            force_exit: false,
            window_state_dirty: false,
            last_window_sync: Instant::now(),
            icon_cache: HashMap::new(),
            toast: None,
            pending_delete_profile: None,
            pending_folder_prompt: None,
            folder_prompt_needs_focus: false,
            show_active_overview: false,
            active_clipboard_snapshot: None,
            startup_time: Instant::now(),
            startup_hook_healed: false,
            fallback_macro_down_times: HashMap::new(),
            fallback_macro_last_time: None,
        }
    }

    fn icons_dir(&self) -> Option<PathBuf> {
        self.asset_root.as_ref().map(|r| r.join("ui").join("icons"))
    }

    fn snips_dir(&self) -> PathBuf {
        self.config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("snips")
    }

    fn fallback_app_icon_path(&self) -> Option<PathBuf> {
        let root = self.asset_root.as_ref()?;
        let p1 = root.join("assets").join("app-icon.png");
        if p1.exists() {
            return Some(p1);
        }
        let p2 = root.join("ui").join("icons").join("app-icon.png");
        if p2.exists() {
            return Some(p2);
        }
        let p3 = root.join("rust").join("assets").join("app-icon.png");
        if p3.exists() {
            return Some(p3);
        }
        None
    }

    fn resolve_profile_icon_path(&self, key: &str) -> Option<PathBuf> {
        let dir = self.icons_dir()?;
        let direct = dir.join(format!("{key}.png"));
        if direct.exists() {
            return Some(direct);
        }
        find_icon_ci(&dir, &key.to_ascii_lowercase())
    }

    fn resolve_osd_icon_path(&self, key: &str, trigger_exe: Option<&str>) -> Option<PathBuf> {
        if let Some(p) = self.resolve_profile_icon_path(key) {
            return Some(p);
        }
        if let Some(exe) = trigger_exe {
            let stem = exe_stem(exe);
            if !stem.is_empty() {
                if let Some(p) = self.resolve_profile_icon_path(&stem) {
                    return Some(p);
                }
            }
        }
        let settings = self.config.profile_settings(key);
        if let Some(first_exe) = settings
            .target_exe
            .split(',')
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
        {
            let stem = exe_stem(first_exe);
            if !stem.is_empty() {
                if let Some(p) = self.resolve_profile_icon_path(&stem) {
                    return Some(p);
                }
            }
        }
        self.fallback_app_icon_path()
    }

    fn load_profile_icon(&mut self, ctx: &Context, key: &str) -> Option<TextureHandle> {
        let low = key.to_ascii_lowercase();
        if let Some(cached) = self.icon_cache.get(&low) {
            return cached.clone();
        }
        let tex = self.resolve_profile_icon_path(key).and_then(|path| {
            let bytes = std::fs::read(path).ok()?;
            let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
            let ci = ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            Some(ctx.load_texture(format!("ahk_prof_{low}"), ci, TextureOptions::LINEAR))
        });
        self.icon_cache.insert(low, tex.clone());
        tex
    }

    fn save_and_sync(&mut self) {
        if let Err(e) = self.config.save(&self.config_path) {
            eprintln!("Failed to save config: {e}");
        }
        self.window_state_dirty = false;
        let theme = NeuTheme::from_config(&self.config.theme);
        self.engine.update_from_config(&self.config, &theme);
    }

    fn capture_window_state(&mut self, ctx: &Context, force_save: bool) {
        if self.window_hidden_to_tray && !force_save {
            return;
        }
        let vp = ctx.input(|i| i.viewport().clone());
        let mut changed = false;
        if let Some(is_max) = vp.maximized {
            self.maximized = is_max;
            if self.config.window.maximized() != is_max {
                self.config.window.is_maximized = Value::from(if is_max { 1 } else { 0 });
                changed = true;
            }
            if !is_max {
                if let Some(outer) = vp.outer_rect {
                    let x = outer.left().round() as i32;
                    let y = outer.top().round() as i32;
                    if self.config.window.x != Some(x) || self.config.window.y != Some(y) {
                        self.config.window.x = Some(x);
                        self.config.window.y = Some(y);
                        changed = true;
                    }
                }
                if let Some(inner) = vp.inner_rect {
                    let w = (inner.width().round() as i32).max(720);
                    let h = (inner.height().round() as i32).max(520);
                    if self.config.window.width != Some(w) || self.config.window.height != Some(h) {
                        self.config.window.width = Some(w);
                        self.config.window.height = Some(h);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.window_state_dirty = true;
        }
        if (force_save && self.window_state_dirty)
            || (self.window_state_dirty && self.last_window_sync.elapsed() >= Duration::from_secs(2))
        {
            self.last_window_sync = Instant::now();
            self.window_state_dirty = false;
            let _ = self.config.save(&self.config_path);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(3)));
    }

    fn switch_profile_with_osd(&mut self, target: &str, trigger_exe: Option<&str>) {
        if !self.config.switch_profile(target) {
            return;
        }
        self.auto_clicker_ui.limit_initialized = false;
        self.system_tools_ui.timer_init = false;
        self.macro_recorder_ui.fixed_delay = self.config.macro_recorder.uses_standard_delays();
        self.screen_scanner_ui.editing_id = None;
        self.macro_recorder_ui.editing_id = None;
        self.save_and_sync();

        let settings = self.config.profile_settings(target);
        let osd_mode = self.config.theme.effective_notification_mode();
        if settings.show_osd_icon && !osd_mode.eq_ignore_ascii_case("off") {
            let ico = self.resolve_osd_icon_path(target, trigger_exe);
            self.engine.show_profile_osd(&settings.name, ico);
        }
        self.show_toast(format!("Profile: {}", settings.name));
    }

    fn cancel_any_capture(&mut self) {
        self.active_capture = ActiveCapture::None;
        self.key_remapper_ui.capturing = None;
        self.app_launcher_ui.capturing = false;
        self.folder_creator_ui.capturing = false;
        self.auto_clicker_ui.capturing_hotkey = false;
        self.auto_clicker_ui.capturing_script_id = None;
        self.macro_recorder_ui.capturing_trigger = false;
        self.system_tools_ui.capturing = None;
        self.radial_menu_ui.capturing_trigger = false;
        self.screen_scanner_ui.capturing_trigger = false;
        self.engine.cancel_key_capture();
    }

    fn generate_unique_profile_name(&self, base: &str) -> String {
        let candidate = format!("{base} Copy");
        if !self
            .config
            .profiles
            .keys()
            .any(|k| k.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
        let mut n = 2usize;
        loop {
            let c = format!("{base} Copy {n}");
            if !self
                .config
                .profiles
                .keys()
                .any(|k| k.eq_ignore_ascii_case(&c))
            {
                return c;
            }
            n += 1;
        }
    }

    fn apply_captured_hotkey(&mut self, hk: String) {
        if let Some(script_id) = self.auto_clicker_ui.capturing_script_id.take() {
            if let Some(edit_item) = self.auto_clicker_ui.editing_script.as_mut() {
                if edit_item.id == script_id {
                    edit_item.hotkey = hk.clone();
                }
            }
            if let Some(item) = self
                .config
                .auto_clicker
                .items
                .iter_mut()
                .find(|it| it.id == script_id)
            {
                item.hotkey = hk;
                let cloned = item.clone();
                self.config
                    .update_item_across_profiles("autoClicker", &cloned, &script_id);
                self.save_and_sync();
            }
            self.active_capture = ActiveCapture::None;
            return;
        }
        match std::mem::replace(&mut self.active_capture, ActiveCapture::None) {
            ActiveCapture::KeyRemap(RemapCaptureTarget::Source) => {
                self.key_remapper_ui.source = hk;
                self.key_remapper_ui.capturing = None;
            }
            ActiveCapture::KeyRemap(RemapCaptureTarget::Target) => {
                self.key_remapper_ui.target = hk;
                self.key_remapper_ui.capturing = None;
            }
            ActiveCapture::AppLauncher => {
                self.app_launcher_ui.trigger = hk;
                self.app_launcher_ui.capturing = false;
            }
            ActiveCapture::FolderCreator => {
                self.folder_creator_ui.trigger = hk;
                self.folder_creator_ui.capturing = false;
            }
            ActiveCapture::AutoClicker => {
                self.config.auto_clicker.hotkey = hk;
                self.auto_clicker_ui.capturing_hotkey = false;
                self.save_and_sync();
            }
            ActiveCapture::AutoClickerScript(script_id) => {
                if let Some(edit_item) = self.auto_clicker_ui.editing_script.as_mut() {
                    if edit_item.id == script_id {
                        edit_item.hotkey = hk.clone();
                    }
                }
                if let Some(item) = self
                    .config
                    .auto_clicker
                    .items
                    .iter_mut()
                    .find(|it| it.id == script_id)
                {
                    item.hotkey = hk;
                    let cloned = item.clone();
                    self.config
                        .update_item_across_profiles("autoClicker", &cloned, &script_id);
                    self.save_and_sync();
                }
                self.auto_clicker_ui.capturing_script_id = None;
            }
            ActiveCapture::MacroRecorder => {
                self.macro_recorder_ui.trigger = hk;
                self.macro_recorder_ui.capturing_trigger = false;
            }
            ActiveCapture::SystemTool(field) => {
                let wm = &mut self.config.window_manager;
                match field {
                    SysToolHotkeyField::AlwaysOnTop => wm.always_on_top_hotkey = hk,
                    SysToolHotkeyField::CenterWindow => wm.center_window_hotkey = hk,
                    SysToolHotkeyField::HideWindow => wm.hide_window_hotkey = hk,
                    SysToolHotkeyField::GhostMode => wm.click_through_ghost_hotkey = hk,
                    SysToolHotkeyField::AppVolumeMute => wm.app_volume_mute_hotkey = hk,
                    SysToolHotkeyField::MasterAudioMute => wm.master_audio_mute_hotkey = hk,
                    SysToolHotkeyField::WindowShade => wm.window_shade_hotkey = hk,
                    SysToolHotkeyField::Borderless => wm.borderless_hotkey = hk,
                    SysToolHotkeyField::TextUpper => wm.text_transform_upper_hotkey = hk,
                    SysToolHotkeyField::TextLower => wm.text_transform_lower_hotkey = hk,
                    SysToolHotkeyField::TextTitle => wm.text_transform_title_hotkey = hk,
                    SysToolHotkeyField::TextClean => wm.text_transform_clean_hotkey = hk,
                    SysToolHotkeyField::ScreenOcr => wm.screen_ocr_hotkey = hk,
                    SysToolHotkeyField::ColorPicker => wm.color_picker_hotkey = hk,
                    SysToolHotkeyField::Sleep => wm.sleep_hotkey = hk,
                }
                self.system_tools_ui.capturing = None;
                self.save_and_sync();
            }
            ActiveCapture::RadialMenu => {
                self.config.radial_menu.trigger_button = hk;
                self.radial_menu_ui.capturing_trigger = false;
                self.save_and_sync();
            }
            ActiveCapture::ScreenScanner => {
                self.screen_scanner_ui.trigger = hk;
                self.screen_scanner_ui.capturing_trigger = false;
            }
            ActiveCapture::None => {}
        }
    }

    fn handle_egui_capture_fallback(&mut self, ctx: &Context) {
        let capturing = !matches!(self.active_capture, ActiveCapture::None);
        let macro_rec = self.engine.is_macro_recording();
        if !capturing && !macro_rec {
            self.fallback_macro_down_times.clear();
            self.fallback_macro_last_time = None;
            return;
        }

        let events = ctx.input(|i| i.events.clone());
        let mut need_reinstall = false;

        for ev in events {
            let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = ev
            else {
                continue;
            };
            let eff_key = physical_key.unwrap_or(key);

            if capturing {
                if !pressed || repeat {
                    continue;
                }
                if key == Key::Escape {
                    self.cancel_any_capture();
                    need_reinstall = true;
                    break;
                }
                let Some(kname) = egui_key_to_name(eff_key) else {
                    continue;
                };
                let mut parts: Vec<&str> = Vec::new();
                if modifiers.ctrl {
                    parts.push("Ctrl");
                }
                if modifiers.alt {
                    parts.push("Alt");
                }
                if modifiers.shift {
                    parts.push("Shift");
                }
                #[cfg(windows)]
                {
                    let win_down = unsafe {
                        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
                        (GetAsyncKeyState(0x5B) as u16 & 0x8000) != 0
                            || (GetAsyncKeyState(0x5C) as u16 & 0x8000) != 0
                    };
                    if win_down {
                        parts.push("Win");
                    }
                }
                let hk = if parts.is_empty() {
                    kname
                } else {
                    format!("{} + {kname}", parts.join(" + "))
                };
                self.engine.cancel_key_capture();
                self.apply_captured_hotkey(hk);
                need_reinstall = true;
                break;
            } else if macro_rec {
                if pressed && !repeat && key == Key::Escape {
                    self.engine
                        .set_macro_recording(false, self.macro_recorder_ui.fixed_delay);
                    self.fallback_macro_down_times.clear();
                    self.show_toast("Macro recording stopped (Esc)");
                    need_reinstall = true;
                    break;
                }
                let Some(kname) = egui_key_to_name(eff_key) else {
                    continue;
                };
                let fixed = self.macro_recorder_ui.fixed_delay;
                let now = Instant::now();
                if pressed && !repeat {
                    let delay = if fixed {
                        50
                    } else if let Some(prev) = self.fallback_macro_last_time {
                        now.duration_since(prev).as_millis().clamp(10, 5000) as u32
                    } else {
                        50
                    };
                    self.fallback_macro_last_time = Some(now);
                    self.fallback_macro_down_times.insert(kname.clone(), now);
                    self.macro_recorder_ui
                        .steps
                        .push(MacroStep::new("Down", kname, delay));
                    need_reinstall = true;
                } else if !pressed {
                    if let Some(t_down) = self.fallback_macro_down_times.remove(&kname) {
                        let delay = if fixed {
                            50
                        } else {
                            now.duration_since(t_down).as_millis().clamp(10, 5000) as u32
                        };
                        self.fallback_macro_last_time = Some(now);
                        self.macro_recorder_ui
                            .steps
                            .push(MacroStep::new("Up", kname, delay));
                        need_reinstall = true;
                    }
                }
            }
        }

        if need_reinstall {
            // A key leaked past WH_KEYBOARD_LL into egui -> reinstall hooks automatically.
            self.engine.reinstall_hooks();
        }
    }

    fn drain_engine_events(&mut self, ctx: &Context) {
        for ev in self.engine.drain_events() {
            match ev {
                EngineEvent::StatusToast(msg) => {
                    self.show_toast(msg);
                }
                EngineEvent::KeyCaptureCancelled => {
                    self.cancel_any_capture();
                }
                EngineEvent::CapturedHotkey(hk) => {
                    self.apply_captured_hotkey(hk);
                }
                EngineEvent::MacroStepRecorded(step) => {
                    self.macro_recorder_ui.steps.push(step);
                }
                EngineEvent::AutoClickerState(on) => {
                    self.show_toast(if on {
                        "Auto Clicker started"
                    } else {
                        "Auto Clicker stopped"
                    });
                }
                EngineEvent::MacroLoopState { id, running } => {
                    if running {
                        self.macro_recorder_ui.running_loops.insert(id);
                        self.show_toast("Macro loop started");
                    } else {
                        self.macro_recorder_ui.running_loops.remove(&id);
                        self.show_toast("Macro loop stopped");
                    }
                }
                EngineEvent::MousePathUpdated(events) => {
                    self.config.auto_clicker.recorded_path = events;
                    self.save_and_sync();
                }
                EngineEvent::MouseStudioState {
                    recording,
                    playing,
                    active_script_id,
                } => {
                    self.auto_clicker_ui.mouse_recording = recording;
                    self.auto_clicker_ui.mouse_playing = playing;
                    self.auto_clicker_ui.active_script_id = active_script_id;
                }
                EngineEvent::ProfileSwitchRequested {
                    profile_name,
                    trigger_exe,
                } => {
                    if !self.config.is_profile_locked() {
                        let trig = if trigger_exe.is_empty() {
                            None
                        } else {
                            Some(trigger_exe.as_str())
                        };
                        self.switch_profile_with_osd(&profile_name, trig);
                    }
                }
                EngineEvent::FolderNamePrompt {
                    item,
                    base_dir,
                    was_hidden,
                } => {
                    self.window_hidden_to_tray = false;
                    self.engine.show_main_window();
                    self.pending_folder_prompt = Some((item, String::new(), base_dir, was_hidden));
                    self.folder_prompt_needs_focus = true;
                }
                EngineEvent::ColorPicked {
                    hex,
                    formatted,
                    x,
                    y,
                    target,
                } => match target {
                    ColorPickerTarget::ScreenScannerPoint => {
                        self.screen_scanner_ui.point_x = x.to_string();
                        self.screen_scanner_ui.point_y = y.to_string();
                        self.screen_scanner_ui.color = hex;
                        self.show_toast(format!("Point picked ({x},{y}) {formatted}"));
                    }
                    ColorPickerTarget::ScreenScannerPixel => {
                        self.screen_scanner_ui.color = hex;
                        self.show_toast(format!("Pixel color picked: {formatted}"));
                    }
                    ColorPickerTarget::SystemTools => {
                        self.show_toast(format!("Copied color: {formatted}"));
                    }
                },
                EngineEvent::ColorFormatChanged(fmt) => {
                    self.config.window_manager.color_format = fmt;
                    self.save_and_sync();
                }
                EngineEvent::RegionSelected {
                    x1,
                    y1,
                    x2,
                    y2,
                    for_snip,
                } => {
                    if for_snip {
                        let snips_dir = self.snips_dir();
                        match capture_screen_snip_png((x1, y1, x2, y2), &snips_dir) {
                            Ok(path) => {
                                self.screen_scanner_ui.image_path =
                                    path.to_string_lossy().to_string();
                                self.screen_scanner_ui.mode = "image".into();
                                self.show_toast("Snip captured");
                            }
                            Err(e) => {
                                self.show_toast(format!("Snip failed: {e}"));
                            }
                        }
                    } else {
                        self.screen_scanner_ui.region = "custom".into();
                        self.screen_scanner_ui.x1 = x1.to_string();
                        self.screen_scanner_ui.y1 = y1.to_string();
                        self.screen_scanner_ui.x2 = x2.to_string();
                        self.screen_scanner_ui.y2 = y2.to_string();
                    }
                }
                EngineEvent::SleepTimerState {
                    active,
                    seconds_left,
                    mode,
                } => {
                    self.sleep_countdown = if active {
                        Some((seconds_left, mode))
                    } else {
                        None
                    };
                }
                EngineEvent::ScreenScannerState { active_ids } => {
                    self.scanner_active_ids = active_ids;
                }
                EngineEvent::TrayToggleWindow => {
                    self.window_hidden_to_tray = false;
                    self.engine.show_main_window();
                }
                EngineEvent::TrayToggleEngine => {
                    let next = !self.config.is_enabled();
                    self.config.set_enabled(next);
                    self.save_and_sync();
                    self.show_toast(if next {
                        "Automation Engine Active"
                    } else {
                        "Automation Engine Suspended"
                    });
                }
                EngineEvent::TrayToggleLock => {
                    let next = !self.config.is_profile_locked();
                    self.config.set_profile_locked(next);
                    self.save_and_sync();
                    self.show_toast(if next {
                        "Profile Auto-Switch Locked"
                    } else {
                        "Profile Auto-Switch Unlocked"
                    });
                }
                EngineEvent::TrayExit => {
                    self.capture_window_state(ctx, true);
                    self.force_exit = true;
                    self.engine.shutdown();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn handle_frameless_resize(&self, ctx: &Context, screen: Rect) {
        if self.maximized {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let border = 6.0;
        let on_left = pos.x <= screen.left() + border;
        let on_right = pos.x >= screen.right() - border;
        let on_top = pos.y <= screen.top() + border;
        let on_bottom = pos.y >= screen.bottom() - border;

        let dir_and_cursor = match (on_left, on_right, on_top, on_bottom) {
            (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
            (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
            (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
            (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
            (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
            (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
            (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
            (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
            _ => None,
        };

        if let Some((dir, cursor)) = dir_and_cursor {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }
}

impl Drop for AutoHotKeyboardApp {
    fn drop(&mut self) {
        if self.window_state_dirty {
            let _ = self.config.save(&self.config_path);
        }
        self.engine.shutdown();
    }
}

fn exe_stem(exe: &str) -> String {
    exe.rsplit(['\\', '/'])
        .next()
        .unwrap_or(exe)
        .trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_string()
}

fn find_icon_ci(dir: &Path, stem_lc: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("png"))
            == Some(true)
            && p.file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
                == Some(stem_lc)
        {
            return Some(p);
        }
    }
    None
}

fn draw_palette_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    p.circle_stroke(c, 6.5, Stroke::new(1.5_f32, col));
    p.circle_filled(c + Vec2::new(-2.5, -1.8), 1.3, col);
    p.circle_filled(c + Vec2::new(2.0, -2.2), 1.3, col);
    p.circle_filled(c + Vec2::new(2.8, 1.8), 1.3, col);
    p.circle_filled(c + Vec2::new(-1.8, 2.5), 1.3, col);
}

fn draw_min_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    p.line_segment(
        [c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)],
        Stroke::new(1.7_f32, col),
    );
}

fn draw_max_icon(p: &Painter, r: Rect, col: Color32) {
    let rect = Rect::from_center_size(r.center(), Vec2::splat(9.5));
    p.rect_stroke(
        rect,
        CornerRadius::same(1),
        Stroke::new(1.5_f32, col),
        StrokeKind::Inside,
    );
}

fn draw_close_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.7_f32, col);
    p.line_segment([c + Vec2::new(-4.5, -4.5), c + Vec2::new(4.5, 4.5)], s);
    p.line_segment([c + Vec2::new(4.5, -4.5), c + Vec2::new(-4.5, 4.5)], s);
}

fn draw_gear_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    p.circle_stroke(c, 4.5, Stroke::new(1.5_f32, col));
    p.circle_stroke(c, 1.8, Stroke::new(1.2_f32, col));
}

fn draw_plus_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.8_f32, col);
    p.line_segment([c + Vec2::new(-4.5, 0.0), c + Vec2::new(4.5, 0.0)], s);
    p.line_segment([c + Vec2::new(0.0, -4.5), c + Vec2::new(0.0, 4.5)], s);
}

fn egui_key_to_name(key: Key) -> Option<String> {
    let s = match key {
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::Space => "Space",
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Insert => "Insert",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::Escape => "Esc",
        Key::Minus => "-",
        Key::Equals | Key::Plus => "=",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Slash => "/",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backslash => "\\",
        _ => return None,
    };
    Some(s.to_string())
}

fn format_hms(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

impl eframe::App for AutoHotKeyboardApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.start_minimized_pending {
            self.start_minimized_pending = false;
            self.window_hidden_to_tray = true;
            self.engine.hide_main_window();
            return;
        }

        // Intercept OS close button so closing hides to tray unless Tray -> Exit was clicked.
        if ctx.input(|i| i.viewport().close_requested()) && !self.force_exit {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.capture_window_state(ctx, true);
            self.window_hidden_to_tray = true;
            self.engine.hide_main_window();
            return;
        }

        self.drain_engine_events(ctx);
        self.handle_egui_capture_fallback(ctx);
        if !self.startup_hook_healed && self.startup_time.elapsed() >= Duration::from_millis(1500) {
            self.startup_hook_healed = true;
            if self.engine.kb_hook_event_count() == 0 {
                self.engine.reinstall_hooks();
            }
        }
        self.capture_window_state(ctx, false);
        ctx.request_repaint_after(Duration::from_millis(50));

        let theme = NeuTheme::from_config(&self.config.theme);
        apply_egui_visuals(ctx, &theme);

        // Expire toast
        if let Some((_, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
            }
        }

        let screen = ctx.screen_rect();
        self.handle_frameless_resize(ctx, screen);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.bg))
            .show(ctx, |ui| {
                ui.painter().rect_stroke(
                    screen,
                    CornerRadius::same(theme.radius_card.round().clamp(0.0, 12.0) as u8),
                    Stroke::new(1.0_f32, theme.shadow_dark),
                    StrokeKind::Inside,
                );

                // Modal Full Views
                match &mut self.modal {
                    ModalView::ThemeStudio => {
                        let act = render_theme_studio(
                            ui,
                            &mut self.theme_studio,
                            &mut self.config.theme,
                            &theme,
                        );
                        match act {
                            ThemeStudioAction::None => {}
                            ThemeStudioAction::Changed => {
                                self.save_and_sync();
                            }
                            ThemeStudioAction::ChangedAndPreviewOsd => {
                                self.save_and_sync();
                                let cur = self.config.active_profile.clone();
                                let name = self.config.profile_settings(&cur).name;
                                let ico = self.resolve_osd_icon_path(&cur, None);
                                self.engine.show_profile_osd(&name, ico);
                            }
                            ThemeStudioAction::Close => self.modal = ModalView::None,
                            ThemeStudioAction::ApplyAndSave => {
                                self.save_and_sync();
                                self.show_toast("Theme saved");
                                self.modal = ModalView::None;
                            }
                        }
                    }
                    ModalView::Options => {
                        let cfg_path = self.config_path.clone();
                        let log_path = self.log_path.clone();
                        let hooks_ok = self.engine.are_hooks_installed();
                        match render_options_modal(
                            ui,
                            &theme,
                            &mut self.config,
                            &cfg_path,
                            &log_path,
                            hooks_ok,
                        ) {
                            OptionsModalAction::None => {}
                            OptionsModalAction::Changed => {
                                self.save_and_sync();
                            }
                            OptionsModalAction::ReinstallHooks => {
                                self.engine.reinstall_hooks();
                                self.show_toast("Input hooks reinstalled");
                            }
                            OptionsModalAction::ReloadConfig => {
                                match AppConfig::load(&self.config_path) {
                                    Ok(reloaded) => {
                                        self.config = reloaded;
                                        self.theme_studio.sync_hex_fields(&self.config.theme);
                                        self.auto_clicker_ui.limit_initialized = false;
                                        self.system_tools_ui.timer_init = false;
                                        self.macro_recorder_ui.fixed_delay =
                                            self.config.macro_recorder.uses_standard_delays();
                                        let th = NeuTheme::from_config(&self.config.theme);
                                        self.engine.update_from_config(&self.config, &th);
                                        self.show_toast("Config reloaded");
                                    }
                                    Err(e) => {
                                        self.show_toast(format!("Reload failed: {e}"));
                                    }
                                }
                            }
                            OptionsModalAction::Toast(msg) => {
                                self.show_toast(msg);
                            }
                            OptionsModalAction::Close => {
                                self.modal = ModalView::None;
                            }
                        }
                    }
                    ModalView::CreateProfile(_) => {
                        let icons_dir = self.icons_dir();
                        let mut st = match std::mem::replace(&mut self.modal, ModalView::None) {
                            ModalView::CreateProfile(s) => s,
                            _ => unreachable!(),
                        };
                        let mut preloaded: HashMap<String, Option<TextureHandle>> = HashMap::new();
                        for app in &st.running_apps {
                            let tex = self.load_profile_icon(ctx, &app.stem);
                            preloaded.insert(app.stem.to_ascii_lowercase(), tex);
                        }
                        let act = render_create_profile(
                            ui,
                            &theme,
                            &mut self.config,
                            &mut st,
                            icons_dir.as_deref(),
                            |stem| preloaded.get(&stem.to_ascii_lowercase()).cloned().flatten(),
                        );
                        match act {
                            ProfileModalAction::None => {
                                self.modal = ModalView::CreateProfile(st);
                            }
                            ProfileModalAction::Close => {
                                self.modal = ModalView::None;
                            }
                            ProfileModalAction::Created(key) => {
                                self.icon_cache.clear();
                                self.save_and_sync();
                                self.show_toast(format!("Created profile: {key}"));
                                self.modal = ModalView::None;
                            }
                            ProfileModalAction::SavedSettings(_) => {
                                self.modal = ModalView::None;
                            }
                        }
                    }
                    ModalView::ProfileSettings(_) => {
                        let icons_dir = self.icons_dir();
                        let mut st = match std::mem::replace(&mut self.modal, ModalView::None) {
                            ModalView::ProfileSettings(s) => s,
                            _ => unreachable!(),
                        };
                        let mut preloaded: HashMap<String, Option<TextureHandle>> = HashMap::new();
                        for app in &st.running_apps {
                            let tex = self.load_profile_icon(ctx, &app.stem);
                            preloaded.insert(app.stem.to_ascii_lowercase(), tex);
                        }
                        let act = render_profile_settings(
                            ui,
                            &theme,
                            &mut self.config,
                            &mut st,
                            icons_dir.as_deref(),
                            |stem| preloaded.get(&stem.to_ascii_lowercase()).cloned().flatten(),
                        );
                        match act {
                            ProfileModalAction::None => {
                                self.modal = ModalView::ProfileSettings(st);
                            }
                            ProfileModalAction::Close => {
                                self.modal = ModalView::None;
                            }
                            ProfileModalAction::SavedSettings(new_key) => {
                                self.icon_cache.clear();
                                self.save_and_sync();
                                self.show_toast(format!("Saved profile settings: {new_key}"));
                                self.modal = ModalView::None;
                            }
                            ProfileModalAction::Created(_) => {
                                self.modal = ModalView::None;
                            }
                        }
                    }
                    ModalView::None => {
                        // Normal Shell
                        self.render_top_bar(ctx, ui, &theme);
                        ui.add_space(6.0);
                        self.render_category_tabs(ui, &theme);
                        ui.add_space(10.0);
                        self.render_active_tab(ui, &theme);

                        // Active Scripts Overview overlay
                        self.render_active_overview_overlay(ctx, &theme);
                        // Delete profile confirmation overlay
                        self.render_delete_confirm_overlay(ctx, &theme);
                        // Folder Creator {Name} prompt overlay
                        self.render_folder_prompt_overlay(ctx, &theme);
                    }
                }
            });

        // Always render toast in foreground above modals and tabs.
        self.render_toast(ctx, &theme);
    }
}

impl AutoHotKeyboardApp {
    fn render_top_bar(&mut self, ctx: &Context, ui: &mut Ui, theme: &NeuTheme) {
        let bar_h = 60.0;
        let full = ui.available_rect_before_wrap();
        let bar_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), bar_h));
        ui.allocate_rect(bar_rect, Sense::hover());

        let drag_resp = ui.interact(
            bar_rect,
            egui::Id::new("ahk_topbar_drag"),
            Sense::click_and_drag(),
        );
        if drag_resp.double_clicked() {
            self.maximized = !self.maximized;
            ctx.send_viewport_cmd(ViewportCommand::Maximized(self.maximized));
        } else if drag_resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut inner = ui.new_child(
            egui::UiBuilder::new().max_rect(bar_rect.shrink2(Vec2::new(14.0, 8.0))),
        );

        let mut switch_to: Option<String> = None;
        let mut configure_prof: Option<String> = None;
        let mut duplicate_prof: Option<String> = None;
        let mut delete_prof: Option<String> = None;
        let mut copy_active_prof: Option<String> = None;
        let mut paste_active_prof: Option<String> = None;
        let mut toggle_lock = false;
        let mut cancel_sleep = false;

        let sleep_pill_w = if self.sleep_countdown.is_some() {
            132.0
        } else {
            0.0
        };

        inner.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;

            // 1. Master ON / OFF switch
            let is_on = self.config.is_enabled();
            let (pwr_r, pwr_resp) = ui.allocate_exact_size(Vec2::new(36.0, 40.0), Sense::click());
            if pwr_resp.clicked() {
                self.config.set_enabled(!is_on);
                self.save_and_sync();
                self.show_toast(if !is_on {
                    "Automation Engine Active"
                } else {
                    "Automation Engine Suspended"
                });
            }
            let p = ui.painter();
            let pr = theme.radius_btn.max(3.0);
            if is_on {
                draw_accent_glow(p, pwr_r, pr, theme.accent, 110);
                p.rect_filled(pwr_r, CornerRadius::same(pr.round() as u8), theme.accent);
                let knob = Rect::from_min_size(
                    Pos2::new(pwr_r.left() + 4.0, pwr_r.top() + 4.0),
                    Vec2::new(pwr_r.width() - 8.0, 17.0),
                );
                draw_neu_outset(
                    p,
                    knob,
                    (pr - 1.0).max(2.0),
                    NeuElevation::Sm,
                    theme,
                    Some(Color32::from_rgb(0xFA, 0xFA, 0xFA)),
                );
                p.text(
                    Pos2::new(pwr_r.center().x, pwr_r.bottom() - 9.0),
                    Align2::CENTER_CENTER,
                    "ON",
                    FontId::monospace(9.0),
                    theme.accent_text_on_fill(),
                );
            } else {
                draw_neu_inset(p, pwr_r, pr, NeuElevation::Sm, theme, false);
                let knob = Rect::from_min_size(
                    Pos2::new(pwr_r.left() + 4.0, pwr_r.bottom() - 21.0),
                    Vec2::new(pwr_r.width() - 8.0, 17.0),
                );
                draw_neu_outset(p, knob, (pr - 1.0).max(2.0), NeuElevation::Sm, theme, None);
                p.text(
                    Pos2::new(pwr_r.center().x, pwr_r.top() + 9.0),
                    Align2::CENTER_CENTER,
                    "OFF",
                    FontId::monospace(9.0),
                    theme.text_muted,
                );
            }

            // 2. Clickable Active Count Badge
            let count = self.config.total_active_count();
            let (cnt_r, cnt_resp) = ui.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::click());
            if self.show_active_overview {
                draw_neu_inset(ui.painter(), cnt_r, theme.radius_btn, NeuElevation::Sm, theme, false);
            } else {
                draw_neu_outset(ui.painter(), cnt_r, theme.radius_btn, NeuElevation::Sm, theme, None);
            }
            ui.painter().text(
                cnt_r.center(),
                Align2::CENTER_CENTER,
                format!("{count}"),
                FontId::monospace(11.5),
                if cnt_resp.hovered() || self.show_active_overview {
                    theme.accent
                } else {
                    theme.text_primary
                },
            );
            if cnt_resp
                .on_hover_text("Click to view & toggle active scripts")
                .clicked()
            {
                self.show_active_overview = !self.show_active_overview;
            }

            // 3. Profile Ribbon Inset Well
            let right_controls_w = 224.0 + sleep_pill_w;
            let well_w = (ui.available_width() - right_controls_w).max(200.0);
            let (well_r, _) = ui.allocate_exact_size(Vec2::new(well_w, 44.0), Sense::hover());
            draw_neu_inset(ui.painter(), well_r, theme.radius_btn, NeuElevation::Sm, theme, false);

            let mut w_ui = ui.new_child(
                egui::UiBuilder::new().max_rect(well_r.shrink2(Vec2::new(8.0, 5.0))),
            );
            w_ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                neu_text_input(ui, theme, &mut self.profile_search, "Search", 92.0, 32.0);
                if neu_icon_button(ui, theme, Vec2::splat(32.0), false, draw_plus_icon)
                    .on_hover_text("Create Profile")
                    .clicked()
                {
                    let icons_dir = self.icons_dir();
                    self.modal =
                        ModalView::CreateProfile(CreateProfileState::open(icons_dir.as_deref()));
                }
                if neu_icon_button(ui, theme, Vec2::splat(32.0), false, draw_gear_icon)
                    .on_hover_text("Configure Active Profile")
                    .clicked()
                {
                    configure_prof = Some(self.config.active_profile.clone());
                }
                let locked = self.config.is_profile_locked();
                if neu_icon_button(ui, theme, Vec2::splat(32.0), locked, |p, r, c| {
                    draw_lock_icon(p, r, c, locked)
                })
                .on_hover_text(if locked {
                    "Profile Locked (click to unlock auto-switching)"
                } else {
                    "Lock Active Profile (pause auto-switching)"
                })
                .clicked()
                {
                    toggle_lock = true;
                }
                if neu_icon_button(ui, theme, Vec2::splat(32.0), false, draw_trash_icon)
                    .on_hover_text("Delete Active Profile")
                    .clicked()
                    && !self.config.active_profile.eq_ignore_ascii_case("Default")
                {
                    delete_prof = Some(self.config.active_profile.clone());
                }

                let filter_lc = self.profile_search.trim().to_ascii_lowercase();
                let profiles = self.config.profile_summaries();
                let has_clipboard = self.active_clipboard_snapshot.is_some();

                let scroll_w = (well_r.right() - 8.0 - ui.cursor().left()).max(80.0);
                ScrollArea::horizontal()
                    .id_salt("ahk_prof_ribbon_scroll")
                    .max_width(scroll_w)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        // Translate vertical mouse wheel over ribbon into horizontal scroll
                        let hover_pos = ui.input(|i| i.pointer.hover_pos());
                        if let Some(pos) = hover_pos {
                            if well_r.contains(pos) {
                                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                                if dy.abs() > 0.1 {
                                    ui.scroll_with_delta(Vec2::new(dy, 0.0));
                                }
                            }
                        }
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for prof in &profiles {
                                if !filter_lc.is_empty()
                                    && !prof.name.to_ascii_lowercase().contains(&filter_lc)
                                    && !prof.target_exe.to_ascii_lowercase().contains(&filter_lc)
                                {
                                    continue;
                                }
                                let active = prof.key == self.config.active_profile;
                                let pill_w = 142.0;
                                let (pr_r, pr_resp) = ui.allocate_exact_size(
                                    Vec2::new(pill_w, 34.0),
                                    Sense::click(),
                                );
                                if pr_resp.clicked() {
                                    switch_to = Some(prof.key.clone());
                                }
                                if active {
                                    draw_neu_outset(
                                        ui.painter(),
                                        pr_r,
                                        theme.radius_btn,
                                        NeuElevation::Sm,
                                        theme,
                                        None,
                                    );
                                }
                                let prof_col = parse_hex(&prof.color).unwrap_or(theme.accent);
                                let ico_r = Rect::from_min_size(
                                    Pos2::new(pr_r.left() + 8.0, pr_r.center().y - 9.0),
                                    Vec2::splat(18.0),
                                );
                                let ico_tex = self.load_profile_icon(ctx, &prof.key).or_else(|| {
                                    prof.target_exe
                                        .split(',')
                                        .map(|s| exe_stem(s))
                                        .find(|s| !s.is_empty())
                                        .and_then(|stem| self.load_profile_icon(ctx, &stem))
                                });
                                if let Some(tex) = ico_tex {
                                    ui.painter().image(
                                        tex.id(),
                                        ico_r,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    draw_monitor_icon(
                                        ui.painter(),
                                        ico_r,
                                        if active { theme.accent } else { prof_col },
                                    );
                                }
                                let max_ch = 11usize;
                                let disp = if prof.name.chars().count() > max_ch {
                                    format!(
                                        "{}…",
                                        prof.name.chars().take(max_ch).collect::<String>()
                                    )
                                } else {
                                    prof.name.clone()
                                };
                                let subtitle = if prof.is_default {
                                    "Default (System)".to_string()
                                } else if let Some(first) = prof
                                    .target_exe
                                    .split(',')
                                    .map(|s| s.trim())
                                    .find(|s| !s.is_empty())
                                {
                                    if first.chars().count() > 15 {
                                        format!(
                                            "{}…",
                                            first.chars().take(14).collect::<String>()
                                        )
                                    } else {
                                        first.to_string()
                                    }
                                } else {
                                    "Manual Switch".to_string()
                                };
                                ui.painter().text(
                                    Pos2::new(ico_r.right() + 7.0, pr_r.center().y - 6.0),
                                    Align2::LEFT_CENTER,
                                    disp,
                                    FontId::proportional(10.2),
                                    if active {
                                        theme.accent
                                    } else {
                                        theme.text_primary
                                    },
                                );
                                ui.painter().text(
                                    Pos2::new(ico_r.right() + 7.0, pr_r.center().y + 6.5),
                                    Align2::LEFT_CENTER,
                                    subtitle,
                                    FontId::proportional(8.1),
                                    theme.text_muted,
                                );

                                // Right-click profile context menu
                                pr_resp.context_menu(|ui| {
                                    if ui.button("Switch to Profile").clicked() {
                                        switch_to = Some(prof.key.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Configure Profile").clicked() {
                                        configure_prof = Some(prof.key.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Duplicate Profile").clicked() {
                                        duplicate_prof = Some(prof.key.clone());
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Copy Active Scripts").clicked() {
                                        copy_active_prof = Some(prof.key.clone());
                                        ui.close_menu();
                                    }
                                    if has_clipboard && ui.button("Paste Active Scripts").clicked() {
                                        paste_active_prof = Some(prof.key.clone());
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    let lock_lbl = if self.config.is_profile_locked() {
                                        "Unlock Auto-Switch"
                                    } else {
                                        "Lock Auto-Switch"
                                    };
                                    if ui.button(lock_lbl).clicked() {
                                        toggle_lock = true;
                                        ui.close_menu();
                                    }
                                    if !prof.is_default && ui.button("Delete Profile").clicked() {
                                        delete_prof = Some(prof.key.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    });
            });

            // 4. Right Window Controls + Persistent Sleep Countdown Pill
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if neu_icon_button(ui, theme, Vec2::splat(36.0), false, draw_close_icon)
                    .on_hover_text("Hide to System Tray (keeps automation running)")
                    .clicked()
                {
                    self.capture_window_state(ctx, true);
                    self.window_hidden_to_tray = true;
                    self.engine.hide_main_window();
                }
                if neu_icon_button(ui, theme, Vec2::splat(36.0), false, draw_max_icon)
                    .on_hover_text("Maximize / Restore")
                    .clicked()
                {
                    self.maximized = !self.maximized;
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(self.maximized));
                }
                if neu_icon_button(ui, theme, Vec2::splat(36.0), false, draw_min_icon)
                    .on_hover_text("Minimize")
                    .clicked()
                {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if neu_icon_button(ui, theme, Vec2::splat(36.0), false, draw_palette_icon)
                    .on_hover_text("Theme & Appearance Studio")
                    .clicked()
                {
                    self.theme_studio.sync_hex_fields(&self.config.theme);
                    self.modal = ModalView::ThemeStudio;
                }
                if neu_icon_button(ui, theme, Vec2::splat(36.0), false, draw_gear_icon)
                    .on_hover_text("Options (System, Utilities & Modules)")
                    .clicked()
                {
                    self.modal = ModalView::Options;
                }
                if let Some((secs, ref mode)) = self.sleep_countdown {
                    let (sp_r, _) =
                        ui.allocate_exact_size(Vec2::new(122.0, 34.0), Sense::hover());
                    draw_neu_inset(
                        ui.painter(),
                        sp_r,
                        theme.radius_btn,
                        NeuElevation::Sm,
                        theme,
                        false,
                    );
                    let mut sp_ui = ui.new_child(
                        egui::UiBuilder::new().max_rect(sp_r.shrink2(Vec2::new(8.0, 4.0))),
                    );
                    sp_ui.horizontal_centered(|ui| {
                        let lbl = if mode.eq_ignore_ascii_case("hibernate") {
                            "HIB"
                        } else {
                            "SLP"
                        };
                        ui.label(
                            RichText::new(format!("{lbl} {}", format_hms(secs)))
                                .font(FontId::monospace(9.5))
                                .color(theme.accent)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if neu_button(ui, theme, "×", false, Vec2::splat(22.0), 10.0)
                                .on_hover_text("Cancel Sleep/Hibernate timer")
                                .clicked()
                            {
                                cancel_sleep = true;
                            }
                        });
                    });
                }
            });
        });

        if cancel_sleep {
            self.engine.cancel_sleep_timer();
            self.sleep_countdown = None;
            self.show_toast("Sleep timer cancelled");
        }
        if toggle_lock {
            let next = !self.config.is_profile_locked();
            self.config.set_profile_locked(next);
            self.save_and_sync();
            self.show_toast(if next {
                "Profile Auto-Switch Locked"
            } else {
                "Profile Auto-Switch Unlocked"
            });
        }
        if let Some(target) = switch_to {
            self.switch_profile_with_osd(&target, None);
        }
        if let Some(key) = configure_prof {
            let icons_dir = self.icons_dir();
            self.modal = ModalView::ProfileSettings(ProfileSettingsState::open(
                &self.config,
                &key,
                icons_dir.as_deref(),
            ));
        }
        if let Some(src) = duplicate_prof {
            let new_name = self.generate_unique_profile_name(&src);
            match self.config.duplicate_profile(&src, &new_name) {
                Ok(k) => {
                    self.save_and_sync();
                    self.show_toast(format!("Duplicated as {k}"));
                }
                Err(e) => self.show_toast(e),
            }
        }
        if let Some(src) = copy_active_prof {
            if let Some(snap) = self.config.copy_active_scripts_snapshot(&src) {
                self.active_clipboard_snapshot = Some(snap);
                self.show_toast(format!("Copied active scripts from {src}"));
            } else {
                self.show_toast("Could not copy active scripts");
            }
        }
        if let Some(dst) = paste_active_prof {
            if let Some(snap) = self.active_clipboard_snapshot.clone() {
                if self.config.paste_active_scripts_snapshot(&dst, &snap) {
                    self.auto_clicker_ui.limit_initialized = false;
                    self.system_tools_ui.timer_init = false;
                    self.save_and_sync();
                    self.show_toast(format!("Pasted active scripts into {dst}"));
                } else {
                    self.show_toast("Paste failed");
                }
            }
        }
        if let Some(key) = delete_prof {
            self.pending_delete_profile = Some(key);
        }
    }

    fn render_category_tabs(&mut self, ui: &mut Ui, theme: &NeuTheme) {
        let strip_h = 44.0;
        let full = ui.available_rect_before_wrap();
        let rect = Rect::from_min_size(
            Pos2::new(full.left() + 14.0, full.top()),
            Vec2::new((full.width() - 28.0).max(200.0), strip_h),
        );
        ui.allocate_rect(rect, Sense::hover());
        draw_neu_inset(ui.painter(), rect, theme.radius_btn, NeuElevation::Sm, theme, false);

        let mut inner = ui.new_child(
            egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 5.0))),
        );
        let visible_tabs: Vec<(&str, &str)> = CATEGORY_TABS
            .iter()
            .copied()
            .filter(|(id, _)| !self.config.is_module_hidden(id))
            .collect();
        let n = visible_tabs.len();
        let spacing = 6.0_f32;
        let gaps = spacing * n.saturating_sub(1) as f32;
        let avail_w = inner.available_width().max(1.0);
        let min_ws: Vec<f32> = visible_tabs
            .iter()
            .map(|(_, label)| {
                let g = inner.painter().layout_no_wrap(
                    (*label).to_string(),
                    FontId::proportional(10.5),
                    Color32::WHITE,
                );
                g.size().x + 18.0
            })
            .collect();
        let sum_min_w: f32 = min_ws.iter().sum();
        let max_min_w: f32 = min_ws.iter().copied().fold(0.0_f32, f32::max);
        let even_w = if n > 0 {
            (avail_w - gaps) / n as f32
        } else {
            0.0
        };
        let tab_ws: Vec<f32> = if n == 0 {
            Vec::new()
        } else if even_w >= max_min_w {
            vec![even_w; n]
        } else if sum_min_w + gaps <= avail_w {
            let extra = (avail_w - gaps - sum_min_w) / n as f32;
            min_ws.iter().map(|w| w + extra).collect()
        } else {
            min_ws
        };

        ScrollArea::horizontal()
            .id_salt("ahk_category_tabs_scroll")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut inner, |ui| {
                if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                    if rect.contains(pos) {
                        let dy = ui.input(|i| i.smooth_scroll_delta.y);
                        if dy.abs() > 0.1 {
                            ui.scroll_with_delta(Vec2::new(dy, 0.0));
                        }
                    }
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = spacing;
                    for (idx, &(tab_id, tab_label)) in visible_tabs.iter().enumerate() {
                        let active = self.config.active_tab == tab_id;
                        let (tr, resp) = ui.allocate_exact_size(
                            Vec2::new(tab_ws[idx], 30.0),
                            Sense::click(),
                        );
                        if resp.clicked() {
                            self.cancel_any_capture();
                            if self.engine.is_macro_recording() {
                                self.engine
                                    .set_macro_recording(false, self.macro_recorder_ui.fixed_delay);
                            }
                            self.config.active_tab = tab_id.to_string();
                            self.save_and_sync();
                        }
                        if active {
                            draw_neu_outset(
                                ui.painter(),
                                tr,
                                theme.radius_btn,
                                NeuElevation::Sm,
                                theme,
                                None,
                            );
                        }
                        ui.painter().text(
                            tr.center(),
                            Align2::CENTER_CENTER,
                            tab_label,
                            FontId::proportional(10.5),
                            if active || resp.hovered() {
                                theme.accent
                            } else {
                                theme.text_secondary
                            },
                        );
                    }
                });
            });
    }

    fn render_active_tab(&mut self, ui: &mut Ui, theme: &NeuTheme) {
        if self.config.is_module_hidden(&self.config.active_tab) {
            if let Some(&(first_visible, _)) = CATEGORY_TABS
                .iter()
                .find(|(id, _)| !self.config.is_module_hidden(id))
            {
                self.config.active_tab = first_visible.to_string();
            }
        }
        let full = ui.available_rect_before_wrap().shrink2(Vec2::new(18.0, 8.0));
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(full));

        match self.config.active_tab.as_str() {
            "textExpander" => match render_text_expander(
                &mut content,
                theme,
                &mut self.config,
                &mut self.text_expander_ui,
            ) {
                TextExpanderAction::None => {}
                TextExpanderAction::Changed => self.save_and_sync(),
                TextExpanderAction::ChangedWithToast(m) => {
                    self.save_and_sync();
                    self.show_toast(m);
                }
                TextExpanderAction::Toast(m) => self.show_toast(m),
            },
            "keyRemapper" => match render_key_remapper(
                &mut content,
                theme,
                &mut self.config,
                &mut self.key_remapper_ui,
            ) {
                KeyRemapperAction::None => {}
                KeyRemapperAction::Changed => self.save_and_sync(),
                KeyRemapperAction::ChangedWithToast(m) => {
                    self.save_and_sync();
                    self.show_toast(m);
                }
                KeyRemapperAction::Toast(m) => self.show_toast(m),
                KeyRemapperAction::StartCapture => {
                    let target = self
                        .key_remapper_ui
                        .capturing
                        .unwrap_or(RemapCaptureTarget::Source);
                    self.active_capture = ActiveCapture::KeyRemap(target);
                    if target == RemapCaptureTarget::Target {
                        self.engine.start_key_or_mouse_capture();
                    } else {
                        self.engine.start_key_capture();
                    }
                }
                KeyRemapperAction::CancelCapture => self.cancel_any_capture(),
            },
            "appLauncher" => match render_app_launcher(
                &mut content,
                theme,
                &mut self.config,
                &mut self.app_launcher_ui,
            ) {
                AppLauncherAction::None => {}
                AppLauncherAction::Changed => self.save_and_sync(),
                AppLauncherAction::ChangedWithToast(m) => {
                    self.save_and_sync();
                    self.show_toast(m);
                }
                AppLauncherAction::Toast(m) => self.show_toast(m),
                AppLauncherAction::StartCapture => {
                    self.active_capture = ActiveCapture::AppLauncher;
                    self.engine.start_key_capture();
                }
                AppLauncherAction::CancelCapture => self.cancel_any_capture(),
                AppLauncherAction::RunTarget(tgt) => {
                    self.engine.test_launch_target(tgt);
                }
            },
            "folderCreator" => match render_folder_creator(
                &mut content,
                theme,
                &mut self.config,
                &mut self.folder_creator_ui,
            ) {
                FolderCreatorAction::None => {}
                FolderCreatorAction::Changed => self.save_and_sync(),
                FolderCreatorAction::ChangedWithToast(m) => {
                    self.save_and_sync();
                    self.show_toast(m);
                }
                FolderCreatorAction::Toast(m) => self.show_toast(m),
                FolderCreatorAction::StartCapture => {
                    self.active_capture = ActiveCapture::FolderCreator;
                    self.engine.start_key_capture();
                }
                FolderCreatorAction::CancelCapture => self.cancel_any_capture(),
                FolderCreatorAction::RunNow(item) => {
                    self.engine.run_folder_creator(item, None, None);
                }
            },
            "autoClicker" => {
                let running = self.engine.is_auto_clicker_running();
                match render_auto_clicker(
                    &mut content,
                    theme,
                    &mut self.config,
                    &mut self.auto_clicker_ui,
                    running,
                ) {
                    AutoClickerAction::None => {}
                    AutoClickerAction::Changed => self.save_and_sync(),
                    AutoClickerAction::ChangedWithToast(m) => {
                        self.save_and_sync();
                        self.show_toast(m);
                    }
                    AutoClickerAction::Toast(m) => self.show_toast(m),
                    AutoClickerAction::StartCapture => {
                        if let Some(id) = self.auto_clicker_ui.capturing_script_id.clone() {
                            self.active_capture = ActiveCapture::AutoClickerScript(id);
                        } else {
                            self.active_capture = ActiveCapture::AutoClicker;
                        }
                        self.engine.start_key_capture();
                    }
                    AutoClickerAction::CancelCapture => self.cancel_any_capture(),
                    AutoClickerAction::ToggleRunning => self.engine.toggle_auto_clicker(),
                    AutoClickerAction::ToggleMouseRecord => self.engine.toggle_mouse_record(),
                    AutoClickerAction::PlayRecordedPath => {
                        let events = self.config.auto_clicker.recorded_path.clone();
                        let cfg = self.config.auto_clicker.clone();
                        self.engine.play_recorded_mouse_path(events, &cfg);
                    }
                    AutoClickerAction::PlayScript(item) => {
                        self.engine.play_mouse_script(&item);
                    }
                    AutoClickerAction::StopMouseStudio => {
                        self.engine.stop_mouse_studio();
                    }
                }
            }
            "macroRecorder" => {
                let recording = self.engine.is_macro_recording();
                match render_macro_recorder(
                    &mut content,
                    theme,
                    &mut self.config,
                    &mut self.macro_recorder_ui,
                    recording,
                ) {
                    MacroRecorderAction::None => {}
                    MacroRecorderAction::Changed => self.save_and_sync(),
                    MacroRecorderAction::ChangedWithToast(m) => {
                        self.save_and_sync();
                        self.show_toast(m);
                    }
                    MacroRecorderAction::Toast(m) => self.show_toast(m),
                    MacroRecorderAction::StartCapture => {
                        self.active_capture = ActiveCapture::MacroRecorder;
                        self.engine.start_key_capture();
                    }
                    MacroRecorderAction::CancelCapture => self.cancel_any_capture(),
                    MacroRecorderAction::SetRecording {
                        active,
                        fixed_delay,
                    } => {
                        self.engine.set_macro_recording(active, fixed_delay);
                    }
                    MacroRecorderAction::TestPlay(steps) => {
                        self.engine.test_play_macro(steps);
                    }
                }
            }
            "systemTools" => {
                let res = render_system_tools(
                    &mut content,
                    theme,
                    &mut self.config,
                    &mut self.system_tools_ui,
                    self.sleep_countdown.clone(),
                );
                if res.changed {
                    self.save_and_sync();
                }
                match res.action {
                    SystemToolsAction::None => {}
                    SystemToolsAction::StartCapture(field) => {
                        self.cancel_any_capture();
                        self.system_tools_ui.capturing = Some(field);
                        self.active_capture = ActiveCapture::SystemTool(field);
                        self.engine.start_key_capture();
                    }
                    SystemToolsAction::CancelCapture => self.cancel_any_capture(),
                    SystemToolsAction::TriggerOcr => self.engine.trigger_screen_ocr(),
                    SystemToolsAction::TriggerColorPicker => {
                        self.engine.trigger_color_picker_for(ColorPickerTarget::SystemTools);
                    }
                    SystemToolsAction::TriggerSleep => self.engine.trigger_sleep_now_or_timer(),
                    SystemToolsAction::CancelSleep => self.engine.cancel_sleep_timer(),
                }
            }
            "mouseGestures" => match render_gestures_corners(&mut content, theme, &mut self.config)
            {
                GesturesCornersAction::None => {}
                GesturesCornersAction::Changed => self.save_and_sync(),
                GesturesCornersAction::ChangedAndPreviewCorners { size, monitor_mode } => {
                    self.save_and_sync();
                    self.engine.preview_hot_corner_zones(size, &monitor_mode);
                }
            },
            "radialMenu" => match render_radial_menu(
                &mut content,
                theme,
                &mut self.config,
                &mut self.radial_menu_ui,
            ) {
                RadialMenuAction::None => {}
                RadialMenuAction::Changed => self.save_and_sync(),
                RadialMenuAction::StartCapture => {
                    self.active_capture = ActiveCapture::RadialMenu;
                    self.engine.start_key_or_mouse_capture();
                }
                RadialMenuAction::CancelCapture => self.cancel_any_capture(),
                RadialMenuAction::PreviewLive => self.engine.preview_radial_menu(),
            },
            "screenScanner" => match render_screen_scanner(
                &mut content,
                theme,
                &mut self.config,
                &mut self.screen_scanner_ui,
                &self.scanner_active_ids,
            ) {
                ScreenScannerAction::None => {}
                ScreenScannerAction::Changed => self.save_and_sync(),
                ScreenScannerAction::ChangedWithToast(m) => {
                    self.save_and_sync();
                    self.show_toast(m);
                }
                ScreenScannerAction::Toast(m) => self.show_toast(m),
                ScreenScannerAction::StartCapture => {
                    self.active_capture = ActiveCapture::ScreenScanner;
                    self.engine.start_key_capture();
                }
                ScreenScannerAction::CancelCapture => self.cancel_any_capture(),
                ScreenScannerAction::PickRegion => self.engine.select_region_async(false),
                ScreenScannerAction::SnipImage => self.engine.select_region_async(true),
                ScreenScannerAction::PickColor(target) => {
                    self.engine.trigger_color_picker_for(target);
                }
                ScreenScannerAction::ToggleMaster => self.engine.toggle_scanner_master(),
                ScreenScannerAction::ToggleItem(id) => self.engine.toggle_scanner_item(&id),
            },
            _ => {}
        }
    }

    fn render_active_overview_overlay(&mut self, ctx: &Context, theme: &NeuTheme) {
        if !self.show_active_overview {
            return;
        }
        let mut close = false;
        let mut dirty = false;

        egui::Area::new(egui::Id::new("ahk_active_overview_modal"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(560.0, 420.0), Sense::click());
                draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Lg, theme, None);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(20.0, 18.0))),
                );
                inner.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "ACTIVE SCRIPTS & FEATURES ({})",
                                self.config.active_profile
                            ))
                            .font(FontId::monospace(12.0))
                            .color(theme.accent)
                            .strong(),
                        );
                        ui.label(
                            RichText::new("Toggle individual rules or modules ON/OFF quickly.")
                                .font(FontId::proportional(9.2))
                                .color(theme.text_muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if neu_button(ui, theme, "Close", false, Vec2::new(72.0, 30.0), 9.8)
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                inner.add_space(12.0);

                ScrollArea::vertical()
                    .id_salt("ahk_active_overview_scroll")
                    .max_height(330.0)
                    .show(&mut inner, |ui| {
                        let row_w = (ui.available_width() - 8.0).max(200.0);
                        let mut any_shown = false;

                        // Helper closure for a section row
                        let mut draw_row = |ui: &mut Ui, tag: &str, label: &str, on: &mut bool| {
                            any_shown = true;
                            let (rr, _) =
                                ui.allocate_exact_size(Vec2::new(row_w, 34.0), Sense::hover());
                            draw_neu_inset(
                                ui.painter(),
                                rr,
                                theme.radius_btn,
                                NeuElevation::Sm,
                                theme,
                                false,
                            );
                            let mut ru = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rr.shrink2(Vec2::new(10.0, 4.0))),
                            );
                            ru.horizontal_centered(|ui| {
                                neu_badge(ui, theme, tag, theme.accent, 66.0);
                                ui.add_space(6.0);
                                let disp: String = label.chars().take(42).collect();
                                ui.label(
                                    RichText::new(disp)
                                        .font(FontId::proportional(10.0))
                                        .color(theme.text_primary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if neu_toggle_switch(ui, theme, on).changed() {
                                            dirty = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(6.0);
                        };

                        // Module-level toggles
                        {
                            let mut on = self.config.radial_menu.is_enabled();
                            if on {
                                draw_row(ui, "RADIAL", "Radial Menu", &mut on);
                                if !on {
                                    self.config.radial_menu.enabled = Value::from(0);
                                }
                            }
                        }
                        {
                            let mut on = self.config.mouse_gestures.are_gestures_enabled();
                            if on {
                                draw_row(ui, "GESTURE", "Mouse Stroke Gestures", &mut on);
                                if !on {
                                    self.config.mouse_gestures.gestures_enabled = Value::from(0);
                                }
                            }
                        }
                        {
                            let mut on = self.config.mouse_gestures.are_corners_enabled();
                            if on {
                                draw_row(ui, "CORNER", "Hot Corners", &mut on);
                                if !on {
                                    self.config.mouse_gestures.corners_enabled = Value::from(0);
                                }
                            }
                        }
                        {
                            let mut on = self.config.mouse_gestures.is_wheel_enabled();
                            if on {
                                draw_row(ui, "WHEEL", "Wheel Gestures", &mut on);
                                if !on {
                                    self.config.mouse_gestures.set_wheel_enabled(false);
                                }
                            }
                        }
                        {
                            let mut on = self.config.mouse_gestures.is_rocker_enabled();
                            if on {
                                draw_row(ui, "ROCKER", "Rocker Gestures", &mut on);
                                if !on {
                                    self.config.mouse_gestures.rocker_enabled = Value::from(0);
                                }
                            }
                        }
                        {
                            let mut on = self.config.auto_clicker.is_enabled();
                            if on {
                                draw_row(
                                    ui,
                                    "CLICKER",
                                    &format!("Auto Clicker ({})", self.config.auto_clicker.hotkey),
                                    &mut on,
                                );
                                if !on {
                                    self.config.auto_clicker.enabled = Value::from(0);
                                }
                            }
                        }

                        // Items in collections
                        for it in &mut self.config.text_expander.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} → {}", it.input, it.output);
                                draw_row(ui, "TEXT", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }
                        for it in &mut self.config.key_remapper.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} → {}", it.source, it.target);
                                draw_row(ui, "REMAP", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }
                        for it in &mut self.config.app_launcher.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} ({})", it.name, it.trigger);
                                draw_row(ui, "LAUNCH", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }
                        for it in &mut self.config.folder_creator.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} ({})", it.name, it.trigger);
                                draw_row(ui, "FOLDER", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }
                        for it in &mut self.config.macro_recorder.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} ({})", it.name, it.trigger);
                                draw_row(ui, "MACRO", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }
                        for it in &mut self.config.screen_scanner.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} ({})", it.name, it.mode);
                                draw_row(ui, "SCAN", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }
                        for it in &mut self.config.auto_clicker.items {
                            if it.is_enabled() {
                                let mut on = true;
                                let lbl = format!("{} ({})", it.name, it.hotkey);
                                draw_row(ui, "MOUSE", &lbl, &mut on);
                                if !on {
                                    it.set_enabled(false);
                                }
                            }
                        }

                        if !any_shown {
                            ui.add_space(32.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("No active rules or features in this profile.")
                                        .font(FontId::proportional(10.5))
                                        .color(theme.text_muted),
                                );
                            });
                        }
                    });
            });

        if dirty {
            self.save_and_sync();
        }
        if close || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_active_overview = false;
        }
    }

    fn render_delete_confirm_overlay(&mut self, ctx: &Context, theme: &NeuTheme) {
        let Some(target) = self.pending_delete_profile.clone() else {
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::new("ahk_del_prof_modal"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(360.0, 150.0), Sense::click());
                draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Lg, theme, None);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(20.0, 18.0))),
                );
                inner.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(format!("Delete profile '{target}'?"))
                            .font(FontId::proportional(13.0))
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("This removes its saved rules from config.json.")
                            .font(FontId::proportional(9.8))
                            .color(theme.text_muted),
                    );
                    ui.add_space(22.0);
                    ui.horizontal(|ui| {
                        ui.add_space(40.0);
                        if neu_button(ui, theme, "Cancel", false, Vec2::new(100.0, 34.0), 10.5)
                            .clicked()
                        {
                            cancel = true;
                        }
                        ui.add_space(12.0);
                        if neu_button(ui, theme, "Delete", true, Vec2::new(100.0, 34.0), 10.5)
                            .clicked()
                        {
                            confirm = true;
                        }
                    });
                });
            });
        if confirm {
            if self.config.delete_profile(&target) {
                self.save_and_sync();
                self.show_toast(format!("Deleted profile: {target}"));
            }
            self.pending_delete_profile = None;
        } else if cancel || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.pending_delete_profile = None;
        }
    }

    fn render_folder_prompt_overlay(&mut self, ctx: &Context, theme: &NeuTheme) {
        let Some((item, mut name, captured_base, was_hidden)) =
            self.pending_folder_prompt.take()
        else {
            return;
        };
        let mut run = false;
        let mut cancel = false;
        let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));
        let esc_pressed = ctx.input(|i| i.key_pressed(Key::Escape));

        egui::Area::new(egui::Id::new("ahk_folder_name_modal"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(400.0, 180.0), Sense::click());
                draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Lg, theme, None);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(20.0, 18.0))),
                );
                inner.vertical(|ui| {
                    ui.label(
                        RichText::new(format!("{} — Enter {{Name}}", item.name))
                            .font(FontId::proportional(12.0))
                            .color(theme.accent)
                            .strong(),
                    );
                    if let Some(ref base) = captured_base {
                        ui.label(
                            RichText::new(format!("Location: {}", base.display()))
                                .font(FontId::monospace(8.5))
                                .color(theme.text_muted),
                        );
                    }
                    ui.add_space(10.0);
                    let resp = neu_text_input(
                        ui,
                        theme,
                        &mut name,
                        "Project / Folder name...",
                        360.0,
                        36.0,
                    );
                    if self.folder_prompt_needs_focus {
                        resp.request_focus();
                        self.folder_prompt_needs_focus = false;
                    }
                    ui.add_space(14.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if neu_button(ui, theme, "Create", true, Vec2::new(96.0, 34.0), 10.5)
                            .clicked()
                            && !name.trim().is_empty()
                        {
                            run = true;
                        }
                        if neu_button(ui, theme, "Cancel", false, Vec2::new(86.0, 34.0), 10.5)
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            });

        if enter_pressed && !name.trim().is_empty() {
            run = true;
        } else if esc_pressed {
            cancel = true;
        }

        if run {
            self.engine
                .run_folder_creator(item, Some(name.trim().to_string()), captured_base);
            if was_hidden {
                self.window_hidden_to_tray = true;
                self.engine.hide_main_window();
            }
        } else if cancel {
            if was_hidden {
                self.window_hidden_to_tray = true;
                self.engine.hide_main_window();
            }
        } else {
            self.pending_folder_prompt = Some((item, name, captured_base, was_hidden));
        }
    }

    fn render_toast(&self, ctx: &Context, theme: &NeuTheme) {
        let Some((ref msg, _)) = self.toast else {
            return;
        };
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("ahk_toast_foreground"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(screen.left(), screen.top()))
            .interactable(false)
            .show(ctx, |ui| {
                let galley = ui.painter().layout_no_wrap(
                    msg.clone(),
                    FontId::proportional(10.5),
                    theme.text_primary,
                );
                let w = (galley.size().x + 28.0).clamp(120.0, 440.0);
                let r = Rect::from_min_size(
                    Pos2::new(screen.right() - w - 18.0, screen.bottom() - 50.0),
                    Vec2::new(w, 34.0),
                );
                draw_neu_outset(ui.painter(), r, theme.radius_btn, NeuElevation::Md, theme, None);
                ui.painter().rect_stroke(
                    r,
                    CornerRadius::same(theme.radius_btn.round().clamp(0.0, 20.0) as u8),
                    Stroke::new(1.2_f32, with_alpha(theme.accent, 180)),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(10.5),
                    theme.accent,
                );
            });
    }
}
