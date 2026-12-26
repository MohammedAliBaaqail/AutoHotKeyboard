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

use crate::config::{AppConfig, FolderCreatorItem};
use crate::engine::{AutomationEngine, EngineEvent};
use crate::theme::neu::{
    draw_accent_glow, draw_neu_inset, draw_neu_outset, neu_button, neu_icon_button,
    neu_text_input, NeuElevation,
};
use crate::theme::{apply_egui_visuals, install_fonts, parse_hex, with_alpha, NeuTheme};
use app_launcher::{render_app_launcher, AppLauncherAction, AppLauncherUiState};
use auto_clicker::{render_auto_clicker, AutoClickerAction, AutoClickerUiState};
use egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, FontId, Painter, Pos2, Rect, ScrollArea,
    Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand,
};
use folder_creator::{render_folder_creator, FolderCreatorAction, FolderCreatorUiState};
use key_remapper::{render_key_remapper, KeyRemapperAction, KeyRemapperUiState, RemapCaptureTarget};
use macro_recorder::{render_macro_recorder, MacroRecorderAction, MacroRecorderUiState};
use options_modal::{render_options_modal, OptionsModalAction};
use profiles_modal::{
    render_create_profile, render_profile_settings, CreateProfileState, ProfileModalAction,
    ProfileSettingsState,
};
use gestures_corners::render_gestures_corners;
use radial_menu::{render_radial_menu, RadialMenuAction, RadialMenuUiState};
use screen_scanner::{render_screen_scanner, ScreenScannerAction, ScreenScannerUiState};
use system_tools::{render_system_tools, SysToolHotkeyField, SystemToolsAction, SystemToolsUiState};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use text_expander::{render_text_expander, TextExpanderAction, TextExpanderUiState};
use theme_studio::{render_theme_studio, ThemeStudioAction, ThemeStudioState};
use widgets::{draw_lock_icon, draw_monitor_icon, draw_trash_icon};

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
    force_exit: bool,
    icon_cache: HashMap<String, Option<TextureHandle>>,
    toast: Option<(String, Instant)>,
    pending_delete_profile: Option<String>,
    pending_folder_prompt: Option<(FolderCreatorItem, String)>,
}

