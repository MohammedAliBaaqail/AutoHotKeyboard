use crate::config::{next_unique_id, AppConfig, MouseScriptItem};
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_icon_button, neu_text_input, neu_slider,
    neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_hotkey_recorder,
};
use egui::{CornerRadius, FontId, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{Map, Value};

pub struct AutoClickerUiState {
    pub capturing_hotkey: bool,
    pub capturing_script_id: Option<String>,
    pub limit_buf: String,
    pub speed_buf: String,
    pub repeat_buf: String,
    pub script_filter: String,
    pub editing_script: Option<MouseScriptItem>,
    pub edit_speed_buf: String,
    pub edit_repeat_buf: String,
    pub edit_countdown_buf: String,
    pub limit_initialized: bool,
    pub mouse_recording: bool,
    pub mouse_playing: bool,
    pub active_script_id: Option<String>,
}

impl Default for AutoClickerUiState {
    fn default() -> Self {
        Self {
            capturing_hotkey: false,
            capturing_script_id: None,
            limit_buf: String::new(),
            speed_buf: "1.0".to_string(),
            repeat_buf: "1".to_string(),
            script_filter: String::new(),
            editing_script: None,
            edit_speed_buf: "1.0".to_string(),
            edit_repeat_buf: "1".to_string(),
            edit_countdown_buf: "0".to_string(),
            limit_initialized: false,
            mouse_recording: false,
            mouse_playing: false,
            active_script_id: None,
        }
    }
}

pub enum AutoClickerAction {
    None,
    Changed,
    ChangedWithToast(String),
    Toast(String),
    StartCapture,
    CancelCapture,
    ToggleRunning,
    ToggleMouseRecord,
    PlayRecordedPath,
    PlayScript(MouseScriptItem),
    StopMouseStudio,
}

fn next_free_script_hotkey(config: &AppConfig) -> String {
    for n in 1..=12 {
        let candidate = format!("Ctrl + Alt + F{n}");
        let used = config
            .auto_clicker
            .items
            .iter()
            .any(|it| format_hotkey_human(&it.hotkey).eq_ignore_ascii_case(&candidate));
        if !used {
            return candidate;
        }
    }
    String::new()
}

pub fn render_auto_clicker(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut AutoClickerUiState,
    is_running: bool,
) -> AutoClickerAction {
    let mut action = AutoClickerAction::None;
    let mut dirty = false;
    let mut toast: Option<String> = None;

    if !st.limit_initialized {
        st.limit_buf = config.auto_clicker.limit.to_string();
        st.speed_buf = format!("{:.1}", config.auto_clicker.playback_speed);
        st.repeat_buf = config.auto_clicker.playback_repeat_count.max(1).to_string();
        st.limit_initialized = true;
    }

    // Header: Mode Switcher (Mouse Path Recorder vs Rapid Auto Clicker) + Enable toggle
    let is_recorder = config.auto_clicker.is_recorder_mode();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(
            RichText::new("MOUSE AUTOMATION STUDIO")
                .font(FontId::monospace(10.5))
                .color(theme.text_secondary)
                .strong(),
        );
        if neu_button(ui, theme, "Mouse Path Recorder", is_recorder, Vec2::new(152.0, 28.0), 9.6)
            .clicked()
        {
            config.auto_clicker.mode = "recorder".into();
            dirty = true;
        }
        if neu_button(ui, theme, "Rapid Auto Clicker", !is_recorder, Vec2::new(142.0, 28.0), 9.6)
            .clicked()
        {
            config.auto_clicker.mode = "clicker".into();
            dirty = true;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut en = config.auto_clicker.is_enabled();
            if neu_toggle_switch(ui, theme, &mut en).changed() {
                config.auto_clicker.set_enabled(en);
                dirty = true;
            }
            ui.label(
                RichText::new(if en { "Enabled" } else { "Disabled" })
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
        });
    });
    ui.add_space(12.0);

    if is_recorder {
        render_mouse_recorder_mode(ui, theme, config, st, &mut action, &mut dirty, &mut toast);
    } else {
        render_rapid_clicker_mode(ui, theme, config, st, is_running, &mut action, &mut dirty);
    }

    // Script Edit Modal (if open)
    if st.editing_script.is_some() {
        render_script_edit_modal(ui.ctx(), theme, config, st, &mut action, &mut dirty, &mut toast);
    }

    if dirty {
        if let Some(msg) = toast {
            AutoClickerAction::ChangedWithToast(msg)
        } else {
            AutoClickerAction::Changed
        }
    } else if let Some(msg) = toast {
        AutoClickerAction::Toast(msg)
    } else {
        action
    }
}

