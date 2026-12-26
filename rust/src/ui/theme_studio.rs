use crate::config::{CustomThemePreset, ThemeConfig};
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, draw_preset_swatch, neu_button, neu_icon_button, neu_slider,
    neu_text_input, preset_matches, NeuElevation,
};
use crate::theme::presets::CURATED_PRESETS;
use crate::theme::{color_to_hex, parse_hex, NeuTheme};
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, Vec2,
};
use std::time::{SystemTime, UNIX_EPOCH};

pub enum ThemeStudioAction {
    None,
    Changed,
    ChangedAndPreviewOsd,
    Close,
    ApplyAndSave,
}

pub struct ThemeStudioState {
    pub bg_hex_input: String,
    pub accent_hex_input: String,
    pub new_preset_name: String,
    pub preview_input: String,
    pub status_msg: Option<String>,
}

impl ThemeStudioState {
    pub fn from_config(cfg: &ThemeConfig) -> Self {
        Self {
            bg_hex_input: cfg.bg_color.to_uppercase(),
            accent_hex_input: cfg.accent_color.to_uppercase(),
            new_preset_name: String::new(),
            preview_input: String::new(),
            status_msg: None,
        }
    }

    pub fn sync_hex_fields(&mut self, cfg: &ThemeConfig) {
        self.bg_hex_input = cfg.bg_color.to_uppercase();
        self.accent_hex_input = cfg.accent_color.to_uppercase();
    }
}

fn draw_back_arrow(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.8_f32, col);
    p.line_segment([c + Vec2::new(5.0, 0.0), c + Vec2::new(-5.0, 0.0)], s);
    p.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(-0.5, -4.5)], s);
    p.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(-0.5, 4.5)], s);
}

fn draw_close_x(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.7_f32, col);
    p.line_segment([c + Vec2::new(-4.5, -4.5), c + Vec2::new(4.5, 4.5)], s);
    p.line_segment([c + Vec2::new(4.5, -4.5), c + Vec2::new(-4.5, 4.5)], s);
}

fn draw_palette_mini(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    p.circle_stroke(c, 7.0, Stroke::new(1.4_f32, col));
    p.circle_filled(c + Vec2::new(-2.8, -2.0), 1.4, col);
    p.circle_filled(c + Vec2::new(2.2, -2.5), 1.4, col);
    p.circle_filled(c + Vec2::new(3.0, 2.0), 1.4, col);
    p.circle_filled(c + Vec2::new(-2.0, 2.6), 1.4, col);
}

