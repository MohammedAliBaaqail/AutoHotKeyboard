use crate::theme::{parse_hex, presets::ThemePreset, with_alpha, NeuTheme};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2,
};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeuElevation {
    Sm,
    Md,
    Card,
    Lg,
}

impl NeuElevation {
    pub fn factor(self) -> f32 {
        match self {
            NeuElevation::Sm => 0.65,
            NeuElevation::Md => 0.85,
            NeuElevation::Card => 1.0,
            NeuElevation::Lg => 1.15,
        }
    }
}

/// True dual-direction GPU Neumorphic outset surface:
/// - Light specular shadow offset at `(-d, -d)` with `blur`
/// - Dark cast shadow offset at `(+d, +d)` with `blur`
/// - Clean surface fill matching `theme.bg` (or `fill_override`).
pub fn draw_neu_outset(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    elev: NeuElevation,
    theme: &NeuTheme,
    fill_override: Option<Color32>,
) {
    let f = elev.factor();
    let d = (theme.distance * f).round().clamp(1.0, 20.0) as i8;
    let b = (theme.blur * f).round().clamp(0.0, 40.0) as u8;
    let cr = CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8);

    // 1. Light specular shadow (top-left)
    let light_shadow = egui::epaint::Shadow {
        offset: [-d, -d],
        blur: b,
        spread: 0,
        color: theme.shadow_light,
    };
    painter.add(light_shadow.as_shape(rect, cr));

    // 2. Dark cast shadow (bottom-right)
    let dark_shadow = egui::epaint::Shadow {
        offset: [d, d],
        blur: b,
        spread: 0,
        color: theme.shadow_dark,
    };
    painter.add(dark_shadow.as_shape(rect, cr));

    // 3. Raised clay surface
    painter.rect_filled(rect, cr, fill_override.unwrap_or(theme.bg));
}

fn rounded_rect_sdf(p: Pos2, rect: Rect, r: f32) -> f32 {
    let center = rect.center();
    let half = rect.size() * 0.5;
    let dx = (p.x - center.x).abs() - (half.x - r);
    let dy = (p.y - center.y).abs() - (half.y - r);
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r
}

/// Abramowitz & Stegun 7.1.26 error function approximation (~1e-7 accuracy).
fn approx_erf(x: f32) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let poly = (((((1.061_405_4 * t - 1.453_152) * t) + 1.421_413_7) * t - 0.284_496_74) * t
        + 0.254_829_6)
        * t;
    let y = 1.0 - poly * (-ax * ax).exp();
    sign * y
}

