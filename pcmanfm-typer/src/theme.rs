use std::collections::HashMap;
use std::fs;

use gdk4::Display;
use gtk4::CssProvider;

use crate::app_config::GtkConfig;

fn strip_css_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            let ch = raw[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn parse_gtk_css_colors(raw: &str) -> HashMap<String, String> {
    let cleaned = strip_css_comments(raw);
    let mut map: HashMap<String, String> = HashMap::new();
    for line in cleaned.split(';') {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("@define-color") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let value = parts.collect::<Vec<_>>().join(" ");
        if !value.is_empty() {
            map.insert(name.to_lowercase(), value);
        }
    }
    let snapshot = map.clone();
    for val in map.values_mut() {
        let mut cur = val.clone();
        for _ in 0..4 {
            if let Some(ref_name) = cur.strip_prefix('@') {
                if let Some(next) = snapshot.get(&ref_name.trim().to_lowercase()) {
                    cur = next.clone();
                    continue;
                }
            }
            break;
        }
        *val = cur;
    }
    map
}

fn load_system_gtk_colors() -> HashMap<String, String> {
    let Some(cfg_dir) = dirs::config_dir() else {
        return HashMap::new();
    };
    for path in [
        cfg_dir.join("gtk-4.0").join("gtk.css"),
        cfg_dir.join("gtk-3.0").join("gtk.css"),
    ] {
        if let Ok(raw) = fs::read_to_string(path) {
            let parsed = parse_gtk_css_colors(&raw);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    HashMap::new()
}

fn parse_rgb_tuple(raw: &str) -> Option<(u8, u8, u8)> {
    let s = raw.trim().to_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 3 {
            let mut ch = hex.chars();
            let r = u8::from_str_radix(&format!("{0}{0}", ch.next()?), 16).ok()?;
            let g = u8::from_str_radix(&format!("{0}{0}", ch.next()?), 16).ok()?;
            let b = u8::from_str_radix(&format!("{0}{0}", ch.next()?), 16).ok()?;
            return Some((r, g, b));
        } else if hex.len() >= 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some((r, g, b));
        }
    }
    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut nums = inner.split(',').map(|p| p.trim().parse::<f32>().ok());
    let r = nums.next()??.round().clamp(0.0, 255.0) as u8;
    let g = nums.next()??.round().clamp(0.0, 255.0) as u8;
    let b = nums.next()??.round().clamp(0.0, 255.0) as u8;
    Some((r, g, b))
}

fn pick_rgb(defs: &HashMap<String, String>, names: &[&str]) -> Option<String> {
    for name in names {
        if let Some(raw) = defs.get(*name) {
            if let Some((r, g, b)) = parse_rgb_tuple(raw) {
                return Some(format!("{}, {}, {}", r, g, b));
            }
        }
    }
    None
}

fn pick_hex(defs: &HashMap<String, String>, names: &[&str]) -> Option<String> {
    for name in names {
        if let Some(raw) = defs.get(*name) {
            if let Some((r, g, b)) = parse_rgb_tuple(raw) {
                return Some(format!("#{:02x}{:02x}{:02x}", r, g, b));
            }
        }
    }
    None
}

/// Generates GTK4 CSS where **only background-color alpha** changes with `bg_alpha`.
/// Reads real `@define-color` definitions from `~/.config/gtk-4.0/gtk.css` / `gtk-3.0/gtk.css`
/// and keeps all Pango labels, icons, thumbnails, and borders at full 1.0 opacity.
pub fn build_css(gtk_cfg: &GtkConfig, is_dark: bool, bg_alpha: f64) -> String {
    let alpha = bg_alpha.clamp(0.25, 1.0);
    let chrome_alpha = (alpha + 0.04).min(1.0);
    let sidebar_alpha = (alpha - 0.04).max(0.18);
    let term_alpha = (alpha + 0.08).min(0.96);
    let defs = load_system_gtk_colors();

    let (def_base, def_surface, def_sidebar, def_chrome, term_rgb, def_fg, def_muted, border, hover) =
        if is_dark {
            (
                "26, 30, 37",
                "31, 36, 44",
                "22, 26, 32",
                "19, 23, 28",
                "13, 16, 21",
                "#e7ecf3",
                "#98a3b3",
                "rgba(231, 236, 243, 0.13)",
                "rgba(231, 236, 243, 0.07)",
            )
        } else {
            (
                "245, 246, 248",
                "255, 255, 255",
                "238, 240, 244",
                "232, 235, 240",
                "20, 24, 30",
                "#181c23",
                "#566070",
                "rgba(24, 28, 35, 0.14)",
                "rgba(24, 28, 35, 0.06)",
            )
        };

    let base_rgb = pick_rgb(&defs, &["window_bg_color", "theme_bg_color"])
        .unwrap_or_else(|| def_base.to_string());
    let surface_rgb = pick_rgb(&defs, &["view_bg_color", "theme_base_color", "card_bg_color"])
        .unwrap_or_else(|| def_surface.to_string());
    let chrome_rgb = pick_rgb(&defs, &["headerbar_bg_color", "window_bg_color", "theme_bg_color"])
        .unwrap_or_else(|| def_chrome.to_string());
    let sidebar_rgb = pick_rgb(&defs, &["sidebar_bg_color", "secondary_sidebar_bg_color"])
        .unwrap_or_else(|| {
            if defs.contains_key("headerbar_bg_color") {
                chrome_rgb.clone()
            } else {
                def_sidebar.to_string()
            }
        });
    let fg = pick_hex(
        &defs,
        &["window_fg_color", "view_fg_color", "theme_fg_color", "theme_text_color"],
    )
    .unwrap_or_else(|| def_fg.to_string());
    let fg_muted = pick_hex(&defs, &["insensitive_fg_color", "dim_label_color"])
        .unwrap_or_else(|| def_muted.to_string());
    let accent = pick_hex(&defs, &["accent_bg_color", "accent_color", "theme_selected_bg_color"])
        .unwrap_or_else(|| gtk_cfg.accent_hex.clone());

    let row_pad = if gtk_cfg.compact_density { 2 } else { 5 };
    let font_family = gtk_cfg.font_name.replace('"', "");

    format!(
        r#"
window.typer-window {{
    background-color: rgba({base_rgb}, {alpha:.3});
    color: {fg};
    font-family: "{font_family}", system-ui, sans-serif;
    font-size: {font_size}px;
}}

.typer-chrome {{
    background-color: rgba({chrome_rgb}, {chrome_alpha:.3});
    border-bottom: 1px solid {border};
    color: {fg};
}}

.typer-sidebar {{
    background-color: rgba({sidebar_rgb}, {sidebar_alpha:.3});
    border-right: 1px solid {border};
    color: {fg};
}}

.typer-info-panel {{
    background-color: rgba({sidebar_rgb}, {sidebar_alpha:.3});
    border-left: 1px solid {border};
    color: {fg};
}}

.typer-surface {{
    background-color: rgba({surface_rgb}, {alpha:.3});
    color: {fg};
}}

.typer-terminal {{
    background-color: rgba({term_rgb}, {term_alpha:.3});
    border-top: 1px solid {border};
    color: #dce4ee;
    font-family: "IBM Plex Mono", monospace;
    font-size: 12px;
}}

.typer-statusbar {{
    background-color: rgba({chrome_rgb}, {chrome_alpha:.3});
    border-top: 1px solid {border};
    color: {fg_muted};
    font-size: 11px;
}}

.typer-breadcrumb-active {{
    border-bottom: 2px solid {accent};
}}

.typer-row {{
    padding: {row_pad}px 8px;
    border-radius: 4px;
}}

.typer-row:hover {{
    background-color: {hover};
}}

.typer-row:selected,
.typer-row-selected {{
    background-color: alpha({accent}, 0.22);
    color: {fg};
}}

.typer-jump-badge {{
    background-color: rgba({surface_rgb}, 0.96);
    border: 1px solid {accent};
    border-radius: 6px;
    padding: 4px 10px;
    color: {fg};
    font-family: "IBM Plex Mono", monospace;
    font-size: 11.5px;
}}

.typer-muted {{
    color: {fg_muted};
}}

.typer-mono {{
    font-family: "IBM Plex Mono", monospace;
    font-variant-numeric: tabular-nums;
}}

/* Explicitly keep text and icons crisp regardless of window surface alpha */
.typer-window label,
.typer-window image {{
    opacity: 1.0;
}}
"#,
        base_rgb = base_rgb,
        surface_rgb = surface_rgb,
        sidebar_rgb = sidebar_rgb,
        chrome_rgb = chrome_rgb,
        term_rgb = term_rgb,
        alpha = alpha,
        chrome_alpha = chrome_alpha,
        sidebar_alpha = sidebar_alpha,
        term_alpha = term_alpha,
        fg = fg,
        fg_muted = fg_muted,
        border = border,
        hover = hover,
        accent = accent,
        font_family = font_family,
        font_size = gtk_cfg.font_size_px,
        row_pad = row_pad,
    )
}

pub fn apply_theme(provider: &CssProvider, gtk_cfg: &GtkConfig, is_dark: bool, bg_alpha: f64) {
    let css = build_css(gtk_cfg, is_dark, bg_alpha);
    provider.load_from_string(&css);

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(is_dark);
        settings.set_gtk_enable_animations(gtk_cfg.enable_animations);
        if !gtk_cfg.icon_theme_name.is_empty() {
            settings.set_gtk_icon_theme_name(Some(&gtk_cfg.icon_theme_name));
        }
        if !gtk_cfg.cursor_theme_name.is_empty() && gtk_cfg.cursor_theme_name != "default" {
            settings.set_gtk_cursor_theme_name(Some(&gtk_cfg.cursor_theme_name));
        }
    }
}

pub fn install_provider(provider: &CssProvider) {
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
