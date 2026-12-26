use crate::config::{next_unique_id, AppConfig, ScreenScannerItem, ScreenScannerRegionBox};
use crate::engine::keys::format_hotkey_human;
use crate::engine::screen_scanner::test_scan_once;
use crate::engine::system_tools::ColorPickerTarget;
use crate::engine::tray_osd::open_file_dialog;
use crate::theme::neu::{
    draw_neu_outset, neu_button, neu_icon_button, neu_slider, neu_text_input, neu_toggle_switch,
    NeuElevation,
};
use crate::theme::{parse_hex, with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_hotkey_recorder,
};
use egui::{Color32, ComboBox, CornerRadius, FontId, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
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
    pub image_trans: String,
    pub condition: String,
    pub repeat_rule: String,
    pub debounce_ms: String,
    pub action_type: String,
    pub click_button: String,
    pub click_offset_x: String,
    pub click_offset_y: String,
    pub key_to_send: String,
    pub macro_id: String,
    pub app_launcher_id: String,
    pub mouse_script_id: String,
    pub system_action: String,
    pub sound_alert: bool,
    pub osd_alert: bool,
    pub search_filter: String,
    pub capturing_trigger: bool,
    pub editing_id: Option<String>,
    pub editing_extra: Map<String, Value>,
}

impl Default for ScreenScannerUiState {
    fn default() -> Self {
        Self {
            name: String::new(),
            trigger: String::new(),
            mode: "image".into(),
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
            image_trans: String::new(),
            condition: "appear".into(),
            repeat_rule: "debounce".into(),
            debounce_ms: "2000".into(),
            action_type: "click".into(),
            click_button: "Left".into(),
            click_offset_x: "0".into(),
            click_offset_y: "0".into(),
            key_to_send: String::new(),
            macro_id: String::new(),
            app_launcher_id: String::new(),
            mouse_script_id: String::new(),
            system_action: "beep".into(),
            sound_alert: true,
            osd_alert: true,
            search_filter: String::new(),
            capturing_trigger: false,
            editing_id: None,
            editing_extra: Map::new(),
        }
    }
}

pub enum ScreenScannerAction {
    None,
    Changed,
    ChangedWithToast(String),
    Toast(String),
    StartCapture,
    CancelCapture,
    PickRegion,
    SnipImage,
    PickColor(ColorPickerTarget),
    ToggleMaster,
    ToggleItem(String),
}

impl ScreenScannerUiState {
    fn reset_editor(&mut self) {
        self.editing_id = None;
        self.editing_extra.clear();
        self.name.clear();
        self.trigger.clear();
        self.capturing_trigger = false;
    }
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
    let mut toast: Option<String> = None;

