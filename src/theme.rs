use iced::{Color, Font};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub struct AppFonts {
    pub ui: Font,
    pub mono: Font,
    pub ui_name: &'static str,
    pub mono_name: &'static str,
}

pub fn system_fonts() -> AppFonts {
    static FONTS: OnceLock<AppFonts> = OnceLock::new();
    *FONTS.get_or_init(resolve_system_fonts)
}

#[cfg(not(target_os = "linux"))]
fn resolve_system_fonts() -> AppFonts {
    AppFonts {
        ui: Font::DEFAULT,
        mono: Font::MONOSPACE,
        ui_name: "System Sans-Serif",
        mono_name: "System Monospace",
    }
}

#[cfg(target_os = "linux")]
fn resolve_system_fonts() -> AppFonts {
    let qtengine_json = read_qtengine_config();

    let ui_candidate = qtengine_json
        .as_deref()
        .and_then(|j| parse_qtengine_font_family(j, "font"))
        .or_else(read_gsettings_ui_font);
    let ui_resolved = fc_match_family(ui_candidate.as_deref().unwrap_or("sans-serif"))
        .or(ui_candidate);
    let (ui, ui_name) = match ui_resolved {
        Some(name) => {
            let leaked: &'static str = Box::leak(name.into_boxed_str());
            (Font::with_name(leaked), leaked)
        }
        None => (Font::DEFAULT, "System Sans-Serif"),
    };

    let mono_query = qtengine_json
        .as_deref()
        .and_then(|j| parse_qtengine_font_family(j, "fontFixed"))
        .unwrap_or_else(|| "monospace".to_string());
    let mono_resolved = fc_match_family(&mono_query).or_else(read_user_fontconfig_monospace);
    let (mono, mono_name) = match mono_resolved {
        Some(name) => {
            let leaked: &'static str = Box::leak(name.into_boxed_str());
            (Font::with_name(leaked), leaked)
        }
        None => (Font::MONOSPACE, "System Monospace"),
    };

    AppFonts {
        ui,
        mono,
        ui_name,
        mono_name,
    }
}

#[cfg(target_os = "linux")]
fn read_qtengine_config() -> Option<String> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
        && let Ok(contents) = fs::read_to_string(PathBuf::from(xdg).join("qtengine/config.json"))
    {
        return Some(contents);
    }
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(contents) =
            fs::read_to_string(PathBuf::from(home).join(".config/qtengine/config.json"))
    {
        return Some(contents);
    }
    fs::read_to_string("/usr/share/omarchy/config/qtengine/config.json").ok()
}

#[cfg(target_os = "linux")]
fn read_gsettings_ui_font() -> Option<String> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "font-name"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    parse_gsettings_font_family(&stdout)
}

#[cfg(target_os = "linux")]
fn read_user_fontconfig_monospace() -> Option<String> {
    let path = if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        PathBuf::from(xdg).join("fontconfig/fonts.conf")
    } else {
        let home = std::env::var_os("HOME")?;
        PathBuf::from(home).join(".config/fontconfig/fonts.conf")
    };
    let xml = fs::read_to_string(path).ok()?;
    parse_fontconfig_monospace_xml(&xml)
}

#[cfg(target_os = "linux")]
fn fc_match_family(pattern: &str) -> Option<String> {
    let output = Command::new("fc-match")
        .args([pattern, "-f", "%{family}\n"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    parse_fc_match_family(&stdout)
}

#[cfg(any(target_os = "linux", test))]
fn parse_qtengine_font_family(json: &str, section: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let needle = format!("\"{}\"", section);
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'"' {
            if json[i..].starts_with(&needle) {
                let mut j = i + needle.len();
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b'{' {
                        let start = j + 1;
                        let mut depth = 1usize;
                        j += 1;
                        while j < bytes.len() && depth > 0 {
                            match bytes[j] {
                                b'"' => {
                                    j = skip_json_string(bytes, j)?;
                                    continue;
                                }
                                b'{' => depth += 1,
                                b'}' => depth -= 1,
                                _ => {}
                            }
                            j += 1;
                        }
                        if depth == 0 {
                            let body = &json[start..j - 1];
                            if let Some(family) = parse_json_string_field(body, "family") {
                                return Some(family);
                            }
                        }
                    }
                }
            }
            i = skip_json_string(bytes, i)?;
            continue;
        }
        i += 1;
    }
    None
}