pub fn render_theme_studio(
    ui: &mut Ui,
    state: &mut ThemeStudioState,
    cfg: &mut ThemeConfig,
    theme: &NeuTheme,
) -> ThemeStudioAction {
    let mut action = ThemeStudioAction::None;
    let mut dirty = false;
    let mut preview_osd = false;

    let total = ui.available_rect_before_wrap();
    ui.allocate_rect(total, Sense::hover());

    // Header Bar
    let header_h = 62.0;
    let header_rect = Rect::from_min_size(total.min, Vec2::new(total.width(), header_h));
    let mut h_ui = ui.new_child(egui::UiBuilder::new().max_rect(header_rect.shrink2(Vec2::new(22.0, 10.0))));
    h_ui.horizontal(|ui| {
        if neu_icon_button(ui, theme, Vec2::splat(34.0), false, draw_back_arrow)
            .on_hover_text("Back to Studio")
            .clicked()
        {
            action = ThemeStudioAction::Close;
        }
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new("Theme & Appearance Studio")
                    .font(FontId::proportional(15.5))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new("Customize palettes, accent colors, and 3D neumorphic lighting geometry")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if neu_icon_button(ui, theme, Vec2::splat(34.0), false, draw_close_x)
                .on_hover_text("Close Theme Studio")
                .clicked()
            {
                action = ThemeStudioAction::Close;
            }
            if neu_button(ui, theme, "APPLY", false, Vec2::new(78.0, 34.0), 11.5)
                .on_hover_text("Apply, save theme, and return")
                .clicked()
            {
                state.status_msg = Some("Saved to config.json".to_string());
                action = ThemeStudioAction::ApplyAndSave;
            }
            if neu_button(ui, theme, "Reset to Default", false, Vec2::new(134.0, 34.0), 11.0)
                .on_hover_text("Reset to Warm Clay (Default)")
                .clicked()
            {
                let def = ThemeConfig {
                    custom_presets: cfg.custom_presets.clone(),
                    profile_notification_mode: cfg.profile_notification_mode.clone(),
                    osd_icon_only: cfg.osd_icon_only.clone(),
                    extra: cfg.extra.clone(),
                    ..Default::default()
                };
                *cfg = def;
                state.sync_hex_fields(cfg);
                state.status_msg = Some("Reset to Warm Clay (Default)".to_string());
                dirty = true;
            }
        });
    });

    ui.painter().line_segment(
        [
            Pos2::new(header_rect.left() + 20.0, header_rect.bottom()),
            Pos2::new(header_rect.right() - 20.0, header_rect.bottom()),
        ],
        Stroke::new(1.0_f32, theme.shadow_dark),
    );

    // Body: Two Columns
    let body_rect = Rect::from_min_max(
        Pos2::new(total.left() + 22.0, header_rect.bottom() + 18.0),
        Pos2::new(total.right() - 22.0, total.bottom() - 18.0),
    );
    let gap = 28.0;
    let left_w = ((body_rect.width() - gap) * 0.56).max(320.0);
    let left_rect = Rect::from_min_size(body_rect.min, Vec2::new(left_w, body_rect.height()));
    let right_rect = Rect::from_min_max(
        Pos2::new(left_rect.right() + gap, body_rect.top()),
        body_rect.max,
    );

    // ── LEFT COLUMN: Curated + Custom Theme Presets ──
    let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
    ScrollArea::vertical()
        .id_salt("theme_studio_left_scroll")
        .show(&mut left_ui, |ui| {
            ui.label(
                RichText::new("Curated Neumorphic Themes")
                    .font(FontId::proportional(13.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new("Handcrafted palettes with harmonic shadow depths and accent colors")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
            ui.add_space(12.0);

            let swatch_size = Vec2::new(38.0, 34.0);
            let swatch_gap = 12.0;
            let per_row = ((ui.available_width() + swatch_gap) / (swatch_size.x + swatch_gap))
                .floor()
                .max(4.0) as usize;

            for row in CURATED_PRESETS.chunks(per_row) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = swatch_gap;
                    for preset in row {
                        let sel = preset_matches(theme, preset);
                        if draw_preset_swatch(
                            ui,
                            preset.name,
                            preset.bg_color,
                            preset.accent_color,
                            preset.radius,
                            preset.distance,
                            preset.light_intensity,
                            preset.dark_intensity,
                            preset.blur,
                            sel,
                            swatch_size,
                        )
                        .clicked()
                        {
                            cfg.bg_color = preset.bg_color.to_string();
                            cfg.accent_color = preset.accent_color.to_string();
                            cfg.radius = preset.radius;
                            cfg.distance = preset.distance;
                            cfg.light_intensity = preset.light_intensity;
                            cfg.dark_intensity = preset.dark_intensity;
                            cfg.intensity = ((preset.light_intensity as u16
                                + preset.dark_intensity as u16)
                                / 2) as u8;
                            cfg.blur = preset.blur;
                            state.sync_hex_fields(cfg);
                            state.status_msg = Some(format!("Applied: {}", preset.name));
                            dirty = true;
                        }
                    }
                });
                ui.add_space(swatch_gap);
            }

            ui.add_space(18.0);
            ui.label(
                RichText::new("Custom Theme Presets")
                    .font(FontId::proportional(13.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new("Save your current color and geometry configuration as a reusable preset")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let input_w = (ui.available_width() - 126.0).max(160.0);
                neu_text_input(
                    ui,
                    theme,
                    &mut state.new_preset_name,
                    "Preset name (e.g. My Dark Clay)...",
                    input_w,
                    36.0,
                );
                if neu_button(ui, theme, "SAVE PRESET", false, Vec2::new(112.0, 36.0), 10.5)
                    .clicked()
                {
                    let name = if state.new_preset_name.trim().is_empty() {
                        format!("Custom Theme {}", cfg.custom_presets.len() + 1)
                    } else {
                        state.new_preset_name.trim().to_string()
                    };
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    let new_preset = CustomThemePreset {
                        id: format!("custom_{ts}"),
                        name: name.clone(),
                        bg_color: cfg.bg_color.clone(),
                        accent_color: cfg.accent_color.clone(),
                        radius: cfg.radius,
                        distance: cfg.distance,
                        light_intensity: cfg.light_intensity,
                        dark_intensity: cfg.dark_intensity,
                        blur: cfg.blur,
                        extra: Default::default(),
                    };
                    // Overwrite existing preset with same name (case-insensitive)
                    if let Some(pos) = cfg
                        .custom_presets
                        .iter()
                        .position(|p| p.name.eq_ignore_ascii_case(&name))
                    {
                        cfg.custom_presets[pos] = new_preset;
                        state.status_msg = Some(format!("Updated preset '{name}'"));
                    } else {
                        cfg.custom_presets.push(new_preset);
                        state.status_msg = Some(format!("Saved preset '{name}'"));
                    }
                    state.new_preset_name.clear();
                    dirty = true;
                }
            });

            ui.add_space(14.0);
            if cfg.custom_presets.is_empty() {
                ui.label(
                    RichText::new("No custom presets saved yet. Adjust colors & sliders on the right, name your preset, and click Save Preset.")
                        .font(FontId::proportional(10.0))
                        .color(theme.text_muted),
                );
            } else {
                let mut delete_idx: Option<usize> = None;
                let mut apply_idx: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                    for (idx, cp) in cfg.custom_presets.iter().enumerate() {
                        let sel = parse_hex(&cp.bg_color) == Some(theme.bg)
                            && parse_hex(&cp.accent_color) == Some(theme.accent)
                            && cp.radius == cfg.radius
                            && cp.distance == cfg.distance
                            && cp.light_intensity == cfg.light_intensity
                            && cp.dark_intensity == cfg.dark_intensity
                            && cp.blur == cfg.blur;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let resp = draw_preset_swatch(
                                ui,
                                &cp.name,
                                &cp.bg_color,
                                &cp.accent_color,
                                cp.radius,
                                cp.distance,
                                cp.light_intensity,
                                cp.dark_intensity,
                                cp.blur,
                                sel,
                                Vec2::new(42.0, 36.0),
                            );
                            if resp.clicked() {
                                apply_idx = Some(idx);
                            }
                            if resp.secondary_clicked() {
                                delete_idx = Some(idx);
                            }
                            if neu_button(ui, theme, "×", false, Vec2::new(18.0, 18.0), 9.0)
                                .on_hover_text(format!("Delete '{}'", cp.name))
                                .clicked()
                            {
                                delete_idx = Some(idx);
                            }
                        });
                    }
                });
                if let Some(idx) = apply_idx {
                    if let Some(cp) = cfg.custom_presets.get(idx).cloned() {
                        cfg.bg_color = cp.bg_color;
                        cfg.accent_color = cp.accent_color;
                        cfg.radius = cp.radius;
                        cfg.distance = cp.distance;
                        cfg.light_intensity = cp.light_intensity;
                        cfg.dark_intensity = cp.dark_intensity;
                        cfg.intensity =
                            ((cp.light_intensity as u16 + cp.dark_intensity as u16) / 2) as u8;
                        cfg.blur = cp.blur;
                        state.sync_hex_fields(cfg);
                        state.status_msg = Some(format!("Applied preset: {}", cp.name));
                        dirty = true;
                    }
                }
                if let Some(idx) = delete_idx {
                    let removed = cfg.custom_presets.remove(idx);
                    state.status_msg = Some(format!("Deleted preset: {}", removed.name));
                    dirty = true;
                }
            }

            if let Some(ref msg) = state.status_msg {
                ui.add_space(14.0);
                ui.label(
                    RichText::new(msg)
                        .font(FontId::monospace(10.0))
                        .color(theme.accent),
                );
            }
        });

    // ── RIGHT COLUMN: Live Preview + Colors + 5 Sliders + Profile Notification Mode ──
    let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
    ScrollArea::vertical()
        .id_salt("theme_studio_right_scroll")
        .show(&mut right_ui, |ui| {
            // 1. Live Neumorphic Preview Card
            let preview_h = 84.0;
            let (prev_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), preview_h), Sense::hover());
            draw_neu_outset(ui.painter(), prev_rect, theme.radius_card, NeuElevation::Card, theme, None);
            let mut p_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(prev_rect.shrink2(Vec2::new(16.0, 12.0))));
            p_ui.vertical(|ui| {
                ui.label(
                    RichText::new("LIVE NEUMORPHIC PREVIEW")
                        .font(FontId::monospace(9.5))
                        .color(theme.text_muted),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let _ = neu_button(ui, theme, "BUTTON", false, Vec2::new(78.0, 34.0), 10.5);
                    let inp_w = (ui.available_width() - 94.0).max(100.0);
                    neu_text_input(
                        ui,
                        theme,
                        &mut state.preview_input,
                        "Inset Input...",
                        inp_w,
                        34.0,
                    );
                    let _ = neu_button(ui, theme, "ACTIVE", true, Vec2::new(78.0, 34.0), 10.5);
                });
            });

            ui.add_space(18.0);

            // 2. Background Color
            if render_color_row(
                ui,
                theme,
                "Background Color",
                "Custom Background Color:",
                &mut cfg.bg_color,
                &mut state.bg_hex_input,
            ) {
                dirty = true;
            }

            ui.add_space(14.0);

            // 3. Elements Color (Accent)
            if render_color_row(
                ui,
                theme,
                "Elements Color (Secondary / Accent)",
                "Custom Accent Color:",
                &mut cfg.accent_color,
                &mut state.accent_hex_input,
            ) {
                dirty = true;
            }

            ui.add_space(18.0);

            // 4. Neumorphism Effect Controls (Radius up to 60px matching legacy presets!)
            ui.label(
                RichText::new("Neumorphism Effect Controls")
                    .font(FontId::proportional(13.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.add_space(10.0);

            let mut any_slider_changed = false;
            if render_slider_row(ui, theme, "Radius", &mut cfg.radius, 0..=60, "px") {
                any_slider_changed = true;
            }
            if render_slider_row(ui, theme, "Distance", &mut cfg.distance, 1..=10, "px") {
                any_slider_changed = true;
            }
            if render_slider_row(ui, theme, "Light Shadow", &mut cfg.light_intensity, 1..=100, "%") {
                any_slider_changed = true;
            }
            if render_slider_row(ui, theme, "Dark Shadow", &mut cfg.dark_intensity, 1..=100, "%") {
                any_slider_changed = true;
            }
            if render_slider_row(ui, theme, "Blur", &mut cfg.blur, 0..=25, "px") {
                any_slider_changed = true;
            }
            if any_slider_changed {
                cfg.intensity =
                    ((cfg.light_intensity as u16 + cfg.dark_intensity as u16) / 2) as u8;
                dirty = true;
            }

            ui.add_space(18.0);

            // 5. Profile Switch Notification Mode (global OSD setting)
            ui.label(
                RichText::new("Profile Switch Notification")
                    .font(FontId::proportional(13.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new("Choose what appears on screen when switching profiles")
                    .font(FontId::proportional(9.5))
                    .color(theme.text_muted),
            );
            ui.add_space(8.0);
            let cur_mode = cfg.effective_notification_mode().to_string();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (lbl, val) in [
                    ("Icon & Text", "both"),
                    ("Icon Only", "icon"),
                    ("Text Only", "text"),
                    ("Disabled", "off"),
                ] {
                    if neu_button(ui, theme, lbl, cur_mode == val, Vec2::new(88.0, 30.0), 9.4)
                        .clicked()
                    {
                        cfg.set_notification_mode(val);
                        dirty = true;
                        preview_osd = val != "off";
                    }
                }
            });
        });

    if matches!(action, ThemeStudioAction::None) {
        if preview_osd {
            ThemeStudioAction::ChangedAndPreviewOsd
        } else if dirty {
            ThemeStudioAction::Changed
        } else {
            ThemeStudioAction::None
        }
    } else {
        action
    }
}