fn lerp_srgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let r = (a.r() as f32 * inv + b.r() as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (a.g() as f32 * inv + b.g() as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    let bl = (a.b() as f32 * inv + b.b() as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, bl)
}

#[allow(clippy::too_many_arguments)]
fn eval_inset_color(
    p: Pos2,
    rect: Rect,
    r: f32,
    d: f32,
    blur: f32,
    bg: Color32,
    dark_col: Color32,
    light_col: Color32,
) -> Color32 {
    let sigma = if blur < 0.25 {
        0.18
    } else {
        0.288_675 * blur + 0.5
    };
    let inv = 1.0 / (std::f32::consts::SQRT_2 * sigma);
    let s_dark = rounded_rect_sdf(p - Vec2::new(d, d), rect, r);
    let a_dark = 0.5 * (1.0 + approx_erf(s_dark * inv));
    let s_light = rounded_rect_sdf(p + Vec2::new(d, d), rect, r);
    let a_light = 0.5 * (1.0 + approx_erf(s_light * inv));
    // Exact CSS box-shadow stacking: dark over light over background.
    lerp_srgb(lerp_srgb(bg, light_col, a_light), dark_col, a_dark)
}

fn build_rounded_ring_points(
    rect: Rect,
    r: f32,
    inset: f32,
    corner_segs: usize,
    m1: f32,
    m2: f32,
) -> Vec<Pos2> {
    let ring_rect = if inset >= 0.0 {
        rect.shrink(inset)
    } else {
        rect.expand(-inset)
    };
    let max_r = (ring_rect.width() * 0.5)
        .min(ring_rect.height() * 0.5)
        .max(0.0);
    let rr = (r - inset).clamp(0.0, max_r);

    let pi = std::f32::consts::PI;
    let corners = [
        (
            Pos2::new(ring_rect.left() + rr, ring_rect.top() + rr),
            pi,
            1.5 * pi,
        ),
        (
            Pos2::new(ring_rect.right() - rr, ring_rect.top() + rr),
            1.5 * pi,
            2.0 * pi,
        ),
        (
            Pos2::new(ring_rect.right() - rr, ring_rect.bottom() - rr),
            0.0,
            0.5 * pi,
        ),
        (
            Pos2::new(ring_rect.left() + rr, ring_rect.bottom() - rr),
            0.5 * pi,
            pi,
        ),
    ];

    let mut corner_pts: Vec<Vec<Pos2>> = Vec::with_capacity(4);
    for &(center, a0, a1) in &corners {
        let mut pts = Vec::with_capacity(corner_segs + 1);
        for i in 0..=corner_segs {
            let t = i as f32 / corner_segs as f32;
            let ang = a0 + (a1 - a0) * t;
            pts.push(Pos2::new(
                center.x + rr * ang.cos(),
                center.y + rr * ang.sin(),
            ));
        }
        corner_pts.push(pts);
    }

    let mut out = Vec::with_capacity(4 * (corner_segs + 1 + 4));
    for k in 0..4 {
        let cur = &corner_pts[k];
        let next = &corner_pts[(k + 1) % 4];
        out.extend_from_slice(cur);

        let a = *cur.last().unwrap();
        let b = next[0];
        let diff = b - a;
        let len = diff.length();
        let f1 = (m1 / len.max(1.0)).min(0.20);
        let f2 = (m2 / len.max(1.0)).min(0.45);
        out.push(a + diff * f1);
        out.push(a + diff * f2);
        out.push(a + diff * (1.0 - f2));
        out.push(a + diff * (1.0 - f1));
    }
    out
}

/// True concave recessed GPU Neumorphic inset well:
/// Exact analytic-SDF rounded-rectangle mesh matching Chromium/Skia CSS `box-shadow: inset`.
pub fn draw_neu_inset(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    elev: NeuElevation,
    theme: &NeuTheme,
    deep: bool,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        painter.rect_filled(rect, CornerRadius::ZERO, theme.bg);
        return;
    }

    let (d, b, dark_col) = if deep {
        (
            theme.distance.clamp(1.0, 14.0),
            (theme.blur * 0.9).clamp(0.0, 28.0),
            theme.shadow_dark_deep,
        )
    } else {
        let f = elev.factor();
        (
            (theme.distance * f).clamp(1.0, 14.0),
            (theme.blur * f).clamp(0.0, 28.0),
            theme.shadow_dark,
        )
    };
    let light_col = theme.shadow_light;
    let bg = theme.bg;

    let min_half = (rect.width() * 0.5).min(rect.height() * 0.5);
    let r = radius.clamp(0.0, min_half);

    // Crisp zero-blur sharp-corner fast path: exact CSS `inset d d 0 dark, inset -d -d 0 light`
    if b < 0.25 && r < 0.5 {
        painter.rect_filled(rect, CornerRadius::ZERO, bg);
        let t = d.min(min_half);
        // Bottom & right light specular strips
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - t), rect.max),
            CornerRadius::ZERO,
            light_col,
        );
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.right() - t, rect.top()), rect.max),
            CornerRadius::ZERO,
            light_col,
        );
        // Top & left dark shadow strips (stacked on top of light, matching CSS box-shadow order)
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + t)),
            CornerRadius::ZERO,
            dark_col,
        );
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.left() + t, rect.bottom())),
            CornerRadius::ZERO,
            dark_col,
        );
        return;
    }

    let sigma = if b < 0.25 {
        0.18
    } else {
        0.288_675 * b + 0.5
    };
    let max_depth = (d + (3.0 * sigma).max(1.5)).min((min_half - 0.2).max(0.0));

    if max_depth <= 0.4 {
        painter.rect_filled(rect, CornerRadius::same(r.round() as u8), bg);
        return;
    }

    let mut depths: Vec<f32> = if b < 0.25 {
        let mut raw = vec![
            0.0,
            (d - 0.35).clamp(0.0, max_depth),
            d.min(max_depth),
            (d + 0.35).min(max_depth),
            (d + 1.2).min(max_depth),
            max_depth,
        ];
        raw.sort_by(|x, y| x.total_cmp(y));
        raw.dedup_by(|x, y| (*x - *y).abs() < 0.05);
        raw
    } else {
        [0.0_f32, 0.08, 0.18, 0.30, 0.45, 0.62, 0.80, 1.0]
            .into_iter()
            .map(|t| t * max_depth)
            .collect()
    };
    if depths.len() < 2 {
        depths = vec![0.0, max_depth];
    }

    let corner_segs = if r >= 1.0 { 6 } else { 1 };
    let (m1, m2) = if b < 0.25 {
        ((d - 0.25).max(0.5), (d + 0.6).max(1.2))
    } else {
        ((d * 1.1).max(2.0), (d + b * 1.4).max(4.0))
    };

    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;

    // Ring 0: outer AA fringe with transparent color.
    let fringe_pts = build_rounded_ring_points(rect, r, -0.6, corner_segs, m1, m2);
    let ring_len = fringe_pts.len();
    for p in fringe_pts {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p,
            uv: white_uv,
            color: Color32::TRANSPARENT,
        });
    }

    let mut ring_count = 1usize;
    for inset in depths {
        let pts = build_rounded_ring_points(rect, r, inset, corner_segs, m1, m2);
        debug_assert_eq!(pts.len(), ring_len);
        for p in pts {
            let color = eval_inset_color(p, rect, r, d, b, bg, dark_col, light_col);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: p,
                uv: white_uv,
                color,
            });
        }
        ring_count += 1;
    }

    // Stitch consecutive ring pairs with closed quad strips.
    for k in 0..(ring_count - 1) {
        let outer_base = (k * ring_len) as u32;
        let inner_base = ((k + 1) * ring_len) as u32;
        for i in 0..ring_len {
            let j = (i + 1) % ring_len;
            let o0 = outer_base + i as u32;
            let o1 = outer_base + j as u32;
            let i0 = inner_base + i as u32;
            let i1 = inner_base + j as u32;
            mesh.indices.extend_from_slice(&[o0, o1, i1, o0, i1, i0]);
        }
    }

    // Center fan closing the innermost ring.
    let inner_base = ((ring_count - 1) * ring_len) as u32;
    let center_pos = rect.center();
    let center_col = eval_inset_color(center_pos, rect, r, d, b, bg, dark_col, light_col);
    let center_idx = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center_pos,
        uv: white_uv,
        color: center_col,
    });
    for i in 0..ring_len {
        let j = (i + 1) % ring_len;
        mesh.indices
            .extend_from_slice(&[inner_base + i as u32, inner_base + j as u32, center_idx]);
    }

    painter.add(egui::Shape::mesh(mesh));
}

