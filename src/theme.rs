use rune::Color;
use rune::color::{srgb_decode, srgb_encode};
use rune_kit::{Kit, PaletteSeed};

use crate::model::{ThemeConfig, ThemePreset};

pub const ACCENT_SWATCHES: &[(&str, &str)] = &[
    ("Titanium", "#d4d4d8"),
    ("Emerald", "#1ed760"),
    ("Tangerine", "#ff5500"),
    ("Violet", "#a238ff"),
    ("Sky", "#38bdf8"),
    ("Amber", "#f59e0b"),
    ("Crimson", "#ef4444"),
    ("Teal", "#14b8a6"),
    ("Indigo", "#6366f1"),
    ("Rose", "#f43f5e"),
    ("Sage", "#84cc16"),
    ("Cyan", "#00f2fe"),
];

pub fn srgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: srgb_decode(r as f32 / 255.0),
        g: srgb_decode(g as f32 / 255.0),
        b: srgb_decode(b as f32 / 255.0),
        a: a.clamp(0.0, 1.0),
    }
}

pub fn hex_color(s: &str) -> Color {
    rune::color::hex(s).unwrap_or(Color::WHITE)
}

pub struct SonaraTheme {
    pub kit: Kit,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_hex: String,
    pub bg_app: Color,
    pub bg_sidebar: Color,
    pub bg_surface: Color,
    pub bg_elevated: Color,
    pub bg_bar: Color,
    pub hairline: Color,
    #[allow(dead_code)]
    pub is_light: bool,
}

impl SonaraTheme {
    pub fn build(cfg: &ThemeConfig, art_accent: Option<Color>) -> Self {
        let accent = resolve_accent(cfg, art_accent);
        let (bg_app, bg_sidebar, bg_surface, bg_elevated, bg_bar, fg_base, hairline) = if cfg.is_light {
            (
                hex_color("#f8f8f7"),
                hex_color("#f0f0ee"),
                hex_color("#ffffff"),
                hex_color("#e9e9e6"),
                hex_color("#f4f4f2"),
                srgba(20, 20, 22, 0.94),
                srgba(20, 20, 22, 0.09),
            )
        } else if cfg.is_oled {
            (
                hex_color("#000000"),
                hex_color("#060608"),
                hex_color("#0d0d10"),
                hex_color("#16161b"),
                hex_color("#070709"),
                srgba(238, 238, 240, 0.95),
                srgba(244, 244, 246, 0.09),
            )
        } else {
            (
                hex_color("#111113"),
                hex_color("#0b0b0d"),
                hex_color("#17171a"),
                hex_color("#202025"),
                hex_color("#0e0e10"),
                srgba(236, 236, 240, 0.94),
                srgba(236, 236, 240, 0.08),
            )
        };

        let mut kit = Kit::from_palette(PaletteSeed {
            bg: bg_app,
            fg: fg_base,
            accent,
        });
        kit.c.bg_base = bg_app;
        kit.c.bg_deep = bg_sidebar;
        kit.c.layer_01 = bg_surface;
        kit.c.layer_02 = bg_elevated;
        kit.c.layer_03 = if cfg.is_light {
            hex_color("#deded9")
        } else {
            hex_color("#27272c")
        };
        kit.c.border_base = hairline;

        let accent_soft = accent.alpha(if cfg.is_light { 0.14 } else { 0.12 });
        let accent_border = accent.alpha(if cfg.is_light { 0.38 } else { 0.34 });

        Self {
            kit,
            accent,
            accent_soft,
            accent_border,
            accent_hex: color_to_hex(accent),
            bg_app,
            bg_sidebar,
            bg_surface,
            bg_elevated,
            bg_bar,
            hairline,
            is_light: cfg.is_light,
        }
    }
}

fn resolve_accent(cfg: &ThemeConfig, art_accent: Option<Color>) -> Color {
    if cfg.dynamic_art_accent {
        if let Some(c) = art_accent {
            return enforce_readable_accent(c, cfg.is_light);
        }
    }
    if cfg.use_custom_hsl {
        return enforce_readable_accent(
            hsl_to_color(cfg.custom_hue, cfg.custom_sat, cfg.custom_light),
            cfg.is_light,
        );
    }
    match cfg.preset {
        ThemePreset::Obsidian => {
            if cfg.is_light {
                hex_color("#18181b")
            } else {
                hex_color("#d4d4d8")
            }
        }
        other => enforce_readable_accent(hex_color(other.hex()), cfg.is_light),
    }
}

fn enforce_readable_accent(c: Color, is_light: bool) -> Color {
    let (h, s, l) = color_to_hsl(c);
    let clamped_l = if is_light {
        l.clamp(22.0, 52.0)
    } else {
        l.clamp(44.0, 76.0)
    };
    hsl_to_color(h, s, clamped_l)
}

pub fn hsl_to_color(h_deg: f32, s_pct: f32, l_pct: f32) -> Color {
    let h = ((h_deg % 360.0) + 360.0) % 360.0 / 360.0;
    let s = (s_pct / 100.0).clamp(0.0, 1.0);
    let l = (l_pct / 100.0).clamp(0.0, 1.0);
    let (r, g, b) = if s <= 0.0001 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let hue_rgb = |mut t: f32| {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        (hue_rgb(h + 1.0 / 3.0), hue_rgb(h), hue_rgb(h - 1.0 / 3.0))
    };
    srgba(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
        1.0,
    )
}

pub fn color_to_hsl(c: Color) -> (f32, f32, f32) {
    let r = srgb_encode(c.r);
    let g = srgb_encode(c.g);
    let b = srgb_encode(c.b);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-5 {
        return (0.0, 0.0, l * 100.0);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let mut h = if (max - r).abs() < 1e-5 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-5 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    (h, s * 100.0, l * 100.0)
}

pub fn color_to_hex(c: Color) -> String {
    let r = (srgb_encode(c.r) * 255.0).round() as u8;
    let g = (srgb_encode(c.g) * 255.0).round() as u8;
    let b = (srgb_encode(c.b) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn parse_hex_color(input: &str) -> Option<Color> {
    let trimmed = input.trim();
    if trimmed.starts_with('#') {
        rune::color::hex(trimmed)
    } else {
        rune::color::hex(&format!("#{trimmed}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_roundtrip_and_hex_parsing_work() {
        let c = parse_hex_color("#1ed760").unwrap();
        assert_eq!(color_to_hex(c), "#1ed760");
        let (h, s, l) = color_to_hsl(c);
        let back = hsl_to_color(h, s, l);
        assert!((srgb_encode(c.r) - srgb_encode(back.r)).abs() < 0.02);
        assert!((srgb_encode(c.g) - srgb_encode(back.g)).abs() < 0.02);
        assert!((srgb_encode(c.b) - srgb_encode(back.b)).abs() < 0.02);
    }
}
