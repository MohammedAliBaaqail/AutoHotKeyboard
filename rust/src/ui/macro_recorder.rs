use crate::config::{next_unique_id, AppConfig, MacroItem, MacroStep};
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_icon_button, neu_text_input,
    neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_hotkey_recorder, neu_module_enable_bar,
};
use egui::{Align2, CornerRadius, FontId, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{Map, Value};
use std::collections::HashSet;

pub struct MacroRecorderUiState {
    pub name: String,
    pub trigger: String,
    pub playback_mode: String,
    pub repeat_interval_buf: String,
    pub steps: Vec<MacroStep>,
    pub selected_step: Option<usize>,
    pub step_delay_buf: String,
    pub fixed_delay: bool,
    pub capturing_trigger: bool,
    pub editing_id: Option<String>,
    pub running_loops: HashSet<String>,
}

impl Default for MacroRecorderUiState {
    fn default() -> Self {
        Self {
            name: String::new(),
            trigger: String::new(),
            playback_mode: "NoRepeat".to_string(),
            repeat_interval_buf: "50".to_string(),
            steps: Vec::new(),
            selected_step: None,
            step_delay_buf: "50".to_string(),
            fixed_delay: true,
            capturing_trigger: false,
            editing_id: None,
            running_loops: HashSet::new(),
        }
    }
}

pub enum MacroRecorderAction {
    None,
    Changed,
    ChangedWithToast(String),
    Toast(String),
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
    let mut toast: Option<String> = None;

    // Module-level enable switch
    let mut mod_on = config.macro_recorder.is_enabled();
    if neu_module_enable_bar(ui, theme, "Macro Recorder", &mut mod_on) {
        config.macro_recorder.enabled = Value::from(if mod_on { 1 } else { 0 });
        dirty = true;
    }
    ui.add_space(6.0);

    // Row 1: Name + Trigger + Clear + Mode (Once/Hold/Toggle) + Repeat Interval + ADD/SAVE
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let name_w = 195.0;
        neu_text_input(
            ui,
            theme,
            &mut st.name,
            "Macro Name (e.g. Fast Combo)",
            name_w,
            36.0,
        );
        let trig_disp = format_hotkey_human(&st.trigger);
        let trig_w = (ui.available_width() - 350.0).max(120.0);
        if neu_hotkey_recorder(
            ui,
            theme,
            &trig_disp,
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
        if neu_button(ui, theme, "×", false, Vec2::new(24.0, 36.0), 10.5)
            .on_hover_text("Clear trigger")
            .clicked()
        {
            st.trigger.clear();
            if st.capturing_trigger {
                st.capturing_trigger = false;
                action = MacroRecorderAction::CancelCapture;
            }
        }

        for (lbl, mode_id) in [
            ("Once", "NoRepeat"),
            ("Hold", "RepeatWhileHolding"),
            ("Toggle", "Toggle"),
        ] {
            let active = st.playback_mode == mode_id;
            if neu_button(ui, theme, lbl, active, Vec2::new(58.0, 36.0), 10.0).clicked() {
                st.playback_mode = mode_id.to_string();
            }
        }

        let save_lbl = if st.editing_id.is_some() { "SAVE" } else { "ADD" };
        if neu_button(ui, theme, save_lbl, false, Vec2::new(68.0, 36.0), 11.0).clicked() {
            if st.trigger.trim().is_empty() {
                toast = Some("Record a trigger hotkey first".into());
            } else if st.steps.is_empty() {
                toast = Some("Record or add at least one macro step".into());
            } else {
                let m_name = if st.name.trim().is_empty() {
                    format!("Macro ({})", format_hotkey_human(&st.trigger))
                } else {
                    st.name.trim().to_string()
                };
                let interval = st
                    .repeat_interval_buf
                    .trim()
                    .parse::<u32>()
                    .unwrap_or(50)
                    .clamp(5, 5000);
                if let Some(eid) = st.editing_id.take() {
                    if let Some(it) = config.macro_recorder.items.iter_mut().find(|i| i.id == eid) {
                        it.name = m_name;
                        it.trigger = st.trigger.trim().to_string();
                        it.playback_mode = st.playback_mode.clone();
                        it.repeat_interval = interval;
                        it.steps = st.steps.clone();
                        let updated = it.clone();
                        config.update_item_across_profiles("macroRecorder", &updated, &eid);
                    }
                    toast = Some("Macro updated".into());
                } else {
                    let item = MacroItem {
                        id: next_unique_id("macro"),
                        name: m_name,
                        trigger: st.trigger.trim().to_string(),
                        playback_mode: st.playback_mode.clone(),
                        repeat_interval: interval,
                        steps: st.steps.clone(),
                        enabled: Value::from(1),
                        forced_all_profiles: Value::from(0),
                        extra: Map::new(),
                    };
                    let nid = item.id.clone();
                    config.add_item_across_profiles("macroRecorder", &item, &nid);
                    config.macro_recorder.items.insert(0, item);
                    toast = Some("Macro added".into());
                }
                st.name.clear();
                st.trigger.clear();
                st.steps.clear();
                st.selected_step = None;
                st.capturing_trigger = false;
                dirty = true;
            }
        }
    });

    if st.playback_mode != "NoRepeat" || st.editing_id.is_some() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if st.playback_mode != "NoRepeat" {
                ui.label(
                    RichText::new("Repeat Interval (ms, 5–5000):")
                        .font(FontId::proportional(9.5))
                        .color(theme.text_secondary),
                );
                neu_text_input(ui, theme, &mut st.repeat_interval_buf, "50", 72.0, 24.0);
            }
            if st.editing_id.is_some()
                && neu_button(ui, theme, "Cancel Edit", false, Vec2::new(88.0, 24.0), 9.2).clicked()
            {
                st.editing_id = None;
                st.name.clear();
                st.trigger.clear();
                st.steps.clear();
                st.selected_step = None;
            }
        });
    }

    ui.add_space(10.0);

    // Recorder panel
    let panel_h = if st.selected_step.is_some() { 158.0 } else { 126.0 };
    let panel_w = ui.available_width();
    let (pr, _) = ui.allocate_exact_size(Vec2::new(panel_w, panel_h), Sense::hover());
    draw_neu_outset(ui.painter(), pr, theme.radius_card, NeuElevation::Md, theme, None);
    let mut pc = ui.new_child(egui::UiBuilder::new().max_rect(pr.shrink2(Vec2::new(14.0, 12.0))));

    pc.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        let rec_lbl = if is_recording { "STOP REC" } else { "RECORD" };
        if neu_button(ui, theme, rec_lbl, is_recording, Vec2::new(98.0, 32.0), 10.0).clicked() {
            action = MacroRecorderAction::SetRecording {
                active: !is_recording,
                fixed_delay: st.fixed_delay,
            };
        }
        if is_recording {
            ui.label(
                RichText::new("● REC")
                    .font(FontId::monospace(9.5))
                    .color(egui::Color32::from_rgb(239, 68, 68))
                    .strong(),
            );
        }
        if neu_button(ui, theme, "+ Left Click", false, Vec2::new(88.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Click", "LButton", 50));
        }
        if neu_button(ui, theme, "+ Right Click", false, Vec2::new(92.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Click", "RButton", 50));
        }
        if neu_button(ui, theme, "+ Mid Click", false, Vec2::new(84.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Click", "MButton", 50));
        }
        if neu_button(ui, theme, "+ 50ms Delay", false, Vec2::new(92.0, 32.0), 9.5).clicked() {
            st.steps.push(MacroStep::new("Delay", "", 50));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if neu_button(ui, theme, "Clear", false, Vec2::new(58.0, 30.0), 9.5).clicked() {
                st.steps.clear();
                st.selected_step = None;
            }
            if neu_button(ui, theme, "Test Play", false, Vec2::new(78.0, 30.0), 9.5).clicked()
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

    // Step sequence inset well (click chip to edit delay/reorder; explicit × deletes!)
    let (well_r, _) = pc.allocate_exact_size(Vec2::new(pc.available_width(), 54.0), Sense::hover());
    draw_neu_inset(pc.painter(), well_r, theme.radius_btn, NeuElevation::Sm, theme, false);
    if st.steps.is_empty() {
        pc.painter().text(
            well_r.center(),
            Align2::CENTER_CENTER,
            if is_recording {
                "Recording active — press keys on your keyboard (Esc to stop)..."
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
        let mut w_ui = pc.new_child(
            egui::UiBuilder::new().max_rect(well_r.shrink2(Vec2::new(8.0, 8.0))),
        );
        ScrollArea::horizontal()
            .id_salt("ahk_macro_steps_scroll")
            .show(&mut w_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (i, step) in st.steps.iter().enumerate() {
                        let sel = st.selected_step == Some(i);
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
                        if neu_button(ui, theme, &lbl, sel, Vec2::new(40.0, 30.0), 9.0)
                            .on_hover_text("Click to edit delay, reorder, or delete")
                            .clicked()
                        {
                            st.selected_step = Some(i);
                            st.step_delay_buf = step.delay.to_string();
                        }
                    }
                });
            });
    }

    // Selected step inline editor (delay 5..=5000ms, move left/right, delete)
    if let Some(si) = st.selected_step {
        if si < st.steps.len() {
            pc.add_space(6.0);
            pc.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let step_name = if st.steps[si].action.eq_ignore_ascii_case("Delay") {
                    "Delay".to_string()
                } else {
                    format!("{} {}", st.steps[si].action, st.steps[si].key)
                };
                ui.label(
                    RichText::new(format!("Step #{}: {step_name}  •  Delay (ms):", si + 1))
                        .font(FontId::monospace(9.5))
                        .color(theme.accent),
                );
                let resp = neu_text_input(ui, theme, &mut st.step_delay_buf, "50", 64.0, 24.0);
                if resp.changed() {
                    if let Ok(ms) = st.step_delay_buf.trim().parse::<u32>() {
                        st.steps[si].delay = ms.clamp(5, 5000);
                    }
                }
                if si > 0 && neu_button(ui, theme, "← Move", false, Vec2::new(62.0, 24.0), 9.0).clicked() {
                    st.steps.swap(si, si - 1);
                    st.selected_step = Some(si - 1);
                }
                if si + 1 < st.steps.len()
                    && neu_button(ui, theme, "Move →", false, Vec2::new(62.0, 24.0), 9.0).clicked()
                {
                    st.steps.swap(si, si + 1);
                    st.selected_step = Some(si + 1);
                }
                if neu_button(ui, theme, "Delete ×", false, Vec2::new(72.0, 24.0), 9.0).clicked() {
                    st.steps.remove(si);
                    st.selected_step = None;
                }
            });
        } else {
            st.selected_step = None;
        }
    }

    ui.add_space(12.0);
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
    ui.add_space(8.0);

    let mut toggle_changes = Vec::new();
    let mut forced_changes = Vec::new();
    let mut move_op: Option<(usize, i32)> = None;
    let mut delete_idx: Option<usize> = None;
    let mut edit_item: Option<MacroItem> = None;
    let mut play_steps: Option<Vec<MacroStep>> = None;
    let total_items = config.macro_recorder.items.len();

    ScrollArea::vertical()
        .id_salt("ahk_mr_scroll")
        .show(ui, |ui| {
            if config.macro_recorder.items.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No recorded macros saved yet.")
                            .font(FontId::proportional(11.5))
                            .color(theme.text_muted),
                    );
                });
                return;
            }
            let full_w = ui.available_width();
            for (idx, item) in config.macro_recorder.items.iter().enumerate() {
                let enabled = item.is_enabled();
                let is_looping = st.running_loops.contains(&item.id);
                let (card_r, _) = ui.allocate_exact_size(Vec2::new(full_w, 58.0), Sense::hover());
                draw_neu_outset(ui.painter(), card_r, theme.radius_card, NeuElevation::Md, theme, None);
                if !enabled {
                    ui.painter().rect_filled(
                        card_r,
                        CornerRadius::same(theme.radius_card.round() as u8),
                        with_alpha(theme.bg, 115),
                    );
                }
                if is_looping {
                    ui.painter().rect_stroke(
                        card_r,
                        CornerRadius::same(theme.radius_card.round() as u8),
                        Stroke::new(1.6_f32, theme.accent),
                        StrokeKind::Inside,
                    );
                }
                let mut c_ui = ui.new_child(
                    egui::UiBuilder::new().max_rect(card_r.shrink2(Vec2::new(14.0, 10.0))),
                );
                c_ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(&item.name)
                            .font(FontId::proportional(11.0))
                            .color(if enabled {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .strong(),
                    );
                    let trig_lbl = format_hotkey_human(&item.trigger);
                    neu_badge(
                        ui,
                        theme,
                        &trig_lbl,
                        if enabled { theme.accent } else { theme.text_muted },
                        42.0,
                    );
                    ui.label(
                        RichText::new(format!("{} STEPS", item.steps.len()))
                            .font(FontId::monospace(9.0))
                            .color(theme.text_muted),
                    );
                    let mode_lbl = match item.playback_mode.as_str() {
                        "RepeatWhileHolding" => format!("HOLD • {}ms", item.repeat_interval),
                        "Toggle" => format!("TOGGLE • {}ms", item.repeat_interval),
                        _ => "ONCE".to_string(),
                    };
                    ui.label(
                        RichText::new(mode_lbl)
                            .font(FontId::monospace(9.0))
                            .color(theme.text_secondary),
                    );
                    if is_looping {
                        ui.label(
                            RichText::new("● RUNNING")
                                .font(FontId::monospace(9.0))
                                .color(theme.accent)
                                .strong(),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let mut on = enabled;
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
                        if idx + 1 < total_items
                            && neu_button(ui, theme, "↓", false, Vec2::splat(24.0), 9.0).clicked()
                        {
                            move_op = Some((idx, 1));
                        }
                        if idx > 0
                            && neu_button(ui, theme, "↑", false, Vec2::splat(24.0), 9.0).clicked()
                        {
                            move_op = Some((idx, -1));
                        }
                    });
                });
                ui.add_space(10.0);
            }
        });

    if let Some((idx, dir)) = move_op {
        let target = (idx as i32 + dir) as usize;
        if target < config.macro_recorder.items.len() {
            config.macro_recorder.items.swap(idx, target);
            dirty = true;
        }
    }
    for (idx, on) in toggle_changes {
        if let Some(it) = config.macro_recorder.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        let id = config.macro_recorder.items.get_mut(idx).map(|it| {
            it.set_forced(f);
            it.id.clone()
        });
        if let Some(id) = id {
            config.set_item_forced("macroRecorder", &id, f);
            dirty = true;
            toast = Some(if f {
                "Forced across all profiles".into()
            } else {
                "Removed cross-profile force".into()
            });
        }
    }
    if let Some(idx) = delete_idx {
        let rem = config.macro_recorder.items.remove(idx);
        if st.editing_id.as_deref() == Some(rem.id.as_str()) {
            st.editing_id = None;
            st.name.clear();
            st.trigger.clear();
            st.steps.clear();
            st.selected_step = None;
        }
        config.delete_item_across_profiles("macroRecorder", &rem.id);
        dirty = true;
        toast = Some("Macro deleted".into());
    }
    if let Some(it) = edit_item {
        st.editing_id = Some(it.id);
        st.name = it.name;
        st.trigger = it.trigger;
        st.playback_mode = it.playback_mode;
        st.repeat_interval_buf = it.repeat_interval.to_string();
        st.steps = it.steps;
        st.selected_step = None;
    }
    if let Some(steps) = play_steps {
        action = MacroRecorderAction::TestPlay(steps);
    }

    if dirty {
        if let Some(msg) = toast {
            MacroRecorderAction::ChangedWithToast(msg)
        } else {
            MacroRecorderAction::Changed
        }
    } else if let Some(msg) = toast {
        MacroRecorderAction::Toast(msg)
    } else {
        action
    }
}
