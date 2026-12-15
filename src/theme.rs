use iced::Color;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppPalette {
    pub canvas_bg: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub border: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_text: Color,
}

impl Default for AppPalette {
    fn default() -> Self {
        Self::load()
    }
}

impl AppPalette {
    /// Load accent and surface cues from Omarchy's active theme if present,
    /// while preserving a neutral darkroom backdrop for accurate photo viewing.
    pub fn load() -> Self {
        let mut accent = Color::from_rgb8(0xEB, 0xCB, 0x8B); // warm neutral gold fallback
        let mut omarchy_bg: Option<Color> = None;

        if let Some(colors) = read_omarchy_colors() {
            if let Some(c) = colors.get("accent").and_then(|s| parse_hex_color(s)) {
                accent = c;
            }
            if let Some(c) = colors.get("background").and_then(|s| parse_hex_color(s)) {
                omarchy_bg = Some(c);
            }
        }

        // Keep the photo canvas neutral darkroom charcoal so colors aren't perceptually skewed,
        // subtly harmonizing chrome surfaces if the user's Omarchy theme is dark.
        let (canvas_bg, surface, surface_elevated) = match omarchy_bg {
            Some(bg) if relative_luminance(bg) < 0.12 => (
                Color::from_rgb(
                    (bg.r * 0.55).min(0.08),
                    (bg.g * 0.55).min(0.08),
                    (bg.b * 0.55).min(0.09),
                ),
                Color::from_rgb(
                    (bg.r * 0.85 + 0.03).min(0.14),
                    (bg.g * 0.85 + 0.03).min(0.14),
                    (bg.b * 0.85 + 0.03).min(0.16),
                ),
                Color::from_rgb(
                    (bg.r * 0.95 + 0.06).min(0.20),
                    (bg.g * 0.95 + 0.06).min(0.20),
                    (bg.b * 0.95 + 0.06).min(0.22),
                ),
            ),
            _ => (
                Color::from_rgb8(0x0D, 0x0D, 0x0F),
                Color::from_rgb8(0x15, 0x15, 0x18),
                Color::from_rgb8(0x1E, 0x1F, 0x24),
            ),
        };

        let accent_text = if relative_luminance(accent) > 0.42 {
            Color::from_rgb8(0x0E, 0x0E, 0x10)
        } else {
            Color::from_rgb8(0xF5, 0xF5, 0xF7)
        };

        Self {
            canvas_bg,
            surface,
            surface_elevated,
            border: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            text_primary: Color::from_rgb8(0xF2, 0xF2, 0xF5),
            text_secondary: Color::from_rgb8(0xA4, 0xA6, 0xB0),
            text_muted: Color::from_rgb8(0x6C, 0x6F, 0x7A),
            accent,
            accent_text,
        }
    }

    pub fn iced_theme(&self) -> iced::Theme {
        iced::Theme::custom(
            "Omaphotos".to_string(),
            iced::theme::Palette {
                background: self.canvas_bg,
                text: self.text_primary,
                primary: self.accent,
                success: Color::from_rgb8(0x6A, 0xBF, 0x84),
                warning: Color::from_rgb8(0xE8, 0xB8, 0x5C),
                danger: Color::from_rgb8(0xE0, 0x6C, 0x75),
            },
        )
    }
}

fn read_omarchy_colors() -> Option<HashMap<String, String>> {
    let home = std::env::var_os("HOME")?;
    let path = PathBuf::from(home).join(".local/state/omarchy/current/theme/colors.toml");
    let contents = fs::read_to_string(path).ok()?;

    let mut map = HashMap::new();
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        if let Some((key, rest)) = line.split_once('=') {
            let key = key.trim().to_string();
            // Strip inline comments and quotes
            let val = rest.split('#').next().unwrap_or("").trim();
            let val = val.trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                map.insert(key, val.to_string());
            }
        }
    }
    Some(map)
}

fn parse_hex_color(s: &str) -> Option<Color> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::from_rgb8(r, g, b))
}

fn relative_luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}
