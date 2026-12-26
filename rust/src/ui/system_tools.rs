use crate::config::{value_to_bool, AppConfig};
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{
    draw_neu_inset, draw_neu_outset, neu_button, neu_toggle_switch, NeuElevation,
};
use crate::theme::NeuTheme;
use crate::ui::widgets::neu_hotkey_recorder;
use egui::{FontId, RichText, ScrollArea, Sense, Ui, Vec2};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SysToolHotkeyField {
    AlwaysOnTop,
    CenterWindow,
    HideWindow,
    GhostMode,
    AppVolumeMute,
    MasterAudioMute,
    WindowShade,
    Borderless,
    TextUpper,
    TextLower,
    TextTitle,
    TextClean,
    ScreenOcr,
    ColorPicker,
    Sleep,
}

#[derive(Default)]
pub struct SystemToolsUiState {
    pub capturing: Option<SysToolHotkeyField>,
    pub timer_buf: String,
    pub timer_init: bool,
}

pub enum SystemToolsAction {
    None,
    Changed,
    StartCapture(SysToolHotkeyField),
    CancelCapture,
    TriggerOcr,
    TriggerColorPicker,
    TriggerSleep,
    CancelSleep,
}

fn set_flag(v: &mut Value, on: bool) {
    *v = Value::from(if on { 1 } else { 0 });
}

#[allow(clippy::too_many_arguments)]
fn draw_tool_card(
    ui: &mut Ui,
    theme: &NeuTheme,
    card_w: f32,
    title: &str,
    desc: &str,
    enabled: &mut bool,
    hotkey: &str,
    field: SysToolHotkeyField,
    capturing: Option<SysToolHotkeyField>,
    dirty: &mut bool,
    action: &mut SystemToolsAction,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(card_w, 72.0), Sense::hover());
    draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Md, theme, None);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(14.0, 12.0))));
    inner.horizontal_centered(|ui| {
        ui.vertical(|ui| {
            let max_left = (card_w - 92.0).max(160.0);
            ui.set_width(max_left);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .font(FontId::proportional(10.8))
                        .color(theme.text_primary)
                        .strong(),
                );
                let is_cap = capturing == Some(field);
                let disp = format_hotkey_human(hotkey);
                if neu_hotkey_recorder(ui, theme, &disp, "Set...", is_cap, 124.0, 22.0).clicked() {
                    if is_cap {
                        *action = SystemToolsAction::CancelCapture;
                    } else {
                        *action = SystemToolsAction::StartCapture(field);
                    }
                }
            });
            ui.add_space(3.0);
            ui.label(
                RichText::new(desc)
                    .font(FontId::proportional(9.2))
                    .color(theme.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if neu_toggle_switch(ui, theme, enabled).changed() {
                *dirty = true;
            }
        });
    });
}

