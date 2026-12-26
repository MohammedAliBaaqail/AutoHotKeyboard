use crate::config::AppConfig;
use crate::engine::tray_osd::{
    is_elevated, is_startup_enabled, open_debug_log, restart_as_admin, set_startup_enabled,
};
use crate::theme::neu::{draw_neu_inset, draw_neu_outset, neu_button, neu_toggle_switch, NeuElevation};
use crate::theme::NeuTheme;
use crate::ui::widgets::neu_badge;
use egui::{FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use std::path::Path;

const MODULE_OPTIONS: &[(&str, &str, &str)] = &[
    (
        "textExpander",
        "Text Expander",
        "Instant snippet expansion anywhere in Windows",
    ),
    (
        "keyRemapper",
        "Key Remapper",
        "Low-level key and modifier remapping",
    ),
    (
        "systemTools",
        "System Tools",
        "Window controls, OCR, color picker, audio & sleep timer",
    ),
    (
        "mouseGestures",
        "Gestures & Corners",
        "Hot corners, 8-direction stroke gestures & rockers",
    ),
    (
        "radialMenu",
        "Radial Menu",
        "4- or 8-slice circular command wheel",
    ),
    (
        "appLauncher",
        "App Launcher",
        "Launch apps, folders & URLs by keyword or hotkey",
    ),
    (
        "folderCreator",
        "Folder Creator",
        "Batch directory scaffolding with tokens & sequences",
    ),
    (
        "autoClicker",
        "Auto Clicker",
        "Mouse path recorder & precision clicking loop up to 60 CPS",
    ),
    (
        "macroRecorder",
        "Macro Recorder",
        "Record and replay keyboard sequences",
    ),
    (
        "screenScanner",
        "Screen Scanner",
        "Pixel, point & image trigger automation",
    ),
];

pub enum OptionsModalAction {
    None,
    Changed,
    ReloadConfig,
    ReinstallHooks,
    Toast(String),
    Close,
}

pub fn render_options_modal(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    config_path: &Path,
    log_path: &Path,
    hooks_ok: (bool, bool),
) -> OptionsModalAction {
    let mut action = OptionsModalAction::None;
    let mut dirty = false;
    let mut toast: Option<String> = None;
    let mut reload = false;
    let mut reinstall_hooks = false;

    let pad = 22.0;
    let full = ui.available_rect_before_wrap().shrink(pad);
    let mut root = ui.new_child(egui::UiBuilder::new().max_rect(full));

    // Header
    root.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("OPTIONS & VISIBLE MODULES")
                    .font(FontId::monospace(14.0))
                    .color(theme.accent)
                    .strong(),
            );
            ui.label(
                RichText::new(
                    "System settings, utilities, and module visibility. Hidden modules are automatically disabled.",
                )
                .font(FontId::proportional(9.8))
                .color(theme.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if neu_button(ui, theme, "Done", true, Vec2::new(82.0, 34.0), 10.5).clicked() {
                action = OptionsModalAction::Close;
            }
            if !config.hidden_modules.is_empty()
                && neu_button(ui, theme, "Show All", false, Vec2::new(92.0, 34.0), 10.0).clicked()
            {
                config.show_all_modules();
                dirty = true;
            }
        });
    });

    root.add_space(14.0);

    ScrollArea::vertical()
        .id_salt("ahk_options_modules_scroll")
        .show(&mut root, |ui| {
            // System & Utilities Row
            let gap = 14.0;
            let half_w = ((ui.available_width() - gap) * 0.5).max(260.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;

                // Start with Windows card
                let (st_r, _) = ui.allocate_exact_size(Vec2::new(half_w, 60.0), Sense::hover());
                draw_neu_outset(ui.painter(), st_r, theme.radius_card, NeuElevation::Md, theme, None);
                let mut st_ui = ui.new_child(egui::UiBuilder::new().max_rect(st_r.shrink2(Vec2::new(14.0, 10.0))));
                st_ui.horizontal_centered(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Start with Windows")
                                .font(FontId::proportional(10.8))
                                .color(theme.text_primary)
                                .strong(),
                        );
                        ui.label(
                            RichText::new("Launch minimized to tray on sign-in.")
                                .font(FontId::proportional(9.0))
                                .color(theme.text_muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut startup_on = is_startup_enabled();
                        if neu_toggle_switch(ui, theme, &mut startup_on).changed() {
                            match set_startup_enabled(startup_on) {
                                Ok(()) => {
                                    toast = Some(if startup_on {
                                        "Startup enabled (minimized to tray)".into()
                                    } else {
                                        "Startup disabled".into()
                                    });
                                }
                                Err(e) => {
                                    toast = Some(format!("Startup update failed: {e}"));
                                }
                            }
                        }
                    });
                });

                // Block Windows System Keys card
                let (bk_r, _) = ui.allocate_exact_size(Vec2::new(half_w, 60.0), Sense::hover());
                draw_neu_outset(ui.painter(), bk_r, theme.radius_card, NeuElevation::Md, theme, None);
                let mut bk_ui = ui.new_child(egui::UiBuilder::new().max_rect(bk_r.shrink2(Vec2::new(14.0, 10.0))));
                bk_ui.horizontal_centered(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Block System Keys")
                                .font(FontId::proportional(10.8))
                                .color(theme.text_primary)
                                .strong(),
                        );
                        ui.label(
                            RichText::new("Suppress Windows shell shortcuts (Win+D/E/R/S/etc.).")
                                .font(FontId::proportional(9.0))
                                .color(theme.text_muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut block_on = config.is_block_system_keys();
                        if neu_toggle_switch(ui, theme, &mut block_on).changed() {
                            config.set_block_system_keys(block_on);
                            dirty = true;
                            toast = Some(if block_on {
                                "Windows system keys blocked".into()
                            } else {
                                "Windows system keys unblocked".into()
                            });
                        }
                    });
                });
            });

            ui.add_space(10.0);

            // Utility buttons bar
            let (ut_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
            draw_neu_inset(ui.painter(), ut_r, theme.radius_btn, NeuElevation::Sm, theme, false);
            let mut ut_ui = ui.new_child(egui::UiBuilder::new().max_rect(ut_r.shrink2(Vec2::new(12.0, 7.0))));
            ut_ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if !is_elevated()
                    && neu_button(ui, theme, "Restart as Administrator", false, Vec2::new(178.0, 32.0), 9.6).clicked()
                {
                    if let Err(e) = restart_as_admin() {
                        toast = Some(format!("Elevation failed: {e}"));
                    }
                }
                if neu_button(ui, theme, "Open Config Folder", false, Vec2::new(142.0, 32.0), 9.6).clicked() {
                    if let Some(parent) = config_path.parent() {
                        let p_str = parent.to_string_lossy().to_string();
                        if let Err(e) = crate::engine::sender::launch_target(&p_str) {
                            toast = Some(format!("Could not open folder: {e}"));
                        }
                    }
                }
                if neu_button(ui, theme, "View Debug Log", false, Vec2::new(124.0, 32.0), 9.6).clicked() {
                    open_debug_log(log_path);
                }
                if neu_button(ui, theme, "Reload Config", false, Vec2::new(112.0, 32.0), 9.6).clicked() {
                    reload = true;
                }
                if neu_button(ui, theme, "Reinstall Hooks", false, Vec2::new(124.0, 32.0), 9.6).clicked() {
                    reinstall_hooks = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_elevated() {
                        neu_badge(ui, theme, "ADMIN", theme.accent, 54.0);
                    } else {
                        neu_badge(ui, theme, "STANDARD", theme.text_muted, 72.0);
                    }
                    let (hk_lbl, hk_col) = if hooks_ok.0 && hooks_ok.1 {
                        ("HOOKS OK", theme.accent)
                    } else {
                        ("HOOKS OFF", egui::Color32::from_rgb(0xDC, 0x26, 0x26))
                    };
                    neu_badge(ui, theme, hk_lbl, hk_col, 74.0);
                });
            });

            ui.add_space(12.0);

            // Global Profile Switching card (matches OBM-AHK Force Switch on Mouse Hover)
            let (ps_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
            draw_neu_outset(ui.painter(), ps_r, theme.radius_card, NeuElevation::Md, theme, None);
            let mut ps_ui = ui.new_child(egui::UiBuilder::new().max_rect(ps_r.shrink2(Vec2::new(16.0, 10.0))));
            ps_ui.horizontal_centered(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Force Switch Profile on Mouse Hover (All Profiles)")
                            .font(FontId::proportional(10.8))
                            .color(theme.text_primary)
                            .strong(),
                    );
                    ui.label(
                        RichText::new(
                            "Instantly switches to the hovered app's profile without clicking (hovering taskbar/desktop switches to Default).",
                        )
                        .font(FontId::proportional(9.0))
                        .color(theme.text_muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut hover_all = config.is_switch_on_hover_all();
                    if neu_toggle_switch(ui, theme, &mut hover_all).changed() {
                        config.set_switch_on_hover_all(hover_all);
                        dirty = true;
                    }
                });
            });

            ui.add_space(12.0);

            // Summary bar
            let hidden_count = config.hidden_modules.len();
            let visible_count = MODULE_OPTIONS.len().saturating_sub(hidden_count);
            let (sum_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
            draw_neu_inset(ui.painter(), sum_r, theme.radius_btn, NeuElevation::Sm, theme, false);
            let mut sum_ui = ui.new_child(egui::UiBuilder::new().max_rect(sum_r.shrink2(Vec2::new(14.0, 5.0))));
            sum_ui.horizontal_centered(|ui| {
                ui.label(
                    RichText::new(format!("{visible_count} visible  •  {hidden_count} hidden & disabled"))
                        .font(FontId::monospace(10.0))
                        .color(theme.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Re-shown modules stay disabled until you turn them back on inside their tab.")
                            .font(FontId::proportional(9.0))
                            .color(theme.text_muted),
                    );
                });
            });

            ui.add_space(12.0);

            // 2-column grid of module visibility cards
            let cw = ((ui.available_width() - gap) * 0.5).max(300.0);
            for pair in MODULE_OPTIONS.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &(mod_id, name, desc) in pair {
                        let is_hidden = config.is_module_hidden(mod_id);
                        let mut is_visible = !is_hidden;
                        let (r, _) = ui.allocate_exact_size(Vec2::new(cw, 66.0), Sense::hover());
                        if is_hidden {
                            draw_neu_inset(ui.painter(), r, theme.radius_card, NeuElevation::Sm, theme, false);
                        } else {
                            draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Md, theme, None);
                        }
                        let mut c = ui.new_child(
                            egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(16.0, 10.0))),
                        );
                        c.horizontal_centered(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((cw - 110.0).max(150.0));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(name)
                                            .font(FontId::proportional(10.8))
                                            .color(if is_hidden {
                                                theme.text_muted
                                            } else {
                                                theme.text_primary
                                            })
                                            .strong(),
                                    );
                                    if is_hidden {
                                        neu_badge(ui, theme, "HIDDEN", theme.text_muted, 54.0);
                                    }
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(desc)
                                        .font(FontId::proportional(9.0))
                                        .color(theme.text_muted),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if neu_toggle_switch(ui, theme, &mut is_visible).changed() {
                                    config.set_module_hidden(mod_id, !is_visible);
                                    dirty = true;
                                }
                            });
                        });
                    }
                });
                ui.add_space(10.0);
            }
        });

    if reinstall_hooks {
        OptionsModalAction::ReinstallHooks
    } else if reload {
        OptionsModalAction::ReloadConfig
    } else if dirty {
        OptionsModalAction::Changed
    } else if let Some(msg) = toast {
        OptionsModalAction::Toast(msg)
    } else {
        action
    }
}
