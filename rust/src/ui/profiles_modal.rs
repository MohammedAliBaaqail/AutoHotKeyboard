use crate::config::{AppConfig, ProfileSettings};
use crate::engine::icons::{extract_exe_icon_to_png, resolve_app_path_from_registry};
use crate::engine::tray_osd::open_file_dialog;
use crate::engine::window_monitor::{scan_running_apps, RunningAppInfo};
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_text_input, neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::draw_monitor_icon;
use egui::{Color32, FontId, Pos2, Rect, RichText, ScrollArea, Sense, TextureHandle, Ui, Vec2};
use std::path::Path;

fn extract_icon_for_exe_path(exe_path: &str, icons_dir: Option<&Path>) {
    let Some(dir) = icons_dir else {
        return;
    };
    let p = Path::new(exe_path);
    let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    let out = dir.join(format!("{stem}.png"));
    if !out.exists() {
        let _ = extract_exe_icon_to_png(p, &out);
    }
}

fn ensure_icons_for_target_list(target_exe: &str, icons_dir: Option<&Path>) {
    let Some(dir) = icons_dir else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    for entry in target_exe.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let stem = entry
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(entry)
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE");
        if stem.is_empty() {
            continue;
        }
        let out = dir.join(format!("{stem}.png"));
        if out.exists() {
            continue;
        }
        if let Some(resolved) = resolve_app_path_from_registry(entry) {
            let _ = extract_exe_icon_to_png(Path::new(&resolved), &out);
        }
    }
}

fn toggle_exe_in_list(list: &mut String, exe_name: &str) {
    let exists = list
        .split(',')
        .map(|s| s.trim())
        .any(|s| s.eq_ignore_ascii_case(exe_name));
    if exists {
        let kept: Vec<&str> = list
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(exe_name))
            .collect();
        *list = kept.join(", ");
    } else if list.trim().is_empty() {
        *list = exe_name.to_string();
    } else {
        *list = format!("{}, {}", list.trim(), exe_name);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_running_apps_grid(
    ui: &mut Ui,
    theme: &NeuTheme,
    salt: &str,
    apps: &[RunningAppInfo],
    filter: &str,
    target_exe: &mut String,
    mut profile_name: Option<&mut String>,
    width: f32,
    mut load_icon: impl FnMut(&str) -> Option<TextureHandle>,
) {
    let filter_lc = filter.trim().to_ascii_lowercase();
    let filtered: Vec<&RunningAppInfo> = apps
        .iter()
        .filter(|app| {
            filter_lc.is_empty()
                || app.title.to_ascii_lowercase().contains(&filter_lc)
                || app.exe_name.to_ascii_lowercase().contains(&filter_lc)
        })
        .collect();

    ScrollArea::vertical().id_salt(salt).show(ui, |ui| {
        if filtered.is_empty() {
            ui.add_space(12.0);
            ui.label(
                RichText::new("No matching running windows found.")
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
            return;
        }
        let cgap = 12.0;
        let cw = ((width - cgap - 8.0) * 0.5).max(145.0);
        for pair in filtered.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = cgap;
                for app in pair {
                    let selected = target_exe
                        .split(',')
                        .map(|s| s.trim())
                        .any(|s| s.eq_ignore_ascii_case(&app.exe_name));
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 54.0), Sense::click());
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
                        toggle_exe_in_list(target_exe, &app.exe_name);
                        if !selected {
                            if let Some(pn) = profile_name.as_deref_mut() {
                                if pn.trim().is_empty() {
                                    *pn = app.stem.clone();
                                }
                            }
                        }
                    }
                }
            });
            ui.add_space(10.0);
        }
    });
}

#[derive(Default)]
pub struct CreateProfileState {
    pub name: String,
    pub target_exe: String,
    pub switch_on_hover: bool,
    pub switch_on_focus: bool,
    pub show_osd: bool,
    pub error: String,
    pub app_filter: String,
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
            app_filter: String::new(),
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
    load_icon: impl FnMut(&str) -> Option<TextureHandle>,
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
                    if let Some(p) =
                        open_file_dialog("Select Application", "Executables\0*.exe\0All Files\0*.*")
                    {
                        extract_icon_for_exe_path(&p, icons_dir);
                        let exe = p.rsplit(['\\', '/']).next().unwrap_or(&p).to_string();
                        if st.target_exe.trim().is_empty() {
                            st.target_exe = exe.clone();
                        } else {
                            st.target_exe = format!("{}, {}", st.target_exe.trim(), exe);
                        }
                        if st.name.trim().is_empty() {
                            st.name = exe
                                .trim_end_matches(".exe")
                                .trim_end_matches(".EXE")
                                .to_string();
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
                        ensure_icons_for_target_list(&st.target_exe, icons_dir);
                        action = ProfileModalAction::Created(key);
                    }
                    Err(e) => st.error = e,
                }
            }
        });

        // Right column: searchable live running apps grid
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PICK FROM RUNNING WINDOWS")
                        .font(FontId::monospace(10.0))
                        .color(theme.text_secondary)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    neu_text_input(
                        ui,
                        theme,
                        &mut st.app_filter,
                        "Filter apps...",
                        160.0,
                        28.0,
                    );
                });
            });
            ui.add_space(8.0);

            render_running_apps_grid(
                ui,
                theme,
                "ahk_running_apps_scroll",
                &st.running_apps,
                &st.app_filter,
                &mut st.target_exe,
                Some(&mut st.name),
                right_w,
                load_icon,
            );
        });
    });

    action
}