pub fn render_system_tools(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut SystemToolsUiState,
    sleep_active: Option<(u32, String)>,
) -> SystemToolsAction {
    let mut action = SystemToolsAction::None;
    let mut dirty = false;

    if !st.timer_init {
        st.timer_buf = config.window_manager.sleep_timer.to_string();
        st.timer_init = true;
    }

    // Header matching docs/screenshots/system-tools.png
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Shortcut Keybinds & Automation Tools")
                    .font(FontId::proportional(12.0))
                    .color(theme.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new("Click any hotkey badge to rebind, or reset all to defaults")
                    .font(FontId::proportional(9.5))
                    .color(theme.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if neu_button(
                ui,
                theme,
                "↺ Reset All Shortcuts",
                false,
                Vec2::new(152.0, 32.0),
                10.0,
            )
            .clicked()
            {
                config.window_manager.reset_shortcuts();
                dirty = true;
            }
        });
    });
    ui.add_space(10.0);

    // Live sleep countdown banner when active
    if let Some((secs, mode)) = sleep_active {
        let mins = secs / 60;
        let rem = secs % 60;
        let (br, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
        draw_neu_inset(ui.painter(), br, theme.radius_btn, NeuElevation::Sm, theme, true);
        let mut bi = ui.new_child(egui::UiBuilder::new().max_rect(br.shrink2(Vec2::new(14.0, 6.0))));
        bi.horizontal_centered(|ui| {
            ui.label(
                RichText::new(format!(
                    "{mode} scheduled in {mins:02}:{rem:02} — Press ESC or Cancel"
                ))
                .font(FontId::monospace(10.5))
                .color(theme.accent)
                .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if neu_button(ui, theme, "Cancel Timer", true, Vec2::new(104.0, 26.0), 9.5).clicked()
                {
                    action = SystemToolsAction::CancelSleep;
                }
            });
        });
        ui.add_space(10.0);
    }

    let wm = &mut config.window_manager;
    let gap = 14.0;
    let cap = st.capturing;

    ScrollArea::vertical()
        .id_salt("ahk_sys_tools_scroll")
        .show(ui, |ui| {
            let cw = ((ui.available_width() - gap) * 0.5).max(300.0);

            // Row 1: Always-on-Top | Center Window
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let mut e1 = value_to_bool(&wm.always_on_top_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Pin Always-on-Top", "Pins the active window above all others",
                    &mut e1, &wm.always_on_top_hotkey, SysToolHotkeyField::AlwaysOnTop, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.always_on_top_enabled, e1);

                let mut e2 = value_to_bool(&wm.center_window_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Center Active Window", "Instantly centers the window on your monitor",
                    &mut e2, &wm.center_window_hotkey, SysToolHotkeyField::CenterWindow, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.center_window_enabled, e2);
            });
            ui.add_space(10.0);

            // Row 2: Boss Key | Ghost Mode
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let mut e1 = value_to_bool(&wm.hide_window_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Boss Key / Minimize", "Instantly minimizes the foreground window",
                    &mut e1, &wm.hide_window_hotkey, SysToolHotkeyField::HideWindow, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.hide_window_enabled, e1);

                let mut e2 = value_to_bool(&wm.click_through_ghost, false);
                draw_tool_card(
                    ui, theme, cw, "Click-Through Ghost", "Hold Win+Wheel for opacity, hotkey for ghost mode",
                    &mut e2, &wm.click_through_ghost_hotkey, SysToolHotkeyField::GhostMode, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.click_through_ghost, e2);
            });
            ui.add_space(10.0);

            // Row 3: Mute Active App | Mute Master Audio
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let mut e1 = value_to_bool(&wm.app_volume_mute_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Mute Active App", "Alt+Wheel adjusts per-app volume, hotkey mutes",
                    &mut e1, &wm.app_volume_mute_hotkey, SysToolHotkeyField::AppVolumeMute, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.app_volume_mute_enabled, e1);

                let mut e2 = value_to_bool(&wm.master_audio_mute_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Mute Master Audio", "Instantly mute/unmute Windows system audio",
                    &mut e2, &wm.master_audio_mute_hotkey, SysToolHotkeyField::MasterAudioMute, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.master_audio_mute_enabled, e2);
            });
            ui.add_space(10.0);

            // Row 4: Window Shade | Borderless Fullscreen
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let mut e1 = value_to_bool(&wm.window_shade_enabled, false);
                draw_tool_card(
                    ui, theme, cw, "Window Shade / Roll Up", "Rolls window into its title bar & unrolls again",
                    &mut e1, &wm.window_shade_hotkey, SysToolHotkeyField::WindowShade, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.window_shade_enabled, e1);

                let mut e2 = value_to_bool(&wm.borderless_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Borderless Fullscreen", "Removes borders & title bar for full display",
                    &mut e2, &wm.borderless_hotkey, SysToolHotkeyField::Borderless, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.borderless_enabled, e2);
            });
            ui.add_space(10.0);

            // Row 5: Clean Plain Text | Text Transformer (UPPER / lower / Title)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let mut e1 = value_to_bool(&wm.text_transform_clean_enabled, true);
                draw_tool_card(
                    ui, theme, cw, "Clean Plain Text", "Strips formatting & trailing spaces in place",
                    &mut e1, &wm.text_transform_clean_hotkey, SysToolHotkeyField::TextClean, cap, &mut dirty, &mut action,
                );
                set_flag(&mut wm.text_transform_clean_enabled, e1);

                let (r, _) = ui.allocate_exact_size(Vec2::new(cw, 72.0), Sense::hover());
                draw_neu_outset(ui.painter(), r, theme.radius_card, NeuElevation::Md, theme, None);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(14.0, 10.0))));
                c.horizontal_centered(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Text Transformer").font(FontId::proportional(10.8)).color(theme.text_primary).strong());
                        let mut te = value_to_bool(&wm.text_transform_enabled, true);
                        ui.horizontal(|ui| {
                            if neu_toggle_switch(ui, theme, &mut te).changed() {
                                set_flag(&mut wm.text_transform_enabled, te);
                                dirty = true;
                            }
                            ui.label(RichText::new("Convert selected text").font(FontId::proportional(9.0)).color(theme.text_muted));
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for (lbl, field, hk) in [
                                ("UPPER", SysToolHotkeyField::TextUpper, &wm.text_transform_upper_hotkey),
                                ("lower", SysToolHotkeyField::TextLower, &wm.text_transform_lower_hotkey),
                                ("Title", SysToolHotkeyField::TextTitle, &wm.text_transform_title_hotkey),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(lbl).font(FontId::monospace(8.5)).color(theme.text_muted));
                                    let disp = format_hotkey_human(hk);
                                    if neu_hotkey_recorder(ui, theme, &disp, "Set", cap == Some(field), 108.0, 17.0).clicked() {
                                        action = if cap == Some(field) {
                                            SystemToolsAction::CancelCapture
                                        } else {
                                            SystemToolsAction::StartCapture(field)
                                        };
                                    }
                                });
                            }
                        });
                    });
                });
            });
            ui.add_space(10.0);

            // Row 6: Instant Screen OCR | Color Picker
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                // OCR
                let (or, _) = ui.allocate_exact_size(Vec2::new(cw, 80.0), Sense::hover());
                draw_neu_outset(ui.painter(), or, theme.radius_card, NeuElevation::Md, theme, None);
                let mut oc = ui.new_child(egui::UiBuilder::new().max_rect(or.shrink2(Vec2::new(14.0, 12.0))));
                oc.horizontal(|ui| {
                    ui.label(RichText::new("Instant Screen OCR").font(FontId::proportional(10.8)).color(theme.text_primary).strong());
                    let disp = format_hotkey_human(&wm.screen_ocr_hotkey);
                    if neu_hotkey_recorder(ui, theme, &disp, "Set", cap == Some(SysToolHotkeyField::ScreenOcr), 116.0, 22.0).clicked() {
                        action = if cap == Some(SysToolHotkeyField::ScreenOcr) {
                            SystemToolsAction::CancelCapture
                        } else {
                            SystemToolsAction::StartCapture(SysToolHotkeyField::ScreenOcr)
                        };
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut eo = value_to_bool(&wm.screen_ocr_enabled, true);
                        if neu_toggle_switch(ui, theme, &mut eo).changed() {
                            set_flag(&mut wm.screen_ocr_enabled, eo);
                            dirty = true;
                        }
                    });
                });
                oc.add_space(6.0);
                oc.horizontal(|ui| {
                    ui.label(RichText::new("Drag a box on screen to copy text (WinRT OCR)").font(FontId::proportional(9.0)).color(theme.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if neu_button(ui, theme, "Grab Now", false, Vec2::new(78.0, 24.0), 9.5).clicked() {
                            action = SystemToolsAction::TriggerOcr;
                        }
                    });
                });

                // Color Picker
                let (cr, _) = ui.allocate_exact_size(Vec2::new(cw, 80.0), Sense::hover());
                draw_neu_outset(ui.painter(), cr, theme.radius_card, NeuElevation::Md, theme, None);
                let mut cc = ui.new_child(egui::UiBuilder::new().max_rect(cr.shrink2(Vec2::new(14.0, 12.0))));
                cc.horizontal(|ui| {
                    ui.label(RichText::new("Color Picker").font(FontId::proportional(10.8)).color(theme.text_primary).strong());
                    let disp = format_hotkey_human(&wm.color_picker_hotkey);
                    if neu_hotkey_recorder(ui, theme, &disp, "Set", cap == Some(SysToolHotkeyField::ColorPicker), 116.0, 22.0).clicked() {
                        action = if cap == Some(SysToolHotkeyField::ColorPicker) {
                            SystemToolsAction::CancelCapture
                        } else {
                            SystemToolsAction::StartCapture(SysToolHotkeyField::ColorPicker)
                        };
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut ec = value_to_bool(&wm.color_picker_enabled, true);
                        if neu_toggle_switch(ui, theme, &mut ec).changed() {
                            set_flag(&mut wm.color_picker_enabled, ec);
                            dirty = true;
                        }
                    });
                });
                cc.add_space(6.0);
                cc.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for fmt in ["HEX", "RGB", "RGBA", "HSL", "HSV", "CMYK"] {
                        let active = wm.color_format.eq_ignore_ascii_case(fmt);
                        if neu_button(ui, theme, fmt, active, Vec2::new(38.0, 22.0), 8.2).clicked() {
                            wm.color_format = fmt.to_string();
                            dirty = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if neu_button(ui, theme, "Pick", false, Vec2::new(50.0, 22.0), 9.0).clicked() {
                            action = SystemToolsAction::TriggerColorPicker;
                        }
                    });
                });
            });
            ui.add_space(10.0);

            // Row 7: Virtual Desktops | Sleep / Hibernate Timer
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                // Virtual Desktops
                let (vr, _) = ui.allocate_exact_size(Vec2::new(cw, 80.0), Sense::hover());
                draw_neu_outset(ui.painter(), vr, theme.radius_card, NeuElevation::Md, theme, None);
                let mut vc = ui.new_child(egui::UiBuilder::new().max_rect(vr.shrink2(Vec2::new(14.0, 12.0))));
                vc.horizontal(|ui| {
                    ui.label(RichText::new("Virtual Desktops").font(FontId::proportional(10.8)).color(theme.text_primary).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut ev = value_to_bool(&wm.virtual_desktops_enabled, true);
                        if neu_toggle_switch(ui, theme, &mut ev).changed() {
                            set_flag(&mut wm.virtual_desktops_enabled, ev);
                            dirty = true;
                        }
                    });
                });
                vc.add_space(6.0);
                vc.horizontal(|ui| {
                    ui.label(RichText::new("Ctrl+Alt+Left/Right • Taskbar wheel").font(FontId::proportional(9.0)).color(theme.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut ts = value_to_bool(&wm.taskbar_scroll_enabled, true);
                        if neu_toggle_switch(ui, theme, &mut ts).changed() {
                            set_flag(&mut wm.taskbar_scroll_enabled, ts);
                            dirty = true;
                        }
                        ui.label(RichText::new("Taskbar Scroll").font(FontId::proportional(8.8)).color(theme.text_muted));
                    });
                });

                // Quick Sleep / Hibernate
                let (sr, _) = ui.allocate_exact_size(Vec2::new(cw, 80.0), Sense::hover());
                draw_neu_outset(ui.painter(), sr, theme.radius_card, NeuElevation::Md, theme, None);
                let mut sc = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(Vec2::new(14.0, 12.0))));
                sc.horizontal(|ui| {
                    ui.label(RichText::new("Quick Sleep / Hibernate").font(FontId::proportional(10.8)).color(theme.text_primary).strong());
                    let disp = format_hotkey_human(&wm.sleep_hotkey);
                    if neu_hotkey_recorder(ui, theme, &disp, "Set", cap == Some(SysToolHotkeyField::Sleep), 96.0, 22.0).clicked() {
                        action = if cap == Some(SysToolHotkeyField::Sleep) {
                            SystemToolsAction::CancelCapture
                        } else {
                            SystemToolsAction::StartCapture(SysToolHotkeyField::Sleep)
                        };
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut es = value_to_bool(&wm.sleep_enabled, true);
                        if neu_toggle_switch(ui, theme, &mut es).changed() {
                            set_flag(&mut wm.sleep_enabled, es);
                            dirty = true;
                        }
                    });
                });
                sc.add_space(6.0);
                sc.horizontal(|ui| {
                    let is_hib = wm.is_hibernate();
                    if neu_button(ui, theme, "Sleep", !is_hib, Vec2::new(52.0, 22.0), 8.8).clicked() {
                        wm.set_hibernate(false);
                        dirty = true;
                    }
                    if neu_button(ui, theme, "Hibernate", is_hib, Vec2::new(72.0, 22.0), 8.8).clicked() {
                        wm.set_hibernate(true);
                        dirty = true;
                    }
                    ui.label(RichText::new("Min:").font(FontId::proportional(9.0)).color(theme.text_muted));
                    let resp = crate::theme::neu::neu_text_input(ui, theme, &mut st.timer_buf, "0", 42.0, 22.0);
                    if resp.changed() {
                        if let Ok(m) = st.timer_buf.trim().parse::<u32>() {
                            wm.sleep_timer = m;
                            dirty = true;
                        } else if st.timer_buf.trim().is_empty() {
                            wm.sleep_timer = 0;
                            dirty = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if neu_button(ui, theme, "Start", false, Vec2::new(54.0, 22.0), 9.0).clicked() {
                            action = SystemToolsAction::TriggerSleep;
                        }
                    });
                });
            });
            ui.add_space(12.0);
        });

    if dirty {
        SystemToolsAction::Changed
    } else {
        action
    }
}
