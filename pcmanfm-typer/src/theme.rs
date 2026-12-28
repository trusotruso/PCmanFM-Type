use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use gdk4::Display;
use gtk4::CssProvider;

use crate::app_config::{GtkConfig, ThemeMode};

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

fn extract_import_target(stmt: &str) -> Option<String> {
    let rest = stmt.strip_prefix("@import")?.trim();
    let inner = if let Some(u) = rest.strip_prefix("url(") {
        u.trim_end_matches(')').trim()
    } else {
        rest
    };
    let unquoted = inner.trim_matches(|c| c == '"' || c == '\'' || c == ' ');
    if unquoted.is_empty() || unquoted.starts_with("http://") || unquoted.starts_with("https://") {
        None
    } else {
        Some(unquoted.to_string())
    }
}

fn load_css_file_recursive(
    path: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    into: &mut HashMap<String, String>,
) {
    if depth > 8 {
        return;
    }
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !visited.insert(canonical) {
        return;
    }
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let cleaned = strip_css_comments(&raw);
    let parent = path.parent().unwrap_or_else(|| Path::new("/"));

    for stmt in cleaned.split(';') {
        let trimmed = stmt.trim();
        if let Some(target) = extract_import_target(trimmed) {
            let import_path = if Path::new(&target).is_absolute() {
                PathBuf::from(&target)
            } else {
                parent.join(&target)
            };
            load_css_file_recursive(&import_path, depth + 1, visited, into);
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("@define-color") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let value = parts.collect::<Vec<_>>().join(" ");
        if !value.is_empty() {
            into.insert(name.to_lowercase(), value);
        }
    }
}

fn resolve_color_refs(map: &mut HashMap<String, String>) {
    let snapshot = map.clone();
    for val in map.values_mut() {
        let mut cur = val.clone();
        for _ in 0..8 {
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
}

fn theme_search_dirs(theme_name: &str) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(data) = dirs::data_dir() {
        roots.push(data.join("themes").join(theme_name));
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".themes").join(theme_name));
    }
    roots.push(PathBuf::from("/usr/local/share/themes").join(theme_name));
    roots.push(PathBuf::from("/usr/share/themes").join(theme_name));
    roots
}

