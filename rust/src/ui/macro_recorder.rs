use crate::config::{next_unique_id, AppConfig, MacroItem, MacroStep};
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_icon_button, neu_text_input,
    neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::{
    draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_hotkey_recorder,
};
use egui::{Align2, FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::{Map, Value};

pub struct MacroRecorderUiState {
    pub name: String,
    pub trigger: String,
    pub playback_mode: String,
    pub steps: Vec<MacroStep>,
    pub fixed_delay: bool,
    pub capturing_trigger: bool,
    pub editing_id: Option<String>,
}

impl Default for MacroRecorderUiState {
    fn default() -> Self {
        Self {
            name: String::new(),
            trigger: String::new(),
            playback_mode: "NoRepeat".to_string(),
            steps: Vec::new(),
            fixed_delay: true,
            capturing_trigger: false,
            editing_id: None,
        }
    }
}

pub enum MacroRecorderAction {
    None,
    Changed,
    StartCapture,
    CancelCapture,
    SetRecording { active: bool, fixed_delay: bool },
    TestPlay(Vec<MacroStep>),
}

pub fn render_macro_recorder(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut MacroRecorderUiState,
    is_recording: bool,
) -> MacroRecorderAction {
    let mut action = MacroRecorderAction::None;
    let mut dirty = false;

    // Row 1: Name + Trigger + Mode (Once/Hold/Toggle) + ADD/SAVE
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let name_w = 240.0;
        neu_text_input(
            ui,
            theme,
            &mut st.name,
            "Macro Name (e.g. Fast Combo)",
            name_w,
            36.0,
        );
        let trig_w = (ui.available_width() - 320.0).max(160.0);
        if neu_hotkey_recorder(
            ui,
            theme,
            &st.trigger,
            "Trigger (e.g. F9)...",
            st.capturing_trigger,
            trig_w,
            36.0,
        )
        .clicked()
        {
            st.capturing_trigger = !st.capturing_trigger;
            action = if st.capturing_trigger {
                MacroRecorderAction::StartCapture
            } else {
                MacroRecorderAction::CancelCapture
            };
        }

        for (lbl, mode_id) in [
            ("Once", "NoRepeat"),
            ("Hold", "RepeatWhileHolding"),
            ("Toggle", "Toggle"),
        ] {
            let active = st.playback_mode == mode_id;
            if neu_button(ui, theme, lbl, active, Vec2::new(62.0, 36.0), 10.0).clicked() {
                st.playback_mode = mode_id.to_string();
            }
        }

        let save_lbl = if st.editing_id.is_some() { "SAVE" } else { "ADD" };
        if neu_button(ui, theme, save_lbl, false, Vec2::new(72.0, 36.0), 11.0).clicked()
            && !st.trigger.trim().is_empty()
            && !st.steps.is_empty()
        {
            let m_name = if st.name.trim().is_empty() {
                format!("Macro ({})", st.trigger.trim())
            } else {
                st.name.trim().to_string()
            };
            if let Some(eid) = st.editing_id.take() {
                if let Some(it) = config.macro_recorder.items.iter_mut().find(|i| i.id == eid) {
                    it.name = m_name;
                    it.trigger = st.trigger.trim().to_string();
                    it.playback_mode = st.playback_mode.clone();
                    it.steps = st.steps.clone();
                }
            } else {
                config.macro_recorder.items.insert(
                    0,
                    MacroItem {
                        id: next_unique_id("macro"),
                        name: m_name,
                        trigger: st.trigger.trim().to_string(),
                        playback_mode: st.playback_mode.clone(),
                        repeat_interval: 50,
                        steps: st.steps.clone(),
                        enabled: Value::from(1),
                        forced_all_profiles: Value::from(0),
                        extra: Map::new(),
                    },
                );
            }
            st.name.clear();
            st.trigger.clear();
            st.steps.clear();
            st.capturing_trigger = false;
            dirty = true;
        }
    });

    ui.add_space(12.0);

    // Recorder panel matching docs/screenshots/macro-recorder.png
    let panel_w = ui.available_width();
    let (pr, _) = ui.allocate_exact_size(Vec2::new(panel_w, 122.0), Sense::hover());
    draw_neu_outset(ui.painter(), pr, theme.radius_card, NeuElevation::Md, theme, None);
    let mut pc = ui.new_child(egui::UiBuilder::new().max_rect(pr.shrink2(Vec2::new(14.0, 12.0))));

    pc.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let rec_lbl = if is_recording { "STOP REC" } else { "RECORD" };
        if neu_button(ui, theme, rec_lbl, is_recording, Vec2::new(102.0, 32.0), 10.0).clicked() {
            action = MacroRecorderAction::SetRecording {
                active: !is_recording,
                fixed_delay: st.fixed_delay,
            };
        }
        if neu_button(ui, theme, "+ Left Click", false, Vec2::new(92.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Click", "LButton", 50));
        }
        if neu_button(ui, theme, "+ Right Click", false, Vec2::new(96.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Click", "RButton", 50));
        }
        if neu_button(ui, theme, "+ Mid Click", false, Vec2::new(88.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Click", "MButton", 50));
        }
        if neu_button(ui, theme, "+ 50ms Delay", false, Vec2::new(96.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Delay", "", 50));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if neu_button(ui, theme, "Clear", false, Vec2::new(62.0, 30.0), 9.5).clicked() {
                st.steps.clear();
            }
            if neu_button(ui, theme, "Test Play", false, Vec2::new(82.0, 30.0), 9.5).clicked()
                && !st.steps.is_empty()
            {
                action = MacroRecorderAction::TestPlay(st.steps.clone());
            }
            if neu_toggle_switch(ui, theme, &mut st.fixed_delay).changed() {
                config.macro_recorder.set_standard_delays(st.fixed_delay);
                dirty = true;
            }
            ui.label(
                RichText::new("Fixed 50ms")
                    .font(FontId::proportional(9.5))
                    .color(theme.text_muted),
            );
        });
    });

    pc.add_space(10.0);

    // Step sequence inset well
    let (well_r, _) = pc.allocate_exact_size(Vec2::new(pc.available_width(), 52.0), Sense::hover());
    draw_neu_inset(pc.painter(), well_r, theme.radius_btn, NeuElevation::Sm, theme, false);
    if st.steps.is_empty() {
        pc.painter().text(
            well_r.center(),
            Align2::CENTER_CENTER,
            if is_recording {
                "Recording active — press keys on your keyboard..."
            } else {
                "No sequence steps recorded yet. Click RECORD or use quick buttons above."
            },
            FontId::proportional(10.0),
            if is_recording {
                theme.accent
            } else {
                theme.text_muted
            },
        );
    } else {
        let mut remove_step: Option<usize> = None;
        let mut w_ui = pc.new_child(
            egui::UiBuilder::new().max_rect(well_r.shrink2(Vec2::new(8.0, 8.0))),
        );
        ScrollArea::horizontal()
            .id_salt("ahk_macro_steps_scroll")
            .show(&mut w_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (i, step) in st.steps.iter().enumerate() {
                        let lbl = if step.action.eq_ignore_ascii_case("Delay") {
                            format!("{}ms", step.delay)
                        } else {
                            let sym = match step.action.as_str() {
                                "Down" => "↓",
                                "Up" => "↑",
                                _ => "•",
                            };
                            format!("{sym} {} ({}ms)", step.key, step.delay)
                        };
                        if neu_button(ui, theme, &lbl, false, Vec2::new(40.0, 28.0), 9.0)
                            .on_hover_text("Click to remove step")
                            .clicked()
                        {
                            remove_step = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = remove_step {
            st.steps.remove(i);
        }
    }

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "ACTIVE RECORDED MACROS  {}",
                config.macro_recorder.items.len()
            ))
            .font(FontId::monospace(10.5))
            .color(theme.text_secondary)
            .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new("Press trigger hotkeys anywhere in Windows to execute macros")
                    .font(FontId::proportional(9.5))
                    .color(theme.text_muted),
            );
        });
    });
    ui.add_space(10.0);

    let mut toggle_changes = Vec::new();
    let mut forced_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut edit_item: Option<MacroItem> = None;
    let mut play_steps: Option<Vec<MacroStep>> = None;

    ScrollArea::vertical()
        .id_salt("ahk_mr_scroll")
        .show(ui, |ui| {
            let full_w = ui.available_width();
            for (idx, item) in config.macro_recorder.items.iter().enumerate() {
                let (card_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 58.0), Sense::hover());
                draw_neu_outset(ui.painter(), card_r, theme.radius_card, NeuElevation::Md, theme, None);
                let mut c_ui = ui.new_child(
                    egui::UiBuilder::new().max_rect(card_r.shrink2(Vec2::new(14.0, 10.0))),
                );
                c_ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(
                        RichText::new(&item.name)
                            .font(FontId::proportional(11.0))
                            .color(theme.text_primary)
                            .strong(),
                    );
                    let trig_lbl = format_hotkey_human(&item.trigger);
                    neu_badge(ui, theme, &trig_lbl, theme.accent, 42.0);
                    ui.label(
                        RichText::new(format!("{} STEPS", item.steps.len()))
                            .font(FontId::monospace(9.0))
                            .color(theme.text_muted),
                    );
                    let mode_lbl = match item.playback_mode.as_str() {
                        "RepeatWhileHolding" => "HOLD",
                        "Toggle" => "TOGGLE",
                        _ => "ONCE",
                    };
                    ui.label(
                        RichText::new(mode_lbl)
                            .font(FontId::monospace(9.0))
                            .color(theme.text_secondary),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut on = item.is_enabled();
                        if neu_toggle_switch(ui, theme, &mut on).changed() {
                            toggle_changes.push((idx, on));
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_trash_icon)
                            .on_hover_text("Delete")
                            .clicked()
                        {
                            delete_idx = Some(idx);
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_edit_icon)
                            .on_hover_text("Edit")
                            .clicked()
                        {
                            edit_item = Some(item.clone());
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_play_icon)
                            .on_hover_text("Test Play")
                            .clicked()
                        {
                            play_steps = Some(item.steps.clone());
                        }
                        let forced = item.is_forced();
                        if neu_forced_button(ui, theme, forced).clicked() {
                            forced_changes.push((idx, !forced));
                        }
                    });
                });
                ui.add_space(10.0);
            }
        });

    for (idx, on) in toggle_changes {
        if let Some(it) = config.macro_recorder.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        if let Some(it) = config.macro_recorder.items.get_mut(idx) {
            it.set_forced(f);
            dirty = true;
        }
    }
    if let Some(idx) = delete_idx {
        config.macro_recorder.items.remove(idx);
        dirty = true;
    }
    if let Some(it) = edit_item {
        st.editing_id = Some(it.id);
        st.name = it.name;
        st.trigger = it.trigger;
        st.playback_mode = it.playback_mode;
        st.steps = it.steps;
    }
    if let Some(steps) = play_steps {
        action = MacroRecorderAction::TestPlay(steps);
    }

    if dirty {
        MacroRecorderAction::Changed
    } else {
        action
    }
}