/// Draw a subtle accent drop glow underneath an active accent element.
pub fn draw_accent_glow(painter: &Painter, rect: Rect, radius: f32, accent: Color32, alpha: u8) {
    let sh = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 14,
        spread: 0,
        color: with_alpha(accent, alpha),
    };
    painter.add(sh.as_shape(rect, CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8)));
}

pub fn neu_button(
    ui: &mut Ui,
    theme: &NeuTheme,
    label: &str,
    active: bool,
    min_size: Vec2,
    font_size: f32,
) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(font_size),
        Color32::WHITE,
    );
    let size = Vec2::new(
        (galley.size().x + 26.0).max(min_size.x),
        (galley.size().y + 14.0).max(min_size.y),
    );
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();

    let pressed = resp.is_pointer_button_down_on();
    if pressed || active {
        draw_neu_inset(p, rect, theme.radius_btn, NeuElevation::Sm, theme, false);
    } else {
        draw_neu_outset(p, rect, theme.radius_btn, NeuElevation::Sm, theme, None);
    }

    let text_col = if active || resp.hovered() || pressed {
        theme.accent
    } else {
        theme.text_primary
    };
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        text_col,
    );
    resp
}

pub fn neu_icon_button<F>(
    ui: &mut Ui,
    theme: &NeuTheme,
    size: Vec2,
    active: bool,
    draw_icon: F,
) -> Response
where
    F: FnOnce(&Painter, Rect, Color32),
{
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let pressed = resp.is_pointer_button_down_on();

    if pressed || active {
        draw_neu_inset(p, rect, theme.radius_btn, NeuElevation::Sm, theme, false);
    } else {
        draw_neu_outset(p, rect, theme.radius_btn, NeuElevation::Sm, theme, None);
    }

    let col = if active || resp.hovered() || pressed {
        theme.accent
    } else {
        theme.text_primary
    };
    draw_icon(p, rect, col);
    resp
}

