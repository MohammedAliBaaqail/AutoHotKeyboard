use crate::config::AppConfig;
use crate::engine::system_tools::{action_friendly_name, SYSTEM_ACTIONS};
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_slider, neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::{draw_monitor_icon, neu_badge};
use egui::{Align2, ComboBox, FontId, Rect, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::Value;

fn action_combo(ui: &mut Ui, id: &str, value: &mut String, width: f32) -> bool {
    let mut changed = false;
    let selected_lbl = action_friendly_name(value).to_string();
    ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(selected_lbl)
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

pub fn render_gestures_corners(ui: &mut Ui, theme: &NeuTheme, config: &mut AppConfig) -> bool {
    let mut dirty = false;
    let mg = &mut config.mouse_gestures;

    let gap = 18.0;
    let col_w = ((ui.available_width() - gap) * 0.5).max(320.0);
    let col_h = (ui.available_height() - 6.0).max(420.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // ── LEFT CARD: Screen Hot Corners (matches docs/screenshots/gestures-corners.png) ──
        let (lr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), lr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut lc = ui.new_child(egui::UiBuilder::new().max_rect(lr.shrink2(Vec2::new(18.0, 16.0))));

        lc.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Screen Hot Corners")
                        .font(FontId::proportional(12.0))
                        .color(theme.text_primary)
                        .strong(),
                );
                ui.label(
                    RichText::new("Trigger actions when holding mouse in screen corners")
                        .font(FontId::proportional(9.2))
                        .color(theme.text_muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut on = mg.are_corners_enabled();
                if neu_toggle_switch(ui, theme, &mut on).changed() {
                    mg.corners_enabled = Value::from(if on { 1 } else { 0 });
                    dirty = true;
                }
            });
        });
        lc.add_space(14.0);

        // Dwell Duration slider (50..=1000 ms -> mapped via 1..=20 * 50ms)
        let mut dwell_step = (mg.dwell_duration / 50).clamp(1, 20) as u8;
        lc.horizontal(|ui| {
            ui.label(RichText::new("Corner Dwell Duration:").font(FontId::proportional(10.0)).color(theme.text_secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                neu_badge(ui, theme, &format!("{} ms", mg.dwell_duration), theme.accent, 64.0);
            });
        });
        if neu_slider(&mut lc, theme, &mut dwell_step, 1..=20) {
            mg.dwell_duration = dwell_step as u32 * 50;
            dirty = true;
        }
        lc.add_space(10.0);

        // Sensitive Zone slider (6..=30 px)
        let mut zone = mg.corner_size.clamp(6, 30);
        lc.horizontal(|ui| {
            ui.label(RichText::new("Corner Sensitive Zone:").font(FontId::proportional(10.0)).color(theme.text_secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                neu_badge(ui, theme, &format!("{zone} px"), theme.accent, 58.0);
            });
        });
        if neu_slider(&mut lc, theme, &mut zone, 6..=30) {
            mg.corner_size = zone;
            dirty = true;
        }
        lc.add_space(10.0);

        lc.horizontal(|ui| {
            ui.label(RichText::new("Displays:").font(FontId::proportional(10.0)).color(theme.text_secondary));
            let is_primary = mg.monitor_mode.eq_ignore_ascii_case("primary");
            if neu_button(ui, theme, "All Monitors", !is_primary, Vec2::new(98.0, 26.0), 9.2).clicked() {
                mg.monitor_mode = "all".into();
                dirty = true;
            }
            if neu_button(ui, theme, "Primary Only", is_primary, Vec2::new(98.0, 26.0), 9.2).clicked() {
                mg.monitor_mode = "primary".into();
                dirty = true;
            }
        });
        lc.add_space(14.0);

        // Interactive Corner Screen Box
        let box_h = (lc.available_height() - 6.0).max(170.0);
        let (br, _) = lc.allocate_exact_size(Vec2::new(lc.available_width(), box_h), Sense::hover());
        draw_neu_inset(lc.painter(), br, theme.radius_card, NeuElevation::Sm, theme, false);
        let mut bc = lc.new_child(egui::UiBuilder::new().max_rect(br.shrink2(Vec2::new(14.0, 14.0))));
        let dd_w = ((bc.available_width() - 24.0) * 0.5).clamp(110.0, 180.0);

        bc.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("TOP LEFT").font(FontId::monospace(8.5)).color(theme.accent).strong());
                if action_combo(ui, "hc_tl", &mut mg.corner_top_left, dd_w) {
                    dirty = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("TOP RIGHT").font(FontId::monospace(8.5)).color(theme.accent).strong());
                    if action_combo(ui, "hc_tr", &mut mg.corner_top_right, dd_w) {
                        dirty = true;
                    }
                });
            });
        });

        let center_y = br.center().y;
        draw_monitor_icon(
            lc.painter(),
            Rect::from_center_size(egui::Pos2::new(br.center().x, center_y - 10.0), Vec2::splat(28.0)),
            theme.text_muted,
        );
        lc.painter().text(
            egui::Pos2::new(br.center().x, center_y + 18.0),
            Align2::CENTER_CENTER,
            "Hold mouse in any corner for dwell duration",
            FontId::proportional(9.2),
            theme.text_muted,
        );

        let bot_rect = Rect::from_min_max(
            egui::Pos2::new(br.left() + 14.0, br.bottom() - 56.0),
            egui::Pos2::new(br.right() - 14.0, br.bottom() - 12.0),
        );
        let mut bot = lc.new_child(egui::UiBuilder::new().max_rect(bot_rect));
        bot.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("BOTTOM LEFT").font(FontId::monospace(8.5)).color(theme.accent).strong());
                if action_combo(ui, "hc_bl", &mut mg.corner_bottom_left, dd_w) {
                    dirty = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("BOTTOM RIGHT").font(FontId::monospace(8.5)).color(theme.accent).strong());
                    if action_combo(ui, "hc_br", &mut mg.corner_bottom_right, dd_w) {
                        dirty = true;
                    }
                });
            });
        });

        // ── RIGHT CARD: Mouse Stroke Gestures ──
        let (rr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), rr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut rc = ui.new_child(egui::UiBuilder::new().max_rect(rr.shrink2(Vec2::new(18.0, 16.0))));

        rc.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Mouse Stroke Gestures")
                        .font(FontId::proportional(12.0))
                        .color(theme.text_primary)
                        .strong(),
                );
                ui.label(
                    RichText::new("Hold trigger button and swipe mouse to execute actions")
                        .font(FontId::proportional(9.2))
                        .color(theme.text_muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut on = mg.are_gestures_enabled();
                if neu_toggle_switch(ui, theme, &mut on).changed() {
                    mg.gestures_enabled = Value::from(if on { 1 } else { 0 });
                    dirty = true;
                }
            });
        });
        rc.add_space(10.0);

        ScrollArea::vertical()
            .id_salt("ahk_gestures_right_scroll")
            .show(&mut rc, |ui| {
                // Trigger Button
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Trigger Button:").font(FontId::proportional(10.0)).color(theme.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ComboBox::from_id_salt("mg_trig_btn")
                            .width(155.0)
                            .selected_text(match mg.trigger_button.as_str() {
                                "MButton" => "Middle Button",
                                "XButton1" => "Side Back (X1)",
                                "XButton2" => "Side Forward (X2)",
                                _ => "Right Button",
                            })
                            .show_ui(ui, |ui| {
                                for (val, lbl) in [
                                    ("RButton", "Right Button"),
                                    ("MButton", "Middle Button"),
                                    ("XButton1", "Side Back (X1)"),
                                    ("XButton2", "Side Forward (X2)"),
                                ] {
                                    if ui.selectable_label(mg.trigger_button == val, lbl).clicked() {
                                        mg.trigger_button = val.to_string();
                                        dirty = true;
                                    }
                                }
                            });
                    });
                });
                ui.add_space(8.0);

                // Duration Limit slider (200..=1500ms)
                let mut to_step = (mg.gesture_timeout / 50).clamp(4, 30) as u8;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Gesture Duration Limit:").font(FontId::proportional(9.8)).color(theme.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_badge(ui, theme, &format!("{} ms", mg.gesture_timeout), theme.accent, 64.0);
                    });
                });
                if neu_slider(ui, theme, &mut to_step, 4..=30) {
                    mg.gesture_timeout = to_step as u32 * 50;
                    dirty = true;
                }
                ui.add_space(6.0);

                // Min Stroke Distance slider (20..=120px)
                let mut thresh = mg.stroke_threshold.clamp(20, 120) as u8;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Min Stroke Distance:").font(FontId::proportional(9.8)).color(theme.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_badge(ui, theme, &format!("{thresh} px"), theme.accent, 58.0);
                    });
                });
                if neu_slider(ui, theme, &mut thresh, 20..=120) {
                    mg.stroke_threshold = thresh as u32;
                    dirty = true;
                }
                ui.add_space(10.0);

                // 8 Stroke Directions
                let swipes: Vec<(&str, &str, &mut String)> = vec![
                    ("mg_l", "←  Swipe Left", &mut mg.action_left),
                    ("mg_r", "→  Swipe Right", &mut mg.action_right),
                    ("mg_u", "↑  Swipe Up", &mut mg.action_up),
                    ("mg_d", "↓  Swipe Down", &mut mg.action_down),
                    ("mg_ul", "↖  Swipe Up-Left", &mut mg.action_up_left),
                    ("mg_ur", "↗  Swipe Up-Right", &mut mg.action_up_right),
                    ("mg_dl", "↙  Swipe Down-Left", &mut mg.action_down_left),
                    ("mg_dr", "↘  Swipe Down-Right", &mut mg.action_down_right),
                ];
                for (cid, lbl, target) in swipes {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(lbl).font(FontId::proportional(10.0)).color(theme.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_combo(ui, cid, target, 180.0) {
                                dirty = true;
                            }
                        });
                    });
                    ui.add_space(5.0);
                }

                ui.add_space(8.0);
                // Wheel Gesture
                ui.horizontal(|ui| {
                    let mut wg = mg.is_wheel_enabled();
                    if neu_toggle_switch(ui, theme, &mut wg).changed() {
                        mg.wheel_gesture_enabled = Value::from(if wg { 1 } else { 0 });
                        dirty = true;
                    }
                    ui.label(RichText::new("Hold Trigger + Wheel:").font(FontId::proportional(9.8)).color(theme.text_primary));
                    let is_tabs = mg.wheel_mode.eq_ignore_ascii_case("tabs");
                    if neu_button(ui, theme, "Volume", !is_tabs, Vec2::new(62.0, 24.0), 9.0).clicked() {
                        mg.wheel_mode = "volume".into();
                        dirty = true;
                    }
                    if neu_button(ui, theme, "Tabs", is_tabs, Vec2::new(54.0, 24.0), 9.0).clicked() {
                        mg.wheel_mode = "tabs".into();
                        dirty = true;
                    }
                });
                ui.add_space(6.0);

                // Rocker Gestures
                ui.horizontal(|ui| {
                    let mut rk = mg.is_rocker_enabled();
                    if neu_toggle_switch(ui, theme, &mut rk).changed() {
                        mg.rocker_enabled = Value::from(if rk { 1 } else { 0 });
                        dirty = true;
                    }
                    ui.label(RichText::new("Mouse Rocker Gestures (L+R / R+L)").font(FontId::proportional(9.8)).color(theme.text_primary));
                });
                if mg.is_rocker_enabled() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hold R + L Click:").font(FontId::proportional(9.2)).color(theme.text_muted));
                        if action_combo(ui, "rk_l", &mut mg.action_rocker_left, 165.0) {
                            dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hold L + R Click:").font(FontId::proportional(9.2)).color(theme.text_muted));
                        if action_combo(ui, "rk_r", &mut mg.action_rocker_right, 165.0) {
                            dirty = true;
                        }
                    });
                }
            });
    });

    dirty
}
