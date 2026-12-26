use crate::config::{next_unique_id, AppConfig, KeyRemapItem};
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{
    draw_neu_outset, neu_button, neu_icon_button, neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::{
    draw_trash_icon, neu_badge, neu_forced_button, neu_hotkey_recorder, neu_module_enable_bar,
};
use egui::{Align2, FontId, Key, RichText, ScrollArea, Sense, Ui, Vec2};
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
    ChangedWithToast(String),
    Toast(String),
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
    let mut toast: Option<String> = None;

    // Module-level enable switch (prevents permanent lockout via Options modal)
    let mut mod_on = config.key_remapper.is_enabled();
    if neu_module_enable_bar(ui, theme, "Key Remapper", &mut mod_on) {
        config.key_remapper.enabled = Value::from(if mod_on { 1 } else { 0 });
        dirty = true;
    }
    ui.add_space(8.0);

    // Input bar with Clear buttons & Enter submit
    let mut submit = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let box_w = ((ui.available_width() - 216.0) * 0.5).max(160.0);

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
        if neu_button(ui, theme, "×", false, Vec2::new(26.0, 38.0), 11.0)
            .on_hover_text("Clear source")
            .clicked()
        {
            st.source.clear();
            if src_cap {
                st.capturing = None;
                action = KeyRemapperAction::CancelCapture;
            }
        }

        let (arr_r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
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
        if neu_button(ui, theme, "×", false, Vec2::new(26.0, 38.0), 11.0)
            .on_hover_text("Clear target")
            .clicked()
        {
            st.target.clear();
            if tgt_cap {
                st.capturing = None;
                action = KeyRemapperAction::CancelCapture;
            }
        }

        if neu_button(ui, theme, "ADD", false, Vec2::new(72.0, 38.0), 11.0).clicked() {
            submit = true;
        }
    });

    if st.capturing.is_none() && ui.input(|i| i.key_pressed(Key::Enter))
        && !st.source.trim().is_empty()
        && !st.target.trim().is_empty()
    {
        submit = true;
    }

    if submit {
        let src = st.source.trim().to_string();
        let tgt = st.target.trim().to_string();
        if src.is_empty() || tgt.is_empty() {
            toast = Some("Record both Source and Target keys".into());
        } else {
            // Auto-disable conflicting enabled remaps sharing the same source key
            let norm_src = format_hotkey_human(&src).to_ascii_lowercase();
            let mut disabled_conflicts = 0usize;
            for existing in &mut config.key_remapper.items {
                if existing.is_enabled()
                    && format_hotkey_human(&existing.source).to_ascii_lowercase() == norm_src
                {
                    existing.set_enabled(false);
                    disabled_conflicts += 1;
                }
            }
            let new_item = KeyRemapItem {
                id: next_unique_id("kr"),
                source: src.clone(),
                target: tgt.clone(),
                name: format!("{src} → {tgt}"),
                enabled: Value::from(1),
                forced_all_profiles: Value::from(0),
                extra: Map::new(),
            };
            let new_id = new_item.id.clone();
            config.add_item_across_profiles("keyRemapper", &new_item, &new_id);
            config.key_remapper.items.insert(0, new_item);
            st.source.clear();
            st.target.clear();
            st.capturing = None;
            dirty = true;
            toast = Some(if disabled_conflicts > 0 {
                format!("Remap added (disabled {disabled_conflicts} conflicting rule(s))")
            } else {
                "Key remap added".into()
            });
        }
    }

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
            ("Win", "LWin"),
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
            if config.key_remapper.items.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No key remaps configured yet.")
                            .font(FontId::proportional(11.5))
                            .color(theme.text_muted),
                    );
                });
                return;
            }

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
                        let enabled = item.is_enabled();
                        let (card_r, card_resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, 56.0), Sense::click());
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
                                egui::CornerRadius::same(theme.radius_card.round() as u8),
                                crate::theme::with_alpha(theme.bg, 115),
                            );
                        }
                        if card_resp.clicked() {
                            toggle_changes.push((*orig_idx, !enabled));
                        }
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
                            neu_badge(
                                ui,
                                theme,
                                &src_lbl,
                                if enabled { theme.accent } else { theme.text_muted },
                                64.0,
                            );
                            ui.label(
                                RichText::new("→")
                                    .font(FontId::proportional(11.0))
                                    .color(theme.text_muted),
                            );
                            ui.label(
                                RichText::new(tgt_lbl)
                                    .font(FontId::monospace(10.5))
                                    .color(if enabled {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    })
                                    .strong(),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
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
        if let Some(target_src) = config.key_remapper.items.get(idx).map(|i| i.source.clone()) {
            let mut conflicts = 0usize;
            if on {
                let norm = format_hotkey_human(&target_src).to_ascii_lowercase();
                for (i, other) in config.key_remapper.items.iter_mut().enumerate() {
                    if i != idx
                        && other.is_enabled()
                        && format_hotkey_human(&other.source).to_ascii_lowercase() == norm
                    {
                        other.set_enabled(false);
                        conflicts += 1;
                    }
                }
            }
            if let Some(it) = config.key_remapper.items.get_mut(idx) {
                it.set_enabled(on);
                dirty = true;
                if conflicts > 0 {
                    toast = Some(format!("Disabled {conflicts} conflicting remap(s)"));
                }
            }
        }
    }
    for (idx, f) in forced_changes {
        let id = config
            .key_remapper
            .items
            .get_mut(idx)
            .map(|it| {
                it.set_forced(f);
                it.id.clone()
            });
        if let Some(id) = id {
            config.set_item_forced("keyRemapper", &id, f);
            dirty = true;
            toast = Some(if f {
                "Forced across all profiles".into()
            } else {
                "Removed cross-profile force".into()
            });
        }
    }
    if let Some(idx) = delete_idx {
        if idx < config.key_remapper.items.len() {
            let rem = config.key_remapper.items.remove(idx);
            config.delete_item_across_profiles("keyRemapper", &rem.id);
            dirty = true;
            toast = Some("Key remap deleted".into());
        }
    }

    if dirty {
        if let Some(msg) = toast {
            KeyRemapperAction::ChangedWithToast(msg)
        } else {
            KeyRemapperAction::Changed
        }
    } else if let Some(msg) = toast {
        KeyRemapperAction::Toast(msg)
    } else {
        action
    }
}
