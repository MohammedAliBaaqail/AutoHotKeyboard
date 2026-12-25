use crate::config::AppConfig;
use crate::engine::keys::format_hotkey_human;
use crate::engine::system_tools::{action_friendly_name, action_short_label, SYSTEM_ACTIONS};
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_slider, neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::{neu_badge, neu_hotkey_recorder};
use egui::{Align2, ComboBox, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::Value;

#[derive(Default)]
pub struct RadialMenuUiState {
    pub capturing_trigger: bool,
}

pub enum RadialMenuAction {
    None,
    Changed,
    StartCapture,
    CancelCapture,
    PreviewLive,
}

fn slice_combo(ui: &mut Ui, id: &str, value: &mut String, width: f32) -> bool {
    let mut changed = false;
    let lbl = action_friendly_name(value).to_string();
    ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(lbl)
        .show_ui(ui, |ui| {
            for &(aid, albl) in SYSTEM_ACTIONS {
                if ui.selectable_label(*value == aid, albl).clicked() {
                    *value = aid.to_string();
                    changed = true;
                }
            }
        });
    changed
}

pub fn render_radial_menu(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut RadialMenuUiState,
) -> RadialMenuAction {
    let mut action = RadialMenuAction::None;
    let mut dirty = false;
    let rm = &mut config.radial_menu;
    while rm.slices.len() < 8 {
        rm.slices.push("None".into());
    }

    let gap = 18.0;
    let col_w = ((ui.available_width() - gap) * 0.5).max(320.0);
    let col_h = (ui.available_height() - 6.0).max(420.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // ── LEFT CARD: Live Neumorphic Pie Wheel Preview (matches docs/screenshots/radial-menu.png) ──
        let (lr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), lr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut lc = ui.new_child(egui::UiBuilder::new().max_rect(lr.shrink2(Vec2::new(18.0, 16.0))));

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
                let mut on = rm.is_enabled();
                if neu_toggle_switch(ui, theme, &mut on).changed() {
                    rm.enabled = Value::from(if on { 1 } else { 0 });
                    dirty = true;
                }
            });
        });
        lc.add_space(12.0);

        let well_h = (lc.available_height() - 52.0).max(260.0);
        let (wr, _) = lc.allocate_exact_size(Vec2::new(lc.available_width(), well_h), Sense::hover());
        draw_neu_inset(lc.painter(), wr, theme.radius_card, NeuElevation::Sm, theme, false);

        // Draw raised wheel preview centered inside well
        let wheel_sz = (well_h - 46.0).min(wr.width() - 46.0).clamp(210.0, 290.0);
        let wheel_r = Rect::from_center_size(wr.center(), Vec2::splat(wheel_sz));
        let wheel_rad = if theme.radius < 0.5 {
            0.0
        } else {
            (theme.radius * 4.0).min(wheel_sz * 0.5)
        };
        draw_neu_outset(lc.painter(), wheel_r, wheel_rad, NeuElevation::Lg, theme, None);

        let is_4 = rm.slice_count == 4;
        let indices: &[usize] = if is_4 { &[0, 2, 4, 6] } else { &[0, 1, 2, 3, 4, 5, 6, 7] };
        let tags: &[&str] = if is_4 { &["N", "E", "S", "W"] } else { &["N", "NE", "E", "SE", "S", "SW", "W", "NW"] };
        let orbit = wheel_sz * 0.34;
        let step_deg = 360.0 / indices.len() as f32;

        for (i, &slice_idx) in indices.iter().enumerate() {
            let rad = (i as f32 * step_deg).to_radians();
            let pos = Pos2::new(
                wheel_r.center().x + rad.sin() * orbit,
                wheel_r.center().y - rad.cos() * orbit,
            );
            lc.painter().text(
                pos + Vec2::new(0.0, -7.0),
                Align2::CENTER_CENTER,
                tags[i],
                FontId::monospace(9.5),
                theme.accent,
            );
            lc.painter().text(
                pos + Vec2::new(0.0, 7.0),
                Align2::CENTER_CENTER,
                action_short_label(&rm.slices[slice_idx]),
                FontId::proportional(9.5),
                theme.text_primary,
            );
        }

        // Center hub
        let hub_r = Rect::from_center_size(wheel_r.center(), Vec2::splat(68.0));
        draw_neu_outset(lc.painter(), hub_r, theme.radius_card.min(18.0), NeuElevation::Sm, theme, None);
        lc.painter().rect_stroke(
            hub_r,
            CornerRadius::same(theme.radius_card.min(18.0).round() as u8),
            Stroke::new(1.5_f32, theme.accent),
            StrokeKind::Inside,
        );
        let hub_lbl = if rm.center_action.trim().is_empty() || rm.center_action.eq_ignore_ascii_case("None") {
            "DISMISS"
        } else {
            action_short_label(&rm.center_action)
        };
        lc.painter().text(
            hub_r.center(),
            Align2::CENTER_CENTER,
            hub_lbl,
            FontId::monospace(9.0),
            theme.accent,
        );

        lc.add_space(10.0);
        lc.centered_and_justified(|ui| {
            if neu_button(ui, theme, "Preview Live Pie Wheel", false, Vec2::new(190.0, 34.0), 10.2).clicked() {
                action = RadialMenuAction::PreviewLive;
            }
        });

        // ── RIGHT CARD: Trigger & Slice Setup ──
        let (rr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), rr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut rc = ui.new_child(egui::UiBuilder::new().max_rect(rr.shrink2(Vec2::new(18.0, 16.0))));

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
                // Activation Trigger
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Trigger:").font(FontId::proportional(10.0)).color(theme.text_secondary));
                    let disp = format_hotkey_human(&rm.trigger_button);
                    if neu_hotkey_recorder(ui, theme, &disp, "Record key...", st.capturing_trigger, 140.0, 28.0).clicked() {
                        st.capturing_trigger = !st.capturing_trigger;
                        action = if st.capturing_trigger {
                            RadialMenuAction::StartCapture
                        } else {
                            RadialMenuAction::CancelCapture
                        };
                    }
                    for (lbl, val) in [("MButton", "MButton"), ("X1", "XButton1"), ("X2", "XButton2")] {
                        if neu_button(ui, theme, lbl, rm.trigger_button == val, Vec2::new(50.0, 26.0), 8.8).clicked() {
                            rm.trigger_button = val.to_string();
                            dirty = true;
                        }
                    }
                });
                ui.add_space(10.0);

                // Wheel Diameter slider (140..=260 px)
                let mut rad_u8 = (rm.wheel_radius as i32 - 140).clamp(0, 120) as u8;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Wheel Diameter:").font(FontId::proportional(10.0)).color(theme.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_badge(ui, theme, &format!("{} px", rm.wheel_radius), theme.accent, 60.0);
                    });
                });
                if neu_slider(ui, theme, &mut rad_u8, 0..=120) {
                    rm.wheel_radius = 140 + rad_u8 as u32;
                    dirty = true;
                }
                ui.add_space(10.0);

                // Slice Layout Mode
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Slice Layout Mode:").font(FontId::proportional(10.0)).color(theme.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if neu_button(ui, theme, "4 Slices", rm.slice_count == 4, Vec2::new(78.0, 26.0), 9.5).clicked() {
                            rm.slice_count = 4;
                            dirty = true;
                        }
                        if neu_button(ui, theme, "8 Slices", rm.slice_count != 4, Vec2::new(78.0, 26.0), 9.5).clicked() {
                            rm.slice_count = 8;
                            dirty = true;
                        }
                    });
                });
                ui.add_space(8.0);

                // Center Hub Click
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Center Hub Click:").font(FontId::proportional(10.0)).color(theme.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if slice_combo(ui, "rm_center", &mut rm.center_action, 190.0) {
                            dirty = true;
                        }
                    });
                });
                ui.add_space(12.0);

                let slice_labels = [
                    "↑  Slice 1 (North)",
                    "↗  Slice 2 (North-East)",
                    "→  Slice 3 (East)",
                    "↘  Slice 4 (South-East)",
                    "↓  Slice 5 (South)",
                    "↙  Slice 6 (South-West)",
                    "←  Slice 7 (West)",
                    "↖  Slice 8 (North-West)",
                ];
                let active_idxs: &[usize] = if rm.slice_count == 4 { &[0, 2, 4, 6] } else { &[0, 1, 2, 3, 4, 5, 6, 7] };
                for &idx in active_idxs {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(slice_labels[idx]).font(FontId::proportional(9.8)).color(theme.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let id = format!("rm_slice_{idx}");
                            if slice_combo(ui, &id, &mut rm.slices[idx], 190.0) {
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