#[cfg(any(target_os = "linux", test))]
fn parse_json_string_field(json_obj: &str, key: &str) -> Option<String> {
    let bytes = json_obj.as_bytes();
    let needle = format!("\"{}\"", key);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            if json_obj[i..].starts_with(&needle) {
                let mut j = i + needle.len();
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b'"' {
                        let val = read_json_string(json_obj, j)?;
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_string());
                        }
                    }
                }
            }
            i = skip_json_string(bytes, i)?;
            continue;
        }
        i += 1;
    }
    None
}

#[cfg(any(target_os = "linux", test))]
fn skip_json_string(bytes: &[u8], start_quote: usize) -> Option<usize> {
    let mut i = start_quote + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

#[cfg(any(target_os = "linux", test))]
fn read_json_string(s: &str, start_quote: usize) -> Option<String> {
    let mut out = String::new();
    let mut chars = s[start_quote + 1..].chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => out.push(other),
            },
            '"' => return Some(out),
            other => out.push(other),
        }
    }
    None
}

#[cfg(any(target_os = "linux", test))]
fn parse_gsettings_font_family(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('\'').trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }
    let family = match trimmed.rsplit_once(char::is_whitespace) {
        Some((head, tail)) if tail.parse::<f32>().is_ok() => head.trim(),
        _ => trimmed,
    };
    if family.is_empty() {
        None
    } else {
        Some(family.to_string())
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_fc_match_family(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let first = line.split(',').next()?.trim();
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_fontconfig_monospace_xml(xml: &str) -> Option<String> {
    let marker = "<string>monospace</string>";
    let start = xml.find(marker)? + marker.len();
    let rest = &xml[start..];
    let open = rest.find("<string>")? + "<string>".len();
    let after_open = &rest[open..];
    let close = after_open.find("</string>")?;
    let unescaped = after_open[..close]
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let trimmed = unescaped.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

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

#[cfg(test)]
mod tests {
    use super::{
        parse_fc_match_family, parse_fontconfig_monospace_xml, parse_gsettings_font_family,
        parse_qtengine_font_family, system_fonts,
    };

    #[test]
    fn parse_qtengine_font_family_reads_font_and_font_fixed() {
        let json = r#"{
  "theme": {
    "colorScheme": "~/.local/state/omarchy/current/theme/qtengine.colors",
    "font": {
      "family": "Adwaita Sans",
      "size": 11
    },
    "fontFixed": {
      "family": "monospace",
      "size": 11
    }
  }
}"#;
        assert_eq!(
            parse_qtengine_font_family(json, "font"),
            Some("Adwaita Sans".to_string())
        );
        assert_eq!(
            parse_qtengine_font_family(json, "fontFixed"),
            Some("monospace".to_string())
        );
        assert_eq!(parse_qtengine_font_family(json, "missing"), None);
    }

    #[test]
    fn parse_gsettings_font_family_strips_quotes_and_size() {
        assert_eq!(
            parse_gsettings_font_family("'Adwaita Sans 11'\n"),
            Some("Adwaita Sans".to_string())
        );
        assert_eq!(
            parse_gsettings_font_family("'Inter 10.5'"),
            Some("Inter".to_string())
        );
        assert_eq!(parse_gsettings_font_family("''"), None);
    }

    #[test]
    fn parse_fc_match_family_takes_first_alias() {
        assert_eq!(
            parse_fc_match_family("JetBrainsMono Nerd Font,JetBrainsMono NF\n"),
            Some("JetBrainsMono Nerd Font".to_string())
        );
        assert_eq!(parse_fc_match_family("Adwaita Sans\n"), Some("Adwaita Sans".to_string()));
        assert_eq!(parse_fc_match_family("\n  \n"), None);
    }

    #[test]
    fn parse_fontconfig_monospace_xml_reads_omarchy_override() {
        let xml = r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <match target="pattern">
    <test name="family" qual="any">
      <string>monospace</string>
    </test>
    <edit name="family" mode="prepend_first" binding="strong">
      <string>CaskaydiaMono Nerd Font</string>
    </edit>
  </match>
</fontconfig>"#;
        assert_eq!(
            parse_fontconfig_monospace_xml(xml),
            Some("CaskaydiaMono Nerd Font".to_string())
        );
    }

    #[test]
    fn system_fonts_resolves_non_empty_families() {
        let fonts = system_fonts();
        println!("resolved fonts: ui={} mono={}", fonts.ui_name, fonts.mono_name);
        assert!(!fonts.ui_name.is_empty());
        assert!(!fonts.mono_name.is_empty());
    }
}
