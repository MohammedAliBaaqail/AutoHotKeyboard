pub mod neu;
pub mod presets;

use crate::config::ThemeConfig;
use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, Stroke, Visuals};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct NeuTheme {
    pub bg: Color32,
    pub shadow_light: Color32,
    pub shadow_dark: Color32,
    pub shadow_dark_deep: Color32,

    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_disabled: Color32,

    pub accent: Color32,
    pub accent_light: Color32,
    pub accent_pastel: Color32,
    pub accent_dark: Color32,
    pub accent_deep: Color32,

    pub radius: f32,
    pub radius_card: f32,
    pub radius_subcard: f32,
    pub radius_btn: f32,
    pub radius_thumb: f32,
    pub radius_badge: f32,

    pub distance: f32,
    pub blur: f32,
    pub light_intensity: u8,
    pub dark_intensity: u8,
    pub is_dark_bg: bool,
}

impl NeuTheme {
    pub fn from_config(cfg: &ThemeConfig) -> Self {
        let bg = parse_hex(&cfg.bg_color).unwrap_or(Color32::from_rgb(0xE8, 0xDF, 0xD5));
        let accent = parse_hex(&cfg.accent_color).unwrap_or(Color32::from_rgb(0xD9, 0x77, 0x06));
        let radius = (cfg.radius as f32).clamp(0.0, 60.0);
        let distance = (cfg.distance as f32).clamp(1.0, 10.0);
        let blur = (cfg.blur as f32).clamp(0.0, 25.0);
        let light_intensity = cfg.light_intensity.min(100);
        let dark_intensity = cfg.dark_intensity.min(100);

        let (shadow_light, shadow_dark, shadow_dark_deep) =
            derive_realistic_shadows(bg, light_intensity, dark_intensity);
        let (text_primary, text_secondary, text_muted, text_disabled) =
            derive_harmonic_typography(bg);

        let lum = (0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32) / 255.0;

        Self {
            bg,
            shadow_light,
            shadow_dark,
            shadow_dark_deep,
            text_primary,
            text_secondary,
            text_muted,
            text_disabled,
            accent,
            accent_light: lighten(accent, 20.0),
            accent_pastel: lighten(accent, 45.0),
            accent_dark: darken(accent, 18.0),
            accent_deep: darken(accent, 35.0),
            radius,
            radius_card: radius,
            radius_subcard: radius * 0.9,
            radius_btn: radius * 0.8,
            radius_thumb: radius * 0.65,
            radius_badge: radius * 0.45,
            distance,
            blur,
            light_intensity,
            dark_intensity,
            is_dark_bg: lum < 0.45,
        }
    }

    pub fn accent_text_on_fill(&self) -> Color32 {
        let l_acc = relative_luminance(self.accent);
        let cw = contrast_ratio(l_acc, 1.0);
        let cb = contrast_ratio(l_acc, 0.0);
        if cw >= cb {
            Color32::WHITE
        } else {
            Color32::from_rgb(0x14, 0x14, 0x18)
        }
    }
}

pub fn parse_hex(hex: &str) -> Option<Color32> {
    let clean = hex.trim().trim_start_matches('#');
    let expanded = if clean.len() == 3 {
        let mut s = String::with_capacity(6);
        for ch in clean.chars() {
            s.push(ch);
            s.push(ch);
        }
        s
    } else if clean.len() >= 6 {
        clean[..6].to_string()
    } else {
        return None;
    };
    let num = u32::from_str_radix(&expanded, 16).ok()?;
    Some(Color32::from_rgb(
        ((num >> 16) & 0xFF) as u8,
        ((num >> 8) & 0xFF) as u8,
        (num & 0xFF) as u8,
    ))
}

pub fn color_to_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgb(c.r(), c.g(), c.b()).gamma_multiply_u8(a)
}

