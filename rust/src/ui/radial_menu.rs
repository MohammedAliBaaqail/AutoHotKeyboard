use crate::config::AppConfig;
use crate::engine::keys::format_hotkey_human;
use crate::engine::system_tools::action_short_label;
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_slider, neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{neu_badge, neu_hotkey_recorder, render_full_action_combo};
use egui::{
    Align2, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};
use serde_json::Value;

#[derive(Default)]
pub struct RadialMenuUiState {
    pub capturing_trigger: bool,
    pub hovered_slice: Option<usize>,
}

pub enum RadialMenuAction {
    None,
    Changed,
    StartCapture,
    CancelCapture,
    PreviewLive,
}

fn friendly_action_label_ext(id: &str, config: &AppConfig) -> String {
    let t = id.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return "Empty".to_string();
    }
    if t.starts_with("al-") {
        if let Some(it) = config
            .app_launcher
            .items
            .iter()
            .find(|i| i.id == t || t.strip_prefix("al-") == Some(i.id.as_str()))
        {
            return if it.name.trim().is_empty() {
                "App".to_string()
            } else {
                it.name.chars().take(12).collect()
            };
        }
    }
    if t.starts_with("macro-") {
        if let Some(it) = config
            .macro_recorder
            .items
            .iter()
            .find(|i| i.id == t || t.strip_prefix("macro-") == Some(i.id.as_str()))
        {
            return if it.name.trim().is_empty() {
                "Macro".to_string()
            } else {
                it.name.chars().take(12).collect()
            };
        }
    }
    if t.starts_with("ms-") {
        if let Some(it) = config
            .auto_clicker
            .items
            .iter()
            .find(|i| i.id == t || t.strip_prefix("ms-") == Some(i.id.as_str()))
        {
            return if it.name.trim().is_empty() {
                "Script".to_string()
            } else {
                it.name.chars().take(12).collect()
            };
        }
    }
    action_short_label(t).to_string()
}

