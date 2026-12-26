use crate::config::AppConfig;
use crate::engine::keys::format_hotkey_human;
use crate::theme::neu::{draw_neu_outset, neu_button, neu_slider, neu_toggle_switch, NeuElevation};
use crate::theme::NeuTheme;
use crate::ui::widgets::{neu_badge, neu_hotkey_recorder};
use egui::{FontId, RichText, Sense, Ui, Vec2};

#[derive(Default)]
pub struct AutoClickerUiState {
    pub capturing_hotkey: bool,
    pub limit_buf: String,
    pub limit_initialized: bool,
}

pub enum AutoClickerAction {
    None,
    Changed,
    StartCapture,
    CancelCapture,
    ToggleRunning,
}

pub fn render_auto_clicker(
    ui: &mut Ui,
    theme: &NeuTheme,
    config: &mut AppConfig,
    st: &mut AutoClickerUiState,
    is_running: bool,
) -> AutoClickerAction {
    let mut action = AutoClickerAction::None;
    let mut dirty = false;

    if !st.limit_initialized {
        st.limit_buf = config.auto_clicker.limit.to_string();
        st.limit_initialized = true;
    }

    // Header enable switch
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("PRECISION AUTO CLICKER")
                .font(FontId::monospace(11.0))
                .color(theme.text_secondary)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut en = config.auto_clicker.is_enabled();
            if neu_toggle_switch(ui, theme, &mut en).changed() {
                config.auto_clicker.set_enabled(en);
                dirty = true;
            }
            ui.label(
                RichText::new(if en { "Enabled" } else { "Disabled" })
                    .font(FontId::proportional(10.0))
                    .color(theme.text_muted),
            );
        });
    });
    ui.add_space(12.0);

    // 3 Top Cards matching docs/screenshots/auto-clicker.png
    let gap = 16.0;
    let card_w = ((ui.available_width() - gap * 2.0) / 3.0).max(200.0);
    let card_h = 94.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // 1. Mouse Button
        let (r1, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
        draw_neu_outset(ui.painter(), r1, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c1 = ui.new_child(egui::UiBuilder::new().max_rect(r1.shrink2(Vec2::new(14.0, 14.0))));
        c1.label(
            RichText::new("MOUSE BUTTON")
                .font(FontId::monospace(9.5))
                .color(theme.text_muted)
                .strong(),
        );
        c1.add_space(10.0);
        c1.horizontal(|ui| {
            let bw = ((ui.available_width() - 12.0) / 3.0).max(52.0);
            for btn in ["Left", "Right", "Middle"] {
                let active = config.auto_clicker.button.eq_ignore_ascii_case(btn);
                if neu_button(ui, theme, btn, active, Vec2::new(bw, 34.0), 10.0).clicked() {
                    config.auto_clicker.button = btn.to_string();
                    dirty = true;
                }
            }
        });

        // 2. Click Type
        let (r2, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
        draw_neu_outset(ui.painter(), r2, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c2 = ui.new_child(egui::UiBuilder::new().max_rect(r2.shrink2(Vec2::new(14.0, 14.0))));
        c2.label(
            RichText::new("CLICK TYPE")
                .font(FontId::monospace(9.5))
                .color(theme.text_muted)
                .strong(),
        );
        c2.add_space(10.0);
        c2.horizontal(|ui| {
            let bw = ((ui.available_width() - 8.0) * 0.5).max(68.0);
            for ct in ["Single", "Double"] {
                let active = config.auto_clicker.click_type.eq_ignore_ascii_case(ct);
                if neu_button(ui, theme, ct, active, Vec2::new(bw, 34.0), 10.0).clicked() {
                    config.auto_clicker.click_type = ct.to_string();
                    dirty = true;
                }
            }
        });

        // 3. Global Hotkey
        let (r3, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
        draw_neu_outset(ui.painter(), r3, theme.radius_card, NeuElevation::Md, theme, None);
        let mut c3 = ui.new_child(egui::UiBuilder::new().max_rect(r3.shrink2(Vec2::new(14.0, 14.0))));
        c3.label(
            RichText::new("GLOBAL HOTKEY")
                .font(FontId::monospace(9.5))
                .color(theme.text_muted)
                .strong(),
        );
        c3.add_space(10.0);
        let hk_disp = format_hotkey_human(&config.auto_clicker.hotkey);
        if neu_hotkey_recorder(
            ui,
            theme,
            &hk_disp,
            "Click to record hotkey...",
            st.capturing_hotkey,
            c3.available_width(),
            34.0,
        )
        .clicked()
        {
            st.capturing_hotkey = !st.capturing_hotkey;
            action = if st.capturing_hotkey {
                AutoClickerAction::StartCapture
            } else {
                AutoClickerAction::CancelCapture
            };
        }
    });

    ui.add_space(16.0);

    // Full-width Click Speed card
    let speed_w = ui.available_width();
    let (sr, _) = ui.allocate_exact_size(Vec2::new(speed_w, 128.0), Sense::hover());
    draw_neu_outset(ui.painter(), sr, theme.radius_card, NeuElevation::Md, theme, None);
    let mut sc = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(Vec2::new(18.0, 16.0))));
    sc.horizontal(|ui| {
        ui.label(
            RichText::new("CLICK SPEED (CLICKS PER SECOND)")
                .font(FontId::monospace(10.0))
                .color(theme.text_secondary)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let txt = format!("{} CPS", config.auto_clicker.cps);
            neu_badge(ui, theme, &txt, theme.accent, 68.0);
        });
    });
    sc.add_space(12.0);
    if neu_slider(&mut sc, theme, &mut config.auto_clicker.cps, 1..=60) {
        dirty = true;
    }
    sc.add_space(6.0);
    sc.horizontal(|ui| {
        ui.label(
            RichText::new("1 CPS (Slow)")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new("60 CPS (Max Speed)")
                    .font(FontId::proportional(9.5))
                    .color(theme.text_muted),
            );
        });
    });
    sc.add_space(4.0);
    sc.horizontal(|ui| {
        ui.label(
            RichText::new("Click Limit (0 = Unlimited):")
                .font(FontId::proportional(9.5))
                .color(theme.text_muted),
        );
        let resp = crate::theme::neu::neu_text_input(
            ui,
            theme,
            &mut st.limit_buf,
            "0",
            72.0,
            24.0,
        );
        if resp.changed() {
            if let Ok(n) = st.limit_buf.trim().parse::<u32>() {
                config.auto_clicker.limit = n;
                dirty = true;
            } else if st.limit_buf.trim().is_empty() {
                config.auto_clicker.limit = 0;
                dirty = true;
            }
        }
    });

    ui.add_space(18.0);

    // Bottom Start / Stop button + status
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let hk_lbl = format_hotkey_human(&config.auto_clicker.hotkey);
        let btn_lbl = if is_running {
            format!("STOP ({hk_lbl})")
        } else {
            format!("START ({hk_lbl})")
        };
        if neu_button(ui, theme, &btn_lbl, is_running, Vec2::new(152.0, 44.0), 11.5).clicked() {
            action = AutoClickerAction::ToggleRunning;
        }
        let status_txt = if is_running {
            format!(
                "RUNNING — {} {} click @ {} CPS (Press {} or ESC to stop)",
                config.auto_clicker.button,
                config.auto_clicker.click_type,
                config.auto_clicker.cps,
                hk_lbl
            )
        } else {
            format!(
                "Ready — Press {hk_lbl} anywhere in Windows to start or stop clicking."
            )
        };
        ui.label(
            RichText::new(status_txt)
                .font(FontId::proportional(10.5))
                .color(if is_running {
                    theme.accent
                } else {
                    theme.text_secondary
                }),
        );
    });

    if dirty {
        AutoClickerAction::Changed
    } else {
        action
    }
}