impl AutoHotKeyboardApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: AppConfig,
        config_path: PathBuf,
        asset_root: Option<PathBuf>,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        let theme = NeuTheme::from_config(&config.theme);
        apply_egui_visuals(&cc.egui_ctx, &theme);

        let engine = AutomationEngine::start(&config, &theme);
        let theme_studio = ThemeStudioState::from_config(&config.theme);
        let mut macro_recorder_ui = MacroRecorderUiState::default();
        macro_recorder_ui.fixed_delay = config.macro_recorder.uses_standard_delays();

        Self {
            config,
            config_path,
            asset_root,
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
            maximized: false,
            window_hidden_to_tray: false,
            force_exit: false,
            icon_cache: HashMap::new(),
            toast: None,
            pending_delete_profile: None,
            pending_folder_prompt: None,
        }
    }

    fn icons_dir(&self) -> Option<PathBuf> {
        self.asset_root.as_ref().map(|r| r.join("ui").join("icons"))
    }

    fn resolve_profile_icon_path(&self, key: &str) -> Option<PathBuf> {
        let dir = self.icons_dir()?;
        let direct = dir.join(format!("{key}.png"));
        if direct.exists() {
            return Some(direct);
        }
        find_icon_ci(&dir, &key.to_ascii_lowercase())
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
        let theme = NeuTheme::from_config(&self.config.theme);
        self.engine.update_from_config(&self.config, &theme);
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(3)));
    }

    fn switch_profile_with_osd(&mut self, target: &str) {
        if !self.config.switch_profile(target) {
            return;
        }
        self.auto_clicker_ui.limit_initialized = false;
        self.save_and_sync();
        let settings = self.config.profile_settings(target);
        if settings.show_osd_icon {
            let ico = self.resolve_profile_icon_path(target);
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
        self.macro_recorder_ui.capturing_trigger = false;
        self.system_tools_ui.capturing = None;
        self.radial_menu_ui.capturing_trigger = false;
        self.screen_scanner_ui.capturing_trigger = false;
        self.engine.cancel_key_capture();
    }

    fn drain_engine_events(&mut self, ctx: &Context) {
        for ev in self.engine.drain_events() {
            match ev {
                EngineEvent::StatusToast(msg) => {
                    self.show_toast(msg);
                }
                EngineEvent::CapturedHotkey(hk) => {
                    match self.active_capture {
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
                    self.active_capture = ActiveCapture::None;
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
                EngineEvent::MacroLoopState { running, .. } => {
                    self.show_toast(if running {
                        "Macro loop started"
                    } else {
                        "Macro loop stopped"
                    });
                }
                EngineEvent::ProfileSwitchRequested { profile_name, .. } => {
                    if !self.config.is_profile_locked() {
                        self.switch_profile_with_osd(&profile_name);
                    }
                }
                EngineEvent::FolderNamePrompt(item) => {
                    self.window_hidden_to_tray = false;
                    self.engine.show_main_window();
                    self.pending_folder_prompt = Some((item, String::new()));
                }
                EngineEvent::ColorPicked { hex, .. } => {
                    self.screen_scanner_ui.color = hex;
                }
                EngineEvent::RegionSelected { x1, y1, x2, y2 } => {
                    self.screen_scanner_ui.region = "custom".into();
                    self.screen_scanner_ui.x1 = x1.to_string();
                    self.screen_scanner_ui.y1 = y1.to_string();
                    self.screen_scanner_ui.x2 = x2.to_string();
                    self.screen_scanner_ui.y2 = y2.to_string();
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
                    if self.window_hidden_to_tray {
                        self.window_hidden_to_tray = false;
                        self.engine.show_main_window();
                    } else {
                        self.engine.show_main_window();
                    }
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
                    self.force_exit = true;
                    self.engine.shutdown();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }
}

impl Drop for AutoHotKeyboardApp {
    fn drop(&mut self) {
        self.engine.shutdown();
    }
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

impl eframe::App for AutoHotKeyboardApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Intercept OS close button so closing hides to tray unless Tray -> Exit was clicked.
        if ctx.input(|i| i.viewport().close_requested()) && !self.force_exit {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.window_hidden_to_tray = true;
            self.engine.hide_main_window();
            return;
        }

        self.drain_engine_events(ctx);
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
                            ThemeStudioAction::Close => self.modal = ModalView::None,
                            ThemeStudioAction::ApplyAndSave => {
                                self.save_and_sync();
                                self.show_toast("Theme saved");
                            }
                        }
                        return;
                    }
                    ModalView::Options => {
                        match render_options_modal(ui, &theme, &mut self.config) {
                            OptionsModalAction::None => {}
                            OptionsModalAction::Changed => {
                                self.save_and_sync();
                            }
                            OptionsModalAction::Close => {
                                self.modal = ModalView::None;
                            }
                        }
                        return;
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
                        return;
                    }
                    ModalView::ProfileSettings(_) => {
                        let mut st = match std::mem::replace(&mut self.modal, ModalView::None) {
                            ModalView::ProfileSettings(s) => s,
                            _ => unreachable!(),
                        };
                        let act =
                            render_profile_settings(ui, &theme, &mut self.config, &mut st);
                        match act {
                            ProfileModalAction::None => {
                                self.modal = ModalView::ProfileSettings(st);
                            }
                            ProfileModalAction::Close => {
                                self.modal = ModalView::None;
                            }
                            ProfileModalAction::SavedSettings(key) => {
                                self.save_and_sync();
                                self.show_toast(format!("Saved profile settings: {key}"));
                                self.modal = ModalView::None;
                            }
                            ProfileModalAction::Created(_) => {
                                self.modal = ModalView::None;
                            }
                        }
                        return;
                    }
                    ModalView::None => {}
                }

                // Normal Shell
                self.render_top_bar(ctx, ui, &theme);
                ui.add_space(6.0);
                self.render_category_tabs(ui, &theme);
                ui.add_space(10.0);
                self.render_active_tab(ui, &theme);

                // Delete profile confirmation overlay
                self.render_delete_confirm_overlay(ctx, &theme);
                // Folder Creator {Name} prompt overlay
                self.render_folder_prompt_overlay(ctx, &theme);
                // Toast pill (bottom-right)
                self.render_toast(ui, &theme, screen);
            });
    }
}

