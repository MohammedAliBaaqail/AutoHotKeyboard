use crate::config::{next_unique_id, AppConfig, KeyRemapItem};
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{draw_neu_outset, neu_button, neu_icon_button, neu_toggle_switch, NeuElevation};
use crate::theme::NeuTheme;
use crate::ui::widgets::{draw_trash_icon, neu_badge, neu_forced_button, neu_hotkey_recorder};
use egui::{Align2, FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemapCaptureTarget {
    Source,
    Target,
}

#[derive(Default)]
pub struct KeyRemapperUiState {
    pub source: String,
    pub target: String,
    pub capturing: Option<RemapCaptureTarget>,
}

pub enum KeyRemapperAction {
    None,
    Changed,
    StartCapture,
    CancelCapture,
}

pub fn render_key_remapper(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut KeyRemapperUiState,
) -> KeyRemapperAction {
    let mut action = KeyRemapperAction::None;
    let mut dirty = false;

    // Input bar matching docs/screenshots/key-remapper.png
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let box_w = ((ui.available_width() - 150.0) * 0.5).max(180.0);

        let src_cap = st.capturing == Some(RemapCaptureTarget::Source);
        if neu_hotkey_recorder(
            ui,
            theme,
            &st.source,
            "Click to record source key...",
            src_cap,
            box_w,
            38.0,
        )
        .clicked()
        {
            if src_cap {
                st.capturing = None;
                action = KeyRemapperAction::CancelCapture;
            } else {
                st.capturing = Some(RemapCaptureTarget::Source);
                action = KeyRemapperAction::StartCapture;
            }
        }

        let (arr_r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        draw_neu_outset(ui.painter(), arr_r, theme.radius_btn, NeuElevation::Sm, theme, None);
        ui.painter().text(
            arr_r.center(),
            Align2::CENTER_CENTER,
            "→",
            FontId::proportional(13.0),
            theme.accent,
        );

        let tgt_cap = st.capturing == Some(RemapCaptureTarget::Target);
        if neu_hotkey_recorder(
            ui,
            theme,
            &st.target,
            "Click to record target key...",
            tgt_cap,
            box_w,
            38.0,
        )
        .clicked()
        {
            if tgt_cap {
                st.capturing = None;
                action = KeyRemapperAction::CancelCapture;
            } else {
                st.capturing = Some(RemapCaptureTarget::Target);
                action = KeyRemapperAction::StartCapture;
            }
        }

        if neu_button(ui, theme, "ADD", false, Vec2::new(78.0, 38.0), 11.0).clicked()
            && !st.source.trim().is_empty()
            && !st.target.trim().is_empty()
        {
            let name = format!("{} → {}", st.source.trim(), st.target.trim());
            config.key_remapper.items.insert(
                0,
                KeyRemapItem {
                    id: next_unique_id("kr"),
                    source: st.source.trim().to_string(),
                    target: st.target.trim().to_string(),
                    name,
                    enabled: Value::from(1),
                    forced_all_profiles: Value::from(0),
                    extra: Map::new(),
                },
            );
            st.source.clear();
            st.target.clear();
            st.capturing = None;
            dirty = true;
        }
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Quick target:")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        for (lbl, val) in [
            ("Ctrl", "Ctrl"),
            ("Shift", "Shift"),
            ("Alt", "Alt"),
            ("MuteAudio", "MuteAudio"),
        ] {
            if neu_button(ui, theme, lbl, st.target == val, Vec2::new(66.0, 24.0), 9.5).clicked() {
                st.target = val.to_string();
                st.capturing = None;
            }
        }
    });
    ui.add_space(14.0);

    ui.label(
        RichText::new("ACTIVE KEY REMAPS")
            .font(FontId::monospace(10.5))
            .color(theme.text_secondary)
            .strong(),
    );
    ui.add_space(10.0);

    let mut toggle_changes = Vec::new();
    let mut forced_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("ahk_kr_scroll")
        .show(ui, |ui| {
            let col_gap = 16.0;
            let card_w = ((ui.available_width() - col_gap) * 0.5).max(280.0);
            let items: Vec<(usize, KeyRemapItem)> = config
                .key_remapper
                .items
                .iter()
                .cloned()
                .enumerate()
                .collect();

            for pair in items.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;
                    for (orig_idx, item) in pair {
                        let (card_r, _) =
                            ui.allocate_exact_size(Vec2::new(card_w, 56.0), Sense::hover());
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
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let src_lbl = format_hotkey_human(&item.source);
                            let tgt_lbl = if item.target.eq_ignore_ascii_case("MuteAudio") {
                                "MuteAudio".to_string()
                            } else {
                                format_hotkey_human(&item.target)
                            };
                            neu_badge(ui, theme, &src_lbl, theme.accent, 64.0);
                            ui.label(
                                RichText::new("→")
                                    .font(FontId::proportional(11.0))
                                    .color(theme.text_muted),
                            );
                            ui.label(
                                RichText::new(tgt_lbl)
                                    .font(FontId::monospace(10.5))
                                    .color(theme.text_primary)
                                    .strong(),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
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
                                    .on_hover_text("Delete remap")
                                    .clicked()
                                    {
                                        delete_idx = Some(*orig_idx);
                                    }
                                    let forced = item.is_forced();
                                    if neu_forced_button(ui, theme, forced).clicked() {
                                        forced_changes.push((*orig_idx, !forced));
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
        if let Some(it) = config.key_remapper.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        if let Some(it) = config.key_remapper.items.get_mut(idx) {
            it.set_forced(f);
            dirty = true;
        }
    }
    if let Some(idx) = delete_idx {
        if idx < config.key_remapper.items.len() {
            config.key_remapper.items.remove(idx);
            dirty = true;
        }
    }

    if dirty {
        KeyRemapperAction::Changed
    } else {
        action
    }
}
