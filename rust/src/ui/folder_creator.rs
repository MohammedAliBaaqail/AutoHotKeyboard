use crate::config::{next_unique_id, AppConfig, FolderCreatorItem};
use crate::engine::keys::{format_hotkey_human, is_shortcut_trigger};
use crate::engine::tray_osd::open_folder_dialog;
use crate::theme::neu::{
    draw_neu_outset, neu_button, neu_icon_button, neu_text_input, neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_copy_icon, draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_hotkey_recorder, neu_module_enable_bar, neu_multiline_input,
};
use egui::{CornerRadius, FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::{Map, Value};

pub struct FolderCreatorUiState {
    pub is_shortcut: bool,
    pub trigger: String,
    pub fixed_folder: bool,
    pub custom_path: String,
    pub auto_open: bool,
    pub name: String,
    pub folder_paths: String,
    pub seed_files: String,
    pub capturing: bool,
    pub editing_id: Option<String>,
}

impl Default for FolderCreatorUiState {
    fn default() -> Self {
        Self {
            is_shortcut: false,
            trigger: String::new(),
            fixed_folder: false,
            custom_path: String::new(),
            auto_open: true,
            name: String::new(),
            folder_paths: String::new(),
            seed_files: String::new(),
            capturing: false,
            editing_id: None,
        }
    }
}

pub enum FolderCreatorAction {
    None,
    Changed,
    ChangedWithToast(String),
    Toast(String),
    StartCapture,
    CancelCapture,
    RunNow(FolderCreatorItem),
}

pub fn render_folder_creator(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut FolderCreatorUiState,
) -> FolderCreatorAction {
    let mut action = FolderCreatorAction::None;
    let mut dirty = false;
    let mut toast: Option<String> = None;

    let mut mod_on = config.folder_creator.is_enabled();
    if neu_module_enable_bar(ui, theme, "Folder Creator", &mut mod_on) {
        config.folder_creator.enabled = Value::from(if mod_on { 1 } else { 0 });
        dirty = true;
    }
    ui.add_space(8.0);

    // Row 1: Shortcut/Text + Trigger + Clear + Active Explorer/Fixed Folder + Label + ADD/SAVE
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if neu_button(ui, theme, "Shortcut", st.is_shortcut, Vec2::new(78.0, 34.0), 9.8).clicked() {
            st.is_shortcut = true;
        }
        if neu_button(ui, theme, "Text", !st.is_shortcut, Vec2::new(58.0, 34.0), 9.8).clicked() {
            st.is_shortcut = false;
            st.capturing = false;
            action = FolderCreatorAction::CancelCapture;
        }

        let trig_w = 165.0;
        if st.is_shortcut {
            if neu_hotkey_recorder(
                ui,
                theme,
                &st.trigger,
                "Record shortcut...",
                st.capturing,
                trig_w,
                34.0,
            )
            .clicked()
            {
                st.capturing = !st.capturing;
                action = if st.capturing {
                    FolderCreatorAction::StartCapture
                } else {
                    FolderCreatorAction::CancelCapture
                };
            }
        } else {
            neu_text_input(
                ui,
                theme,
                &mut st.trigger,
                "Trigger (e.g. @mkproj)",
                trig_w,
                34.0,
            );
        }
        if neu_button(ui, theme, "×", false, Vec2::new(24.0, 34.0), 10.5)
            .on_hover_text("Clear trigger")
            .clicked()
        {
            st.trigger.clear();
            if st.capturing {
                st.capturing = false;
                action = FolderCreatorAction::CancelCapture;
            }
        }

        if neu_button(
            ui,
            theme,
            "Active Explorer",
            !st.fixed_folder,
            Vec2::new(110.0, 34.0),
            9.5,
        )
        .clicked()
        {
            st.fixed_folder = false;
        }
        if neu_button(
            ui,
            theme,
            "Fixed Folder",
            st.fixed_folder,
            Vec2::new(94.0, 34.0),
            9.5,
        )
        .clicked()
        {
            st.fixed_folder = true;
        }

        let lbl_w = (ui.available_width() - 84.0).max(95.0);
        neu_text_input(ui, theme, &mut st.name, "Preset Label...", lbl_w, 34.0);

        let save_lbl = if st.editing_id.is_some() { "SAVE" } else { "ADD" };
        if neu_button(ui, theme, save_lbl, false, Vec2::new(70.0, 34.0), 10.5).clicked() {
            if st.trigger.trim().is_empty() || st.folder_paths.trim().is_empty() {
                toast = Some("Enter a trigger and at least one folder line".into());
            } else if st.fixed_folder && st.custom_path.trim().is_empty() {
                toast = Some("Enter or browse a Fixed Folder path".into());
            } else {
                let t_type = if st.is_shortcut || is_shortcut_trigger(&st.trigger, "string") {
                    "hotkey"
                } else {
                    "string"
                };
                let loc = if st.fixed_folder {
                    "custom"
                } else {
                    "activeExplorer"
                };
                let label = st.name.trim().to_string();
                if let Some(eid) = st.editing_id.take() {
                    if let Some(it) = config.folder_creator.items.iter_mut().find(|i| i.id == eid) {
                        it.name = label;
                        it.trigger = st.trigger.trim().to_string();
                        it.trigger_type = t_type.to_string();
                        it.target_location = loc.to_string();
                        it.custom_path = st.custom_path.trim().to_string();
                        it.folder_paths = st.folder_paths.clone();
                        it.seed_files = st.seed_files.clone();
                        it.set_auto_open(st.auto_open);
                        let updated = it.clone();
                        config.update_item_across_profiles("folderCreator", &updated, &eid);
                    }
                    toast = Some("Folder preset updated".into());
                } else {
                    let item = FolderCreatorItem {
                        id: next_unique_id("fc"),
                        name: label,
                        trigger: st.trigger.trim().to_string(),
                        trigger_type: t_type.to_string(),
                        target_location: loc.to_string(),
                        custom_path: st.custom_path.trim().to_string(),
                        folder_paths: st.folder_paths.clone(),
                        seed_files: st.seed_files.clone(),
                        auto_open: Value::from(if st.auto_open { 1 } else { 0 }),
                        enabled: Value::from(1),
                        forced_all_profiles: Value::from(0),
                        extra: Map::new(),
                    };
                    let nid = item.id.clone();
                    config.add_item_across_profiles("folderCreator", &item, &nid);
                    config.folder_creator.items.insert(0, item);
                    toast = Some("Folder preset added".into());
                }
                st.trigger.clear();
                st.name.clear();
                st.folder_paths.clear();
                st.seed_files.clear();
                // Keep st.custom_path populated for convenience (legacy parity)
                st.capturing = false;
                dirty = true;
            }
        }
    });

    if st.fixed_folder {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let pw = (ui.available_width() - 246.0).max(180.0);
            neu_text_input(
                ui,
                theme,
                &mut st.custom_path,
                "Target directory path (e.g. D:\\Projects)",
                pw,
                32.0,
            );
            if neu_button(ui, theme, "Browse", false, Vec2::new(76.0, 32.0), 10.0).clicked() {
                if let Some(dir) = open_folder_dialog("Select Base Folder") {
                    st.custom_path = dir;
                }
            }
            ui.label(
                RichText::new("Auto-Open")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_secondary),
            );
            let _ = neu_toggle_switch(ui, theme, &mut st.auto_open);
        });
    }

    ui.add_space(10.0);

    // Dual multiline editors
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let half = ((ui.available_width() - 14.0) * 0.56).max(260.0);
        let seed_w = (ui.available_width() - half - 14.0).max(200.0);
        neu_multiline_input(
            ui,
            theme,
            &mut st.folder_paths,
            "Folders to create (one per line, nested supported):\n{Name}\\src\n{Name}\\docs\nChapter [1-5]",
            half,
            84.0,
        );
        neu_multiline_input(
            ui,
            theme,
            &mut st.seed_files,
            "Seed files (one per line or comma-separated):\nREADME.md\n.gitignore",
            seed_w,
            84.0,
        );
    });

    ui.add_space(6.0);
    // Clickable inline variable & sequence pills (never force leading newline)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new("Variables:")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        for tok in ["{Name}", "{YYYY}", "{MM}", "{DD}", "{Date}", "{Time}"] {
            if neu_button(ui, theme, tok, false, Vec2::new(48.0, 22.0), 9.0).clicked() {
                st.folder_paths.push_str(tok);
            }
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new("Sequences:")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        for seq in ["Chapter [1-10]", "Episode [01-12]"] {
            if neu_button(ui, theme, seq, false, Vec2::new(92.0, 22.0), 9.0).clicked() {
                st.folder_paths.push_str(seq);
            }
        }
        if st.editing_id.is_some()
            && neu_button(ui, theme, "Cancel Edit", false, Vec2::new(86.0, 22.0), 9.0).clicked()
        {
            st.editing_id = None;
            st.trigger.clear();
            st.name.clear();
            st.folder_paths.clear();
            st.seed_files.clear();
        }
    });

    ui.add_space(12.0);
    ui.label(
        RichText::new("CONFIGURED FOLDER CREATORS")
            .font(FontId::monospace(10.5))
            .color(theme.text_secondary)
            .strong(),
    );
    ui.add_space(8.0);

    let mut toggle_changes = Vec::new();
    let mut forced_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut dup_item: Option<FolderCreatorItem> = None;
    let mut edit_item: Option<FolderCreatorItem> = None;
    let mut run_item: Option<FolderCreatorItem> = None;

    ScrollArea::vertical()
        .id_salt("ahk_fc_scroll")
        .show(ui, |ui| {
            if config.folder_creator.items.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No folder creator presets configured yet.")
                            .font(FontId::proportional(11.5))
                            .color(theme.text_muted),
                    );
                });
                return;
            }
            let full_w = ui.available_width();
            for (idx, item) in config.folder_creator.items.iter().enumerate() {
                let enabled = item.is_enabled();
                let (card_r, card_resp) =
                    ui.allocate_exact_size(Vec2::new(full_w, 54.0), Sense::click());
                draw_neu_outset(ui.painter(), card_r, theme.radius_card, NeuElevation::Md, theme, None);
                if !enabled {
                    ui.painter().rect_filled(
                        card_r,
                        CornerRadius::same(theme.radius_card.round() as u8),
                        with_alpha(theme.bg, 115),
                    );
                }
                if card_resp.clicked() {
                    toggle_changes.push((idx, !enabled));
                }
                let mut c_ui = ui.new_child(
                    egui::UiBuilder::new().max_rect(card_r.shrink2(Vec2::new(14.0, 10.0))),
                );
                c_ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let is_hk = is_shortcut_trigger(&item.trigger, &item.trigger_type);
                    let trig_lbl = if is_hk {
                        format_hotkey_human(&item.trigger)
                    } else {
                        item.trigger.clone()
                    };
                    neu_badge(
                        ui,
                        theme,
                        &trig_lbl,
                        if enabled { theme.accent } else { theme.text_muted },
                        64.0,
                    );
                    ui.label(
                        RichText::new("→")
                            .font(FontId::proportional(11.0))
                            .color(theme.text_muted),
                    );
                    let folder_count = item
                        .folder_paths
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .count();
                    let display_title = if item.name.trim().is_empty() {
                        format!("{folder_count} Folders")
                    } else {
                        item.name.clone()
                    };
                    let loc = if item.target_location.eq_ignore_ascii_case("custom") {
                        format!("({})", item.custom_path)
                    } else {
                        "(Active Explorer)".to_string()
                    };
                    ui.label(
                        RichText::new(format!("{display_title} {loc}"))
                            .font(FontId::proportional(10.5))
                            .color(if enabled {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            }),
                    )
                    .on_hover_text(&item.folder_paths);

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
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_copy_icon)
                            .on_hover_text("Duplicate")
                            .clicked()
                        {
                            dup_item = Some(item.clone());
                        }
                        if neu_icon_button(ui, theme, Vec2::splat(28.0), false, draw_play_icon)
                            .on_hover_text("Run now")
                            .clicked()
                        {
                            run_item = Some(item.clone());
                        }
                        let forced = item.is_forced();
                        if neu_forced_button(ui, theme, forced).clicked() {
                            forced_changes.push((idx, !forced));
                        }
                        ui.label(
                            RichText::new(if is_hk { "SHORTCUT" } else { "TEXT" })
                                .font(FontId::monospace(8.5))
                                .color(theme.text_muted),
                        );
                    });
                });
                ui.add_space(10.0);
            }
        });

    for (idx, on) in toggle_changes {
        if let Some(it) = config.folder_creator.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        let id = config.folder_creator.items.get_mut(idx).map(|it| {
            it.set_forced(f);
            it.id.clone()
        });
        if let Some(id) = id {
            config.set_item_forced("folderCreator", &id, f);
            dirty = true;
            toast = Some(if f {
                "Forced across all profiles".into()
            } else {
                "Removed cross-profile force".into()
            });
        }
    }
    if let Some(idx) = delete_idx {
        let rem = config.folder_creator.items.remove(idx);
        if st.editing_id.as_deref() == Some(rem.id.as_str()) {
            st.editing_id = None;
            st.trigger.clear();
            st.name.clear();
            st.folder_paths.clear();
            st.seed_files.clear();
        }
        config.delete_item_across_profiles("folderCreator", &rem.id);
        dirty = true;
        toast = Some("Folder preset deleted".into());
    }
    if let Some(mut it) = dup_item {
        it.id = next_unique_id("fc");
        it.name = if it.name.trim().is_empty() {
            "Copy".to_string()
        } else {
            format!("{} (Copy)", it.name)
        };
        let nid = it.id.clone();
        config.add_item_across_profiles("folderCreator", &it, &nid);
        config.folder_creator.items.insert(0, it);
        dirty = true;
        toast = Some("Folder preset duplicated".into());
    }
    if let Some(it) = edit_item {
        st.is_shortcut = is_shortcut_trigger(&it.trigger, &it.trigger_type);
        st.auto_open = it.is_auto_open();
        st.fixed_folder = it.target_location.eq_ignore_ascii_case("custom");
        st.editing_id = Some(it.id);
        st.trigger = it.trigger;
        st.custom_path = it.custom_path;
        st.name = it.name;
        st.folder_paths = it.folder_paths;
        st.seed_files = it.seed_files;
    }
    if let Some(it) = run_item {
        action = FolderCreatorAction::RunNow(it);
    }

    if dirty {
        if let Some(msg) = toast {
            FolderCreatorAction::ChangedWithToast(msg)
        } else {
            FolderCreatorAction::Changed
        }
    } else if let Some(msg) = toast {
        FolderCreatorAction::Toast(msg)
    } else {
        action
    }
}
