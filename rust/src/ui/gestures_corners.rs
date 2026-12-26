use crate::config::AppConfig;
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_slider, neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{draw_monitor_icon, neu_badge, render_full_action_combo};
use egui::{Align2, ComboBox, CornerRadius, FontId, Rect, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::Value;

pub enum GesturesCornersAction {
    None,
    Changed,
    ChangedAndPreviewCorners { size: u8, monitor_mode: String },
}

pub fn render_gestures_corners(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
) -> GesturesCornersAction {
    let mut dirty = false;
    let mut preview_corners = false;

    let corners_on = config.mouse_gestures.are_corners_enabled();
    let gestures_on = config.mouse_gestures.are_gestures_enabled();
    let mon_mode_now = config.mouse_gestures.effective_monitor_mode().to_string();
    let wheel_mode_now = config.mouse_gestures.effective_wheel_mode().to_string();

    let gap = 18.0;
    let col_w = ((ui.available_width() - gap) * 0.5).max(320.0);
    let col_h = (ui.available_height() - 6.0).max(420.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // ── LEFT CARD: Screen Hot Corners ──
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
                let mut on = corners_on;
                if neu_toggle_switch(ui, theme, &mut on).changed() {
                    config.mouse_gestures.corners_enabled = Value::from(if on { 1 } else { 0 });
                    dirty = true;
                }
            });
        });
        lc.add_space(14.0);

        // Dwell Duration slider (50..=1000 ms in 25ms steps -> 2..=40)
        let mut dwell_step = ((config.mouse_gestures.dwell_duration as f32 / 25.0).round() as i32)
            .clamp(2, 40) as u8;
        lc.horizontal(|ui| {
            ui.label(
                RichText::new("Corner Dwell Duration:")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                neu_badge(
                    ui,
                    theme,
                    &format!("{} ms", config.mouse_gestures.dwell_duration),
                    theme.accent,
                    64.0,
                );
            });
        });
        if neu_slider(&mut lc, theme, &mut dwell_step, 2..=40) {
            config.mouse_gestures.dwell_duration = dwell_step as u32 * 25;
            dirty = true;
        }
        lc.add_space(10.0);

        // Corner Sensitive Zone slider (1..=30 px, matching legacy UI)
        let mut zone = config.mouse_gestures.corner_size.clamp(1, 30);
        lc.horizontal(|ui| {
            ui.label(
                RichText::new("Corner Sensitive Zone:")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                neu_badge(ui, theme, &format!("{zone} px"), theme.accent, 58.0);
            });
        });
        if neu_slider(&mut lc, theme, &mut zone, 1..=30) {
            config.mouse_gestures.corner_size = zone;
            dirty = true;
            preview_corners = true;
        }
        lc.add_space(10.0);

        lc.horizontal(|ui| {
            ui.label(
                RichText::new("Displays:")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_secondary),
            );
            let is_primary = mon_mode_now.eq_ignore_ascii_case("primary");
            if neu_button(ui, theme, "All Monitors", !is_primary, Vec2::new(98.0, 26.0), 9.2)
                .clicked()
            {
                config.mouse_gestures.monitor_mode = "all".into();
                config.mouse_gestures.extra.remove("targetDisplays");
                dirty = true;
                preview_corners = true;
            }
            if neu_button(ui, theme, "Primary Only", is_primary, Vec2::new(98.0, 26.0), 9.2)
                .clicked()
            {
                config.mouse_gestures.monitor_mode = "primary".into();
                config.mouse_gestures.extra.remove("targetDisplays");
                dirty = true;
                preview_corners = true;
            }
            if neu_button(ui, theme, "Preview", false, Vec2::new(66.0, 26.0), 9.0).clicked() {
                preview_corners = true;
            }
        });
        lc.add_space(14.0);

        // Interactive Corner Screen Box
        let box_h = (lc.available_height() - 6.0).max(170.0);
        let (br, _) = lc.allocate_exact_size(Vec2::new(lc.available_width(), box_h), Sense::hover());
        draw_neu_inset(lc.painter(), br, theme.radius_card, NeuElevation::Sm, theme, false);
        let mut bc = lc.new_child(
            egui::UiBuilder::new()
                .max_rect(br.shrink2(Vec2::new(14.0, 14.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        let dd_w = ((bc.available_width() - 24.0) * 0.5).clamp(110.0, 180.0);

        let mut tl = config.mouse_gestures.corner_top_left.clone();
        let mut tr = config.mouse_gestures.corner_top_right.clone();
        let mut bl = config.mouse_gestures.corner_bottom_left.clone();
        let mut br_act = config.mouse_gestures.corner_bottom_right.clone();

        bc.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("TOP LEFT")
                        .font(FontId::monospace(8.5))
                        .color(theme.accent)
                        .strong(),
                );
                if render_full_action_combo(ui, "hc_tl", &mut tl, config, dd_w) {
                    config.mouse_gestures.corner_top_left = tl.clone();
                    dirty = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("TOP RIGHT")
                            .font(FontId::monospace(8.5))
                            .color(theme.accent)
                            .strong(),
                    );
                    if render_full_action_combo(ui, "hc_tr", &mut tr, config, dd_w) {
                        config.mouse_gestures.corner_top_right = tr.clone();
                        dirty = true;
                    }
                });
            });
        });

        let center_y = br.center().y;
        draw_monitor_icon(
            lc.painter(),
            Rect::from_center_size(
                egui::Pos2::new(br.center().x, center_y - 10.0),
                Vec2::splat(28.0),
            ),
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
        let mut bot = lc.new_child(
            egui::UiBuilder::new()
                .max_rect(bot_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        bot.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("BOTTOM LEFT")
                        .font(FontId::monospace(8.5))
                        .color(theme.accent)
                        .strong(),
                );
                if render_full_action_combo(ui, "hc_bl", &mut bl, config, dd_w) {
                    config.mouse_gestures.corner_bottom_left = bl.clone();
                    dirty = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("BOTTOM RIGHT")
                            .font(FontId::monospace(8.5))
                            .color(theme.accent)
                            .strong(),
                    );
                    if render_full_action_combo(ui, "hc_br", &mut br_act, config, dd_w) {
                        config.mouse_gestures.corner_bottom_right = br_act.clone();
                        dirty = true;
                    }
                });
            });
        });

        if !corners_on {
            lc.painter().rect_filled(
                br,
                CornerRadius::same(theme.radius_card.round() as u8),
                with_alpha(theme.bg, 100),
            );
        }

        // ── RIGHT CARD: Mouse Stroke Gestures ──
        let (rr, _) = ui.allocate_exact_size(Vec2::new(col_w, col_h), Sense::hover());
        draw_neu_outset(ui.painter(), rr, theme.radius_card, NeuElevation::Card, theme, None);
        let mut rc = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rr.shrink2(Vec2::new(18.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );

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
                let mut on = gestures_on;
                if neu_toggle_switch(ui, theme, &mut on).changed() {
                    config.mouse_gestures.gestures_enabled = Value::from(if on { 1 } else { 0 });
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
                    ui.label(
                        RichText::new("Trigger Button:")
                            .font(FontId::proportional(10.0))
                            .color(theme.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ComboBox::from_id_salt("mg_trig_btn")
                            .width(155.0)
                            .selected_text(match config.mouse_gestures.trigger_button.as_str() {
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
                                    if ui
                                        .selectable_label(
                                            config.mouse_gestures.trigger_button == val,
                                            lbl,
                                        )
                                        .clicked()
                                    {
                                        config.mouse_gestures.trigger_button = val.to_string();
                                        dirty = true;
                                    }
                                }
                            });
                    });
                });
                ui.add_space(8.0);

                // Duration Limit slider (200..=1500ms)
                let mut to_step = (config.mouse_gestures.gesture_timeout / 50).clamp(4, 30) as u8;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Gesture Duration Limit:")
                            .font(FontId::proportional(9.8))
                            .color(theme.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_badge(
                            ui,
                            theme,
                            &format!("{} ms", config.mouse_gestures.gesture_timeout),
                            theme.accent,
                            64.0,
                        );
                    });
                });
                if neu_slider(ui, theme, &mut to_step, 4..=30) {
                    config.mouse_gestures.gesture_timeout = to_step as u32 * 50;
                    dirty = true;
                }
                ui.add_space(6.0);

                // Min Stroke Distance slider (20..=120px)
                let mut thresh = config.mouse_gestures.stroke_threshold.clamp(20, 120) as u8;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Min Stroke Distance:")
                            .font(FontId::proportional(9.8))
                            .color(theme.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_badge(ui, theme, &format!("{thresh} px"), theme.accent, 58.0);
                    });
                });
                if neu_slider(ui, theme, &mut thresh, 20..=120) {
                    config.mouse_gestures.stroke_threshold = thresh as u32;
                    dirty = true;
                }
                ui.add_space(10.0);

                // 8 Stroke Directions (uses shared dynamic action combo)
                let mut vals = [
                    config.mouse_gestures.action_left.clone(),
                    config.mouse_gestures.action_right.clone(),
                    config.mouse_gestures.action_up.clone(),
                    config.mouse_gestures.action_down.clone(),
                    config.mouse_gestures.action_up_left.clone(),
                    config.mouse_gestures.action_up_right.clone(),
                    config.mouse_gestures.action_down_left.clone(),
                    config.mouse_gestures.action_down_right.clone(),
                ];
                let labels = [
                    ("mg_l", "←  Swipe Left"),
                    ("mg_r", "→  Swipe Right"),
                    ("mg_u", "↑  Swipe Up"),
                    ("mg_d", "↓  Swipe Down"),
                    ("mg_ul", "↖  Swipe Up-Left"),
                    ("mg_ur", "↗  Swipe Up-Right"),
                    ("mg_dl", "↙  Swipe Down-Left"),
                    ("mg_dr", "↘  Swipe Down-Right"),
                ];
                for (i, (cid, lbl)) in labels.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(*lbl)
                                .font(FontId::proportional(10.0))
                                .color(if gestures_on {
                                    theme.text_primary
                                } else {
                                    theme.text_muted
                                }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if render_full_action_combo(ui, *cid, &mut vals[i], config, 185.0) {
                                match i {
                                    0 => config.mouse_gestures.action_left = vals[i].clone(),
                                    1 => config.mouse_gestures.action_right = vals[i].clone(),
                                    2 => config.mouse_gestures.action_up = vals[i].clone(),
                                    3 => config.mouse_gestures.action_down = vals[i].clone(),
                                    4 => config.mouse_gestures.action_up_left = vals[i].clone(),
                                    5 => config.mouse_gestures.action_up_right = vals[i].clone(),
                                    6 => config.mouse_gestures.action_down_left = vals[i].clone(),
                                    _ => config.mouse_gestures.action_down_right = vals[i].clone(),
                                }
                                dirty = true;
                            }
                        });
                    });
                    ui.add_space(5.0);
                }

                ui.add_space(8.0);
                // Wheel Gesture (works independently of stroke gestures; clears legacy extra alias!)
                ui.horizontal(|ui| {
                    let mut wg = config.mouse_gestures.is_wheel_enabled();
                    if neu_toggle_switch(ui, theme, &mut wg).changed() {
                        config.mouse_gestures.set_wheel_enabled(wg);
                        dirty = true;
                    }
                    ui.label(
                        RichText::new("Hold Trigger + Wheel:")
                            .font(FontId::proportional(9.8))
                            .color(theme.text_primary),
                    );
                    let is_tabs = wheel_mode_now.eq_ignore_ascii_case("tabs");
                    if neu_button(ui, theme, "Volume", !is_tabs, Vec2::new(62.0, 24.0), 9.0)
                        .clicked()
                    {
                        config.mouse_gestures.wheel_mode = "volume".into();
                        config.mouse_gestures.extra.remove("wheelGestureMode");
                        dirty = true;
                    }
                    if neu_button(ui, theme, "Tabs", is_tabs, Vec2::new(54.0, 24.0), 9.0).clicked() {
                        config.mouse_gestures.wheel_mode = "tabs".into();
                        config.mouse_gestures.extra.remove("wheelGestureMode");
                        dirty = true;
                    }
                });
                ui.add_space(6.0);

                // Rocker Gestures (always visible, matching legacy UI)
                let rocker_on = config.mouse_gestures.is_rocker_enabled();
                ui.horizontal(|ui| {
                    let mut rk = rocker_on;
                    if neu_toggle_switch(ui, theme, &mut rk).changed() {
                        config.mouse_gestures.rocker_enabled = Value::from(if rk { 1 } else { 0 });
                        dirty = true;
                    }
                    ui.label(
                        RichText::new("Mouse Rocker Gestures (L+R / R+L)")
                            .font(FontId::proportional(9.8))
                            .color(theme.text_primary),
                    );
                });
                ui.add_space(4.0);
                let mut rk_l = config.mouse_gestures.action_rocker_left.clone();
                let mut rk_r = config.mouse_gestures.action_rocker_right.clone();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Hold R + L Click:")
                            .font(FontId::proportional(9.2))
                            .color(if rocker_on {
                                theme.text_secondary
                            } else {
                                theme.text_muted
                            }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if render_full_action_combo(ui, "rk_l", &mut rk_l, config, 185.0) {
                            config.mouse_gestures.action_rocker_left = rk_l.clone();
                            dirty = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Hold L + R Click:")
                            .font(FontId::proportional(9.2))
                            .color(if rocker_on {
                                theme.text_secondary
                            } else {
                                theme.text_muted
                            }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if render_full_action_combo(ui, "rk_r", &mut rk_r, config, 185.0) {
                            config.mouse_gestures.action_rocker_right = rk_r.clone();
                            dirty = true;
                        }
                    });
                });
            });
    });

    if preview_corners {
        GesturesCornersAction::ChangedAndPreviewCorners {
            size: config.mouse_gestures.corner_size,
            monitor_mode: config.mouse_gestures.effective_monitor_mode().to_string(),
        }
    } else if dirty {
        GesturesCornersAction::Changed
    } else {
        GesturesCornersAction::None
    }
}
