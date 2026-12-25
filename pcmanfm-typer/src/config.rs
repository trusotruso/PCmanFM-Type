use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, TypeRError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Icons,
    Compact,
    Details,
}

impl Default for ViewMode {
    fn default() -> Self {
        Self::Details
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolbarStyle {
    Icons,
    BothHoriz,
    Text,
}

impl Default for ToolbarStyle {
    fn default() -> Self {
        Self::Icons
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub bg_alpha: f64,
    pub show_hidden: bool,
    pub dirs_first: bool,
    pub default_view: ViewMode,
    pub theme_mode: ThemeMode,
    pub show_sidebar: bool,
    pub show_info_panel: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            bg_alpha: 0.88,
            show_hidden: false,
            dirs_first: true,
            default_view: ViewMode::Details,
            theme_mode: ThemeMode::System,
            show_sidebar: true,
            show_info_panel: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("pcmanfm-typer").join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| TypeRError::io(parent, e))?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| TypeRError::Config(e.to_string()))?;
        fs::write(&path, body).map_err(|e| TypeRError::io(&path, e))
    }
}

#[derive(Debug, Clone)]
pub struct GtkConfig {
    pub source_path: Option<PathBuf>,
    pub theme_name: String,
    pub prefer_dark_theme: Option<bool>,
    pub font_name: String,
    pub font_size_px: u8,
    pub icon_theme_name: String,
    pub cursor_theme_name: String,
    pub enable_animations: bool,
    pub toolbar_style: ToolbarStyle,
    pub compact_density: bool,
    pub accent_hex: String,
    pub raw_ini: String,
}

impl Default for GtkConfig {
    fn default() -> Self {
        Self {
            source_path: None,
            theme_name: "Adwaita".to_string(),
            prefer_dark_theme: None,
            font_name: "system-ui".to_string(),
            font_size_px: 13,
            icon_theme_name: "Papirus".to_string(),
            cursor_theme_name: "default".to_string(),
            enable_animations: true,
            toolbar_style: ToolbarStyle::Icons,
            compact_density: false,
            accent_hex: "#3584e4".to_string(),
            raw_ini: default_gtk_ini().to_string(),
        }
    }
}

pub fn default_gtk_ini() -> &'static str {
    "[Settings]\n\
gtk-theme-name=Adwaita\n\
gtk-application-prefer-dark-theme=auto\n\
gtk-font-name=system-ui 13\n\
gtk-icon-theme-name=Papirus\n\
gtk-cursor-theme-name=Bibata-Modern-Classic\n\
gtk-enable-animations=true\n\
gtk-toolbar-style=GTK_TOOLBAR_ICONS\n\
gtk-xft-antialias=1\n"
}

impl GtkConfig {
    /// Reads `$XDG_CONFIG_HOME/gtk-4.0/settings.ini`, falling back to `gtk-3.0/settings.ini`
    /// and then `GTK_THEME` environment variable.
    pub fn load_system() -> Self {
        let mut candidates = Vec::new();
        if let Some(cfg_dir) = dirs::config_dir() {
            candidates.push(cfg_dir.join("gtk-4.0").join("settings.ini"));
            candidates.push(cfg_dir.join("gtk-3.0").join("settings.ini"));
        }

        for path in candidates {
            if let Ok(raw) = fs::read_to_string(&path) {
                let mut cfg = Self::parse_ini(&raw);
                cfg.source_path = Some(path);
                return cfg;
            }
        }

        let mut fallback = Self::default();
        if let Ok(env_theme) = std::env::var("GTK_THEME") {
            let trimmed = env_theme.split(':').next().unwrap_or(&env_theme).trim();
            if !trimmed.is_empty() {
                fallback.theme_name = trimmed.to_string();
                fallback.accent_hex = accent_for_theme(trimmed).to_string();
                if env_theme.to_lowercase().contains("dark") {
                    fallback.prefer_dark_theme = Some(true);
                }
            }
        }
        fallback
    }

    pub fn parse_ini(raw: &str) -> Self {
        let mut kv: HashMap<String, String> = HashMap::new();
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with(';') || t.starts_with('[') {
                continue;
            }
            if let Some((k, v)) = t.split_once('=') {
                kv.insert(k.trim().to_lowercase(), v.trim().to_string());
            }
        }

        let theme_name = kv
            .get("gtk-theme-name")
            .cloned()
            .unwrap_or_else(|| "Adwaita".to_string());

