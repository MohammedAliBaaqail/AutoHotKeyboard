use crate::config::{next_unique_id, AppConfig, AppLauncherItem};
use crate::engine::keys::{format_hotkey_human, is_shortcut_trigger};
use crate::engine::tray_osd::open_file_dialog;
use crate::theme::neu::{
    draw_neu_outset, neu_button, neu_icon_button, neu_text_input, neu_toggle_switch, NeuElevation,
};
use crate::theme::{with_alpha, NeuTheme};
use crate::ui::widgets::{
    draw_edit_icon, draw_play_icon, draw_trash_icon, neu_badge, neu_forced_button,
    neu_hotkey_recorder, neu_module_enable_bar,
};
use egui::{CornerRadius, FontId, Key, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::{Map, Value};
use std::path::Path;

pub struct AppLauncherUiState {
    pub is_shortcut: bool,
    pub trigger: String,
    pub target: String,
    pub name: String,
    pub capturing: bool,
    pub editing_id: Option<String>,
}

impl Default for AppLauncherUiState {
    fn default() -> Self {
        Self {
            is_shortcut: false,
            trigger: String::new(),
            target: String::new(),
            name: String::new(),
            capturing: false,
            editing_id: None,
        }
    }
}

pub enum AppLauncherAction {
    None,
    Changed,
    ChangedWithToast(String),
    Toast(String),
    StartCapture,
    CancelCapture,
    RunTarget(String),
}

pub fn render_app_launcher(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut AppLauncherUiState,
) -> AppLauncherAction {
    let mut action = AppLauncherAction::None;
    let mut dirty = false;
    let mut toast: Option<String> = None;

    let mut mod_on = config.app_launcher.is_enabled();
    if neu_module_enable_bar(ui, theme, "App Launcher", &mut mod_on) {
        config.app_launcher.enabled = Value::from(if mod_on { 1 } else { 0 });
        dirty = true;
    }
    ui.add_space(8.0);

    // Row 1: Text / Shortcut segmented toggle + Trigger + Clear
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if neu_button(ui, theme, "Text", !st.is_shortcut, Vec2::new(76.0, 36.0), 10.5).clicked() {
            st.is_shortcut = false;
            st.capturing = false;
            action = AppLauncherAction::CancelCapture;
        }
        if neu_button(ui, theme, "Shortcut", st.is_shortcut, Vec2::new(92.0, 36.0), 10.5).clicked()
        {
            st.is_shortcut = true;
        }
        let trig_w = (ui.available_width() - 36.0).max(200.0);
        if st.is_shortcut {
            if neu_hotkey_recorder(
                ui,
                theme,
                &st.trigger,
                "Click to record shortcut...",
                st.capturing,
                trig_w,
                36.0,
            )
            .clicked()
            {
                st.capturing = !st.capturing;
                action = if st.capturing {
                    AppLauncherAction::StartCapture
                } else {
                    AppLauncherAction::CancelCapture
                };
            }
        } else {
            neu_text_input(
                ui,
                theme,
                &mut st.trigger,
                "Trigger (e.g. @calc, @yt, @work)",
                trig_w,
                36.0,
            );
        }
        if neu_button(ui, theme, "×", false, Vec2::new(26.0, 36.0), 11.0)
            .on_hover_text("Clear trigger")
            .clicked()
        {
            st.trigger.clear();
            if st.capturing {
                st.capturing = false;
                action = AppLauncherAction::CancelCapture;
            }
        }
    });

    ui.add_space(10.0);

    // Row 2: Target + Browse + Name + ADD/SAVE
    let mut submit = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let target_w = ((ui.available_width() - 206.0) * 0.62).max(200.0);
        let t_resp = neu_text_input(
            ui,
            theme,
            &mut st.target,
            "Target app path, URL, or command...",
            target_w,
            36.0,
        );
        if neu_button(ui, theme, "Browse", false, Vec2::new(78.0, 36.0), 10.0).clicked() {
            if let Some(p) = open_file_dialog(
                "Select Application or File",
                "Programs\0*.exe;*.lnk;*.bat;*.cmd;*.com;*.ps1;*.vbs\0All Files\0*.*",
            ) {
                if st.name.trim().is_empty() {
                    if let Some(stem) = Path::new(&p).file_stem().and_then(|s| s.to_str()) {
                        st.name = stem.to_string();
                    }
                }
                st.target = p;
            }
        }
        let name_w = (ui.available_width() - 92.0).max(140.0);
        let n_resp = neu_text_input(ui, theme, &mut st.name, "Name (optional)...", name_w, 36.0);
        if (t_resp.lost_focus() || n_resp.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter))
        {
            submit = true;
        }
        let add_lbl = if st.editing_id.is_some() { "SAVE" } else { "ADD" };
        if neu_button(ui, theme, add_lbl, false, Vec2::new(76.0, 36.0), 11.0).clicked() {
            submit = true;
        }
    });

    if submit {
        if st.trigger.trim().is_empty() || st.target.trim().is_empty() {
            toast = Some("Enter both trigger and target path/URL".into());
        } else {
            let t_type = if st.is_shortcut || is_shortcut_trigger(&st.trigger, "string") {
                "hotkey"
            } else {
                "string"
            };
            let display_name = if st.name.trim().is_empty() {
                st.target.trim().to_string()
            } else {
                st.name.trim().to_string()
            };
            if let Some(eid) = st.editing_id.take() {
                if let Some(it) = config.app_launcher.items.iter_mut().find(|i| i.id == eid) {
                    it.trigger = st.trigger.trim().to_string();
                    it.trigger_type = t_type.to_string();
                    it.target = st.target.trim().to_string();
                    it.name = display_name;
                    let updated = it.clone();
                    config.update_item_across_profiles("appLauncher", &updated, &eid);
                }
                toast = Some("Launcher updated".into());
            } else {
                let item = AppLauncherItem {
                    id: next_unique_id("al"),
                    trigger: st.trigger.trim().to_string(),
                    trigger_type: t_type.to_string(),
                    target: st.target.trim().to_string(),
                    name: display_name,
                    enabled: Value::from(1),
                    forced_all_profiles: Value::from(0),
                    extra: Map::new(),
                };
                let nid = item.id.clone();
                config.add_item_across_profiles("appLauncher", &item, &nid);
                config.app_launcher.items.insert(0, item);
                toast = Some("Launcher added".into());
            }
            st.trigger.clear();
            st.target.clear();
            st.name.clear();
            st.capturing = false;
            dirty = true;
        }
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let hint = if st.is_shortcut {
            "Pressing this key combination anywhere launches the target immediately"
        } else {
            "Typing this trigger anywhere launches apps, websites, or commands (case-insensitive)"
        };
        ui.label(
            RichText::new(hint)
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        if st.editing_id.is_some()
            && neu_button(ui, theme, "Cancel Edit", false, Vec2::new(92.0, 24.0), 9.5).clicked()
        {
            st.editing_id = None;
            st.trigger.clear();
            st.target.clear();
            st.name.clear();
            st.capturing = false;
        }
    });
    ui.add_space(12.0);

    ui.label(
        RichText::new("CONFIGURED LAUNCHERS")
            .font(FontId::monospace(10.5))
            .color(theme.text_secondary)
            .strong(),
    );
    ui.add_space(10.0);

    let mut toggle_changes = Vec::new();
    let mut forced_changes = Vec::new();
    let mut delete_idx: Option<usize> = None;
    let mut edit_item: Option<AppLauncherItem> = None;
    let mut run_target: Option<String> = None;

    ScrollArea::vertical()
        .id_salt("ahk_al_scroll")
        .show(ui, |ui| {
            if config.app_launcher.items.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No app launchers configured yet.")
                            .font(FontId::proportional(11.5))
                            .color(theme.text_muted),
                    );
                });
                return;
            }
            let full_w = ui.available_width();
            for (idx, item) in config.app_launcher.items.iter().enumerate() {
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
                    let desc = if item.name.trim().is_empty() {
                        item.target.clone()
                    } else {
                        format!("{}: {}", item.name, item.target)
                    };
                    let clipped: String = if desc.chars().count() > 58 {
                        let s: String = desc.chars().take(57).collect();
                        format!("{s}…")
                    } else {
                        desc.clone()
                    };
                    ui.label(
                        RichText::new(clipped)
                            .font(FontId::proportional(10.5))
                            .color(if enabled {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            }),
                    )
                    .on_hover_text(&desc);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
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
                            .on_hover_text("Test Launch")
                            .clicked()
                        {
                            run_target = Some(item.target.clone());
                        }
                        let forced = item.is_forced();
                        if neu_forced_button(ui, theme, forced).clicked() {
                            forced_changes.push((idx, !forced));
                        }
                        ui.label(
                            RichText::new(if is_hk { "KEY COMBO" } else { "STRING" })
                                .font(FontId::monospace(8.5))
                                .color(theme.text_muted),
                        );
                    });
                });
                ui.add_space(10.0);
            }
        });

    for (idx, on) in toggle_changes {
        if let Some(it) = config.app_launcher.items.get_mut(idx) {
            it.set_enabled(on);
            dirty = true;
        }
    }
    for (idx, f) in forced_changes {
        let id = config.app_launcher.items.get_mut(idx).map(|it| {
            it.set_forced(f);
            it.id.clone()
        });
        if let Some(id) = id {
            config.set_item_forced("appLauncher", &id, f);
            dirty = true;
            toast = Some(if f {
                "Forced across all profiles".into()
            } else {
                "Removed cross-profile force".into()
            });
        }
    }
    if let Some(idx) = delete_idx {
        let rem = config.app_launcher.items.remove(idx);
        if st.editing_id.as_deref() == Some(rem.id.as_str()) {
            st.editing_id = None;
            st.trigger.clear();
            st.target.clear();
            st.name.clear();
        }
        config.delete_item_across_profiles("appLauncher", &rem.id);
        dirty = true;
        toast = Some("Launcher deleted".into());
    }
    if let Some(it) = edit_item {
        st.editing_id = Some(it.id);
        st.is_shortcut = is_shortcut_trigger(&it.trigger, &it.trigger_type);
        st.trigger = it.trigger;
        st.target = it.target;
        st.name = it.name;
    }
    if let Some(tgt) = run_target {
        action = AppLauncherAction::RunTarget(tgt);
    }

    if dirty {
        if let Some(msg) = toast {
            AppLauncherAction::ChangedWithToast(msg)
        } else {
            AppLauncherAction::Changed
        }
    } else if let Some(msg) = toast {
        AppLauncherAction::Toast(msg)
    } else {
        action
    }
}