fn load_system_gtk_colors(theme_name: &str, is_dark: bool) -> HashMap<String, String> {
    let mut defs = HashMap::new();
    let mut visited = HashSet::new();

    // 1. Installed system theme CSS (GTK3 then GTK4, dark variant preferred when dark)
    if !theme_name.is_empty() {
        for base in theme_search_dirs(theme_name) {
            for ver in ["gtk-3.0", "gtk-4.0"] {
                let candidates = if is_dark {
                    vec![base.join(ver).join("gtk-dark.css"), base.join(ver).join("gtk.css")]
                } else {
                    vec![base.join(ver).join("gtk.css")]
                };
                for p in candidates {
                    if p.exists() {
                        load_css_file_recursive(&p, 0, &mut visited, &mut defs);
                        break;
                    }
                }
            }
        }
    }

    // 2. User theme/colors in ~/.config/gtk-3.0 and ~/.config/gtk-4.0 (following @import)
    if let Some(cfg_dir) = dirs::config_dir() {
        for p in [
            cfg_dir.join("gtk-3.0").join("colors.css"),
            cfg_dir.join("gtk-3.0").join("gtk.css"),
            cfg_dir.join("gtk-4.0").join("colors.css"),
            cfg_dir.join("gtk-4.0").join("gtk.css"),
        ] {
            if p.exists() {
                load_css_file_recursive(&p, 0, &mut visited, &mut defs);
            }
        }
    }

    resolve_color_refs(&mut defs);
    defs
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

/// Resolves `(fg, bg)` `gdk4::RGBA` matching the active system GTK theme and `bg_alpha`
/// for the embedded VTE terminal so it obeys both color scheme and background opacity.
pub fn resolve_terminal_colors(
    gtk_cfg: &GtkConfig,
    is_dark: bool,
    bg_alpha: f64,
    live_theme_name: &str,
) -> (Option<gdk4::RGBA>, Option<gdk4::RGBA>) {
    let effective_theme = if !gtk_cfg.theme_name.is_empty() {
        gtk_cfg.theme_name.as_str()
    } else {
        live_theme_name
    };
    let defs = load_system_gtk_colors(effective_theme, is_dark);
    let alpha = bg_alpha.clamp(0.25, 1.0) as f32;

    let fg = pick_hex(
        &defs,
        &["view_fg_color", "theme_text_color", "window_fg_color", "theme_fg_color"],
    )
    .and_then(|hex| gdk4::RGBA::parse(&hex).ok());

    let bg = pick_rgb(&defs, &["view_bg_color", "theme_base_color", "window_bg_color", "theme_bg_color"])
        .and_then(|rgb| gdk4::RGBA::parse(&format!("rgba({}, {:.3})", rgb, alpha)).ok());

    (fg, bg)
}

/// Generates GTK4 CSS driven by the active system GTK theme (`@define-color` from
/// system theme + `~/.config/gtk-{3,4}.0/{colors,gtk}.css` + XDG Portal accent),
/// keeping icons and text 100% opaque while applying configurable background alpha.
pub fn build_css(
    gtk_cfg: &GtkConfig,
    is_dark: bool,
    bg_alpha: f64,
    live_theme_name: &str,
    portal_accent: Option<&str>,
) -> String {
    let alpha = bg_alpha.clamp(0.25, 1.0);
    let chrome_alpha = (alpha + 0.04).min(1.0);
    let sidebar_alpha = (alpha - 0.03).max(0.20);

    let effective_theme = if !gtk_cfg.theme_name.is_empty() {
        gtk_cfg.theme_name.as_str()
    } else {
        live_theme_name
    };
    let defs = load_system_gtk_colors(effective_theme, is_dark);

    let base_rgb = pick_rgb(&defs, &["window_bg_color", "theme_bg_color"]);
    let surface_rgb = pick_rgb(&defs, &["view_bg_color", "theme_base_color", "card_bg_color"]);
    let chrome_rgb = pick_rgb(&defs, &["headerbar_bg_color", "window_bg_color", "theme_bg_color"]);
    let sidebar_rgb = pick_rgb(
        &defs,
        &["sidebar_bg_color", "secondary_sidebar_bg_color", "view_bg_color", "theme_base_color"],
    );
    let fg_hex = pick_hex(&defs, &["window_fg_color", "theme_fg_color", "view_fg_color", "theme_text_color"]);

    let accent = pick_hex(
        &defs,
        &["accent_bg_color", "accent_color", "theme_selected_bg_color"],
    )
    .or_else(|| {
        if !gtk_cfg.accent_hex.is_empty() {
            Some(gtk_cfg.accent_hex.clone())
        } else {
            None
        }
    })
    .or_else(|| portal_accent.map(|s| s.to_string()))
    .unwrap_or_else(|| "@theme_selected_bg_color".to_string());

    let accent_fg = pick_hex(&defs, &["accent_fg_color", "theme_selected_fg_color"])
        .unwrap_or_else(|| "#111111".to_string());

    let win_bg = base_rgb
        .as_ref()
        .map(|rgb| format!("rgba({}, {:.3})", rgb, alpha))
        .unwrap_or_else(|| format!("alpha(@theme_bg_color, {:.3})", alpha));

    let view_bg = surface_rgb
        .as_ref()
        .map(|rgb| format!("rgba({}, {:.3})", rgb, alpha))
        .unwrap_or_else(|| format!("alpha(@theme_base_color, {:.3})", alpha));

    let chrome_bg = chrome_rgb
        .as_ref()
        .map(|rgb| format!("rgba({}, {:.3})", rgb, chrome_alpha))
        .unwrap_or_else(|| format!("alpha(@theme_bg_color, {:.3})", chrome_alpha));

    let side_bg = sidebar_rgb
        .as_ref()
        .map(|rgb| format!("rgba({}, {:.3})", rgb, sidebar_alpha))
        .unwrap_or_else(|| format!("alpha(@theme_base_color, {:.3})", sidebar_alpha));

    let jump_bg = surface_rgb
        .as_ref()
        .map(|rgb| format!("rgba({}, 0.96)", rgb))
        .unwrap_or_else(|| "alpha(@theme_base_color, 0.96)".to_string());

    let row_pad = if gtk_cfg.compact_density { 2 } else { 3 };

    let font_rule = if !gtk_cfg.font_name.is_empty() && gtk_cfg.font_size_px > 0 {
        let fam = gtk_cfg.font_name.replace('"', "");
        format!(
            "    font-family: \"{}\", sans-serif;\n    font-size: {}px;\n",
            fam, gtk_cfg.font_size_px
        )
    } else {
        String::new()
    };

    let fg_rule = fg_hex
        .as_ref()
        .map(|c| format!("    color: {};\n", c))
        .unwrap_or_default();

    let menu_bg = surface_rgb
        .as_ref()
        .or(base_rgb.as_ref())
        .map(|rgb| format!("rgba({}, {:.3})", rgb, alpha))
        .unwrap_or_else(|| format!("alpha(@theme_base_color, {:.3})", alpha));

    let bg_rules = if alpha < 0.995 || base_rgb.is_some() {
        format!(
            r#"
window.typer-window {{
    background-color: {win_bg};
{fg_rule}{font_rule}}}

.typer-chrome {{
    background-color: {chrome_bg};
    border-bottom: 1px solid @borders;
}}

.typer-menubar {{
    background-color: {chrome_bg};
    border-bottom: 1px solid @borders;
}}

.typer-sidebar {{
    background-color: {side_bg};
    border-right: 1px solid @borders;
}}

.typer-info-panel {{
    background-color: {side_bg};
    border-left: 1px solid @borders;
}}

.typer-surface {{
    background-color: {view_bg};
}}

.typer-statusbar {{
    background-color: {chrome_bg};
    border-top: 1px solid @borders;
    font-size: 11px;
}}

/* Let Preferences / Properties / Connect / Error dialogs obey background opacity & colors */
window.typer-window headerbar,
window.typer-window .titlebar {{
    background-color: {chrome_bg};
    background-image: none;
    border-bottom: 1px solid @borders;
}}

window.typer-window notebook,
window.typer-window notebook > stack,
window.typer-window notebook > stack > box,
window.typer-window notebook > header,
window.typer-window notebook > header > tabs,
window.typer-window scrolledwindow,
window.typer-window viewport {{
    background-color: transparent;
    background-image: none;
}}

window.typer-window textview,
window.typer-window textview > text {{
    background-color: {view_bg};
    background-image: none;
{fg_rule}}}
"#,
            win_bg = win_bg,
            chrome_bg = chrome_bg,
            side_bg = side_bg,
            view_bg = view_bg,
            fg_rule = fg_rule,
            font_rule = font_rule,
        )
    } else {
        format!(
            r#"
window.typer-window {{
{fg_rule}{font_rule}}}

.typer-chrome {{
    border-bottom: 1px solid @borders;
}}

.typer-menubar {{
    border-bottom: 1px solid @borders;
}}

.typer-sidebar {{
    background-color: @theme_base_color;
    border-right: 1px solid @borders;
}}

.typer-info-panel {{
    background-color: @theme_base_color;
    border-left: 1px solid @borders;
}}

.typer-surface {{
    background-color: @theme_base_color;
}}

.typer-statusbar {{
    border-top: 1px solid @borders;
    font-size: 11px;
}}
"#,
            fg_rule = fg_rule,
            font_rule = font_rule,
        )
    };

    format!(
        r#"
{bg_rules}

/* Balanced PCManFM chrome & sidebar density */
menubar.typer-menubar {{
    min-height: 25px;
}}

menubar.typer-menubar > item {{
    padding: 2px 7px;
    min-height: 22px;
}}

.typer-chrome {{
    min-height: 30px;
}}

.typer-chrome button,
.typer-chrome button.image-button,
.typer-chrome .linked > button {{
    min-height: 24px;
    min-width: 24px;
    padding: 2px 6px;
}}

.typer-sidebar dropdown > button {{
    min-height: 24px;
    padding: 2px 7px;
}}

.typer-sidebar button.flat {{
    min-height: 23px;
    padding: 2px 6px;
}}

/* Crisp rectangular menus & dropdowns: zero shadow/margin so compositor blur never leaks outside */
popover,
popover.background,
popover.menu,
popover.typer-context-menu,
popover.typer-context-menu.background,
menubar popover,
dropdown popover {{
    background-color: transparent;
    background-image: none;
    border-radius: 0px;
    margin: 0px;
    padding: 0px;
    box-shadow: none;
}}

popover > arrow,
popover.typer-context-menu > arrow {{
    background: none;
    border: none;
    margin: 0px;
    padding: 0px;
}}

popover > contents,
popover.background > contents,
popover.menu > contents,
popover.typer-context-menu > contents,
popover.typer-context-menu.background > contents,
menubar popover > contents,
dropdown popover > contents {{
    background-color: {menu_bg};
    background-image: none;
    border: 1px solid @borders;
    border-radius: 0px;
    margin: 0px;
    padding: 3px;
    box-shadow: none;
}}

popover > contents scrolledwindow,
popover > contents viewport,
popover > contents listview,
popover > contents stack,
dropdown popover listview {{
    background-color: transparent;
    background-image: none;
    border-radius: 0px;
    box-shadow: none;
}}

popover.typer-context-menu button,
popover.typer-context-menu button.flat,
popover.menu modelbutton,
dropdown popover listview > row {{
    min-height: 24px;
    padding: 2px 10px;
    border-radius: 0px;
}}

popover.typer-context-menu button.flat:hover,
popover.menu modelbutton:hover,
dropdown popover listview > row:hover,
dropdown popover listview > row:selected {{
    background-color: alpha({accent}, 0.24);
}}

.typer-tabbar {{
    border-bottom: 1px solid @borders;
}}

.typer-tabbar button.flat {{
    min-height: 22px;
    padding: 1px 6px;
}}

.typer-tab-active {{
    background-color: alpha({accent}, 0.18);
    border-bottom: 2px solid {accent};
}}

.typer-breadcrumb button.flat {{
    min-height: 22px;
    padding: 1px 6px;
}}

.typer-breadcrumb entry {{
    min-height: 24px;
    padding: 1px 6px;
}}

.typer-crumb-current {{
    background-color: {accent};
    color: {accent_fg};
    border-radius: 3px;
    font-weight: 600;
}}

.typer-col-header {{
    border-bottom: 1px solid @borders;
    font-size: 11.5px;
    font-weight: 600;
}}

.typer-terminal {{
    background-color: {view_bg};
    border-top: 1px solid @borders;
{fg_rule}    font-family: monospace;
    font-size: 12px;
}}

.typer-terminal scrolledwindow,
.typer-terminal viewport,
.typer-terminal textview,
.typer-terminal textview > text {{
    background-color: transparent;
    background-image: none;
{fg_rule}}}

.typer-terminal entry {{
    background-color: {chrome_bg};
    background-image: none;
{fg_rule}    border: 1px solid @borders;
    border-radius: 2px;
}}

.typer-row {{
    padding: {row_pad}px 5px;
    border-radius: 3px;
    background-color: transparent;
    transition: background-color 140ms ease, color 120ms ease;
}}

.typer-icon-cell {{
    padding: 5px 4px;
    border-radius: 4px;
    background-color: transparent;
}}

.typer-window flowboxchild {{
    padding: 2px;
    margin: 0px;
    border-radius: 5px;
    background-color: transparent;
    transition: background-color 140ms ease, outline-color 140ms ease, box-shadow 140ms ease;
}}

.typer-window list.typer-list > row {{
    padding: 1px 4px;
    margin: 0px;
    min-height: 24px;
    border-radius: 4px;
    background-color: transparent;
    transition: background-color 140ms ease;
}}

.typer-window button {{
    transition: background-color 130ms ease, border-color 130ms ease, color 120ms ease, opacity 130ms ease;
}}

.typer-window flowboxchild:hover,
.typer-window list.typer-list > row:hover {{
    background-color: alpha(@theme_fg_color, 0.07);
}}

.typer-window flowboxchild:hover .typer-icon-cell,
.typer-window flowboxchild:selected .typer-icon-cell,
.typer-window flowboxchild:hover .typer-row,
.typer-window flowboxchild:selected .typer-row,
.typer-window list.typer-list > row:hover .typer-row,
.typer-window list.typer-list > row:selected .typer-row {{
    background-color: transparent;
}}

.typer-window flowboxchild:active,
.typer-window list.typer-list > row:active {{
    background-color: alpha({accent}, 0.16);
}}

.typer-row:selected,
.typer-row-selected,
.typer-window flowboxchild:selected,
.typer-window list.typer-list > row:selected {{
    background-color: alpha({accent}, 0.24);
}}

.typer-drop-hover {{
    background-color: alpha({accent}, 0.30);
    outline: 1px solid {accent};
}}

.typer-rubberband {{
    background-color: alpha({accent}, 0.16);
    border: 1px solid {accent};
    border-radius: 0px;
}}

.typer-home-title {{
    font-size: 18px;
    font-weight: 700;
}}

.typer-home-section {{
    font-size: 11.5px;
    font-weight: 600;
    opacity: 0.80;
}}

.typer-home-card {{
    background-color: alpha(@theme_fg_color, 0.04);
    border: 1px solid alpha(@borders, 0.70);
    border-radius: 4px;
    padding: 6px 8px;
    transition: background-color 140ms ease, border-color 140ms ease;
}}

.typer-home-card:hover {{
    background-color: alpha({accent}, 0.14);
    border-color: alpha({accent}, 0.55);
}}

.typer-home-file-row {{
    border-radius: 3px;
    padding: 1px 2px;
    transition: background-color 130ms ease;
}}

.typer-home-file-row:hover {{
    background-color: alpha(@theme_fg_color, 0.05);
}}

.typer-usage-track {{
    background-color: alpha(@theme_fg_color, 0.12);
    min-height: 4px;
    border-radius: 2px;
    margin: 2px 6px 2px 6px;
}}

.typer-usage-fill {{
    background-color: {accent};
    min-height: 4px;
    border-radius: 2px;
    transition: background-color 160ms ease;
}}

.typer-sidebar-compact button.flat {{
    padding: 4px;
    min-width: 34px;
    min-height: 30px;
}}

.typer-sidebar-compact button.flat:hover {{
    background-color: alpha(@theme_fg_color, 0.08);
}}

.typer-jump-badge {{
    background-color: {jump_bg};
    border: 1px solid {accent};
    border-radius: 4px;
    padding: 4px 10px;
    font-family: monospace;
    font-size: 11.5px;
    transition: opacity 120ms ease;
}}

.typer-muted {{
    opacity: 0.72;
}}

.typer-mono {{
    font-family: monospace;
    font-variant-numeric: tabular-nums;
}}

/* Keep text and icons crisp when background alpha is lowered */
.typer-window label,
.typer-window image {{
    opacity: 1.0;
}}
.typer-window .typer-muted {{
    opacity: 0.72;
}}
"#,
        bg_rules = bg_rules,
        view_bg = view_bg,
        chrome_bg = chrome_bg,
        fg_rule = fg_rule,
        menu_bg = menu_bg,
        accent = accent,
        accent_fg = accent_fg,
        row_pad = row_pad,
        jump_bg = jump_bg,
    )
}

pub fn apply_theme(
    provider: &CssProvider,
    gtk_cfg: &GtkConfig,
    theme_mode: ThemeMode,
    is_dark: bool,
    bg_alpha: f64,
    portal_accent: Option<&str>,
) {
    let mut live_theme_name = String::new();
    if let Some(settings) = gtk4::Settings::default() {
        // Avoid triggering GTK 4.20+ deprecation warning when following system color scheme
        if theme_mode != ThemeMode::System {
            #[allow(deprecated)]
            settings.set_gtk_application_prefer_dark_theme(is_dark);
        }
        settings.set_gtk_enable_animations(gtk_cfg.enable_animations);
        if !gtk_cfg.theme_name.is_empty() {
            settings.set_gtk_theme_name(Some(&gtk_cfg.theme_name));
        }
        if let Some(tn) = settings.gtk_theme_name() {
            live_theme_name = tn.to_string();
        }
        if !gtk_cfg.icon_theme_name.is_empty() {
            settings.set_gtk_icon_theme_name(Some(&gtk_cfg.icon_theme_name));
        }
        if !gtk_cfg.cursor_theme_name.is_empty() && gtk_cfg.cursor_theme_name != "default" {
            settings.set_gtk_cursor_theme_name(Some(&gtk_cfg.cursor_theme_name));
        }
    }

    let css = build_css(gtk_cfg, is_dark, bg_alpha, &live_theme_name, portal_accent);
    provider.load_from_string(&css);
}

pub fn install_provider(provider: &CssProvider) {
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
}