fn render_color_row(
    ui: &mut Ui,
    theme: &NeuTheme,
    heading: &str,
    sub_label: &str,
    color_hex: &mut String,
    hex_input: &mut String,
) -> bool {
    let mut changed = false;
    ui.label(
        RichText::new(heading)
            .font(FontId::proportional(13.0))
            .color(theme.text_primary)
            .strong(),
    );
    ui.add_space(6.0);

    let (row_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
    draw_neu_inset(ui.painter(), row_rect, theme.radius_btn, NeuElevation::Sm, theme, false);

    let mut r_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(row_rect.shrink2(Vec2::new(14.0, 6.0))));
    r_ui.horizontal_centered(|ui| {
        ui.label(
            RichText::new(sub_label)
                .font(FontId::proportional(10.5))
                .color(theme.text_secondary),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;

            let (hex_rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 28.0), Sense::hover());
            draw_neu_outset(ui.painter(), hex_rect, theme.radius_thumb, NeuElevation::Sm, theme, None);
            let mut h_ui = ui.new_child(egui::UiBuilder::new().max_rect(hex_rect.shrink2(Vec2::new(8.0, 3.0))));
            let resp = h_ui
                .centered_and_justified(|ui| {
                    ui.add(
                        TextEdit::singleline(hex_input)
                            .char_limit(7)
                            .font(FontId::monospace(10.5))
                            .text_color(theme.text_primary)
                            .frame(false),
                    )
                })
                .inner;
            let clean = hex_input.trim().trim_start_matches('#');
            if (resp.changed() && clean.len() == 6) || resp.lost_focus() {
                if let Some(parsed) = parse_hex(hex_input) {
                    let norm = color_to_hex(parsed);
                    if *color_hex != norm {
                        *color_hex = norm.clone();
                        changed = true;
                    }
                    if resp.lost_focus() {
                        *hex_input = norm;
                    }
                }
            }

            // RGB-only color picker (no unused alpha channel!)
            let cur_c = parse_hex(color_hex).unwrap_or(theme.accent);
            let mut rgb = [cur_c.r(), cur_c.g(), cur_c.b()];
            let picker_resp = ui.color_edit_button_srgb(&mut rgb);
            if picker_resp.changed() {
                let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                *color_hex = color_to_hex(c);
                *hex_input = color_hex.to_uppercase();
                changed = true;
            }

            let (ico_r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            draw_palette_mini(ui.painter(), ico_r, theme.text_muted);
        });
    });
    changed
}

fn render_slider_row(
    ui: &mut Ui,
    theme: &NeuTheme,
    label: &str,
    value: &mut u8,
    range: std::ops::RangeInclusive<u8>,
    unit: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (lbl_r, _) = ui.allocate_exact_size(Vec2::new(98.0, 26.0), Sense::hover());
        ui.painter().text(
            lbl_r.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.0),
            theme.text_primary,
        );

        let badge_txt = format!("{}{unit}", *value);
        let (badge_r, _) = ui.allocate_exact_size(Vec2::new(48.0, 24.0), Sense::hover());
        draw_neu_inset(ui.painter(), badge_r, theme.radius_badge.max(3.0), NeuElevation::Sm, theme, false);
        ui.painter().text(
            badge_r.center(),
            Align2::CENTER_CENTER,
            badge_txt,
            FontId::monospace(10.0),
            theme.accent,
        );

        changed = neu_slider(ui, theme, value, range);
    });
    ui.add_space(6.0);
    changed
}
