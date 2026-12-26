use crate::config::{next_unique_id, AppConfig, TextExpanderItem};
use crate::theme::neu::{
    draw_neu_outset, neu_button, neu_icon_button, neu_text_input, neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_copy_icon, draw_edit_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_module_enable_bar, neu_multiline_input,
};
use egui::{CornerRadius, FontId, Key, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2};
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
    ChangedWithToast(String),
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

    // Module-level enable switch (prevents permanent lockout via Options modal)
    let mut mod_on = config.text_expander.is_enabled();
    if neu_module_enable_bar(ui, theme, "Text Expander", &mut mod_on) {
        config.text_expander.enabled = Value::from(if mod_on { 1 } else { 0 });
        dirty = true;
    }
    ui.add_space(8.0);

    let mut submit = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let trig_resp = neu_text_input(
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
            let r = neu_text_input(
                ui,
                theme,
                &mut st.replacement,
                "Replacement text or snippet...",
                repl_w,
                38.0,
            );
            if (trig_resp.lost_focus() || r.lost_focus())
                && ui.input(|i| i.key_pressed(Key::Enter))
            {
                submit = true;
            }
        } else {
            ui.label(
                RichText::new("Multiline snippet editor below ↓")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
            let used = 195.0;
            if repl_w > used {
                ui.add_space(repl_w - used);
            }
        }
        if neu_button(ui, theme, "Multiline", st.multiline, Vec2::new(98.0, 38.0), 10.5).clicked()
        {
            st.multiline = !st.multiline;
        }
        let go_lbl = if st.editing_id.is_some() { "SAVE" } else { "GO" };
        if neu_button(ui, theme, go_lbl, false, Vec2::new(72.0, 38.0), 11.5).clicked() {
            submit = true;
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

    if submit {
        let trig = st.trigger.trim().to_string();
        let repl = st.replacement.clone();
        if trig.is_empty() || repl.is_empty() {
            toast = Some("Enter both trigger and replacement text".into());
        } else {
            let is_ml = st.multiline || repl.contains('\n');
            if let Some(eid) = st.editing_id.take() {
                if let Some(it) = config.text_expander.items.iter_mut().find(|i| i.id == eid) {
                    it.input = trig;
                    it.output = repl;
                    it.set_multiline(is_ml);
                    let updated = it.clone();
                    config.update_item_across_profiles("textExpander", &updated, &eid);
                }
                toast = Some("Snippet updated".into());
            } else if let Some(existing) = config
                .text_expander
                .items
                .iter_mut()
                .find(|i| i.input.eq_ignore_ascii_case(&trig))
            {
                // Update existing trigger in place instead of creating a dead duplicate
                existing.input = trig;
                existing.output = repl;
                existing.set_multiline(is_ml);
                existing.set_enabled(true);
                let updated = existing.clone();
                let eid = updated.id.clone();
                config.update_item_across_profiles("textExpander", &updated, &eid);
                toast = Some("Existing snippet updated".into());
            } else {
                let item = TextExpanderItem {
                    id: next_unique_id("te"),
                    input: trig,
                    output: repl,
                    multiline: Value::from(if is_ml { 1 } else { 0 }),
                    enabled: Value::from(1),
                    forced_all_profiles: Value::from(0),
                    extra: Map::new(),
                };
                let nid = item.id.clone();
                config.add_item_across_profiles("textExpander", &item, &nid);
                config.text_expander.items.insert(0, item);
                toast = Some("Snippet added".into());
            }
            st.trigger.clear();
            st.replacement.clear();
            st.multiline = false;
            dirty = true;
        }
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Typing trigger replaces immediately anywhere in Windows (case-insensitive)")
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
            neu_text_input(ui, theme, &mut st.filter, "Filter snippets...", 190.0, 30.0);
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
            if visible.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(if config.text_expander.items.is_empty() {
                            "No text expansions configured yet."
                        } else {
                            "No snippets match your filter."
                        })
                        .font(FontId::proportional(11.5))
                        .color(theme.text_muted),
                    );
                });
                return;
            }

            let col_gap = 16.0;
            let card_w = ((ui.available_width() - col_gap) * 0.5).max(280.0);
            for pair in visible.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;
                    for (orig_idx, item) in pair {
                        let enabled = item.is_enabled();
                        let is_editing = st.editing_id.as_deref() == Some(item.id.as_str());
                        let (card_r, card_resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, 54.0), Sense::click());
                        draw_neu_outset(
                            ui.painter(),
                            card_r,
                            theme.radius_card,
                            NeuElevation::Md,
                            theme,
                            None,
                        );
                        if !enabled {
                            ui.painter().rect_filled(
                                card_r,
                                CornerRadius::same(theme.radius_card.round() as u8),
                                with_alpha(theme.bg, 115),
                            );
                        }
                        if is_editing {
                            ui.painter().rect_stroke(
                                card_r,
                                CornerRadius::same(theme.radius_card.round() as u8),
                                Stroke::new(1.6_f32, theme.accent),
                                StrokeKind::Inside,
                            );
                        }
                        if card_resp.clicked() {
                            toggle_changes.push((*orig_idx, !enabled));
                        }
                        let is_ml = item.is_multiline() || item.output.contains('\n');
                        let flat_preview = item.output.replace("\r\n", " \\n ").replace('\n', " \\n ");
                        let preview: String = if flat_preview.chars().count() > 24 {
                            let s: String = flat_preview.chars().take(23).collect();
                            format!("{s}…")
                        } else {
                            flat_preview
                        };
                        let mut c_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(card_r.shrink2(Vec2::new(14.0, 10.0))),
                        );
                        c_ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            neu_badge(
                                ui,
                                theme,
                                &item.input,
                                if enabled { theme.accent } else { theme.text_muted },
                                48.0,
                            );
                            ui.label(
                                RichText::new("→")
                                    .font(FontId::proportional(11.0))
                                    .color(theme.text_muted),
                            );
                            ui.label(
                                RichText::new(preview)
                                    .font(FontId::proportional(10.5))
                                    .color(if enabled {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    }),
                            )
                            .on_hover_text(&item.output);

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let mut on = enabled;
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
                                    if is_ml {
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
        let id = config.text_expander.items.get_mut(idx).map(|it| {
            it.set_forced(f);
            it.id.clone()
        });
        if let Some(id) = id {
            config.set_item_forced("textExpander", &id, f);
            dirty = true;
            toast = Some(if f {
                "Forced across all profiles".into()
            } else {
                "Removed cross-profile force".into()
            });
        }
    }
    if let Some(idx) = delete_idx {
        if idx < config.text_expander.items.len() {
            let rem = config.text_expander.items.remove(idx);
            if st.editing_id.as_deref() == Some(rem.id.as_str()) {
                st.editing_id = None;
                st.trigger.clear();
                st.replacement.clear();
                st.multiline = false;
            }
            config.delete_item_across_profiles("textExpander", &rem.id);
            dirty = true;
            toast = Some("Snippet deleted".into());
        }
    }
    if let Some(it) = edit_item {
        st.multiline = it.is_multiline() || it.output.contains('\n');
        st.editing_id = Some(it.id);
        st.trigger = it.input;
        st.replacement = it.output;
    }
    if let Some(txt) = copy_text {
        ui.ctx().copy_text(txt);
        toast = Some("Copied to clipboard".into());
    }

    if dirty {
        if let Some(msg) = toast {
            TextExpanderAction::ChangedWithToast(msg)
        } else {
            TextExpanderAction::Changed
        }
    } else if let Some(msg) = toast {
        TextExpanderAction::Toast(msg)
    } else {
        TextExpanderAction::None
    }
}