/// Tactile Neumorphic pill toggle matching `text-expander.png` & `system-tools.png`:
/// Inset recessed trough when OFF, glowing accent fill when ON + raised rounded thumb knob.
pub fn neu_toggle_switch(ui: &mut Ui, theme: &NeuTheme, value: &mut bool) -> Response {
    let size = Vec2::new(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let p = ui.painter();
    let tr = (theme.radius_thumb * 1.4).max(4.0).min(11.0);
    let cr = CornerRadius::same(tr.round() as u8);

    if *value {
        draw_accent_glow(p, rect, tr, theme.accent, 85);
        p.rect_filled(rect, cr, theme.accent);
        // Subtle top inner sheen
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, with_alpha(theme.accent_light, 110)),
            StrokeKind::Inside,
        );
    } else {
        draw_neu_inset(p, rect, tr, NeuElevation::Sm, theme, false);
    }

    let knob_w = 16.0;
    let knob_h = 16.0;
    let knob_x = if *value {
        rect.right() - knob_w - 3.0
    } else {
        rect.left() + 3.0
    };
    let knob_rect = Rect::from_min_size(Pos2::new(knob_x, rect.center().y - knob_h * 0.5), Vec2::new(knob_w, knob_h));
    let kr = (theme.radius_thumb).max(3.0).min(8.0);
    let knob_fill = if *value {
        Color32::from_rgb(0xFA, 0xFA, 0xFA)
    } else {
        theme.bg
    };
    draw_neu_outset(p, knob_rect, kr, NeuElevation::Sm, theme, Some(knob_fill));
    resp
}

/// Custom Neumorphic slider matching `theme-customizer.png`:
/// Inset horizontal trough + accent-colored progress bar + raised square/rounded thumb knob.
pub fn neu_slider(
    ui: &mut Ui,
    theme: &NeuTheme,
    value: &mut u8,
    range: RangeInclusive<u8>,
) -> bool {
    let h = 24.0;
    let w = ui.available_width().max(80.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());

    let min_v = *range.start() as f32;
    let max_v = *range.end() as f32;
    let span = (max_v - min_v).max(1.0);

    let thumb_w = 18.0;
    let track_left = rect.left() + thumb_w * 0.5;
    let track_right = rect.right() - thumb_w * 0.5;
    let track_w = (track_right - track_left).max(1.0);

    let mut changed = false;
    if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
        let px = resp.interact_pointer_pos().unwrap().x;
        let t = ((px - track_left) / track_w).clamp(0.0, 1.0);
        let next = (min_v + t * span).round().clamp(min_v, max_v) as u8;
        if next != *value {
            *value = next;
            changed = true;
        }
    }

    let t = ((*value as f32 - min_v) / span).clamp(0.0, 1.0);
    let track_h = 8.0;
    let track_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.center().y - track_h * 0.5),
        Pos2::new(rect.right(), rect.center().y + track_h * 0.5),
    );
    let p = ui.painter();
    draw_neu_inset(p, track_rect, 4.0, NeuElevation::Sm, theme, false);

    let knob_cx = track_left + t * track_w;
    if t > 0.005 {
        let fill_rect = Rect::from_min_max(
            track_rect.min,
            Pos2::new(knob_cx, track_rect.bottom()),
        );
        p.rect_filled(fill_rect, CornerRadius::same(4), theme.accent);
    }

    let knob_rect = Rect::from_center_size(
        Pos2::new(knob_cx, rect.center().y),
        Vec2::new(thumb_w, 18.0),
    );
    let kr = (theme.radius_thumb).clamp(3.0, 9.0);
    draw_neu_outset(p, knob_rect, kr, NeuElevation::Sm, theme, Some(theme.bg));
    if resp.hovered() || resp.dragged() {
        p.rect_stroke(
            knob_rect,
            CornerRadius::same(kr.round() as u8),
            Stroke::new(1.2_f32, with_alpha(theme.accent, 180)),
            StrokeKind::Inside,
        );
    }
    changed
}

