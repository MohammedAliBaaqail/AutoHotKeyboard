use crate::config::AppConfig;
use crate::theme::neu::{draw_neu_inset, draw_neu_outset, neu_button, neu_toggle_switch, NeuElevation};
use crate::theme::NeuTheme;
use crate::ui::widgets::neu_badge;
use egui::{FontId, RichText, ScrollArea, Sense, Ui, Vec2};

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
        "Precision clicking loop up to 60 CPS",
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
    Close,
}

pub fn render_options_modal(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
) -> OptionsModalAction {
    let mut action = OptionsModalAction::None;
    let mut dirty = false;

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
                    "Hide any module you don't use. Hidden modules are removed from the tab bar and automatically disabled.",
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

    root.add_space(16.0);

    // Global Profile Switching card (matches OBM-AHK Force Switch on Mouse Hover)
    let (ps_r, _) = root.allocate_exact_size(Vec2::new(root.available_width(), 64.0), Sense::hover());
    draw_neu_outset(root.painter(), ps_r, theme.radius_card, NeuElevation::Md, theme, None);
    let mut ps_ui = root.new_child(egui::UiBuilder::new().max_rect(ps_r.shrink2(Vec2::new(16.0, 12.0))));
    ps_ui.horizontal_centered(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Force Switch Profile on Mouse Hover (All Profiles)")
                    .font(FontId::proportional(11.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new(
                    "Instantly switches to the hovered app's profile without clicking (hovering taskbar/desktop switches to Default).",
                )
                .font(FontId::proportional(9.2))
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

    root.add_space(14.0);

    // Summary bar
    let hidden_count = config.hidden_modules.len();
    let visible_count = MODULE_OPTIONS.len().saturating_sub(hidden_count);
    let (sum_r, _) = root.allocate_exact_size(Vec2::new(root.available_width(), 38.0), Sense::hover());
    draw_neu_inset(root.painter(), sum_r, theme.radius_btn, NeuElevation::Sm, theme, false);
    let mut sum_ui = root.new_child(egui::UiBuilder::new().max_rect(sum_r.shrink2(Vec2::new(14.0, 6.0))));
    sum_ui.horizontal_centered(|ui| {
        ui.label(
            RichText::new(format!("{visible_count} visible  •  {hidden_count} hidden & disabled"))
                .font(FontId::monospace(10.0))
                .color(theme.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new("Re-shown modules stay disabled until you turn them back on inside their tab.")
                    .font(FontId::proportional(9.2))
                    .color(theme.text_muted),
            );
        });
    });

    root.add_space(14.0);

    // 2-column grid of module visibility cards
    let gap = 16.0;
    ScrollArea::vertical()
        .id_salt("ahk_options_modules_scroll")
        .show(&mut root, |ui| {
            let cw = ((ui.available_width() - gap) * 0.5).max(300.0);
            for pair in MODULE_OPTIONS.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &(mod_id, name, desc) in pair {
                        let is_hidden = config.is_module_hidden(mod_id);
                        let mut is_visible = !is_hidden;
                        let (r, _) = ui.allocate_exact_size(Vec2::new(cw, 70.0), Sense::hover());
                        if is_hidden {
                            draw_neu_inset(ui.painter(), r, theme.radius_card, NeuElevation::Sm, theme, false);
                        } else {
                            draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Md, theme, None);
                        }
                        let mut c = ui.new_child(
                            egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(16.0, 12.0))),
                        );
                        c.horizontal_centered(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((cw - 110.0).max(150.0));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(name)
                                            .font(FontId::proportional(11.0))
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
                                        .font(FontId::proportional(9.2))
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
                ui.add_space(12.0);
            }
        });

    if dirty {
        OptionsModalAction::Changed
    } else {
        action
    }
}