        let prefer_dark_theme = match kv
            .get("gtk-application-prefer-dark-theme")
            .map(|s| s.to_lowercase())
            .as_deref()
        {
            Some("1") | Some("true") | Some("yes") => Some(true),
            Some("0") | Some("false") | Some("no") => Some(false),
            Some("auto") | None => {
                if theme_name.to_lowercase().contains("dark") {
                    Some(true)
                } else {
                    None
                }
            }
            _ => None,
        };

        let font_spec = kv
            .get("gtk-font-name")
            .cloned()
            .unwrap_or_else(|| "system-ui 13".to_string());
        let (font_name, font_size_px) = parse_font_spec(&font_spec);

        let enable_animations = !matches!(
            kv.get("gtk-enable-animations")
                .map(|s| s.to_lowercase())
                .as_deref(),
            Some("0") | Some("false") | Some("no")
        );

        let toolbar_style = match kv
            .get("gtk-toolbar-style")
            .map(|s| s.to_lowercase())
            .as_deref()
        {
            Some(v) if v.contains("both") => ToolbarStyle::BothHoriz,
            Some(v) if v.contains("text") => ToolbarStyle::Text,
            _ => ToolbarStyle::Icons,
        };

        let compact_density = matches!(
            kv.get("gtk-compact-mode").map(|s| s.to_lowercase()).as_deref(),
            Some("1") | Some("true") | Some("yes")
        ) || theme_name.to_lowercase().contains("compact");

        let accent_hex = kv
            .get("gtk-accent-color")
            .cloned()
            .unwrap_or_else(|| accent_for_theme(&theme_name).to_string());

        Self {
            source_path: None,
            theme_name,
            prefer_dark_theme,
            font_name,
            font_size_px,
            icon_theme_name: kv
                .get("gtk-icon-theme-name")
                .cloned()
                .unwrap_or_else(|| "Papirus".to_string()),
            cursor_theme_name: kv
                .get("gtk-cursor-theme-name")
                .cloned()
                .unwrap_or_else(|| "default".to_string()),
            enable_animations,
            toolbar_style,
            compact_density,
            accent_hex,
            raw_ini: raw.to_string(),
        }
    }

    pub fn save_to_disk(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| TypeRError::io(parent, e))?;
        }
        fs::write(path, &self.raw_ini).map_err(|e| TypeRError::io(path, e))
    }

    pub fn resolve_is_dark(&self, mode: ThemeMode, system_dark: bool) -> bool {
        match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => self.prefer_dark_theme.unwrap_or(system_dark),
        }
    }
}

fn parse_font_spec(spec: &str) -> (String, u8) {
    let parts: Vec<&str> = spec.split_whitespace().collect();
    if parts.len() >= 2 {
        if let Ok(size) = parts[parts.len() - 1].parse::<f32>() {
            let clamped = size.round().clamp(10.0, 18.0) as u8;
            let name = parts[..parts.len() - 1].join(" ");
            return (
                if name.is_empty() {
                    "system-ui".to_string()
                } else {
                    name
                },
                clamped,
            );
        }
    }
    (spec.trim().to_string(), 13)
}

fn accent_for_theme(name: &str) -> &'static str {
    let low = name.to_lowercase();
    if low.contains("breeze") {
        "#3daee9"
    } else if low.contains("nord") {
        "#5e81ac"
    } else if low.contains("gruvbox") {
        "#d79921"
    } else if low.contains("catppuccin") {
        "#89b4fa"
    } else if low.contains("yaru") || low.contains("mint") {
        "#e95420"
    } else if low.contains("dracula") {
        "#bd93f9"
    } else {
        "#3584e4"
    }
}

/// Checks Freedesktop portal `color-scheme` over D-Bus without blocking UI startup.
/// Returns `true` when system prefers dark (portal value `1`).
pub fn query_system_prefers_dark() -> bool {
    if let Ok(conn) = zbus::blocking::Connection::session() {
        let reply = conn.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "color-scheme"),
        );
        if let Ok(msg) = reply {
            if let Ok(variant) = msg.body().deserialize::<zbus::zvariant::OwnedValue>() {
                if let Ok(val) = u32::try_from(variant) {
                    return val == 1;
                }
            }
        }
    }
    std::env::var("GTK_THEME")
        .map(|t| t.to_lowercase().contains("dark"))
        .unwrap_or(false)
}