    // Top master control bar (with quick scan-rate pills: 50ms / 150ms / 300ms)
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut en = config.screen_scanner.is_enabled();
        if neu_toggle_switch(ui, theme, &mut en).changed() {
            config.screen_scanner.enabled = Value::from(if en { 1 } else { 0 });
            dirty = true;
        }
        ui.label(
            RichText::new("SCREEN SCANNER")
                .font(FontId::monospace(10.5))
                .color(theme.text_primary)
                .strong(),
        );
        for ms in [50u32, 150, 300] {
            if neu_button(
                ui,
                theme,
                &format!("{ms}ms"),
                config.screen_scanner.scan_rate == ms,
                Vec2::new(48.0, 24.0),
                8.5,
            )
            .clicked()
            {
                config.screen_scanner.scan_rate = ms;
                dirty = true;
            }
        }
        let mut rate_step = ((config.screen_scanner.scan_rate as i32) / 50).clamp(1, 20) as u8;
        ui.allocate_ui(Vec2::new(96.0, 22.0), |ui| {
            if neu_slider(ui, theme, &mut rate_step, 1..=20) {
                config.screen_scanner.scan_rate = rate_step as u32 * 50;
                dirty = true;
            }
        });
        neu_badge(
            ui,
            theme,
            &format!("{}ms", config.screen_scanner.scan_rate),
            theme.accent,
            52.0,
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let any_on = !active_ids.is_empty();
            let lbl = if any_on {
                format!("STOP ALL ({})", active_ids.len())
            } else {
                "START ALL".into()
            };
            if neu_button(ui, theme, &lbl, any_on, Vec2::new(114.0, 30.0), 9.6).clicked() {
                action = ScreenScannerAction::ToggleMaster;
            }
        });
    });

    ui.add_space(10.0);

    // Editor card
    let card_h = 186.0;
    let (er, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card_h), Sense::hover());
    draw_neu_outset(ui.painter(), er, theme.radius_card, NeuElevation::Md, theme, None);
    let mut ec = ui.new_child(egui::UiBuilder::new().max_rect(er.shrink2(Vec2::new(14.0, 12.0))));

    let build_draft_item = |st: &ScreenScannerUiState| ScreenScannerItem {
        id: st.editing_id.clone().unwrap_or_else(|| next_unique_id("ss")),
        name: if st.name.trim().is_empty() {
            "Visual Trigger".into()
        } else {
            st.name.trim().into()
        },
        enabled: Value::from(1),
        mode: st.mode.clone(),
        region: st.region.clone(),
        region_box: ScreenScannerRegionBox {
            x1: st.x1.trim().parse().unwrap_or(0),
            y1: st.y1.trim().parse().unwrap_or(0),
            x2: st.x2.trim().parse().unwrap_or(1920),
            y2: st.y2.trim().parse().unwrap_or(1080),
        },
        pixel_color: st.color.trim().into(),
        pixel_variation: st.tolerance,
        point_x: st.point_x.trim().parse().unwrap_or(960),
        point_y: st.point_y.trim().parse().unwrap_or(540),
        point_color: st.color.trim().into(),
        image_path: st.image_path.trim().into(),
        image_variation: st.tolerance,
        image_trans: st.image_trans.trim().into(),
        condition: st.condition.clone(),
        repeat_rule: st.repeat_rule.clone(),
        debounce_ms: st.debounce_ms.trim().parse().unwrap_or(2000),
        action_type: st.action_type.clone(),
        click_button: st.click_button.clone(),
        click_offset_x: st.click_offset_x.trim().parse().unwrap_or(0),
        click_offset_y: st.click_offset_y.trim().parse().unwrap_or(0),
        key_to_send: st.key_to_send.trim().into(),
        macro_id: st.macro_id.clone(),
        app_launcher_id: st.app_launcher_id.clone(),
        mouse_script_id: st.mouse_script_id.clone(),
        system_action: st.system_action.clone(),
        trigger: st.trigger.trim().into(),
        osd_alert: Value::from(if st.osd_alert { 1 } else { 0 }),
        sound_alert: Value::from(if st.sound_alert { 1 } else { 0 }),
        extra: st.editing_extra.clone(),
    };

    // Row 1: Name + Trigger + Mode + Region + Test Scan + SAVE/ADD + Cancel
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        neu_text_input(ui, theme, &mut st.name, "Trigger name...", 148.0, 28.0);
        let disp = format_hotkey_human(&st.trigger);
        if neu_hotkey_recorder(ui, theme, &disp, "Hotkey...", st.capturing_trigger, 118.0, 28.0)
            .clicked()
        {
            st.capturing_trigger = !st.capturing_trigger;
            action = if st.capturing_trigger {
                ScreenScannerAction::StartCapture
            } else {
                ScreenScannerAction::CancelCapture
            };
        }
        ComboBox::from_id_salt("ss_mode")
            .width(80.0)
            .selected_text(st.mode.to_ascii_uppercase())
            .show_ui(ui, |ui| {
                for m in ["image", "pixel", "point"] {
                    if ui
                        .selectable_label(st.mode == m, m.to_ascii_uppercase())
                        .clicked()
                    {
                        st.mode = m.to_string();
                    }
                }
            });
        ComboBox::from_id_salt("ss_region")
            .width(106.0)
            .selected_text(st.region.as_str())
            .show_ui(ui, |ui| {
                for r in ["fullscreen", "activeWindow", "custom"] {
                    if ui.selectable_label(st.region == r, r).clicked() {
                        st.region = r.to_string();
                    }
                }
            });
        if neu_button(ui, theme, "Pick Region", false, Vec2::new(82.0, 28.0), 8.8).clicked() {
            action = ScreenScannerAction::PickRegion;
        }
        if neu_button(ui, theme, "Test Scan", false, Vec2::new(72.0, 28.0), 8.8).clicked() {
            let draft = build_draft_item(st);
            match test_scan_once(&draft) {
                Ok(res) => {
                    toast = Some(match res.found {
                        Some((fx, fy)) => {
                            format!("MATCH at ({fx}, {fy}) in {}ms", res.elapsed_ms)
                        }
                        None => format!("No match found ({}ms)", res.elapsed_ms),
                    });
                }
                Err(e) => toast = Some(e),
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let lbl = if st.editing_id.is_some() { "SAVE" } else { "ADD" };
            if neu_button(ui, theme, lbl, true, Vec2::new(62.0, 28.0), 9.6).clicked() {
                let item = build_draft_item(st);
                if let Some(eid) = st.editing_id.clone() {
                    if let Some(pos) = config.screen_scanner.items.iter().position(|x| x.id == eid) {
                        config.screen_scanner.items[pos] = item;
                    }
                    toast = Some("Visual trigger updated".into());
                } else {
                    config.screen_scanner.items.push(item);
                    toast = Some("Visual trigger added".into());
                }
                st.reset_editor();
                dirty = true;
            }
            if st.editing_id.is_some()
                && neu_button(ui, theme, "Cancel", false, Vec2::new(58.0, 28.0), 8.8).clicked()
            {
                st.reset_editor();
            }
        });
    });

    ec.add_space(7.0);

    // Row 2: Mode-specific target + Snip + Color swatch + Tolerance (0..=100) + manual X1/Y1/X2/Y2
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        if st.mode == "image" {
            let pw = (ui.available_width() - 320.0).max(120.0);
            neu_text_input(ui, theme, &mut st.image_path, "Template PNG path...", pw, 26.0);
            if neu_button(ui, theme, "Snip", false, Vec2::new(52.0, 26.0), 8.8).clicked() {
                action = ScreenScannerAction::SnipImage;
            }
            if neu_button(ui, theme, "Browse", false, Vec2::new(60.0, 26.0), 8.8).clicked() {
                if let Some(p) = open_file_dialog(
                    "Select Template Image",
                    "Images\0*.png;*.bmp;*.jpg\0All\0*.*",
                ) {
                    st.image_path = p;
                }
            }
            neu_text_input(ui, theme, &mut st.image_trans, "Trans #hex", 72.0, 26.0);
        } else {
            let sw_col = parse_hex(&st.color).unwrap_or(Color32::from_rgb(255, 55, 70));
            let (sr, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            ui.painter().rect_filled(sr, CornerRadius::same(4), sw_col);
            ui.painter().rect_stroke(sr, CornerRadius::same(4), Stroke::new(1.0_f32, theme.shadow_dark), StrokeKind::Inside);

            neu_text_input(ui, theme, &mut st.color, "#RRGGBB", 86.0, 26.0);
            if neu_button(ui, theme, "Pick Color", false, Vec2::new(76.0, 26.0), 8.8).clicked() {
                let target = if st.mode == "point" {
                    ColorPickerTarget::ScreenScannerPoint
                } else {
                    ColorPickerTarget::ScreenScannerPixel
                };
                action = ScreenScannerAction::PickColor(target);
            }
            if st.mode == "point" {
                ui.label(RichText::new("X:").font(FontId::proportional(9.0)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.point_x, "960", 52.0, 26.0);
                ui.label(RichText::new("Y:").font(FontId::proportional(9.0)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.point_y, "540", 52.0, 26.0);
            }
        }
        ui.label(
            RichText::new(format!("Tol: {}", st.tolerance))
                .font(FontId::monospace(8.8))
                .color(theme.text_muted),
        );
        ui.allocate_ui(Vec2::new(92.0, 22.0), |ui| {
            let _ = neu_slider(ui, theme, &mut st.tolerance, 0..=100);
        });
    });

    if st.region == "custom" {
        ec.add_space(5.0);
        ec.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(RichText::new("Region:").font(FontId::proportional(8.8)).color(theme.text_muted));
            ui.label(RichText::new("X1").font(FontId::monospace(8.4)).color(theme.text_muted));
            neu_text_input(ui, theme, &mut st.x1, "0", 52.0, 22.0);
            ui.label(RichText::new("Y1").font(FontId::monospace(8.4)).color(theme.text_muted));
            neu_text_input(ui, theme, &mut st.y1, "0", 52.0, 22.0);
            ui.label(RichText::new("X2").font(FontId::monospace(8.4)).color(theme.text_muted));
            neu_text_input(ui, theme, &mut st.x2, "1920", 52.0, 22.0);
            ui.label(RichText::new("Y2").font(FontId::monospace(8.4)).color(theme.text_muted));
            neu_text_input(ui, theme, &mut st.y2, "1080", 52.0, 22.0);
        });
    }

    ec.add_space(7.0);

    // Row 3: Condition, Repeat, Debounce ms, Action type + full sub-selectors!
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        ComboBox::from_id_salt("ss_cond")
            .width(86.0)
            .selected_text(st.condition.as_str())
            .show_ui(ui, |ui| {
                for c in ["appear", "disappear"] {
                    if ui.selectable_label(st.condition == c, c).clicked() {
                        st.condition = c.into();
                    }
                }
            });
        ComboBox::from_id_salt("ss_rep")
            .width(90.0)
            .selected_text(st.repeat_rule.as_str())
            .show_ui(ui, |ui| {
                for r in ["debounce", "once", "continuous"] {
                    if ui.selectable_label(st.repeat_rule == r, r).clicked() {
                        st.repeat_rule = r.into();
                    }
                }
            });
        ui.label(RichText::new("Cooldown ms:").font(FontId::proportional(8.8)).color(theme.text_muted));
        neu_text_input(ui, theme, &mut st.debounce_ms, "2000", 56.0, 24.0);
        ComboBox::from_id_salt("ss_act")
            .width(102.0)
            .selected_text(st.action_type.as_str())
            .show_ui(ui, |ui| {
                for a in ["click", "key", "system", "macro", "appLauncher", "mouseScript"] {
                    if ui.selectable_label(st.action_type == a, a).clicked() {
                        st.action_type = a.into();
                    }
                }
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let _ = neu_toggle_switch(ui, theme, &mut st.sound_alert);
            ui.label(RichText::new("Beep").font(FontId::proportional(8.8)).color(theme.text_muted));
            let _ = neu_toggle_switch(ui, theme, &mut st.osd_alert);
            ui.label(RichText::new("Alert").font(FontId::proportional(8.8)).color(theme.text_muted));
        });
    });

    ec.add_space(6.0);

    // Row 4: Action-specific sub-controls (Click btn + offsets, Macro picker, App Launcher picker, Mouse Script picker!)
    ec.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        match st.action_type.as_str() {
            "click" => {
                ui.label(RichText::new("Button:").font(FontId::proportional(9.0)).color(theme.text_muted));
                ComboBox::from_id_salt("ss_click_btn")
                    .width(96.0)
                    .selected_text(if st.click_button.eq_ignore_ascii_case("None") {
                        "Hover Only"
                    } else {
                        st.click_button.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for (val, lbl) in [
                            ("Left", "Left Click"),
                            ("Double", "Double Click"),
                            ("Right", "Right Click"),
                            ("Middle", "Middle Click"),
                            ("None", "Hover Only"),
                        ] {
                            if ui.selectable_label(st.click_button == val, lbl).clicked() {
                                st.click_button = val.into();
                            }
                        }
                    });
                ui.label(RichText::new("Offset X:").font(FontId::proportional(9.0)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.click_offset_x, "0", 48.0, 24.0);
                ui.label(RichText::new("Y:").font(FontId::proportional(9.0)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.click_offset_y, "0", 48.0, 24.0);
            }
            "key" => {
                ui.label(RichText::new("Key / Text:").font(FontId::proportional(9.0)).color(theme.text_muted));
                neu_text_input(ui, theme, &mut st.key_to_send, "Ctrl+C or text...", 220.0, 24.0);
            }
            "system" => {
                ui.label(RichText::new("System Action:").font(FontId::proportional(9.0)).color(theme.text_muted));
                ComboBox::from_id_salt("ss_sys_act")
                    .width(120.0)
                    .selected_text(st.system_action.as_str())
                    .show_ui(ui, |ui| {
                        for s in ["beep", "mute", "sleep", "osd", "LockWorkstation", "Screenshot"] {
                            if ui.selectable_label(st.system_action == s, s).clicked() {
                                st.system_action = s.into();
                            }
                        }
                    });
            }
            "macro" => {
                ui.label(RichText::new("Macro:").font(FontId::proportional(9.0)).color(theme.text_muted));
                let sel_name = config
                    .macro_recorder
                    .items
                    .iter()
                    .find(|i| i.id == st.macro_id)
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| "Select macro...".into());
                ComboBox::from_id_salt("ss_macro_pick")
                    .width(220.0)
                    .selected_text(sel_name)
                    .show_ui(ui, |ui| {
                        for it in &config.macro_recorder.items {
                            if ui.selectable_label(st.macro_id == it.id, &it.name).clicked() {
                                st.macro_id = it.id.clone();
                            }
                        }
                    });
            }
            "appLauncher" => {
                ui.label(RichText::new("App Launcher:").font(FontId::proportional(9.0)).color(theme.text_muted));
                let sel_name = config
                    .app_launcher
                    .items
                    .iter()
                    .find(|i| i.id == st.app_launcher_id)
                    .map(|i| if i.name.is_empty() { i.target.clone() } else { i.name.clone() })
                    .unwrap_or_else(|| "Select app launcher...".into());
                ComboBox::from_id_salt("ss_al_pick")
                    .width(220.0)
                    .selected_text(sel_name)
                    .show_ui(ui, |ui| {
                        for it in &config.app_launcher.items {
                            let lbl = if it.name.is_empty() { &it.target } else { &it.name };
                            if ui.selectable_label(st.app_launcher_id == it.id, lbl).clicked() {
                                st.app_launcher_id = it.id.clone();
                            }
                        }
                    });
            }
            "mouseScript" => {
                ui.label(RichText::new("Mouse Script:").font(FontId::proportional(9.0)).color(theme.text_muted));
                let sel_name = config
                    .auto_clicker
                    .items
                    .iter()
                    .find(|i| i.id == st.mouse_script_id)
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| "Select mouse script...".into());
                ComboBox::from_id_salt("ss_ms_pick")
                    .width(220.0)
                    .selected_text(sel_name)
                    .show_ui(ui, |ui| {
                        for it in &config.auto_clicker.items {
                            if ui.selectable_label(st.mouse_script_id == it.id, &it.name).clicked() {
                                st.mouse_script_id = it.id.clone();
                            }
                        }
                    });
            }
            _ => {}
        }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "CONFIGURED VISUAL TRIGGERS ({})",
                config.screen_scanner.items.len()
            ))
            .font(FontId::monospace(10.2))
            .color(theme.text_secondary)
            .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            neu_text_input(ui, theme, &mut st.search_filter, "Filter triggers...", 180.0, 26.0);
        });
    });
    ui.add_space(8.0);

    let filter_lc = st.search_filter.trim().to_ascii_lowercase();
    let mut toggle_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut edit_item: Option<ScreenScannerItem> = None;

    ScrollArea::vertical()
        .id_salt("ahk_ss_scroll")
        .show(ui, |ui| {
            let full_w = ui.available_width();
            for (idx, item) in config.screen_scanner.items.iter().enumerate() {
                if !filter_lc.is_empty()
                    && !item.name.to_ascii_lowercase().contains(&filter_lc)
                    && !item.mode.to_ascii_lowercase().contains(&filter_lc)
                    && !item.trigger.to_ascii_lowercase().contains(&filter_lc)
                {
                    continue;
                }
                let enabled = item.is_enabled();
                let is_scanning = active_ids.iter().any(|id| id == &item.id);
                let (card_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 56.0), Sense::hover());
                draw_neu_outset(ui.painter(), card_r, theme.radius_card, NeuElevation::Md, theme, None);
                if !enabled {
                    ui.painter().rect_filled(
                        card_r,
                        CornerRadius::same(theme.radius_card.round() as u8),
                        with_alpha(theme.bg, 115),
                    );
                }
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card_r.shrink2(Vec2::new(14.0, 8.0))));
                c.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.label(
                        RichText::new(&item.name)
                            .font(FontId::proportional(10.6))
                            .color(if is_scanning {
                                theme.accent
                            } else if enabled {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .strong(),
                    );
                    if !item.trigger.trim().is_empty() {
                        neu_badge(ui, theme, &format_hotkey_human(&item.trigger), theme.accent, 42.0);
                    }
                    let target_info = match item.mode.to_ascii_lowercase().as_str() {
                        "image" => std::path::Path::new(&item.image_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("img")
                            .to_string(),
                        "point" => format!("({},{}) {}", item.point_x, item.point_y, item.point_color),
                        _ => item.pixel_color.clone(),
                    };
                    let meta = format!(
                        "{} • {} • {} • {}",
                        item.mode.to_ascii_uppercase(),
                        target_info,
                        item.condition,
                        item.repeat_rule
                    );
                    neu_badge(
                        ui,
                        theme,
                        &meta,
                        if is_scanning { theme.accent } else { theme.text_secondary },
                        110.0,
                    );
                    if is_scanning {
                        ui.label(RichText::new("RUNNING").font(FontId::monospace(8.8)).color(theme.accent).strong());
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let mut on = enabled;
                        if neu_toggle_switch(ui, theme, &mut on).changed() {
                            toggle_changes.push((idx, on));
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(26.0), false, draw_trash_icon)
                            .on_hover_text("Delete")
                            .clicked()
                        {
                            delete_idx = Some(idx);
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(26.0), false, draw_edit_icon)
                            .on_hover_text("Edit")
                            .clicked()
                        {
                            edit_item = Some(item.clone());
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(26.0), is_scanning, draw_play_icon)
                            .on_hover_text(if is_scanning { "Stop scanning" } else { "Start scanning" })
                            .clicked()
                        {
                            action = ScreenScannerAction::ToggleItem(item.id.clone());
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });

    for (idx, on) in toggle_changes {
        if let Some(it) = config.screen_scanner.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    if let Some(idx) = delete_idx {
        let rem = config.screen_scanner.items.remove(idx);
        if st.editing_id.as_deref() == Some(rem.id.as_str()) {
            st.reset_editor();
        }
        dirty = true;
        toast = Some("Visual trigger deleted".into());
    }
    if let Some(it) = edit_item {
        st.sound_alert = it.wants_sound();
        st.osd_alert = it.wants_osd();
        st.tolerance = if it.mode == "image" {
            it.image_variation
        } else {
            it.pixel_variation
        };
        st.x1 = it.region_box.x1.to_string();
        st.y1 = it.region_box.y1.to_string();
        st.x2 = it.region_box.x2.to_string();
        st.y2 = it.region_box.y2.to_string();
        st.point_x = it.point_x.to_string();
        st.point_y = it.point_y.to_string();
        st.debounce_ms = it.debounce_ms.to_string();
        st.color = if it.mode == "point" {
            it.point_color
        } else {
            it.pixel_color
        };
        st.editing_id = Some(it.id);
        st.editing_extra = it.extra;
        st.name = it.name;
        st.trigger = it.trigger;
        st.mode = it.mode;
        st.region = it.region;
        st.image_path = it.image_path;
        st.image_trans = it.image_trans;
        st.condition = it.condition;
        st.repeat_rule = it.repeat_rule;
        st.action_type = it.action_type;
        st.click_button = it.click_button;
        st.click_offset_x = it.click_offset_x.to_string();
        st.click_offset_y = it.click_offset_y.to_string();
        st.key_to_send = it.key_to_send;
        st.macro_id = it.macro_id;
        st.app_launcher_id = it.app_launcher_id;
        st.mouse_script_id = it.mouse_script_id;
        st.system_action = it.system_action;
    }

    if dirty {
        if let Some(msg) = toast {
            ScreenScannerAction::ChangedWithToast(msg)
        } else {
            ScreenScannerAction::Changed
        }
    } else if let Some(msg) = toast {
        ScreenScannerAction::Toast(msg)
    } else {
        action
    }
}
