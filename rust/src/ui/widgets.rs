use crate::config::AppConfig;
use crate::engine::system_tools::SYSTEM_ACTIONS;
use crate::theme::neu::{draw_neu_inset, neu_icon_button, neu_toggle_switch, NeuElevation};
use crate::theme::NeuTheme;
use egui::{
    Align2, ComboBox, Color32, CornerRadius, FontId, Painter, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextEdit, Ui, Vec2,
};

pub fn draw_monitor_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.4_f32, col);
    let scr = Rect::from_center_size(c + Vec2::new(0.0, -1.5), Vec2::new(12.0, 8.2));
    p.rect_stroke(scr, CornerRadius::same(1), s, StrokeKind::Inside);
    p.line_segment([c + Vec2::new(0.0, 2.6), c + Vec2::new(0.0, 5.0)], s);
    p.line_segment([c + Vec2::new(-3.2, 5.0), c + Vec2::new(3.2, 5.0)], s);
}

pub fn draw_trash_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.4_f32, col);
    p.line_segment([c + Vec2::new(-4.8, -3.5), c + Vec2::new(4.8, -3.5)], s);
    p.line_segment([c + Vec2::new(-2.0, -5.0), c + Vec2::new(2.0, -5.0)], s);
    let body = Rect::from_center_size(c + Vec2::new(0.0, 1.4), Vec2::new(7.4, 7.6));
    p.rect_stroke(body, CornerRadius::same(1), s, StrokeKind::Inside);
}

pub fn draw_edit_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.4_f32, col);
    p.line_segment([c + Vec2::new(-4.2, 3.8), c + Vec2::new(3.2, -3.6)], s);
    p.line_segment([c + Vec2::new(1.8, -4.6), c + Vec2::new(4.6, -1.8)], s);
    p.line_segment([c + Vec2::new(-4.8, 4.8), c + Vec2::new(-1.8, 4.0)], s);
}

pub fn draw_copy_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let s = Stroke::new(1.3_f32, col);
    let back = Rect::from_center_size(c + Vec2::new(-1.8, -1.8), Vec2::new(7.2, 8.2));
    let front = Rect::from_center_size(c + Vec2::new(1.8, 1.8), Vec2::new(7.2, 8.2));
    p.rect_stroke(back, CornerRadius::same(1), s, StrokeKind::Inside);
    p.rect_stroke(front, CornerRadius::same(1), s, StrokeKind::Inside);
}

pub fn draw_play_icon(p: &Painter, r: Rect, col: Color32) {
    let c = r.center();
    let pts = vec![
        c + Vec2::new(-3.2, -4.6),
        c + Vec2::new(4.8, 0.0),
        c + Vec2::new(-3.2, 4.6),
    ];
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

pub fn draw_lock_icon(p: &Painter, r: Rect, col: Color32, locked: bool) {
    let c = r.center();
    let s = Stroke::new(1.5_f32, col);
    let body = Rect::from_center_size(c + Vec2::new(0.0, 2.2), Vec2::new(10.0, 7.6));
    p.rect_stroke(body, CornerRadius::same(2), s, StrokeKind::Inside);
    if locked {
        p.circle_stroke(c + Vec2::new(0.0, -2.5), 3.0, s);
    } else {
        p.line_segment([c + Vec2::new(-3.0, -1.8), c + Vec2::new(-3.0, -4.8)], s);
        p.line_segment([c + Vec2::new(-3.0, -4.8), c + Vec2::new(1.8, -4.8)], s);
    }
}

pub fn neu_forced_button(ui: &mut Ui, theme: &NeuTheme, forced: bool) -> Response {
    neu_icon_button(ui, theme, Vec2::splat(28.0), forced, draw_monitor_icon).on_hover_text(
        if forced {
            "Forced across ALL profiles (click to make profile-only)"
        } else {
            "Profile-only (click to force across ALL profiles)"
        },
    )
}

pub fn neu_badge(ui: &mut Ui, theme: &NeuTheme, text: &str, color: Color32, min_w: f32) -> Rect {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::monospace(10.0), color);
    let (r, _) = ui.allocate_exact_size(Vec2::new((g.size().x + 16.0).max(min_w), 28.0), Sense::hover());
    draw_neu_inset(
        ui.painter(),
        r,
        theme.radius_badge.max(3.0),
        NeuElevation::Sm,
        theme,
        false,
    );
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, FontId::monospace(10.0), color);
    r
}