/// Recessed Neumorphic single-line text input well.
pub fn neu_text_input(
    ui: &mut Ui,
    theme: &NeuTheme,
    text: &mut String,
    hint: &str,
    width: f32,
    height: f32,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    draw_neu_inset(ui.painter(), rect, theme.radius_btn, NeuElevation::Sm, theme, false);
    let inner = rect.shrink2(Vec2::new(10.0, 4.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child
        .centered_and_justified(|ui| {
            ui.add(
                TextEdit::singleline(text)
                    .hint_text(
                        egui::RichText::new(hint)
                            .color(theme.text_muted)
                            .font(FontId::proportional(11.0)),
                    )
                    .text_color(theme.text_primary)
                    .font(FontId::proportional(11.0))
                    .frame(false)
                    .desired_width(inner.width()),
            )
        })
        .inner
}

/// Curated or custom theme preset swatch matching `theme-customizer.png`:
/// Filled with preset `bg`, bordered with preset `accent`, slight raised preset shadow,
/// and accent checkmark when selected!
pub fn draw_preset_swatch(
    ui: &mut Ui,
    name: &str,
    bg_hex: &str,
    accent_hex: &str,
    radius: u8,
    distance: u8,
    light_intensity: u8,
    dark_intensity: u8,
    blur: u8,
    is_selected: bool,
    size: Vec2,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = parse_hex(bg_hex).unwrap_or(Color32::from_rgb(0xE8, 0xDF, 0xD5));
    let acc = parse_hex(accent_hex).unwrap_or(Color32::from_rgb(0xD9, 0x77, 0x06));
    let r = (radius as f32).clamp(0.0, 24.0);
    let cr = CornerRadius::same(r.round() as u8);
    let p = ui.painter();

    let d = ((distance as f32 * 0.75).round().clamp(1.0, 6.0)) as i8;
    let b = ((blur as f32).round().clamp(0.0, 14.0)) as u8;
    let cap = if blur == 0 { 0.85 } else { 0.60 };
    let dark_a = (((dark_intensity as f32 / 100.0) * 1.1).clamp(0.12, cap) * 255.0) as u8;
    let light_a = (((light_intensity as f32 / 100.0) * 1.1).clamp(0.10, cap) * 255.0) as u8;

    p.add(
        egui::epaint::Shadow {
            offset: [-d, -d],
            blur: b,
            spread: 0,
            color: Color32::WHITE.gamma_multiply_u8(light_a),
        }
        .as_shape(rect, cr),
    );
    p.add(
        egui::epaint::Shadow {
            offset: [d, d],
            blur: b,
            spread: 0,
            color: Color32::BLACK.gamma_multiply_u8(dark_a),
        }
        .as_shape(rect, cr),
    );

    let draw_rect = if resp.hovered() {
        rect.expand(1.5)
    } else {
        rect
    };
    p.rect_filled(draw_rect, cr, bg);
    p.rect_stroke(
        draw_rect,
        cr,
        Stroke::new(if is_selected { 2.4_f32 } else { 1.8_f32 }, acc),
        StrokeKind::Inside,
    );

    if is_selected {
        let c = draw_rect.center();
        let s = Stroke::new(2.2_f32, acc);
        p.line_segment([c + Vec2::new(-5.5, 0.5), c + Vec2::new(-1.5, 4.5)], s);
        p.line_segment([c + Vec2::new(-1.5, 4.5), c + Vec2::new(6.0, -4.5)], s);
    }

    resp.on_hover_text(name)
}

pub fn preset_matches(theme: &NeuTheme, preset: &ThemePreset) -> bool {
    let bg = parse_hex(preset.bg_color).unwrap_or(Color32::BLACK);
    let acc = parse_hex(preset.accent_color).unwrap_or(Color32::BLACK);
    bg == theme.bg
        && acc == theme.accent
        && preset.radius == theme.radius.round() as u8
        && preset.distance == theme.distance.round() as u8
        && preset.light_intensity == theme.light_intensity
        && preset.dark_intensity == theme.dark_intensity
        && preset.blur == theme.blur.round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::derive_realistic_shadows;

    fn lum(c: Color32) -> f32 {
        0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32
    }

    #[test]
    fn inset_sdf_shading_matches_concave_neumorphism() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 60.0));
        let cases = [
            ("#e8dfd5", 39u8, 5u8), // Warm Clay
            ("#131316", 14u8, 65u8), // Dark Obsidian
        ];
        for (hex, light_i, dark_i) in cases {
            let bg = parse_hex(hex).unwrap();
            let (light_col, dark_col, _) = derive_realistic_shadows(bg, light_i, dark_i);
            let tl = eval_inset_color(
                Pos2::new(1.0, 1.0),
                rect,
                5.0,
                4.0,
                9.0,
                bg,
                dark_col,
                light_col,
            );
            let br = eval_inset_color(
                Pos2::new(199.0, 59.0),
                rect,
                5.0,
                4.0,
                9.0,
                bg,
                dark_col,
                light_col,
            );
            let center = eval_inset_color(
                rect.center(),
                rect,
                5.0,
                4.0,
                9.0,
                bg,
                dark_col,
                light_col,
            );

            assert!(lum(tl) < lum(bg), "top-left must be darker than bg on {hex}: tl={tl:?} bg={bg:?}");
            assert_ne!(tl, Color32::WHITE, "top-left must not be pure white on {hex}");
            assert!(lum(br) > lum(bg), "bottom-right must be lighter than bg on {hex}: br={br:?} bg={bg:?}");
            assert_ne!(br, Color32::WHITE, "bottom-right must not clip to pure white on {hex}");
            assert!((center.r() as i16 - bg.r() as i16).abs() <= 1, "center r mismatch on {hex}");
            assert!((center.g() as i16 - bg.g() as i16).abs() <= 1, "center g mismatch on {hex}");
            assert!((center.b() as i16 - bg.b() as i16).abs() <= 1, "center b mismatch on {hex}");
        }
    }

    #[test]
    fn inset_zero_blur_has_crisp_edge_and_pure_bg_interior() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 40.0));
        let bg = parse_hex("#facc15").unwrap(); // Hard Canary Yellow
        let (light_col, dark_col, _) = derive_realistic_shadows(bg, 70, 80);

        let top = eval_inset_color(Pos2::new(100.0, 1.0), rect, 0.0, 5.0, 0.0, bg, dark_col, light_col);
        let bottom = eval_inset_color(Pos2::new(100.0, 39.0), rect, 0.0, 5.0, 0.0, bg, dark_col, light_col);
        let interior = eval_inset_color(Pos2::new(100.0, 6.5), rect, 0.0, 5.0, 0.0, bg, dark_col, light_col);

        assert!((top.r() as i16 - dark_col.r() as i16).abs() <= 1 && (top.g() as i16 - dark_col.g() as i16).abs() <= 1 && (top.b() as i16 - dark_col.b() as i16).abs() <= 1, "top={top:?} dark={dark_col:?}");
        assert!((bottom.r() as i16 - light_col.r() as i16).abs() <= 1 && (bottom.g() as i16 - light_col.g() as i16).abs() <= 1 && (bottom.b() as i16 - light_col.b() as i16).abs() <= 1, "bottom={bottom:?} light={light_col:?}");
        assert!((interior.r() as i16 - bg.r() as i16).abs() <= 1 && (interior.g() as i16 - bg.g() as i16).abs() <= 1 && (interior.b() as i16 - bg.b() as i16).abs() <= 1, "interior={interior:?} bg={bg:?}");
    }
}