pub fn lighten(c: Color32, percent: f32) -> Color32 {
    let f = percent / 100.0;
    let r = (c.r() as f32 + (255.0 - c.r() as f32) * f).round().clamp(0.0, 255.0) as u8;
    let g = (c.g() as f32 + (255.0 - c.g() as f32) * f).round().clamp(0.0, 255.0) as u8;
    let b = (c.b() as f32 + (255.0 - c.b() as f32) * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

pub fn darken(c: Color32, percent: f32) -> Color32 {
    let f = 1.0 - (percent / 100.0);
    let r = (c.r() as f32 * f).round().clamp(0.0, 255.0) as u8;
    let g = (c.g() as f32 * f).round().clamp(0.0, 255.0) as u8;
    let b = (c.b() as f32 * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

/// Exact port of `deriveRealisticShadows()` from `ui/js/theme.js`.
pub fn derive_realistic_shadows(
    bg: Color32,
    light_intensity: u8,
    dark_intensity: u8,
) -> (Color32, Color32, Color32) {
    let rf = bg.r() as f32;
    let gf = bg.g() as f32;
    let bf = bg.b() as f32;
    let lum = (0.299 * rf + 0.587 * gf + 0.114 * bf) / 255.0;

    let l_mult = if lum < 0.25 {
        0.45
    } else if lum < 0.55 {
        0.65
    } else {
        0.95
    };
    let l_factor = ((light_intensity as f32 / 100.0) * l_mult).clamp(0.03, 0.95);
    let shadow_light = Color32::from_rgb(
        (rf + (255.0 - rf) * l_factor).round().min(255.0) as u8,
        (gf + (255.0 - gf) * l_factor).round().min(255.0) as u8,
        (bf + (255.0 - bf) * l_factor).round().min(255.0) as u8,
    );

    let d_mult = if lum < 0.25 {
        0.75
    } else if lum < 0.55 {
        0.95
    } else {
        1.15
    };
    let d_factor = ((dark_intensity as f32 / 100.0) * d_mult).clamp(0.03, 0.95);
    let shadow_dark = Color32::from_rgb(
        (rf * (1.0 - d_factor)).round().max(0.0) as u8,
        (gf * (1.0 - d_factor)).round().max(0.0) as u8,
        (bf * (1.0 - d_factor)).round().max(0.0) as u8,
    );

    let deep_factor = (d_factor * 1.35).min(0.98);
    let shadow_dark_deep = Color32::from_rgb(
        (rf * (1.0 - deep_factor)).round().max(0.0) as u8,
        (gf * (1.0 - deep_factor)).round().max(0.0) as u8,
        (bf * (1.0 - deep_factor)).round().max(0.0) as u8,
    );

    (shadow_light, shadow_dark, shadow_dark_deep)
}

pub fn relative_luminance(c: Color32) -> f32 {
    let lin = |v: u8| -> f32 {
        let f = v as f32 / 255.0;
        if f <= 0.03928 {
            f / 12.92
        } else {
            ((f + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

pub fn contrast_ratio(l1: f32, l2: f32) -> f32 {
    let lighter = l1.max(l2);
    let darker = l1.min(l2);
    (lighter + 0.05) / (darker + 0.05)
}

fn rgb_to_hsl(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f32::EPSILON {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < f32::EPSILON {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color32 {
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s <= 0.0 {
        let v = (l * 255.0).round() as u8;
        return Color32::from_rgb(v, v, v);
    }
    let hue2rgb = |p: f32, q: f32, mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let r = (hue2rgb(p, q, h + 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = (hue2rgb(p, q, h) * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (hue2rgb(p, q, h - 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

/// Exact port of `deriveHarmonicTypography()` from `ui/js/theme.js` (WCAG AA >= 4.5:1 muted).
pub fn derive_harmonic_typography(bg: Color32) -> (Color32, Color32, Color32, Color32) {
    let bg_lum = relative_luminance(bg);
    let (h, s, _) = rgb_to_hsl(bg);

    let contrast_white = (1.0 + 0.05) / (bg_lum + 0.05);
    let contrast_black = (bg_lum + 0.05) / 0.05;
    let harm_sat = (s * 0.45).clamp(0.06, 0.22);

    if contrast_black >= contrast_white {
        let primary = hsl_to_rgb(h, harm_sat, 0.09);
        let mut sec_l = 0.09f32;
        for l in 12..=45 {
            let t = hsl_to_rgb(h, harm_sat, l as f32 / 100.0);
            if contrast_ratio(bg_lum, relative_luminance(t)) >= 5.5 {
                sec_l = l as f32 / 100.0;
            } else {
                break;
            }
        }
        let secondary = hsl_to_rgb(h, harm_sat, sec_l);

        let mut muted_l = sec_l;
        for l in (sec_l * 100.0).round() as i32..=55 {
            let t = hsl_to_rgb(h, harm_sat, l as f32 / 100.0);
            if contrast_ratio(bg_lum, relative_luminance(t)) >= 4.5 {
                muted_l = l as f32 / 100.0;
            } else {
                break;
            }
        }
        let muted = hsl_to_rgb(h, harm_sat, muted_l);

        let mut dis_l = muted_l;
        for l in (muted_l * 100.0).round() as i32..=75 {
            let t = hsl_to_rgb(h, harm_sat, l as f32 / 100.0);
            if contrast_ratio(bg_lum, relative_luminance(t)) >= 2.4 {
                dis_l = l as f32 / 100.0;
            } else {
                break;
            }
        }
        let disabled = hsl_to_rgb(h, harm_sat, dis_l);
        (primary, secondary, muted, disabled)
    } else {
        let primary = hsl_to_rgb(h, harm_sat * 0.5, 0.96);
        let mut sec_l = 0.96f32;
        for l in (50..=92).rev() {
            let t = hsl_to_rgb(h, harm_sat, l as f32 / 100.0);
            if contrast_ratio(bg_lum, relative_luminance(t)) >= 5.5 {
                sec_l = l as f32 / 100.0;
            } else {
                break;
            }
        }
        let secondary = hsl_to_rgb(h, harm_sat, sec_l);

        let mut muted_l = sec_l;
        for l in (40..=(sec_l * 100.0).round() as i32).rev() {
            let t = hsl_to_rgb(h, harm_sat, l as f32 / 100.0);
            if contrast_ratio(bg_lum, relative_luminance(t)) >= 4.5 {
                muted_l = l as f32 / 100.0;
            } else {
                break;
            }
        }
        let muted = hsl_to_rgb(h, harm_sat, muted_l);

        let mut dis_l = muted_l;
        for l in (20..=(muted_l * 100.0).round() as i32).rev() {
            let t = hsl_to_rgb(h, harm_sat, l as f32 / 100.0);
            if contrast_ratio(bg_lum, relative_luminance(t)) >= 2.4 {
                dis_l = l as f32 / 100.0;
            } else {
                break;
            }
        }
        let disabled = hsl_to_rgb(h, harm_sat, dis_l);
        (primary, secondary, muted, disabled)
    }
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mono_bytes = include_bytes!("../../assets/JetBrainsMono-VariableFont_wght.ttf");
    fonts.font_data.insert(
        "jetbrains_mono".to_string(),
        Arc::new(FontData::from_static(mono_bytes)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "jetbrains_mono".to_string());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains_mono".to_string());
    ctx.set_fonts(fonts);
}

pub fn apply_egui_visuals(ctx: &Context, t: &NeuTheme) {
    let mut v = if t.is_dark_bg {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = t.bg;
    v.window_fill = t.bg;
    v.extreme_bg_color = t.bg;
    v.override_text_color = Some(t.text_primary);
    v.selection.bg_fill = with_alpha(t.accent, 90);
    v.selection.stroke = Stroke::new(1.0_f32, t.accent);
    v.widgets.noninteractive.bg_fill = t.bg;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    v.widgets.inactive.bg_fill = t.bg;
    v.widgets.inactive.weak_bg_fill = t.bg;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.bg_fill = t.bg;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.accent);
    v.widgets.active.bg_fill = t.bg;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, t.accent);
    ctx.set_visuals(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realistic_shadows_light_and_dark() {
        let warm_bg = parse_hex("#e8dfd5").unwrap();
        let (sl, sd, sdd) = derive_realistic_shadows(warm_bg, 39, 5);
        assert!(relative_luminance(sl) > relative_luminance(warm_bg));
        assert!(relative_luminance(sd) < relative_luminance(warm_bg));
        assert!(relative_luminance(sdd) <= relative_luminance(sd));

        let dark_bg = parse_hex("#131316").unwrap();
        let (dsl, dsd, _) = derive_realistic_shadows(dark_bg, 14, 65);
        assert!(relative_luminance(dsl) > relative_luminance(dark_bg));
        assert!(relative_luminance(dsd) < relative_luminance(dark_bg));
    }

    #[test]
    fn harmonic_typography_meets_wcag_aa() {
        for hex in ["#e8dfd5", "#131316", "#e0e5ec", "#241829", "#dce5d8"] {
            let bg = parse_hex(hex).unwrap();
            let bg_lum = relative_luminance(bg);
            let (p, s, m, _) = derive_harmonic_typography(bg);
            assert!(contrast_ratio(bg_lum, relative_luminance(p)) >= 7.0, "primary on {hex}");
            assert!(contrast_ratio(bg_lum, relative_luminance(s)) >= 5.5, "secondary on {hex}");
            assert!(contrast_ratio(bg_lum, relative_luminance(m)) >= 4.5, "muted on {hex}");
        }
    }

    #[test]
    fn with_alpha_uses_gamma_premultiplication() {
        let out = with_alpha(Color32::from_rgb(219, 210, 201), 110);
        assert_eq!(out.r(), 94);
        assert_eq!(out.a(), 110);
    }

    #[test]
    fn all_91_curated_presets_parse_cleanly() {
        assert_eq!(presets::CURATED_PRESETS.len(), 91);
        for p in presets::CURATED_PRESETS {
            assert!(parse_hex(p.bg_color).is_some(), "bad bg in {}", p.id);
            assert!(parse_hex(p.accent_color).is_some(), "bad accent in {}", p.id);
        }
    }

    #[test]
    fn theme_radius_supports_up_to_60() {
        for r in [34_u8, 38, 42, 60] {
            let mut tc = crate::config::ThemeConfig::default();
            tc.radius = r;
            let th = NeuTheme::from_config(&tc);
            assert!((th.radius_card - r as f32).abs() < 0.01, "expected radius {r}, got {}", th.radius_card);
        }
        let mut over = crate::config::ThemeConfig::default();
        over.radius = 99;
        let th = NeuTheme::from_config(&over);
        assert!((th.radius_card - 60.0).abs() < 0.01);
    }
}