impl AutoHotKeyboardApp {
    fn render_top_bar(&mut self, ctx: &Context, ui: &mut Ui, theme: &NeuTheme) {
        let bar_h = 60.0;
        let full = ui.available_rect_before_wrap();
        let bar_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), bar_h));
        ui.allocate_rect(bar_rect, Sense::hover());

        let drag_resp = ui.interact(bar_rect, egui::Id::new("ahk_topbar_drag"), Sense::drag());
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut inner = ui.new_child(
            egui::UiBuilder::new().max_rect(bar_rect.shrink2(Vec2::new(14.0, 8.0))),
        );

        let mut switch_to: Option<String> = None;
        let mut configure_prof: Option<String> = None;
        let mut duplicate_prof: Option<String> = None;
        let mut delete_prof: Option<String> = None;
        let mut toggle_lock = false;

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

            // 2. Active Count Badge
            let count = self.config.total_active_count();
            let (cnt_r, _) = ui.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::hover());
            draw_neu_outset(ui.painter(), cnt_r, theme.radius_btn, NeuElevation::Sm, theme, None);
            ui.painter().text(
                cnt_r.center(),
                Align2::CENTER_CENTER,
                format!("{count}"),
                FontId::monospace(11.5),
                theme.text_primary,
            );

            // 3. Profile Ribbon Inset Well
            let right_controls_w = 224.0;
            let well_w = (ui.available_width() - right_controls_w).max(260.0);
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
                                {
                                    continue;
                                }
                                let active = prof.key == self.config.active_profile;
                                let pill_w = 138.0;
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
                                if let Some(tex) = self.load_profile_icon(ctx, &prof.key) {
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
                                    if prof.is_default {
                                        "Default (System)"
                                    } else {
                                        "App Profile"
                                    },
                                    FontId::proportional(8.2),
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

            // 4. Right Window Controls: Palette, Minimize, Maximize, Hide-to-Tray (Close)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if neu_icon_button(ui, theme, Vec2::splat(36.0), false, draw_close_icon)
                    .on_hover_text("Hide to System Tray (keeps automation running)")
                    .clicked()
                {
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
                    .on_hover_text("Options (Hide / Disable Modules)")
                    .clicked()
                {
                    self.modal = ModalView::Options;
                }
            });
        });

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
            self.switch_profile_with_osd(&target);
        }
        if let Some(key) = configure_prof {
            self.modal = ModalView::ProfileSettings(ProfileSettingsState::open(&self.config, &key));
        }
        if let Some(src) = duplicate_prof {
            let new_name = format!("{src} Copy");
            match self.config.duplicate_profile(&src, &new_name) {
                Ok(k) => {
                    self.save_and_sync();
                    self.show_toast(format!("Duplicated as {k}"));
                }
                Err(e) => self.show_toast(e),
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
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &(tab_id, tab_label) in CATEGORY_TABS {
                        if self.config.is_module_hidden(tab_id) {
                            continue;
                        }
                        let active = self.config.active_tab == tab_id;
                        let galley = ui.painter().layout_no_wrap(
                            tab_label.to_string(),
                            FontId::proportional(10.5),
                            Color32::WHITE,
                        );
                        let (tr, resp) = ui.allocate_exact_size(
                            Vec2::new(galley.size().x + 24.0, 30.0),
                            Sense::click(),
                        );
                        if resp.clicked() {
                            self.cancel_any_capture();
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
                KeyRemapperAction::StartCapture => {
                    let target = self
                        .key_remapper_ui
                        .capturing
                        .unwrap_or(RemapCaptureTarget::Source);
                    self.active_capture = ActiveCapture::KeyRemap(target);
                    self.engine.start_key_capture();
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
                FolderCreatorAction::StartCapture => {
                    self.active_capture = ActiveCapture::FolderCreator;
                    self.engine.start_key_capture();
                }
                FolderCreatorAction::CancelCapture => self.cancel_any_capture(),
                FolderCreatorAction::RunNow(item) => {
                    self.engine.run_folder_creator(item, None);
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
                    AutoClickerAction::StartCapture => {
                        self.active_capture = ActiveCapture::AutoClicker;
                        self.engine.start_key_capture();
                    }
                    AutoClickerAction::CancelCapture => self.cancel_any_capture(),
                    AutoClickerAction::ToggleRunning => self.engine.toggle_auto_clicker(),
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
            "systemTools" => match render_system_tools(
                &mut content,
                theme,
                &mut self.config,
                &mut self.system_tools_ui,
                self.sleep_countdown.clone(),
            ) {
                SystemToolsAction::None => {}
                SystemToolsAction::Changed => self.save_and_sync(),
                SystemToolsAction::StartCapture(field) => {
                    self.cancel_any_capture();
                    self.system_tools_ui.capturing = Some(field);
                    self.active_capture = ActiveCapture::SystemTool(field);
                    self.engine.start_key_capture();
                }
                SystemToolsAction::CancelCapture => self.cancel_any_capture(),
                SystemToolsAction::TriggerOcr => self.engine.trigger_screen_ocr(),
                SystemToolsAction::TriggerColorPicker => self.engine.trigger_color_picker(),
                SystemToolsAction::TriggerSleep => self.engine.trigger_sleep_now_or_timer(),
                SystemToolsAction::CancelSleep => self.engine.cancel_sleep_timer(),
            },
            "mouseGestures" => {
                if render_gestures_corners(&mut content, theme, &mut self.config) {
                    self.save_and_sync();
                }
            }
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
                    self.engine.start_key_capture();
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
                ScreenScannerAction::StartCapture => {
                    self.active_capture = ActiveCapture::ScreenScanner;
                    self.engine.start_key_capture();
                }
                ScreenScannerAction::CancelCapture => self.cancel_any_capture(),
                ScreenScannerAction::PickRegion => self.engine.select_region_async(),
                ScreenScannerAction::PickColor => self.engine.trigger_color_picker(),
                ScreenScannerAction::ToggleMaster => self.engine.toggle_scanner_master(),
                ScreenScannerAction::ToggleItem(id) => self.engine.toggle_scanner_item(&id),
            },
            _ => {}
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
                let (r, _) = ui.allocate_exact_size(Vec2::new(360.0, 150.0), Sense::hover());
                draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Lg, theme, None);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(20.0, 18.0))),
                );
                inner.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Delete profile '{target}'?"))
                            .font(FontId::proportional(13.0))
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("This removes its saved rules from config.json.")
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
        } else if cancel {
            self.pending_delete_profile = None;
        }
    }

    fn render_folder_prompt_overlay(&mut self, ctx: &Context, theme: &NeuTheme) {
        let Some((item, mut name)) = self.pending_folder_prompt.take() else {
            return;
        };
        let mut run = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::new("ahk_folder_name_modal"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(380.0, 170.0), Sense::hover());
                draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Lg, theme, None);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(20.0, 18.0))),
                );
                inner.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{} — Enter {{Name}}", item.name))
                            .font(FontId::proportional(12.0))
                            .color(theme.accent)
                            .strong(),
                    );
                    ui.add_space(12.0);
                    neu_text_input(ui, theme, &mut name, "Project / Folder name...", 340.0, 36.0);
                    ui.add_space(16.0);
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
        if run {
            self.engine
                .run_folder_creator(item, Some(name.trim().to_string()));
        } else if !cancel {
            self.pending_folder_prompt = Some((item, name));
        }
    }

    fn render_toast(&self, ui: &Ui, theme: &NeuTheme, screen: Rect) {
        let Some((ref msg, _)) = self.toast else {
            return;
        };
        let galley = ui.painter().layout_no_wrap(
            msg.clone(),
            FontId::proportional(10.5),
            theme.text_primary,
        );
        let w = (galley.size().x + 28.0).clamp(120.0, 400.0);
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
    }
}