fn render_rapid_clicker_mode(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut AutoClickerUiState,
    is_running: bool,
    action: &mut AutoClickerAction,
    dirty: &mut bool,
) {
    let gap = 16.0;
    let card_w = ((ui.available_width() - gap * 2.0) / 3.0).max(200.0);
    let card_h = 94.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        let (r1, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
        draw_neu_outset(ui.painter(), r1, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c1 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r1.shrink2(Vec2::new(14.0, 14.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        c1.label(RichText::new("MOUSE BUTTON").font(FontId::monospace(9.5)).color(theme.text_muted).strong());
        c1.add_space(10.0);
        c1.horizontal(|ui| {
            let bw = ((ui.available_width() - 12.0) / 3.0).max(52.0);
            for btn in ["Left", "Right", "Middle"] {
                let active = config.auto_clicker.button.eq_ignore_ascii_case(btn);
                if neu_button(ui, theme, btn, active, Vec2::new(bw, 34.0), 10.0).clicked() {
                    config.auto_clicker.button = btn.to_string();
                    *dirty = true;
                }
            }
        });

        let (r2, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
        draw_neu_outset(ui.painter(), r2, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c2 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r2.shrink2(Vec2::new(14.0, 14.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        c2.label(RichText::new("CLICK TYPE").font(FontId::monospace(9.5)).color(theme.text_muted).strong());
        c2.add_space(10.0);
        c2.horizontal(|ui| {
            let bw = ((ui.available_width() - 8.0) * 0.5).max(68.0);
            for ct in ["Single", "Double"] {
                let active = config.auto_clicker.click_type.eq_ignore_ascii_case(ct);
                if neu_button(ui, theme, ct, active, Vec2::new(bw, 34.0), 10.0).clicked() {
                    config.auto_clicker.click_type = ct.to_string();
                    *dirty = true;
                }
            }
        });

        let (r3, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
        draw_neu_outset(ui.painter(), r3, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c3 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r3.shrink2(Vec2::new(14.0, 14.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        c3.label(RichText::new("GLOBAL HOTKEY").font(FontId::monospace(9.5)).color(theme.text_muted).strong());
        c3.add_space(10.0);
        let hk_disp = format_hotkey_human(&config.auto_clicker.hotkey);
        let rec_w = c3.available_width();
        if neu_hotkey_recorder(
            &mut c3,
            theme,
            &hk_disp,
            "Click to record hotkey...",
            st.capturing_hotkey,
            rec_w,
            34.0,
        )
        .clicked()
        {
            st.capturing_hotkey = !st.capturing_hotkey;
            st.capturing_script_id = None;
            *action = if st.capturing_hotkey {
                AutoClickerAction::StartCapture
            } else {
                AutoClickerAction::CancelCapture
            };
        }
    });

    ui.add_space(16.0);

    let speed_w = ui.available_width();
    let (sr, _) = ui.allocate_exact_size(Vec2::new(speed_w, 128.0), Sense::hover());
    draw_neu_outset(ui.painter(), sr, theme.radius_card, NeuElevation::Md, theme, None);
    let mut sc = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(Vec2::new(18.0, 16.0))));
    sc.horizontal(|ui| {
        ui.label(RichText::new("CLICK SPEED (CLICKS PER SECOND)").font(FontId::monospace(10.0)).color(theme.text_secondary).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            neu_badge(ui, theme, &format!("{} CPS", config.auto_clicker.cps), theme.accent, 68.0);
        });
    });
    sc.add_space(12.0);
    if neu_slider(&mut sc, theme, &mut config.auto_clicker.cps, 1..=60) {
        *dirty = true;
    }
    sc.add_space(6.0);
    sc.horizontal(|ui| {
        ui.label(RichText::new("1 CPS (Slow)").font(FontId::proportional(9.5)).color(theme.text_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("60 CPS (Max Speed)").font(FontId::proportional(9.5)).color(theme.text_muted));
        });
    });
    sc.add_space(4.0);
    sc.horizontal(|ui| {
        ui.label(RichText::new("Click Limit (0 = Unlimited):").font(FontId::proportional(9.5)).color(theme.text_muted));
        let resp = neu_text_input(ui, theme, &mut st.limit_buf, "0", 72.0, 24.0);
        if resp.changed() {
            if let Ok(n) = st.limit_buf.trim().parse::<u32>() {
                config.auto_clicker.limit = n;
                *dirty = true;
            } else if st.limit_buf.trim().is_empty() {
                config.auto_clicker.limit = 0;
                *dirty = true;
            }
        }
    });

    ui.add_space(18.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let hk_lbl = format_hotkey_human(&config.auto_clicker.hotkey);
        let btn_lbl = if is_running {
            format!("STOP ({hk_lbl})")
        } else {
            format!("START ({hk_lbl})")
        };
        if neu_button(ui, theme, &btn_lbl, is_running, Vec2::new(152.0, 44.0), 11.5).clicked() {
            *action = AutoClickerAction::ToggleRunning;
        }
        let status_txt = if is_running {
            format!(
                "RUNNING — {} {} click @ {} CPS (Press {} or ESC to stop)",
                config.auto_clicker.button, config.auto_clicker.click_type, config.auto_clicker.cps, hk_lbl
            )
        } else {
            format!("Ready — Press {hk_lbl} anywhere in Windows to start or stop clicking.")
        };
        ui.label(
            RichText::new(status_txt)
                .font(FontId::proportional(10.5))
                .color(if is_running { theme.accent } else { theme.text_secondary }),
        );
    });
}

fn render_mouse_recorder_mode(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut AutoClickerUiState,
    action: &mut AutoClickerAction,
    dirty: &mut bool,
    toast: &mut Option<String>,
) {
    let ac = &mut config.auto_clicker;

    // Recording & Playback Settings Cards
    let gap = 14.0;
    let half_w = ((ui.available_width() - gap) * 0.5).max(280.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // Left: Recording Settings
        let (r1, _) = ui.allocate_exact_size(Vec2::new(half_w, 128.0), Sense::hover());
        draw_neu_outset(ui.painter(), r1, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c1 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r1.shrink2(Vec2::new(14.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        c1.horizontal(|ui| {
            ui.label(RichText::new("RECORDING SETTINGS").font(FontId::monospace(9.5)).color(theme.text_muted).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let hk_disp = format_hotkey_human(&ac.hotkey);
                if neu_hotkey_recorder(ui, theme, &hk_disp, "Hotkey...", st.capturing_hotkey, 92.0, 22.0).clicked() {
                    st.capturing_hotkey = !st.capturing_hotkey;
                    st.capturing_script_id = None;
                    *action = if st.capturing_hotkey {
                        AutoClickerAction::StartCapture
                    } else {
                        AutoClickerAction::CancelCapture
                    };
                }
            });
        });
        c1.add_space(6.0);
        c1.horizontal(|ui| {
            let is_poll = ac.record_technique.eq_ignore_ascii_case("polling");
            ui.label(RichText::new("Mode:").font(FontId::proportional(9.5)).color(theme.text_secondary));
            if neu_button(ui, theme, "Hook (LL)", !is_poll, Vec2::new(72.0, 24.0), 8.8).clicked() {
                ac.record_technique = "hook".into();
                *dirty = true;
            }
            if neu_button(ui, theme, "Polling", is_poll, Vec2::new(62.0, 24.0), 8.8).clicked() {
                ac.record_technique = "polling".into();
                *dirty = true;
            }
            if is_poll {
                for (lbl, ms) in [("100Hz", 10), ("50Hz", 20), ("20Hz", 50)] {
                    if neu_button(ui, theme, lbl, ac.polling_rate == ms, Vec2::new(46.0, 24.0), 8.4).clicked() {
                        ac.polling_rate = ms;
                        *dirty = true;
                    }
                }
            }
        });
        c1.add_space(5.0);
        c1.horizontal(|ui| {
            ui.label(RichText::new("Countdown:").font(FontId::proportional(9.5)).color(theme.text_secondary));
            for s in [0u32, 1, 2, 3, 5] {
                let lbl = if s == 0 { "Off".to_string() } else { format!("{s}s") };
                if neu_button(ui, theme, &lbl, ac.record_countdown == s, Vec2::new(38.0, 22.0), 8.4).clicked() {
                    ac.record_countdown = s;
                    *dirty = true;
                }
            }
        });
        c1.add_space(5.0);
        c1.horizontal(|ui| {
            let mut rk = ac.is_record_keys();
            if neu_toggle_switch(ui, theme, &mut rk).changed() {
                ac.record_keys = Value::from(if rk { 1 } else { 0 });
                *dirty = true;
            }
            ui.label(RichText::new("Record Keyboard Keys alongside mouse path").font(FontId::proportional(9.2)).color(theme.text_primary));
        });

        // Right: Playback Settings
        let (r2, _) = ui.allocate_exact_size(Vec2::new(half_w, 128.0), Sense::hover());
        draw_neu_outset(ui.painter(), r2, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c2 = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r2.shrink2(Vec2::new(14.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        c2.label(RichText::new("PLAYBACK SETTINGS").font(FontId::monospace(9.5)).color(theme.text_muted).strong());
        c2.add_space(6.0);
        c2.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("Speed:").font(FontId::proportional(9.2)).color(theme.text_secondary));
            for sp in [0.5f32, 1.0, 2.0, 5.0, 10.0, 25.0] {
                let lbl = if sp == 0.5 { "0.5x".into() } else { format!("{}x", sp as u32) };
                if neu_button(ui, theme, &lbl, (ac.playback_speed - sp).abs() < 0.05, Vec2::new(36.0, 22.0), 8.2).clicked() {
                    ac.playback_speed = sp;
                    st.speed_buf = format!("{sp}");
                    *dirty = true;
                }
            }
            if neu_text_input(ui, theme, &mut st.speed_buf, "1.0", 42.0, 22.0).changed() {
                if let Ok(v) = st.speed_buf.trim().parse::<f32>() {
                    ac.playback_speed = v.clamp(0.1, 100.0);
                    *dirty = true;
                }
            }
        });
        c2.add_space(5.0);
        c2.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(RichText::new("Origin:").font(FontId::proportional(9.2)).color(theme.text_secondary));
            for (lbl, val) in [("Screen", "absolute"), ("Relative", "relative"), ("Window", "window")] {
                if neu_button(ui, theme, lbl, ac.origin_mode.eq_ignore_ascii_case(val), Vec2::new(56.0, 22.0), 8.4).clicked() {
                    ac.origin_mode = val.into();
                    *dirty = true;
                }
            }
            ui.label(RichText::new("Rep:").font(FontId::proportional(9.2)).color(theme.text_secondary));
            if neu_text_input(ui, theme, &mut st.repeat_buf, "1", 36.0, 22.0).changed() {
                if let Ok(n) = st.repeat_buf.trim().parse::<u32>() {
                    ac.playback_repeat_count = n.clamp(1, 99999);
                    *dirty = true;
                }
            }
            let inf = ac.is_infinite();
            if neu_button(ui, theme, "∞", inf, Vec2::new(26.0, 22.0), 10.0).clicked() {
                ac.playback_infinite = Value::from(if inf { 0 } else { 1 });
                *dirty = true;
            }
        });
        c2.add_space(5.0);
        c2.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let co = ac.is_clicks_only();
            if neu_button(ui, theme, "Clicks Only", co, Vec2::new(72.0, 22.0), 8.2).clicked() {
                ac.clicks_only = Value::from(if co { 0 } else { 1 });
                *dirty = true;
            }
            let hu = ac.is_humanize();
            if neu_button(ui, theme, "Humanize", hu, Vec2::new(66.0, 22.0), 8.2).clicked() {
                ac.humanize = Value::from(if hu { 0 } else { 1 });
                *dirty = true;
            }
            let es = ac.is_emergency_stop();
            if neu_button(ui, theme, "Move-Stop", es, Vec2::new(70.0, 22.0), 8.2).clicked() {
                ac.emergency_stop = Value::from(if es { 0 } else { 1 });
                *dirty = true;
            }
        });
    });

    ui.add_space(10.0);

    // Recorded path stats + action buttons
    let pts = ac.recorded_path.iter().filter(|e| e.t == "m").count();
    let clicks = ac.recorded_path.iter().filter(|e| e.t == "d").count();
    let keys = ac.recorded_path.iter().filter(|e| e.t == "k" && e.action == "Down").count();
    let dur_ms: u64 = ac.recorded_path.iter().map(|e| e.dt as u64).sum();
    let (bar_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
    draw_neu_inset(ui.painter(), bar_r, theme.radius_btn, NeuElevation::Sm, theme, false);
    let mut bc = ui.new_child(egui::UiBuilder::new().max_rect(bar_r.shrink2(Vec2::new(10.0, 6.0))));
    bc.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let rec_lbl = if st.mouse_recording { "STOP REC" } else { "RECORD PATH" };
        if neu_button(ui, theme, rec_lbl, st.mouse_recording, Vec2::new(106.0, 30.0), 9.6).clicked() {
            *action = AutoClickerAction::ToggleMouseRecord;
        }
        let play_lbl = if st.mouse_playing { "STOP PLAY" } else { "PLAY BACK" };
        if neu_button(ui, theme, play_lbl, st.mouse_playing, Vec2::new(92.0, 30.0), 9.6).clicked() {
            *action = if st.mouse_playing {
                AutoClickerAction::StopMouseStudio
            } else {
                AutoClickerAction::PlayRecordedPath
            };
        }
        if neu_button(ui, theme, "SAVE SCRIPT", false, Vec2::new(96.0, 30.0), 9.4).clicked() {
            if config.auto_clicker.recorded_path.is_empty() {
                *toast = Some("Record a mouse path first".into());
            } else {
                let hk = next_free_script_hotkey(config);
                let num = config.auto_clicker.items.len() + 1;
                let item = MouseScriptItem {
                    id: next_unique_id("ms"),
                    name: format!("Mouse Script {num}"),
                    hotkey: hk,
                    enabled: Value::from(1),
                    forced_all_profiles: Value::from(0),
                    speed: config.auto_clicker.playback_speed,
                    origin_mode: config.auto_clicker.origin_mode.clone(),
                    repeat_count: config.auto_clicker.playback_repeat_count,
                    infinite: config.auto_clicker.playback_infinite.clone(),
                    clicks_only: config.auto_clicker.clicks_only.clone(),
                    humanize: config.auto_clicker.humanize.clone(),
                    emergency_stop: config.auto_clicker.emergency_stop.clone(),
                    countdown: config.auto_clicker.countdown,
                    events: config.auto_clicker.recorded_path.clone(),
                    extra: Map::new(),
                };
                let nid = item.id.clone();
                config.add_item_across_profiles("autoClicker", &item, &nid);
                config.auto_clicker.items.insert(0, item);
                *dirty = true;
                *toast = Some("Mouse script saved".into());
            }
        }
        if neu_button(ui, theme, "CLEAR", false, Vec2::new(62.0, 30.0), 9.2).clicked() {
            config.auto_clicker.recorded_path.clear();
            *dirty = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "Pts: {pts}  •  Clicks: {clicks}  •  Keys: {keys}  •  {:.2}s",
                    dur_ms as f64 / 1000.0
                ))
                .font(FontId::monospace(9.2))
                .color(theme.text_secondary),
            );
        });
    });

    ui.add_space(10.0);

    // Saved Mouse Scripts Library
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("SAVED MOUSE SCRIPTS  {}", config.auto_clicker.items.len()))
                .font(FontId::monospace(10.0))
                .color(theme.text_secondary)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            neu_text_input(ui, theme, &mut st.script_filter, "Search scripts...", 180.0, 26.0);
        });
    });
    ui.add_space(6.0);

    let filter_lc = st.script_filter.trim().to_ascii_lowercase();
    let mut toggle_changes = Vec::new();
    let mut forced_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut play_item: Option<MouseScriptItem> = None;
    let mut edit_item: Option<MouseScriptItem> = None;
    let mut cycle_speed: Option<usize> = None;
    let mut cycle_origin: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("ahk_mouse_scripts_scroll")
        .show(ui, |ui| {
            if config.auto_clicker.items.is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No saved mouse scripts yet. Record a path and click SAVE SCRIPT.")
                            .font(FontId::proportional(10.5))
                            .color(theme.text_muted),
                    );
                });
                return;
            }
            let full_w = ui.available_width();
            for (idx, item) in config.auto_clicker.items.iter().enumerate() {
                if !filter_lc.is_empty()
                    && !item.name.to_ascii_lowercase().contains(&filter_lc)
                    && !item.hotkey.to_ascii_lowercase().contains(&filter_lc)
                {
                    continue;
                }
                let enabled = item.is_enabled();
                let is_active = st.active_script_id.as_deref() == Some(item.id.as_str());
                let (card_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 52.0), Sense::hover());
                draw_neu_outset(ui.painter(), card_r, theme.radius_card, NeuElevation::Md, theme, None);
                if !enabled {
                    ui.painter().rect_filled(
                        card_r,
                        CornerRadius::same(theme.radius_card.round() as u8),
                        with_alpha(theme.bg, 115),
                    );
                }
                if is_active {
                    ui.painter().rect_stroke(
                        card_r,
                        CornerRadius::same(theme.radius_card.round() as u8),
                        Stroke::new(1.6_f32, theme.accent),
                        StrokeKind::Inside,
                    );
                }
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card_r.shrink2(Vec2::new(12.0, 8.0))));
                c.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(&item.name)
                            .font(FontId::proportional(10.5))
                            .color(if enabled { theme.text_primary } else { theme.text_muted })
                            .strong(),
                    );
                    let hk_disp = if item.hotkey.is_empty() {
                        "No key".to_string()
                    } else {
                        format_hotkey_human(&item.hotkey)
                    };
                    neu_badge(ui, theme, &hk_disp, if enabled { theme.accent } else { theme.text_muted }, 54.0);
                    let sp_lbl = format!("{}x", item.speed);
                    if neu_button(ui, theme, &sp_lbl, false, Vec2::new(40.0, 22.0), 8.2)
                        .on_hover_text("Click to cycle speed")
                        .clicked()
                    {
                        cycle_speed = Some(idx);
                    }
                    let orig_lbl = match item.origin_mode.to_ascii_lowercase().as_str() {
                        "relative" => "REL",
                        "window" => "WIN",
                        _ => "ABS",
                    };
                    if neu_button(ui, theme, orig_lbl, false, Vec2::new(36.0, 22.0), 8.2)
                        .on_hover_text("Click to cycle origin mode")
                        .clicked()
                    {
                        cycle_origin = Some(idx);
                    }
                    if is_active {
                        ui.label(RichText::new("● PLAY").font(FontId::monospace(8.5)).color(theme.accent).strong());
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
                            .on_hover_text("Edit script settings")
                            .clicked()
                        {
                            edit_item = Some(item.clone());
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(26.0), is_active, draw_play_icon)
                            .on_hover_text(if is_active { "Stop" } else { "Play script" })
                            .clicked()
                        {
                            play_item = Some(item.clone());
                        }
                        let forced = item.is_forced();
                        if neu_forced_button(ui, theme, forced).clicked() {
                            forced_changes.push((idx, !forced));
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });

    if let Some(i) = cycle_speed {
        if let Some(it) = config.auto_clicker.items.get_mut(i) {
            it.speed = match it.speed as i32 {
                1 => 2.0,
                2 => 5.0,
                5 => 10.0,
                _ => 1.0,
            };
            *dirty = true;
        }
    }
    if let Some(i) = cycle_origin {
        if let Some(it) = config.auto_clicker.items.get_mut(i) {
            it.origin_mode = match it.origin_mode.to_ascii_lowercase().as_str() {
                "absolute" => "relative".into(),
                "relative" => "window".into(),
                _ => "absolute".into(),
            };
            *dirty = true;
        }
    }
    for (idx, on) in toggle_changes {
        if let Some(it) = config.auto_clicker.items.get_mut(idx) {
            it.set_enabled(on);
            *dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        let id = config.auto_clicker.items.get_mut(idx).map(|it| {
            it.set_forced(f);
            it.id.clone()
        });
        if let Some(id) = id {
            config.set_item_forced("autoClicker", &id, f);
            *dirty = true;
        }
    }
    if let Some(idx) = delete_idx {
        let rem = config.auto_clicker.items.remove(idx);
        config.delete_item_across_profiles("autoClicker", &rem.id);
        *dirty = true;
        *toast = Some("Mouse script deleted".into());
    }
    if let Some(it) = edit_item {
        st.edit_speed_buf = format!("{}", it.speed);
        st.edit_repeat_buf = format!("{}", it.repeat_count.max(1));
        st.edit_countdown_buf = format!("{}", it.countdown);
        st.editing_script = Some(it);
    }
    if let Some(it) = play_item {
        *action = if st.active_script_id.as_deref() == Some(it.id.as_str()) {
            AutoClickerAction::StopMouseStudio
        } else {
            AutoClickerAction::PlayScript(it)
        };
    }
}