pub fn render_radial_menu(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut RadialMenuUiState,
) -> RadialMenuAction {
    let mut action = RadialMenuAction::None;
    let mut dirty = false;
    while config.radial_menu.slices.len() < 8 {
        config.radial_menu.slices.push("None".into());
    }
    let rm_enabled = config.radial_menu.is_enabled();
    let rm_slice_count = config.radial_menu.slice_count;
    let rm_wheel_radius = config.radial_menu.wheel_radius;
    let rm_center_action = config.radial_menu.center_action.clone();
    let rm_slices_snapshot = config.radial_menu.slices.clone();

    let gap = 18.0;
    let col_w = ((ui.available_width() - gap) * 0.5).max(320.0);
    let col_h = (ui.available_height() - 6.0).max(420.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // ── LEFT CARD: Interactive Neumorphic Pie Wheel Preview ──
        let (lr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), lr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut lc = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(lr.shrink2(Vec2::new(18.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );

        lc.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Radial Menu (Pie Wheel)")
                        .font(FontId::proportional(12.0))
                        .color(theme.text_primary)
                        .strong(),
                );
                ui.label(
                    RichText::new("Circular popup wheel centered on mouse cursor")
                        .font(FontId::proportional(9.2))
                        .color(theme.text_muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut on = rm_enabled;
                if neu_toggle_switch(ui, theme, &mut on).changed() {
                    config.radial_menu.enabled = Value::from(if on { 1 } else { 0 });
                    dirty = true;
                }
            });
        });
        lc.add_space(12.0);

        let well_h = (lc.available_height() - 52.0).max(260.0);
        let (wr, well_resp) =
            lc.allocate_exact_size(Vec2::new(lc.available_width(), well_h), Sense::hover());
        draw_neu_inset(lc.painter(), wr, theme.radius_card, NeuElevation::Sm, theme, false);

        // Dynamically scale preview wheel with wheel_radius slider (140..=260)
        let max_fit = (well_h - 38.0).min(wr.width() - 38.0).max(160.0);
        let scale_t = ((rm_wheel_radius as f32 - 140.0) / 120.0).clamp(0.0, 1.0);
        let wheel_sz = (max_fit * (0.72 + 0.28 * scale_t)).clamp(160.0, 300.0);
        let wheel_r = Rect::from_center_size(wr.center(), Vec2::splat(wheel_sz));
        let wheel_rad = if theme.radius < 0.5 {
            0.0
        } else {
            (theme.radius * 4.5).min(wheel_sz * 0.5)
        };
        draw_neu_outset(lc.painter(), wheel_r, wheel_rad, NeuElevation::Lg, theme, None);

        let is_4 = rm_slice_count == 4;
        let indices: &[usize] = if is_4 {
            &[0, 2, 4, 6]
        } else {
            &[0, 1, 2, 3, 4, 5, 6, 7]
        };
        let key_hints: &[&str] = if is_4 {
            &["W", "D", "S", "A"]
        } else {
            &["W", "E", "D", "C", "S", "Z", "A", "Q"]
        };
        let count = indices.len();
        let step_deg = 360.0 / count as f32;
        let r_outer = wheel_sz * 0.5;
        let r_hub = 34.0_f32;

        // Interactive hover detection
        st.hovered_slice = None;
        if let Some(pos) = well_resp.hover_pos() {
            let dx = pos.x - wheel_r.center().x;
            let dy = pos.y - wheel_r.center().y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > r_hub && dist <= r_outer {
                let mut ang = dx.atan2(-dy).to_degrees();
                if ang < 0.0 {
                    ang += 360.0;
                }
                let wedge = (((ang + step_deg * 0.5) / step_deg).floor() as usize) % count;
                st.hovered_slice = Some(wedge);
            }
        }

        // Draw spoke dividers
        let spoke_stroke = Stroke::new(1.0_f32, with_alpha(theme.text_muted, 70));
        for i in 0..count {
            let a = ((i as f32 - 0.5) * step_deg).to_radians();
            let p1 = Pos2::new(
                wheel_r.center().x + a.sin() * r_hub,
                wheel_r.center().y - a.cos() * r_hub,
            );
            let p2 = Pos2::new(
                wheel_r.center().x + a.sin() * (r_outer - 3.0),
                wheel_r.center().y - a.cos() * (r_outer - 3.0),
            );
            lc.painter().line_segment([p1, p2], spoke_stroke);
        }

        let orbit = wheel_sz * 0.34;
        for (i, &slice_idx) in indices.iter().enumerate() {
            let rad = (i as f32 * step_deg).to_radians();
            let pos = Pos2::new(
                wheel_r.center().x + rad.sin() * orbit,
                wheel_r.center().y - rad.cos() * orbit,
            );
            let is_h = st.hovered_slice == Some(i);
            if is_h {
                lc.painter()
                    .circle_filled(pos, 26.0, with_alpha(theme.accent, 52));
                lc.painter()
                    .circle_stroke(pos, 26.0, Stroke::new(1.2_f32, theme.accent));
            }
            lc.painter().text(
                pos + Vec2::new(0.0, -7.0),
                Align2::CENTER_CENTER,
                key_hints[i],
                FontId::monospace(10.0),
                theme.accent,
            );
            let short = friendly_action_label_ext(&rm_slices_snapshot[slice_idx], config);
            lc.painter().text(
                pos + Vec2::new(0.0, 7.0),
                Align2::CENTER_CENTER,
                short,
                FontId::proportional(9.2),
                if is_h {
                    theme.accent
                } else {
                    theme.text_primary
                },
            );
        }

        // Center hub (updates dynamically with hovered slice!)
        let hub_r = Rect::from_center_size(wheel_r.center(), Vec2::splat(r_hub * 2.0));
        draw_neu_outset(
            lc.painter(),
            hub_r,
            theme.radius_card.min(18.0),
            NeuElevation::Sm,
            theme,
            None,
        );
        lc.painter().rect_stroke(
            hub_r,
            CornerRadius::same(theme.radius_card.min(18.0).round() as u8),
            Stroke::new(1.5_f32, theme.accent),
            StrokeKind::Inside,
        );
        let hub_lbl = if let Some(hi) = st.hovered_slice {
            friendly_action_label_ext(&rm_slices_snapshot[indices[hi]], config)
        } else if rm_center_action.trim().is_empty() || rm_center_action.eq_ignore_ascii_case("none")
        {
            "DISMISS".to_string()
        } else {
            friendly_action_label_ext(&rm_center_action, config)
        };
        lc.painter().text(
            hub_r.center(),
            Align2::CENTER_CENTER,
            hub_lbl,
            FontId::monospace(8.8),
            theme.accent,
        );

        if !rm_enabled {
            lc.painter().rect_filled(
                wr,
                CornerRadius::same(theme.radius_card.round() as u8),
                with_alpha(theme.bg, 110),
            );
        }

        lc.add_space(10.0);
        lc.vertical_centered(|ui| {
            if neu_button(ui, theme, "Preview Live Pie Wheel", false, Vec2::new(190.0, 34.0), 10.2)
                .clicked()
            {
                action = RadialMenuAction::PreviewLive;
            }
        });

        // ── RIGHT CARD: Trigger & Slice Setup ──
        let (rr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), rr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut rc = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rr.shrink2(Vec2::new(18.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );

        rc.label(
            RichText::new("Trigger & Slice Setup")
                .font(FontId::proportional(12.0))
                .color(theme.text_primary)
                .strong(),
        );
        rc.label(
            RichText::new("Customize wheel size, trigger, and assigned slice actions")
                .font(FontId::proportional(9.2))
                .color(theme.text_muted),
        );
        rc.add_space(10.0);

        ScrollArea::vertical()
            .id_salt("ahk_radial_right_scroll")
            .show(&mut rc, |ui| {
                // Activation Trigger (supports keyboard + mouse button capture & RButton quick pill)
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("Trigger:")
                            .font(FontId::proportional(10.0))
                            .color(theme.text_secondary),
                    );
                    let disp = format_hotkey_human(&config.radial_menu.trigger_button);
                    if neu_hotkey_recorder(
                        ui,
                        theme,
                        &disp,
                        "Record key/btn...",
                        st.capturing_trigger,
                        126.0,
                        28.0,
                    )
                    .clicked()
                    {
                        st.capturing_trigger = !st.capturing_trigger;
                        action = if st.capturing_trigger {
                            RadialMenuAction::StartCapture
                        } else {
                            RadialMenuAction::CancelCapture
                        };
                    }
                    for (lbl, val) in [
                        ("RBtn", "RButton"),
                        ("MBtn", "MButton"),
                        ("X1", "XButton1"),
                        ("X2", "XButton2"),
                    ] {
                        if neu_button(
                            ui,
                            theme,
                            lbl,
                            config.radial_menu.trigger_button.eq_ignore_ascii_case(val),
                            Vec2::new(40.0, 26.0),
                            8.6,
                        )
                        .clicked()
                        {
                            config.radial_menu.trigger_button = val.to_string();
                            dirty = true;
                        }
                    }
                });
                ui.add_space(10.0);

                // Wheel Diameter slider (140..=260 px)
                let mut rad_u8 = (config.radial_menu.wheel_radius as i32 - 140).clamp(0, 120) as u8;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Wheel Diameter:")
                            .font(FontId::proportional(10.0))
                            .color(theme.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_badge(
                            ui,
                            theme,
                            &format!("{} px", config.radial_menu.wheel_radius),
                            theme.accent,
                            60.0,
                        );
                    });
                });
                if neu_slider(ui, theme, &mut rad_u8, 0..=120) {
                    config.radial_menu.wheel_radius = 140 + rad_u8 as u32;
                    dirty = true;
                }
                ui.add_space(10.0);

                // Slice Layout Mode
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Slice Layout Mode:")
                            .font(FontId::proportional(10.0))
                            .color(theme.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if neu_button(
                            ui,
                            theme,
                            "4 Slices",
                            config.radial_menu.slice_count == 4,
                            Vec2::new(78.0, 26.0),
                            9.5,
                        )
                        .clicked()
                        {
                            config.radial_menu.slice_count = 4;
                            dirty = true;
                        }
                        if neu_button(
                            ui,
                            theme,
                            "8 Slices",
                            config.radial_menu.slice_count != 4,
                            Vec2::new(78.0, 26.0),
                            9.5,
                        )
                        .clicked()
                        {
                            config.radial_menu.slice_count = 8;
                            dirty = true;
                        }
                    });
                });
                ui.add_space(8.0);

                // Center Hub Click (uses dynamic full action combo!)
                let mut center_val = config.radial_menu.center_action.clone();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Center Hub [Space]:")
                            .font(FontId::proportional(10.0))
                            .color(theme.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if render_full_action_combo(ui, "rm_center", &mut center_val, config, 195.0)
                        {
                            config.radial_menu.center_action = center_val.clone();
                            dirty = true;
                        }
                    });
                });
                ui.add_space(12.0);

                let slice_labels = [
                    "Slice 1 [W] (North)",
                    "Slice 2 [E] (North-East)",
                    "Slice 3 [D] (East)",
                    "Slice 4 [C] (South-East)",
                    "Slice 5 [S/X] (South)",
                    "Slice 6 [Z] (South-West)",
                    "Slice 7 [A] (West)",
                    "Slice 8 [Q] (North-West)",
                ];
                let active_idxs: &[usize] = if config.radial_menu.slice_count == 4 {
                    &[0, 2, 4, 6]
                } else {
                    &[0, 1, 2, 3, 4, 5, 6, 7]
                };
                for &idx in active_idxs {
                    let mut slice_val = config.radial_menu.slices[idx].clone();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(slice_labels[idx])
                                .font(FontId::proportional(9.6))
                                .color(theme.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let id = format!("rm_slice_{idx}");
                            if render_full_action_combo(ui, &id, &mut slice_val, config, 195.0) {
                                config.radial_menu.slices[idx] = slice_val.clone();
                                dirty = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
    });

    if dirty {
        RadialMenuAction::Changed
    } else {
        action
    }
}
