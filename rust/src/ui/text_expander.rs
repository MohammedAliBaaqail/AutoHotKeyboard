use crate::config::{next_unique_id, AppConfig, TextExpanderItem};
use crate::theme::neu::{draw_neu_outset, neu_button, neu_icon_button, neu_text_input, neu_toggle_switch, NeuElevation};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_copy_icon, draw_edit_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_multiline_input,
};
use egui::{FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::{Map, Value};

#[derive(Default)]
pub struct TextExpanderUiState {
    pub trigger: String,
    pub replacement: String,
    pub multiline: bool,
    pub filter: String,
    pub editing_id: Option<String>,
}

pub enum TextExpanderAction {
    None,
    Changed,
    Toast(String),
}

pub fn render_text_expander(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut TextExpanderUiState,
) -> TextExpanderAction {
    let mut dirty = false;
    let mut toast: Option<String> = None;

    // Input bar matching docs/screenshots/text-expander.png
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        neu_text_input(
            ui,
            theme,
            &mut st.trigger,
            "Trigger (e.g. @@1, @@sig)",
            220.0,
            38.0,
        );
        let buttons_w = 198.0;
        let repl_w = (ui.available_width() - buttons_w).max(160.0);
        if !st.multiline {
            neu_text_input(
                ui,
                theme,
                &mut st.replacement,
                "Replacement text or snippet...",
                repl_w,
                38.0,
            );
        } else {
            ui.allocate_exact_size(Vec2::new(repl_w, 38.0), Sense::hover());
        }
        if neu_button(ui, theme, "Multiline", st.multiline, Vec2::new(98.0, 38.0), 10.5).clicked()
        {
            st.multiline = !st.multiline;
        }
        let go_lbl = if st.editing_id.is_some() { "SAVE" } else { "GO" };
        if neu_button(ui, theme, go_lbl, false, Vec2::new(72.0, 38.0), 11.5).clicked()
            && !st.trigger.trim().is_empty()
            && !st.replacement.is_empty()
        {
            let trig = st.trigger.trim().to_string();
            let repl = st.replacement.clone();
            if let Some(eid) = st.editing_id.take() {
                if let Some(it) = config.text_expander.items.iter_mut().find(|i| i.id == eid) {
                    it.input = trig;
                    it.output = repl;
                    it.set_multiline(st.multiline);
                }
                toast = Some("Snippet updated".into());
            } else {
                config.text_expander.items.insert(
                    0,
                    TextExpanderItem {
                        id: next_unique_id("te"),
                        input: trig,
                        output: repl,
                        multiline: Value::from(if st.multiline { 1 } else { 0 }),
                        enabled: Value::from(1),
                        forced_all_profiles: Value::from(0),
                        extra: Map::new(),
                    },
                );
                toast = Some("Snippet added".into());
            }
            st.trigger.clear();
            st.replacement.clear();
            st.multiline = false;
            dirty = true;
        }
    });

    if st.multiline {
        ui.add_space(8.0);
        neu_multiline_input(
            ui,
            theme,
            &mut st.replacement,
            "Enter multiline replacement snippet...",
            ui.available_width(),
            92.0,
        );
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Typing trigger replaces immediately anywhere in Windows")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        if st.editing_id.is_some()
            && neu_button(ui, theme, "Cancel Edit", false, Vec2::new(92.0, 24.0), 9.5).clicked()
        {
            st.editing_id = None;
            st.trigger.clear();
            st.replacement.clear();
            st.multiline = false;
        }
    });
    ui.add_space(12.0);

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("CONFIGURED EXPANSIONS")
                .font(FontId::monospace(10.5))
                .color(theme.text_secondary)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            neu_text_input(
                ui,
                theme,
                &mut st.filter,
                "Filter snippets...",
                190.0,
                30.0,
            );
        });
    });
    ui.add_space(12.0);

    let filter_lc = st.filter.trim().to_ascii_lowercase();
    let mut toggle_changes: Vec<(usize, bool)> = Vec::new();
    let mut forced_changes: Vec<(usize, bool)> = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut edit_item: Option<TextExpanderItem> = None;
    let mut copy_text: Option<String> = None;

    let visible: Vec<(usize, TextExpanderItem)> = config
        .text_expander
        .items
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, it)| {
            filter_lc.is_empty()
                || it.input.to_ascii_lowercase().contains(&filter_lc)
                || it.output.to_ascii_lowercase().contains(&filter_lc)
        })
        .collect();

    ScrollArea::vertical()
        .id_salt("ahk_te_items_scroll")
        .show(ui, |ui| {
            let col_gap = 16.0;
            let card_w = ((ui.available_width() - col_gap) * 0.5).max(280.0);
            for pair in visible.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;
                    for (orig_idx, item) in pair {
                        let (card_r, _) =
                            ui.allocate_exact_size(Vec2::new(card_w, 54.0), Sense::hover());
                        draw_neu_outset(
                            ui.painter(),
                            card_r,
                            theme.radius_card,
                            NeuElevation::Md,
                            theme,
                            None,
                        );
                        let mut c_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(card_r.shrink2(Vec2::new(14.0, 10.0))),
                        );
                        c_ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            neu_badge(ui, theme, &item.input, theme.accent, 48.0);
                            ui.label(
                                RichText::new("→")
                                    .font(FontId::proportional(11.0))
                                    .color(theme.text_muted),
                            );
                            let preview: String = item
                                .output
                                .lines()
                                .next()
                                .unwrap_or("")
                                .chars()
                                .take(22)
                                .collect();
                            ui.label(
                                RichText::new(preview)
                                    .font(FontId::proportional(10.5))
                                    .color(theme.text_primary),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let mut on = item.is_enabled();
                                    if neu_toggle_switch(ui, theme, &mut on).changed() {
                                        toggle_changes.push((*orig_idx, on));
                                    }
                                    if neu_icon_button(
                                        ui,
                                        theme,
                                        Vec2::splat(28.0),
                                        false,
                                        draw_trash_icon,
                                    )
                                    .on_hover_text("Delete")
                                    .clicked()
                                    {
                                        delete_idx = Some(*orig_idx);
                                    }
                                    if neu_icon_button(
                                        ui,
                                        theme,
                                        Vec2::splat(28.0),
                                        false,
                                        draw_edit_icon,
                                    )
                                    .on_hover_text("Edit")
                                    .clicked()
                                    {
                                        edit_item = Some(item.clone());
                                    }
                                    if neu_icon_button(
                                        ui,
                                        theme,
                                        Vec2::splat(28.0),
                                        false,
                                        draw_copy_icon,
                                    )
                                    .on_hover_text("Copy replacement")
                                    .clicked()
                                    {
                                        copy_text = Some(item.output.clone());
                                    }
                                    let forced = item.is_forced();
                                    if neu_forced_button(ui, theme, forced).clicked() {
                                        forced_changes.push((*orig_idx, !forced));
                                    }
                                    if item.is_multiline() {
                                        ui.label(
                                            RichText::new("ML")
                                                .font(FontId::monospace(8.5))
                                                .color(with_alpha(theme.text_muted, 210)),
                                        );
                                    }
                                },
                            );
                        });
                    }
                });
                ui.add_space(12.0);
            }
        });

    for (idx, on) in toggle_changes {
        if let Some(it) = config.text_expander.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        if let Some(it) = config.text_expander.items.get_mut(idx) {
            it.set_forced(f);
            dirty = true;
        }
    }
    if let Some(idx) = delete_idx {
        if idx < config.text_expander.items.len() {
            config.text_expander.items.remove(idx);
            dirty = true;
            toast = Some("Snippet deleted".into());
        }
    }
    if let Some(it) = edit_item {
        st.multiline = it.is_multiline();
        st.editing_id = Some(it.id);
        st.trigger = it.input;
        st.replacement = it.output;
    }
    if let Some(txt) = copy_text {
        ui.ctx().copy_text(txt);
        toast = Some("Copied to clipboard".into());
    }

    if dirty {
        TextExpanderAction::Changed
    } else if let Some(msg) = toast {
        TextExpanderAction::Toast(msg)
    } else {
        TextExpanderAction::None
    }
}