pub struct ProfileSettingsState {
    pub key: String,
    pub settings: ProfileSettings,
    pub app_filter: String,
    pub running_apps: Vec<RunningAppInfo>,
}

impl ProfileSettingsState {
    pub fn open(config: &AppConfig, key: &str, icons_dir: Option<&Path>) -> Self {
        let is_default = key.eq_ignore_ascii_case("Default");
        Self {
            key: key.to_string(),
            settings: config.profile_settings(key),
            app_filter: String::new(),
            running_apps: if is_default {
                Vec::new()
            } else {
                scan_running_apps(icons_dir)
            },
        }
    }
}

pub fn render_profile_settings(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut ProfileSettingsState,
    icons_dir: Option<&Path>,
    load_icon: impl FnMut(&str) -> Option<TextureHandle>,
) -> ProfileModalAction {
    let mut action = ProfileModalAction::None;
    let is_default = st.key.eq_ignore_ascii_case("Default");

    let pad = 24.0;
    let full = ui.available_rect_before_wrap().shrink(pad);
    let mut root = ui.new_child(egui::UiBuilder::new().max_rect(full));

    // Header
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
    root.add_space(18.0);

    let body_h = (root.available_height() - 56.0).max(200.0);
    let gap = 20.0;
    let use_two_col = !is_default && root.available_width() >= 760.0;
    let left_w = if use_two_col {
        ((root.available_width() - gap) * 0.52).max(360.0)
    } else {
        540.0_f32.min(root.available_width())
    };
    let start_x = if use_two_col {
        0.0
    } else {
        ((root.available_width() - left_w) * 0.5).max(0.0)
    };

    let body_rect = Rect::from_min_size(
        Pos2::new(root.cursor().left() + start_x, root.cursor().top()),
        Vec2::new(
            if use_two_col {
                root.available_width()
            } else {
                left_w
            },
            body_h,
        ),
    );
    let mut body = root.new_child(egui::UiBuilder::new().max_rect(body_rect));

    body.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        ui.vertical(|ui| {
            ui.set_width(left_w);

            ui.label(
                RichText::new("Profile Name:")
                    .font(FontId::proportional(10.5))
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);
            if is_default {
                let (nr, _) = ui.allocate_exact_size(Vec2::new(left_w, 38.0), Sense::hover());
                draw_neu_inset(ui.painter(), nr, theme.radius_btn, NeuElevation::Sm, theme, false);
                ui.painter().text(
                    nr.left_center() + Vec2::new(12.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    "Default (cannot be renamed)",
                    FontId::proportional(10.5),
                    theme.text_muted,
                );
            } else {
                neu_text_input(
                    ui,
                    theme,
                    &mut st.settings.name,
                    "Profile name",
                    left_w,
                    38.0,
                );
            }
            ui.add_space(12.0);

            // System Default / Target Executable card
            let card_h = if is_default { 72.0 } else { 108.0 };
            let (cr1, _) = ui.allocate_exact_size(Vec2::new(left_w, card_h), Sense::hover());
            draw_neu_outset(ui.painter(), cr1, theme.radius_card, NeuElevation::Md, theme, None);
            let mut c1 =
                ui.new_child(egui::UiBuilder::new().max_rect(cr1.shrink2(Vec2::new(16.0, 12.0))));
            if is_default {
                c1.label(
                    RichText::new("System Default Profile")
                        .font(FontId::proportional(11.0))
                        .color(theme.text_primary)
                        .strong(),
                );
                c1.label(
                    RichText::new(
                        "Fallback profile activated when no application-specific profile matches.",
                    )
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
                    left_w - 32.0,
                    28.0,
                );
                c1.add_space(8.0);
                c1.horizontal(|ui| {
                    if neu_button(ui, theme, "Browse .exe", false, Vec2::new(102.0, 28.0), 9.5)
                        .clicked()
                    {
                        if let Some(p) = open_file_dialog(
                            "Select Application",
                            "Executables\0*.exe\0All Files\0*.*",
                        ) {
                            extract_icon_for_exe_path(&p, icons_dir);
                            let exe = p.rsplit(['\\', '/']).next().unwrap_or(&p).to_string();
                            toggle_exe_in_list(&mut st.settings.target_exe, &exe);
                        }
                    }
                    if neu_button(ui, theme, "Rescan Apps", false, Vec2::new(102.0, 28.0), 9.5)
                        .clicked()
                    {
                        st.running_apps = scan_running_apps(icons_dir);
                    }
                });
            }

            ui.add_space(12.0);

            // Switch Trigger card (Fully Off / Window Focus / Mouse Hover)
            let (cr2, _) = ui.allocate_exact_size(Vec2::new(left_w, 78.0), Sense::hover());
            draw_neu_outset(ui.painter(), cr2, theme.radius_card, NeuElevation::Md, theme, None);
            let mut c2 =
                ui.new_child(egui::UiBuilder::new().max_rect(cr2.shrink2(Vec2::new(16.0, 14.0))));
            c2.horizontal_centered(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((left_w - 310.0).max(120.0));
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
                    if neu_button(ui, theme, "Mouse Hover", mode == 2, Vec2::new(88.0, 32.0), 9.2)
                        .clicked()
                    {
                        st.settings.switch_trigger_enabled = true;
                        st.settings.switch_on_focus = false;
                        st.settings.switch_on_hover = true;
                    }
                    if neu_button(ui, theme, "Window Focus", mode == 1, Vec2::new(92.0, 32.0), 9.2)
                        .clicked()
                    {
                        st.settings.switch_trigger_enabled = true;
                        st.settings.switch_on_focus = true;
                        st.settings.switch_on_hover = false;
                    }
                    if neu_button(ui, theme, "Fully Off", mode == 0, Vec2::new(72.0, 32.0), 9.2)
                        .clicked()
                    {
                        st.settings.switch_trigger_enabled = false;
                        st.settings.switch_on_focus = false;
                        st.settings.switch_on_hover = false;
                    }
                });
            });

            ui.add_space(12.0);

            // OSD Notification card
            let (cr3, _) = ui.allocate_exact_size(Vec2::new(left_w, 52.0), Sense::hover());
            draw_neu_outset(ui.painter(), cr3, theme.radius_card, NeuElevation::Md, theme, None);
            let mut c3 =
                ui.new_child(egui::UiBuilder::new().max_rect(cr3.shrink2(Vec2::new(16.0, 10.0))));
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

            ui.add_space(12.0);

            // Info banner
            let (ir, _) = ui.allocate_exact_size(Vec2::new(left_w, 42.0), Sense::hover());
            draw_neu_inset(ui.painter(), ir, theme.radius_btn, NeuElevation::Sm, theme, false);
            ui.painter().text(
                ir.left_center() + Vec2::new(14.0, 0.0),
                egui::Align2::LEFT_CENTER,
                "Auto-Switching detects active windows automatically across all displays.",
                FontId::proportional(9.2),
                theme.text_muted,
            );
        });

        // Right column: searchable Running Apps picker (non-Default)
        if use_two_col {
            let right_w = (body_rect.width() - left_w - gap).max(220.0);
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("RUNNING WINDOWS")
                            .font(FontId::monospace(10.0))
                            .color(theme.text_secondary)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        neu_text_input(
                            ui,
                            theme,
                            &mut st.app_filter,
                            "Filter apps...",
                            150.0,
                            28.0,
                        );
                    });
                });
                ui.add_space(8.0);
                render_running_apps_grid(
                    ui,
                    theme,
                    "ahk_prof_settings_apps_scroll",
                    &st.running_apps,
                    &st.app_filter,
                    &mut st.settings.target_exe,
                    None,
                    right_w,
                    load_icon,
                );
            });
        }
    });

    // Bottom buttons
    let footer_rect = Rect::from_min_size(
        Pos2::new(full.left(), full.bottom() - 42.0),
        Vec2::new(full.width(), 42.0),
    );
    let mut foot = root.new_child(egui::UiBuilder::new().max_rect(footer_rect));
    foot.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if neu_button(ui, theme, "Save Changes", true, Vec2::new(124.0, 38.0), 10.5).clicked() {
            let new_key = config.update_profile_settings(&st.key, &st.settings);
            if !is_default {
                ensure_icons_for_target_list(&st.settings.target_exe, icons_dir);
            }
            action = ProfileModalAction::SavedSettings(new_key);
        }
        if neu_button(ui, theme, "Cancel", false, Vec2::new(92.0, 38.0), 10.5).clicked() {
            action = ProfileModalAction::Close;
        }
    });

    action
}
