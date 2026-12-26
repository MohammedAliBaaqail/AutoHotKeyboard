use crate::config::{AppConfig, ProfileSettings};
use crate::engine::tray_osd::open_file_dialog;
use crate::engine::window_monitor::{scan_running_apps, RunningAppInfo};
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_text_input, neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::draw_monitor_icon;
use egui::{Color32, FontId, Pos2, Rect, RichText, ScrollArea, Sense, TextureHandle, Ui, Vec2};
use std::path::Path;

#[derive(Default)]
pub struct CreateProfileState {
    pub name: String,
    pub target_exe: String,
    pub switch_on_hover: bool,
    pub switch_on_focus: bool,
    pub show_osd: bool,
    pub error: String,
    pub running_apps: Vec<RunningAppInfo>,
}

impl CreateProfileState {
    pub fn open(icons_dir: Option<&Path>) -> Self {
        Self {
            name: String::new(),
            target_exe: String::new(),
            switch_on_hover: false,
            switch_on_focus: true,
            show_osd: true,
            error: String::new(),
            running_apps: scan_running_apps(icons_dir),
        }
    }
}

pub enum ProfileModalAction {
    None,
    Close,
    Created(String),
    SavedSettings(String),
}

pub fn render_create_profile(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut CreateProfileState,
    icons_dir: Option<&Path>,
    mut load_icon: impl FnMut(&str) -> Option<TextureHandle>,
) -> ProfileModalAction {
    let mut action = ProfileModalAction::None;
    let pad = 20.0;
    let full = ui.available_rect_before_wrap().shrink(pad);
    let mut root = ui.new_child(egui::UiBuilder::new().max_rect(full));

    // Header
    root.horizontal(|ui| {
        ui.label(
            RichText::new("CREATE NEW PROFILE")
                .font(FontId::monospace(14.0))
                .color(theme.accent)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if neu_button(ui, theme, "Cancel", false, Vec2::new(82.0, 32.0), 10.5).clicked() {
                action = ProfileModalAction::Close;
            }
        });
    });
    root.add_space(16.0);

    let gap = 20.0;
    let left_w = 340.0;
    let right_w = (root.available_width() - left_w - gap).max(260.0);

    root.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // Left column: form fields
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.label(
                RichText::new("Profile Name:")
                    .font(FontId::proportional(10.5))
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);
            neu_text_input(
                ui,
                theme,
                &mut st.name,
                "e.g. Vivaldi, Code, Gaming",
                left_w,
                36.0,
            );
            ui.add_space(12.0);

            ui.label(
                RichText::new("Target Executable(s):")
                    .font(FontId::proportional(10.5))
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);
            neu_text_input(
                ui,
                theme,
                &mut st.target_exe,
                "e.g. vivaldi.exe, chrome.exe",
                left_w,
                36.0,
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if neu_button(ui, theme, "Browse .exe", false, Vec2::new(104.0, 30.0), 9.8).clicked()
                {
                    if let Some(p) = open_file_dialog("Select Application", "Executables\0*.exe\0All Files\0*.*") {
                        let exe = p.rsplit(['\\', '/']).next().unwrap_or(&p).to_string();
                        if st.target_exe.trim().is_empty() {
                            st.target_exe = exe.clone();
                        } else {
                            st.target_exe = format!("{}, {}", st.target_exe.trim(), exe);
                        }
                        if st.name.trim().is_empty() {
                            st.name = exe.trim_end_matches(".exe").trim_end_matches(".EXE").to_string();
                        }
                    }
                }
                if neu_button(ui, theme, "Rescan Apps", false, Vec2::new(104.0, 30.0), 9.8).clicked()
                {
                    st.running_apps = scan_running_apps(icons_dir);
                }
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Switch on Window Focus")
                        .font(FontId::proportional(10.5))
                        .color(theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let _ = neu_toggle_switch(ui, theme, &mut st.switch_on_focus);
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Switch on Mouse Hover")
                        .font(FontId::proportional(10.5))
                        .color(theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let _ = neu_toggle_switch(ui, theme, &mut st.switch_on_hover);
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Show OSD on Switch")
                        .font(FontId::proportional(10.5))
                        .color(theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let _ = neu_toggle_switch(ui, theme, &mut st.show_osd);
                });
            });

            if !st.error.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(&st.error)
                        .font(FontId::proportional(10.0))
                        .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                );
            }

            ui.add_space(18.0);
            if neu_button(ui, theme, "Create Profile", true, Vec2::new(left_w, 40.0), 11.0).clicked()
            {
                match config.create_profile(
                    &st.name,
                    &st.target_exe,
                    st.switch_on_hover,
                    st.switch_on_focus,
                    st.show_osd,
                ) {
                    Ok(key) => {
                        action = ProfileModalAction::Created(key);
                    }
                    Err(e) => st.error = e,
                }
            }
        });

        // Right column: live running apps grid
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.label(
                RichText::new("PICK FROM RUNNING WINDOWS (Click to bind)")
                    .font(FontId::monospace(10.0))
                    .color(theme.text_secondary)
                    .strong(),
            );
            ui.add_space(8.0);

            ScrollArea::vertical()
                .id_salt("ahk_running_apps_scroll")
                .show(ui, |ui| {
                    let cgap = 12.0;
                    let cw = ((right_w - cgap - 8.0) * 0.5).max(150.0);
                    let apps = st.running_apps.clone();
                    for pair in apps.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = cgap;
                            for app in pair {
                                let selected = st
                                    .target_exe
                                    .to_ascii_lowercase()
                                    .contains(&app.exe_name.to_ascii_lowercase());
                                let (r, resp) = ui
                                    .allocate_exact_size(Vec2::new(cw, 54.0), Sense::click());
                                if selected {
                                    draw_neu_inset(
                                        ui.painter(),
                                        r,
                                        theme.radius_btn,
                                        NeuElevation::Sm,
                                        theme,
                                        false,
                                    );
                                } else {
                                    draw_neu_outset(
                                        ui.painter(),
                                        r,
                                        theme.radius_btn,
                                        NeuElevation::Sm,
                                        theme,
                                        None,
                                    );
                                }
                                let ico_r = Rect::from_min_size(
                                    Pos2::new(r.left() + 10.0, r.center().y - 12.0),
                                    Vec2::splat(24.0),
                                );
                                if let Some(tex) = load_icon(&app.stem) {
                                    ui.painter().image(
                                        tex.id(),
                                        ico_r,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    draw_monitor_icon(ui.painter(), ico_r, theme.accent);
                                }
                                let title: String = app.title.chars().take(20).collect();
                                ui.painter().text(
                                    Pos2::new(ico_r.right() + 10.0, r.center().y - 7.0),
                                    egui::Align2::LEFT_CENTER,
                                    title,
                                    FontId::proportional(10.0),
                                    if selected {
                                        theme.accent
                                    } else {
                                        theme.text_primary
                                    },
                                );
                                ui.painter().text(
                                    Pos2::new(ico_r.right() + 10.0, r.center().y + 7.5),
                                    egui::Align2::LEFT_CENTER,
                                    &app.exe_name,
                                    FontId::monospace(8.5),
                                    theme.text_muted,
                                );
                                if resp.clicked() {
                                    if selected {
                                        let kept: Vec<&str> = st
                                            .target_exe
                                            .split(',')
                                            .map(|s| s.trim())
                                            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(&app.exe_name))
                                            .collect();
                                        st.target_exe = kept.join(", ");
                                    } else {
                                        if st.target_exe.trim().is_empty() {
                                            st.target_exe = app.exe_name.clone();
                                        } else {
                                            st.target_exe =
                                                format!("{}, {}", st.target_exe.trim(), app.exe_name);
                                        }
                                        if st.name.trim().is_empty() {
                                            st.name = app.stem.clone();
                                        }
                                    }
                                }
                            }
                        });
                        ui.add_space(10.0);
                    }
                });
        });
    });

    action
}

