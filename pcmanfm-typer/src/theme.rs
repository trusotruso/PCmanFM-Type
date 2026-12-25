use gdk4::Display;
use gtk4::CssProvider;

use crate::config::GtkConfig;

/// Generates GTK4 CSS where **only background-color alpha** changes with `bg_alpha`.
/// All Pango labels, icons, thumbnails, and borders stay at full 1.0 opacity.
pub fn build_css(gtk_cfg: &GtkConfig, is_dark: bool, bg_alpha: f64) -> String {
    let alpha = bg_alpha.clamp(0.25, 1.0);
    let chrome_alpha = (alpha + 0.04).min(1.0);
    let sidebar_alpha = (alpha - 0.04).max(0.18);
    let term_alpha = (alpha + 0.08).min(0.96);

    let (base_rgb, surface_rgb, sidebar_rgb, chrome_rgb, term_rgb, fg, fg_muted, border, hover) =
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
        accent = gtk_cfg.accent_hex,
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