pub fn neu_multiline_input(
    ui: &mut Ui,
    theme: &NeuTheme,
    text: &mut String,
    hint: &str,
    width: f32,
    height: f32,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    draw_neu_inset(ui.painter(), rect, theme.radius_btn, NeuElevation::Sm, theme, false);
    let inner = rect.shrink2(Vec2::new(10.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.add_sized(
        inner.size(),
        TextEdit::multiline(text)
            .hint_text(
                egui::RichText::new(hint)
                    .color(theme.text_muted)
                    .font(FontId::monospace(10.5)),
            )
            .text_color(theme.text_primary)
            .font(FontId::monospace(10.5))
            .frame(false),
    )
}

/// Recessed clickable hotkey recorder pill. Shows pulsing accent hint when capturing.
pub fn neu_hotkey_recorder(
    ui: &mut Ui,
    theme: &NeuTheme,
    value: &str,
    placeholder: &str,
    capturing: bool,
    width: f32,
    height: f32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    draw_neu_inset(
        ui.painter(),
        rect,
        theme.radius_btn,
        NeuElevation::Sm,
        theme,
        capturing,
    );
    if capturing {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(theme.radius_btn.round().clamp(0.0, 30.0) as u8),
            Stroke::new(1.6_f32, theme.accent),
            StrokeKind::Inside,
        );
    }
    let label = if capturing {
        "Press any key combination...".to_string()
    } else if value.trim().is_empty() {
        placeholder.to_string()
    } else {
        value.trim().to_string()
    };
    let color = if capturing {
        theme.accent
    } else if value.trim().is_empty() {
        theme.text_muted
    } else {
        theme.accent
    };
    ui.painter().text(
        rect.left_center() + Vec2::new(12.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::monospace(10.5),
        color,
    );
    resp
}

/// Compact module-level enable switch row so hidden/re-shown modules can always be re-enabled.
pub fn neu_module_enable_bar(
    ui: &mut Ui,
    theme: &NeuTheme,
    label: &str,
    enabled: &mut bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let lbl_col = if *enabled {
            theme.text_secondary
        } else {
            theme.accent
        };
        ui.label(
            RichText::new(if *enabled {
                format!("{label} Active")
            } else {
                format!("{label} Disabled")
            })
            .font(FontId::monospace(9.5))
            .color(lbl_col)
            .strong(),
        );
        if neu_toggle_switch(ui, theme, enabled).changed() {
            changed = true;
        }
    });
    changed
}

/// Shared dynamic action selector listing built-in `SYSTEM_ACTIONS` PLUS all configured
/// App Launchers (`al-*`), Macros (`macro-*`), and Mouse Scripts (`ms-*`) across profiles.
pub fn render_full_action_combo(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    value: &mut String,
    config: &AppConfig,
    width: f32,
) -> bool {
    let mut options: Vec<(String, String)> = SYSTEM_ACTIONS
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();

    // Active profile items first, then fallback across all profiles
    let mut seen_al = std::collections::HashSet::new();
    for item in &config.app_launcher.items {
        if !item.id.is_empty() && seen_al.insert(item.id.clone()) {
            let aid = if item.id.starts_with("al-") {
                item.id.clone()
            } else {
                format!("al-{}", item.id)
            };
            let name = if item.name.trim().is_empty() {
                item.target.clone()
            } else {
                item.name.clone()
            };
            options.push((aid, format!("Launch: {name}")));
        }
    }
    let mut seen_mr = std::collections::HashSet::new();
    for item in &config.macro_recorder.items {
        if !item.id.is_empty() && seen_mr.insert(item.id.clone()) {
            let mid = if item.id.starts_with("macro-") {
                item.id.clone()
            } else {
                format!("macro-{}", item.id)
            };
            let name = if item.name.trim().is_empty() {
                mid.clone()
            } else {
                item.name.clone()
            };
            options.push((mid, format!("Macro: {name}")));
        }
    }
    let mut seen_ms = std::collections::HashSet::new();
    for item in &config.auto_clicker.items {
        if !item.id.is_empty() && seen_ms.insert(item.id.clone()) {
            let sid = if item.id.starts_with("ms-") {
                item.id.clone()
            } else {
                format!("ms-{}", item.id)
            };
            let name = if item.name.trim().is_empty() {
                sid.clone()
            } else {
                item.name.clone()
            };
            options.push((sid, format!("Mouse Script: {name}")));
        }
    }

    let selected_label = if value.trim().is_empty() || value.eq_ignore_ascii_case("none") {
        "Disabled".to_string()
    } else {
        options
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(value.trim()))
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| value.clone())
    };

    let mut changed = false;
    ComboBox::from_id_salt(id_salt)
        .width(width)
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            for (k, label) in &options {
                let is_sel = (k == "None"
                    && (value.trim().is_empty() || value.eq_ignore_ascii_case("none")))
                    || value.eq_ignore_ascii_case(k);
                if ui.selectable_label(is_sel, label).clicked() && !is_sel {
                    *value = k.clone();
                    changed = true;
                }
            }
        });
    changed
}
