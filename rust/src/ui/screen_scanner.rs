use crate::config::{next_unique_id, AppConfig, ScreenScannerItem, ScreenScannerRegionBox};
use crate::engine::keys::format_hotkey_human;
use crate::engine::tray_osd::open_file_dialog;
use crate::theme::neu::{
    draw_neu_outset, neu_button, neu_icon_button, neu_slider, neu_text_input, neu_toggle_switch,
    NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::{draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_hotkey_recorder};
use egui::{ComboBox, FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::{Map, Value};

pub struct ScreenScannerUiState {
    pub name: String,
    pub trigger: String,
    pub mode: String,
    pub region: String,
    pub x1: String,
    pub y1: String,
    pub x2: String,
    pub y2: String,
    pub color: String,
    pub tolerance: u8,
    pub point_x: String,
    pub point_y: String,
    pub image_path: String,
    pub condition: String,
    pub repeat_rule: String,
    pub debounce_ms: String,
    pub action_type: String,
    pub key_to_send: String,
    pub system_action: String,
    pub sound_alert: bool,
    pub osd_alert: bool,
    pub capturing_trigger: bool,
    pub editing_id: Option<String>,
}

impl Default for ScreenScannerUiState {
    fn default() -> Self {
        Self {
            name: String::new(),
            trigger: String::new(),
            mode: "pixel".into(),
            region: "fullscreen".into(),
            x1: "0".into(),
            y1: "0".into(),
            x2: "1920".into(),
            y2: "1080".into(),
            color: "#FF3746".into(),
            tolerance: 15,
            point_x: "960".into(),
            point_y: "540".into(),
            image_path: String::new(),
            condition: "appear".into(),
            repeat_rule: "debounce".into(),
            debounce_ms: "2000".into(),
            action_type: "click".into(),
            key_to_send: String::new(),
            system_action: "beep".into(),
            sound_alert: true,
            osd_alert: true,
            capturing_trigger: false,
            editing_id: None,
        }
    }
}

pub enum ScreenScannerAction {
    None,
    Changed,
    StartCapture,
    CancelCapture,
    PickRegion,
    PickColor,
    ToggleMaster,
    ToggleItem(String),
}

pub fn render_screen_scanner(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut ScreenScannerUiState,
    active_ids: &[String],
) -> ScreenScannerAction {
    let mut action = ScreenScannerAction::None;
    let mut dirty = false;

    // Top master control bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let mut en = config.screen_scanner.is_enabled();
        if neu_toggle_switch(ui, theme, &mut en).changed() {
            config.screen_scanner.enabled = Value::from(if en { 1 } else { 0 });
            dirty = true;
        }
        ui.label(
            RichText::new("SCREEN SCANNER")
                .font(FontId::monospace(11.0))
                .color(theme.text_primary)
                .strong(),
        );
        ui.label(
            RichText::new("Scan Rate:")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        let mut rate_step = ((config.screen_scanner.scan_rate as i32) / 30).clamp(1, 33) as u8;
        ui.allocate_ui(Vec2::new(150.0, 24.0), |ui| {
            if neu_slider(ui, theme, &mut rate_step, 1..=33) {
                config.screen_scanner.scan_rate = rate_step as u32 * 30;
                dirty = true;
            }
        });
        neu_badge(
            ui,
            theme,
            &format!("{}ms", config.screen_scanner.scan_rate),
            theme.accent,
            56.0,
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let any_on = !active_ids.is_empty();
            let lbl = if any_on {
                format!("STOP ALL ({})", active_ids.len())
            } else {
                "START ALL".into()
            };
            if neu_button(ui, theme, &lbl, any_on, Vec2::new(118.0, 32.0), 10.0).clicked() {
                action = ScreenScannerAction::ToggleMaster;
            }
        });
    });

    ui.add_space(10.0);

    // Editor card
    let (er, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 148.0), Sense::hover());
    draw_neu_outset(ui.painter(), er, theme.radius_card, NeuElevation::Md, theme, None);
    let mut ec = ui.new_child(egui::UiBuilder::new().max_rect(er.shrink2(Vec2::new(14.0, 12.0))));

    // Row 1: Name + Trigger + Mode + Region + SAVE/ADD
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        neu_text_input(ui, theme, &mut st.name, "Trigger name...", 160.0, 30.0);
        let disp = format_hotkey_human(&st.trigger);
        if neu_hotkey_recorder(ui, theme, &disp, "Hotkey...", st.capturing_trigger, 130.0, 30.0).clicked() {
            st.capturing_trigger = !st.capturing_trigger;
            action = if st.capturing_trigger {
                ScreenScannerAction::StartCapture
            } else {
                ScreenScannerAction::CancelCapture
            };
        }
        ComboBox::from_id_salt("ss_mode")
            .width(86.0)
            .selected_text(st.mode.to_ascii_uppercase())
            .show_ui(ui, |ui| {
                for m in ["pixel", "point", "image"] {
                    if ui.selectable_label(st.mode == m, m.to_ascii_uppercase()).clicked() {
                        st.mode = m.to_string();
                    }
                }
            });
        ComboBox::from_id_salt("ss_region")
            .width(116.0)
            .selected_text(st.region.as_str())
            .show_ui(ui, |ui| {
                for r in ["fullscreen", "activeWindow", "custom"] {
                    if ui.selectable_label(st.region == r, r).clicked() {
                        st.region = r.to_string();
                    }
                }
            });
        if neu_button(ui, theme, "Pick Region", false, Vec2::new(88.0, 30.0), 9.2).clicked() {
            action = ScreenScannerAction::PickRegion;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let lbl = if st.editing_id.is_some() { "SAVE" } else { "ADD" };
            if neu_button(ui, theme, lbl, true, Vec2::new(68.0, 30.0), 10.0).clicked() {
                let rbox = ScreenScannerRegionBox {
                    x1: st.x1.trim().parse().unwrap_or(0),
                    y1: st.y1.trim().parse().unwrap_or(0),
                    x2: st.x2.trim().parse().unwrap_or(1920),
                    y2: st.y2.trim().parse().unwrap_or(1080),
                };
                let item = ScreenScannerItem {
                    id: st.editing_id.clone().unwrap_or_else(|| next_unique_id("ss")),
                    name: if st.name.trim().is_empty() {
                        "Visual Trigger".into()
                    } else {
                        st.name.trim().into()
                    },
                    enabled: Value::from(1),
                    mode: st.mode.clone(),
                    region: st.region.clone(),
                    region_box: rbox,
                    pixel_color: st.color.trim().into(),
                    pixel_variation: st.tolerance,
                    point_x: st.point_x.trim().parse().unwrap_or(960),
                    point_y: st.point_y.trim().parse().unwrap_or(540),
                    point_color: st.color.trim().into(),
                    image_path: st.image_path.trim().into(),
                    image_variation: st.tolerance,
                    condition: st.condition.clone(),
                    repeat_rule: st.repeat_rule.clone(),
                    debounce_ms: st.debounce_ms.trim().parse().unwrap_or(2000),
                    action_type: st.action_type.clone(),
                    click_button: "Left".into(),
                    click_offset_x: 0,
                    click_offset_y: 0,
                    key_to_send: st.key_to_send.trim().into(),
                    macro_id: String::new(),
                    app_launcher_id: String::new(),
                    system_action: st.system_action.clone(),
                    trigger: st.trigger.trim().into(),
                    osd_alert: Value::from(if st.osd_alert { 1 } else { 0 }),
                    sound_alert: Value::from(if st.sound_alert { 1 } else { 0 }),
                    extra: Map::new(),
                };
                if let Some(eid) = st.editing_id.take() {
                    if let Some(pos) = config.screen_scanner.items.iter().position(|x| x.id == eid) {
                        config.screen_scanner.items[pos] = item;
                    }
                } else {
                    config.screen_scanner.items.insert(0, item);
                }
                st.name.clear();
                st.trigger.clear();
                st.capturing_trigger = false;
                dirty = true;
            }
        });
    });

    ec.add_space(8.0);

    // Row 2: Mode-specific target
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if st.mode == "image" {
            let pw = (ui.available_width() - 240.0).max(160.0);
            neu_text_input(ui, theme, &mut st.image_path, "Template PNG path...", pw, 28.0);
            if neu_button(ui, theme, "Browse", false, Vec2::new(72.0, 28.0), 9.2).clicked() {
                if let Some(p) = open_file_dialog("Select Template Image", "Images\0*.png;*.bmp;*.jpg\0All\0*.*") {
                    st.image_path = p;
                }
            }
        } else {
            neu_text_input(ui, theme, &mut st.color, "#RRGGBB", 96.0, 28.0);
            if neu_button(ui, theme, "Pick Color", false, Vec2::new(82.0, 28.0), 9.2).clicked() {
                action = ScreenScannerAction::PickColor;
            }
            if st.mode == "point" {
                ui.label(RichText::new("X:").font(FontId::proportional(9.5)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.point_x, "960", 60.0, 28.0);
                ui.label(RichText::new("Y:").font(FontId::proportional(9.5)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.point_y, "540", 60.0, 28.0);
            }
        }
        ui.label(RichText::new(format!("Tol: {}", st.tolerance)).font(FontId::monospace(9.2)).color(theme.text_muted));
        ui.allocate_ui(Vec2::new(110.0, 24.0), |ui| {
            let _ = neu_slider(ui, theme, &mut st.tolerance, 0..=80);
        });
        if st.region == "custom" {
            ui.label(RichText::new(format!("({},{})–({},{})", st.x1, st.y1, st.x2, st.y2)).font(FontId::monospace(8.8)).color(theme.accent));
        }
    });

    ec.add_space(8.0);

    // Row 3: Condition, Repeat, Action, Alerts
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ComboBox::from_id_salt("ss_cond")
            .width(92.0)
            .selected_text(st.condition.as_str())
            .show_ui(ui, |ui| {
                for c in ["appear", "disappear"] {
                    if ui.selectable_label(st.condition == c, c).clicked() {
                        st.condition = c.into();
                    }
                }
            });
        ComboBox::from_id_salt("ss_rep")
            .width(98.0)
            .selected_text(st.repeat_rule.as_str())
            .show_ui(ui, |ui| {
                for r in ["debounce", "once", "continuous"] {
                    if ui.selectable_label(st.repeat_rule == r, r).clicked() {
                        st.repeat_rule = r.into();
                    }
                }
            });
        neu_text_input(ui, theme, &mut st.debounce_ms, "ms", 62.0, 28.0);
        ComboBox::from_id_salt("ss_act")
            .width(102.0)
            .selected_text(st.action_type.as_str())
            .show_ui(ui, |ui| {
                for a in ["click", "key", "system", "macro", "appLauncher"] {
                    if ui.selectable_label(st.action_type == a, a).clicked() {
                        st.action_type = a.into();
                    }
                }
            });
        if st.action_type == "key" {
            neu_text_input(ui, theme, &mut st.key_to_send, "Key or text...", 120.0, 28.0);
        } else if st.action_type == "system" {
            ComboBox::from_id_salt("ss_sys_act")
                .width(92.0)
                .selected_text(st.system_action.as_str())
                .show_ui(ui, |ui| {
                    for s in ["beep", "mute", "sleep", "osd"] {
                        if ui.selectable_label(st.system_action == s, s).clicked() {
                            st.system_action = s.into();
                        }
                    }
                });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let _ = neu_toggle_switch(ui, theme, &mut st.sound_alert);
            ui.label(RichText::new("Beep").font(FontId::proportional(9.0)).color(theme.text_muted));
            let _ = neu_toggle_switch(ui, theme, &mut st.osd_alert);
            ui.label(RichText::new("Alert").font(FontId::proportional(9.0)).color(theme.text_muted));
        });
    });

    ui.add_space(12.0);
    ui.label(
        RichText::new(format!("CONFIGURED VISUAL TRIGGERS ({})", config.screen_scanner.items.len()))
            .font(FontId::monospace(10.2))
            .color(theme.text_secondary)
            .strong(),
    );
    ui.add_space(8.0);

    let mut toggle_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut edit_item: Option<ScreenScannerItem> = None;

    ScrollArea::vertical()
        .id_salt("ahk_ss_scroll")
        .show(ui, |ui| {
            let full_w = ui.available_width();
            for (idx, item) in config.screen_scanner.items.iter().enumerate() {
                let is_scanning = active_ids.iter().any(|id| id == &item.id);
                let (card_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 54.0), Sense::hover());
                draw_neu_outset(ui.painter(), card_r, theme.radius_card, NeuElevation::Md, theme, None);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card_r.shrink2(Vec2::new(14.0, 10.0))));
                c.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(&item.name)
                            .font(FontId::proportional(10.8))
                            .color(if is_scanning { theme.accent } else { theme.text_primary })
                            .strong(),
                    );
                    let meta = format!("{} • {} • {}", item.mode.to_ascii_uppercase(), item.region, item.action_type);
                    neu_badge(ui, theme, &meta, if is_scanning { theme.accent } else { theme.text_secondary }, 100.0);
                    if is_scanning {
                        ui.label(RichText::new("SCANNING").font(FontId::monospace(9.0)).color(theme.accent).strong());
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut on = item.is_enabled();
                        if neu_toggle_switch(ui, theme, &mut on).changed() {
                            toggle_changes.push((idx, on));
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_trash_icon).on_hover_text("Delete").clicked() {
                            delete_idx = Some(idx);
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_edit_icon).on_hover_text("Edit").clicked() {
                            edit_item = Some(item.clone());
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), is_scanning, draw_play_icon).on_hover_text(if is_scanning { "Stop scanning" } else { "Start scanning" }).clicked() {
                            action = ScreenScannerAction::ToggleItem(item.id.clone());
                        }
                    });
                });
                ui.add_space(10.0);
            }
        });

    for (idx, on) in toggle_changes {
        if let Some(it) = config.screen_scanner.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    if let Some(idx) = delete_idx {
        config.screen_scanner.items.remove(idx);
        dirty = true;
    }
    if let Some(it) = edit_item {
        st.sound_alert = it.wants_sound();
        st.osd_alert = it.wants_osd();
        st.tolerance = if it.mode == "image" { it.image_variation } else { it.pixel_variation };
        st.x1 = it.region_box.x1.to_string();
        st.y1 = it.region_box.y1.to_string();
        st.x2 = it.region_box.x2.to_string();
        st.y2 = it.region_box.y2.to_string();
        st.point_x = it.point_x.to_string();
        st.point_y = it.point_y.to_string();
        st.debounce_ms = it.debounce_ms.to_string();
        st.color = if it.mode == "point" { it.point_color } else { it.pixel_color };
        st.editing_id = Some(it.id);
        st.name = it.name;
        st.trigger = it.trigger;
        st.mode = it.mode;
        st.region = it.region;
        st.image_path = it.image_path;
        st.condition = it.condition;
        st.repeat_rule = it.repeat_rule;
        st.action_type = it.action_type;
        st.key_to_send = it.key_to_send;
        st.system_action = it.system_action;
    }

    if dirty {
        ScreenScannerAction::Changed
    } else {
        action
    }
}