fn render_script_edit_modal(
    ctx: &egui::Context,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut AutoClickerUiState,
    action: &mut AutoClickerAction,
    dirty: &mut bool,
    toast: &mut Option<String>,
) {
    let mut close = false;
    let mut save = false;
    let Some(mut item) = st.editing_script.clone() else {
        return;
    };

    egui::Area::new(egui::Id::new("ahk_ms_edit_modal"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(430.0, 310.0), Sense::click());
            draw_neu_outset(ui.painter(), rect, theme.radius_card, NeuElevation::Lg, theme, None);
            let mut m = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(20.0, 18.0))));

            m.label(RichText::new("Edit Mouse Script").font(FontId::proportional(13.0)).color(theme.text_primary).strong());
            m.add_space(10.0);
            m.horizontal(|ui| {
                ui.label(RichText::new("Name:").color(theme.text_secondary).font(FontId::proportional(10.0)));
                neu_text_input(ui, theme, &mut item.name, "Script name", 280.0, 28.0);
            });
            m.add_space(6.0);
            m.horizontal(|ui| {
                ui.label(RichText::new("Hotkey:").color(theme.text_secondary).font(FontId::proportional(10.0)));
                neu_text_input(ui, theme, &mut item.hotkey, "Ctrl + Alt + F1", 160.0, 28.0);
                let is_cap = st.capturing_script_id.as_deref() == Some(item.id.as_str());
                let rec_lbl = if is_cap { "Listening..." } else { "Record" };
                if neu_button(ui, theme, rec_lbl, is_cap, Vec2::new(86.0, 28.0), 9.4).clicked() {
                    if is_cap {
                        st.capturing_script_id = None;
                        *action = AutoClickerAction::CancelCapture;
                    } else {
                        st.capturing_hotkey = false;
                        st.capturing_script_id = Some(item.id.clone());
                        *action = AutoClickerAction::StartCapture;
                    }
                }
            });
            m.add_space(6.0);
            m.horizontal(|ui| {
                ui.label(RichText::new("Speed (0.1–100x):").color(theme.text_secondary).font(FontId::proportional(10.0)));
                neu_text_input(ui, theme, &mut st.edit_speed_buf, "1.0", 72.0, 26.0);
                ui.label(RichText::new("Repeats:").color(theme.text_secondary).font(FontId::proportional(10.0)));
                neu_text_input(ui, theme, &mut st.edit_repeat_buf, "1", 60.0, 26.0);
                let inf = item.is_infinite();
                if neu_button(ui, theme, "∞", inf, Vec2::new(30.0, 26.0), 10.0).clicked() {
                    item.infinite = Value::from(if inf { 0 } else { 1 });
                }
            });
            m.add_space(6.0);
            m.horizontal(|ui| {
                ui.label(RichText::new("Origin:").color(theme.text_secondary).font(FontId::proportional(10.0)));
                for (lbl, val) in [("Screen", "absolute"), ("Relative", "relative"), ("Window", "window")] {
                    if neu_button(ui, theme, lbl, item.origin_mode.eq_ignore_ascii_case(val), Vec2::new(66.0, 26.0), 9.0).clicked() {
                        item.origin_mode = val.into();
                    }
                }
            });
            m.add_space(6.0);
            m.horizontal(|ui| {
                ui.label(RichText::new("Pre-play Countdown (s):").color(theme.text_secondary).font(FontId::proportional(10.0)));
                neu_text_input(ui, theme, &mut st.edit_countdown_buf, "0", 54.0, 26.0);
            });
            m.add_space(6.0);
            m.horizontal(|ui| {
                let co = item.is_clicks_only();
                if neu_button(ui, theme, "Clicks Only", co, Vec2::new(90.0, 24.0), 9.0).clicked() {
                    item.clicks_only = Value::from(if co { 0 } else { 1 });
                }
                let hu = item.is_humanize();
                if neu_button(ui, theme, "Humanize", hu, Vec2::new(82.0, 24.0), 9.0).clicked() {
                    item.humanize = Value::from(if hu { 0 } else { 1 });
                }
                let es = item.is_emergency_stop();
                if neu_button(ui, theme, "Move-Stop", es, Vec2::new(86.0, 24.0), 9.0).clicked() {
                    item.emergency_stop = Value::from(if es { 0 } else { 1 });
                }
            });
            m.add_space(16.0);
            m.horizontal(|ui| {
                if neu_button(ui, theme, "SAVE", true, Vec2::new(96.0, 32.0), 10.5).clicked() {
                    save = true;
                }
                if neu_button(ui, theme, "Cancel", false, Vec2::new(88.0, 32.0), 10.5).clicked() {
                    close = true;
                }
            });
        });

    if save {
        item.speed = st.edit_speed_buf.trim().parse::<f32>().unwrap_or(1.0).clamp(0.1, 100.0);
        item.repeat_count = st.edit_repeat_buf.trim().parse::<u32>().unwrap_or(1).clamp(1, 99999);
        item.countdown = st.edit_countdown_buf.trim().parse::<u32>().unwrap_or(0).min(60);
        if let Some(pos) = config.auto_clicker.items.iter().position(|x| x.id == item.id) {
            config.auto_clicker.items[pos] = item.clone();
            config.update_item_across_profiles("autoClicker", &item, &item.id);
            *dirty = true;
            *toast = Some("Mouse script updated".into());
        }
        st.editing_script = None;
    } else if close {
        st.editing_script = None;
    } else {
        st.editing_script = Some(item);
    }
}