pub struct ProfileSettingsState {
    pub key: String,
    pub settings: ProfileSettings,
}

impl ProfileSettingsState {
    pub fn open(config: &AppConfig, key: &str) -> Self {
        Self {
            key: key.to_string(),
            settings: config.profile_settings(key),
        }
    }
}

pub fn render_profile_settings(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut ProfileSettingsState,
) -> ProfileModalAction {
    let mut action = ProfileModalAction::None;
    let is_default = st.key.eq_ignore_ascii_case("Default");

    let pad = 24.0;
    let full = ui.available_rect_before_wrap().shrink(pad);
    let mut root = ui.new_child(egui::UiBuilder::new().max_rect(full));

    // Header matching docs/screenshots/profile-settings.png
    root.horizontal(|ui| {
        ui.label(
            RichText::new(format!("CONFIGURE PROFILE: {}", st.key))
                .font(FontId::monospace(14.0))
                .color(theme.accent)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if neu_button(ui, theme, "✕", false, Vec2::splat(34.0), 12.0).clicked() {
                action = ProfileModalAction::Close;
            }
        });
    });
    root.add_space(24.0);

    // Centered column matching screenshot
    let col_w = 540.0_f32.min(root.available_width());
    let start_x = ((root.available_width() - col_w) * 0.5).max(0.0);
    let col_rect = egui::Rect::from_min_size(
        Pos2::new(root.cursor().left() + start_x, root.cursor().top()),
        Vec2::new(col_w, root.available_height() - 64.0),
    );
    let mut col = root.new_child(egui::UiBuilder::new().max_rect(col_rect));

    col.label(
        RichText::new("Profile Name:")
            .font(FontId::proportional(10.5))
            .color(theme.text_secondary),
    );
    col.add_space(6.0);
    neu_text_input(&mut col, theme, &mut st.settings.name, "Profile name", col_w, 38.0);
    col.add_space(14.0);

    // System Default / Target Executable card
    let (cr1, _) = col.allocate_exact_size(Vec2::new(col_w, 72.0), Sense::hover());
    draw_neu_outset(col.painter(), cr1, theme.radius_card, NeuElevation::Md, theme, None);
    let mut c1 = col.new_child(egui::UiBuilder::new().max_rect(cr1.shrink2(Vec2::new(16.0, 12.0))));
    if is_default {
        c1.label(
            RichText::new("System Default Profile")
                .font(FontId::proportional(11.0))
                .color(theme.text_primary)
                .strong(),
        );
        c1.label(
            RichText::new("Fallback profile activated when no application-specific profile matches.")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
    } else {
        c1.label(
            RichText::new("Target Executable(s)")
                .font(FontId::proportional(10.0))
                .color(theme.text_secondary)
                .strong(),
        );
        c1.add_space(4.0);
        neu_text_input(
            &mut c1,
            theme,
            &mut st.settings.target_exe,
            "vivaldi.exe, chrome.exe",
            col_w - 32.0,
            28.0,
        );
    }

    col.add_space(14.0);

    // Switch Trigger card (Fully Off / Window Focus / Mouse Hover)
    let (cr2, _) = col.allocate_exact_size(Vec2::new(col_w, 78.0), Sense::hover());
    draw_neu_outset(col.painter(), cr2, theme.radius_card, NeuElevation::Md, theme, None);
    let mut c2 = col.new_child(egui::UiBuilder::new().max_rect(cr2.shrink2(Vec2::new(16.0, 14.0))));
    c2.horizontal_centered(|ui| {
        ui.vertical(|ui| {
            ui.set_width(210.0);
            ui.label(
                RichText::new("Switch Trigger")
                    .font(FontId::proportional(11.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            let desc = if !st.settings.switch_trigger_enabled {
                "Auto-switch disabled for this profile."
            } else if st.settings.switch_on_hover {
                "Switches when mouse hovers over its window."
            } else {
                "Switches when its target window gains focus."
            };
            ui.label(
                RichText::new(desc)
                    .font(FontId::proportional(9.0))
                    .color(theme.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mode = if !st.settings.switch_trigger_enabled {
                0
            } else if st.settings.switch_on_hover {
                2
            } else {
                1
            };
            if neu_button(ui, theme, "Mouse Hover", mode == 2, Vec2::new(92.0, 32.0), 9.5).clicked()
            {
                st.settings.switch_trigger_enabled = true;
                st.settings.switch_on_focus = false;
                st.settings.switch_on_hover = true;
            }
            if neu_button(ui, theme, "Window Focus", mode == 1, Vec2::new(96.0, 32.0), 9.5).clicked()
            {
                st.settings.switch_trigger_enabled = true;
                st.settings.switch_on_focus = true;
                st.settings.switch_on_hover = false;
            }
            if neu_button(ui, theme, "Fully Off", mode == 0, Vec2::new(76.0, 32.0), 9.5).clicked() {
                st.settings.switch_trigger_enabled = false;
                st.settings.switch_on_focus = false;
                st.settings.switch_on_hover = false;
            }
        });
    });

    col.add_space(14.0);

    // OSD Notification card
    let (cr3, _) = col.allocate_exact_size(Vec2::new(col_w, 54.0), Sense::hover());
    draw_neu_outset(col.painter(), cr3, theme.radius_card, NeuElevation::Md, theme, None);
    let mut c3 = col.new_child(egui::UiBuilder::new().max_rect(cr3.shrink2(Vec2::new(16.0, 10.0))));
    c3.horizontal_centered(|ui| {
        ui.label(
            RichText::new("Show OSD Notification on Switch")
                .font(FontId::proportional(10.5))
                .color(theme.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let _ = neu_toggle_switch(ui, theme, &mut st.settings.show_osd_icon);
        });
    });

    col.add_space(14.0);

    // Info banner
    let (ir, _) = col.allocate_exact_size(Vec2::new(col_w, 46.0), Sense::hover());
    draw_neu_inset(col.painter(), ir, theme.radius_btn, NeuElevation::Sm, theme, false);
    col.painter().text(
        ir.left_center() + Vec2::new(14.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "Auto-Switching detects active windows automatically across all displays.",
        FontId::proportional(9.5),
        theme.text_muted,
    );

    // Bottom buttons
    let footer_rect = egui::Rect::from_min_size(
        Pos2::new(full.left(), full.bottom() - 42.0),
        Vec2::new(full.width(), 42.0),
    );
    let mut foot = root.new_child(egui::UiBuilder::new().max_rect(footer_rect));
    foot.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if neu_button(ui, theme, "Save Changes", true, Vec2::new(124.0, 38.0), 10.5).clicked() {
            config.update_profile_settings(&st.key, &st.settings);
            action = ProfileModalAction::SavedSettings(st.key.clone());
        }
        if neu_button(ui, theme, "Cancel", false, Vec2::new(92.0, 38.0), 10.5).clicked() {
            action = ProfileModalAction::Close;
        }
    });

    action
}
