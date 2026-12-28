//! Direct Rust translation of upstream `lxde/pcmanfm` `src/app-config.h` and `src/app-config.c`
//! (`FmWallpaperMode`, `FmOpenMethod`, `FmDesktopConfig`, `FmAutorunChoice`, `FmAppConfig`,
//! per-folder `.directory` config, and `pcmanfm.conf` load/save),
//! extended with `bg_alpha` (background-only RGBA opacity) and `GtkConfig` (`settings.ini`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Result, TypeRError};

/// Upstream `typedef enum FmWallpaperMode` in `src/app-config.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FmWallpaperMode {
    Color,
    Stretch,
    Fit,
    Center,
    Tile,
    Crop,
    Screen,
}

impl FmWallpaperMode {
    /// Upstream `fm_app_wallpaper_get_mode_by_name()`.
    pub fn by_name(name: &str) -> Self {
        match name.trim().to_lowercase().as_str() {
            "color" => Self::Color,
            "stretch" => Self::Stretch,
            "center" => Self::Center,
            "tile" => Self::Tile,
            "crop" => Self::Crop,
            "screen" => Self::Screen,
            _ => Self::Fit,
        }
    }

    /// Upstream `fm_app_wallpaper_get_mode_name()`.
    pub fn as_name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Stretch => "stretch",
            Self::Fit => "fit",
            Self::Center => "center",
            Self::Tile => "tile",
            Self::Crop => "crop",
            Self::Screen => "screen",
        }
    }
}

/// Upstream `typedef enum FmOpenMethod` in `src/app-config.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FmOpenMethod {
    CurrentTab = 0,
    NewTab = 1,
    NewWindow = 2,
    LastActiveWindow = 3,
}

impl FmOpenMethod {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::NewTab,
            2 => Self::NewWindow,
            3 => Self::LastActiveWindow,
            _ => Self::CurrentTab,
        }
    }
}

/// Upstream `FmSidePaneMode` + `FM_SP_HIDE` flag (`0x20`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FmSidePaneMode {
    Places,
    DirTree,
    Remote,
}

impl FmSidePaneMode {
    pub fn as_conf_str(self) -> &'static str {
        match self {
            Self::Places => "places",
            Self::DirTree => "dirtree",
            Self::Remote => "remote",
        }
    }

    pub fn parse_with_hidden(raw: &str) -> (Self, bool) {
        let mut hidden = false;
        let mut mode = Self::Places;
        for token in raw.split(';').map(|s| s.trim().to_lowercase()) {
            match token.as_str() {
                "hidden" => hidden = true,
                "dirtree" | "dir_tree" => mode = Self::DirTree,
                "remote" => mode = Self::Remote,
                "places" => mode = Self::Places,
                _ => {}
            }
        }
        (mode, hidden)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Icons,
    Compact,
    Details,
}

impl ViewMode {
    pub fn as_conf_str(self) -> &'static str {
        match self {
            Self::Icons => "icon",
            Self::Compact => "compact",
            Self::Details => "list",
        }
    }

    pub fn from_conf_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "icon" | "icons" | "thumbnail" => Self::Icons,
            "compact" => Self::Compact,
            _ => Self::Details,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_conf_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_conf_str(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFormat {
    Iso,
    Relative,
}

impl DateFormat {
    pub fn as_conf_str(self) -> &'static str {
        match self {
            Self::Iso => "iso",
            Self::Relative => "relative",
        }
    }

    pub fn from_conf_str(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "relative" => Self::Relative,
            _ => Self::Iso,
        }
    }
}

/// Snapshot of live display/behavior settings passed to panes and panels.
#[derive(Debug, Clone, Copy)]
pub struct PanePrefs {
    pub single_click_open: bool,
    pub remember_view_props: bool,
    pub expandable_folders: bool,
    pub natural_sort: bool,
    pub case_sensitive_sort: bool,
    pub icon_size_px: u32,
    pub compact_icon_size_px: u32,
    pub show_icon_thumbnails: bool,
    pub show_col_size: bool,
    pub show_col_type: bool,
    pub show_col_modified: bool,
    pub show_col_permissions: bool,
    pub date_format: DateFormat,
    pub use_si_units: bool,
    pub show_home_recent_dirs: bool,
    pub show_home_recent_files: bool,
    pub max_recent_files: u32,
}

impl From<&FmAppConfig> for PanePrefs {
    fn from(c: &FmAppConfig) -> Self {
        Self {
            single_click_open: c.single_click_open,
            remember_view_props: c.remember_view_props,
            expandable_folders: c.expandable_folders,
            natural_sort: c.natural_sort,
            case_sensitive_sort: c.case_sensitive_sort,
            icon_size_px: c.icon_size_px,
            compact_icon_size_px: c.compact_icon_size_px,
            show_icon_thumbnails: c.show_icon_thumbnails,
            show_col_size: c.show_col_size,
            show_col_type: c.show_col_type,
            show_col_modified: c.show_col_modified,
            show_col_permissions: c.show_col_permissions,
            date_format: c.date_format,
            use_si_units: c.use_si_units,
            show_home_recent_dirs: c.show_home_recent_dirs,
            show_home_recent_files: c.show_home_recent_files,
            max_recent_files: c.max_recent_files,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarStyle {
    Icons,
    BothHoriz,
    Text,
}

/// Upstream `typedef struct FmAutorunChoice` in `src/app-config.h`.
#[derive(Debug, Clone)]
pub struct FmAutorunChoice {
    pub last_used: Option<String>,
    pub dont_ask: bool,
}

/// Upstream `typedef struct FmDesktopConfig` in `src/app-config.h`.
#[derive(Debug, Clone)]
pub struct FmDesktopConfig {
    pub wallpaper_mode: FmWallpaperMode,
    pub wallpaper: String,
    #[allow(dead_code)]
    pub wallpapers: Vec<String>,
    pub wallpaper_common: bool,
    pub desktop_bg: String,
    pub desktop_fg: String,
    pub desktop_shadow: String,
    pub desktop_font: String,
    #[allow(dead_code)]
    pub folder: Option<String>,
    pub show_wm_menu: bool,
    pub show_documents: bool,
    pub show_trash: bool,
    pub show_mounts: bool,
}

impl Default for FmDesktopConfig {
    fn default() -> Self {
        Self {
            wallpaper_mode: FmWallpaperMode::Fit,
            wallpaper: String::new(),
            wallpapers: Vec::new(),
            wallpaper_common: true,
            desktop_bg: "#1b1f24".to_string(),
            desktop_fg: "#ffffff".to_string(),
            desktop_shadow: "#000000".to_string(),
            desktop_font: String::new(),
            folder: None,
            show_wm_menu: false,
            show_documents: false,
            show_trash: true,
            show_mounts: false,
        }
    }
}

/// Upstream anonymous `tb` struct in `struct _FmAppConfig`.
#[derive(Debug, Clone)]
pub struct FmToolbarConfig {
    pub visible: bool,
    pub new_win: bool,
    pub new_tab: bool,
    pub nav: bool,
    pub home: bool,
}

impl Default for FmToolbarConfig {
    fn default() -> Self {
        Self {
            visible: true,
            new_win: false,
            new_tab: true,
            nav: true,
            home: true,
        }
    }
}

impl FmToolbarConfig {
    pub fn parse(raw: &str) -> Self {
        let mut tb = Self {
            visible: true,
            new_win: false,
            new_tab: false,
            nav: false,
            home: false,
        };
        for tok in raw.split(';').map(|s| s.trim().to_lowercase()) {
            match tok.as_str() {
                "hidden" => tb.visible = false,
                "newwin" => tb.new_win = true,
                "newtab" => tb.new_tab = true,
                "navigation" => tb.nav = true,
                "home" => tb.home = true,
                _ => {}
            }
        }
        tb
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        if !self.visible {
            out.push_str("hidden;");
        }
        if self.new_win {
            out.push_str("newwin;");
        }
        if self.new_tab {
            out.push_str("newtab;");
        }
        if self.nav {
            out.push_str("navigation;");
        }
        if self.home {
            out.push_str("home;");
        }
        out
    }
}

/// Per-folder config read from `.directory` `[File Manager]` (upstream `fm_folder_config_open`).
#[derive(Debug, Clone, Default)]
pub struct FmFolderConfig {
    pub view_mode: Option<ViewMode>,
    pub show_hidden: Option<bool>,
    pub sort_by: Option<String>,
    pub sort_type: Option<String>,
}

/// Direct translation of `struct _FmAppConfig` (`src/app-config.h`).
#[derive(Debug, Clone)]
pub struct FmAppConfig {
    // [config]
    pub bm_open_method: FmOpenMethod,
    pub home_path: Option<String>,

    // [volume]
    pub mount_on_startup: bool,
    pub mount_removable: bool,
    pub autorun: bool,
    pub autorun_choices: HashMap<String, FmAutorunChoice>,

    // [ui]
    pub always_show_tabs: bool,
    pub max_tab_chars: u32,
    pub win_width: i32,
    pub win_height: i32,
    pub maximized: bool,
    pub splitter_pos: i32,
    pub media_in_new_tab: bool,
    pub desktop_folder_new_win: bool,
    pub change_tab_on_drop: bool,
    pub close_on_unmount: bool,
    pub focus_previous: bool,
    pub side_pane_mode: FmSidePaneMode,
    pub show_side_pane: bool,
    pub view_mode: ViewMode,
    pub show_hidden: bool,
    pub dirs_first: bool,
    pub sort_by: String,
    pub sort_type: String,
    pub columns: Vec<String>,
    pub show_statusbar: bool,
    pub pathbar_mode_buttons: bool,
    pub tb: FmToolbarConfig,

    // [desktop]
    pub desktop_section: FmDesktopConfig,

    // TypeR / Dolphin extensions (persisted under [ui] / [typer])
    pub show_info_panel: bool,
    pub bg_alpha: f64,
    pub theme_mode: ThemeMode,

    // Behavior (Dolphin)
    pub single_click_open: bool,
    pub remember_view_props: bool,
    pub expandable_folders: bool,
    pub start_on_home: bool,
    pub natural_sort: bool,
    pub case_sensitive_sort: bool,

    // Display & Columns (Dolphin)
    pub icon_size_px: u32,
    pub compact_icon_size_px: u32,
    pub show_icon_thumbnails: bool,
    pub show_col_size: bool,
    pub show_col_type: bool,
    pub show_col_modified: bool,
    pub show_col_permissions: bool,
    pub date_format: DateFormat,
    pub use_si_units: bool,
    pub show_full_path_in_title: bool,
    pub preview_images_in_info: bool,
    pub preview_text_in_info: bool,

    // Layout, Panels & Home (Dolphin)
    pub sidebar_compact_default: bool,
    pub sidebar_auto_collapse_width: i32,
    pub info_auto_hide_width: i32,
    pub terminal_height_px: i32,
    pub show_trash_count_in_sidebar: bool,
    pub show_home_recent_dirs: bool,
    pub show_home_recent_files: bool,
    pub max_recent_files: u32,

    // Confirmations (Dolphin)
    pub confirm_trash: bool,
    pub confirm_delete: bool,
    pub confirm_close_multi_tabs: bool,
}

impl Default for FmAppConfig {
    /// Mirrors upstream `fm_app_config_init()` with modern default window dimensions and bg_alpha.
    fn default() -> Self {
        Self {
            bm_open_method: FmOpenMethod::CurrentTab,
            home_path: None,
            mount_on_startup: true,
            mount_removable: true,
            autorun: true,
            autorun_choices: HashMap::new(),
            always_show_tabs: false,
            max_tab_chars: 32,
            win_width: 1240,
            win_height: 780,
            maximized: false,
            splitter_pos: 220,
            media_in_new_tab: false,
            desktop_folder_new_win: false,
            change_tab_on_drop: true,
            close_on_unmount: true,
            focus_previous: false,
            side_pane_mode: FmSidePaneMode::Places,
            show_side_pane: true,
            view_mode: ViewMode::Details,
            show_hidden: false,
            dirs_first: true,
            sort_by: "name".to_string(),
            sort_type: "ascending".to_string(),
            columns: Vec::new(),
            show_statusbar: true,
            pathbar_mode_buttons: true,
            tb: FmToolbarConfig::default(),
            desktop_section: FmDesktopConfig::default(),
            show_info_panel: false,
            bg_alpha: 0.90,
            theme_mode: ThemeMode::System,
            single_click_open: false,
            remember_view_props: true,
            expandable_folders: true,
            start_on_home: true,
            natural_sort: true,
            case_sensitive_sort: false,
            icon_size_px: 48,
            compact_icon_size_px: 20,
            show_icon_thumbnails: true,
            show_col_size: true,
            show_col_type: true,
            show_col_modified: true,
            show_col_permissions: false,
            date_format: DateFormat::Iso,
            use_si_units: false,
            show_full_path_in_title: false,
            preview_images_in_info: true,
            preview_text_in_info: true,
            sidebar_compact_default: false,
            sidebar_auto_collapse_width: 860,
            info_auto_hide_width: 700,
            terminal_height_px: 185,
            show_trash_count_in_sidebar: true,
            show_home_recent_dirs: true,
            show_home_recent_files: true,
            max_recent_files: 14,
            confirm_trash: false,
            confirm_delete: true,
            confirm_close_multi_tabs: false,
        }
    }
}

impl FmAppConfig {
    pub fn conf_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("pcmanfm").join("default").join("pcmanfm.conf"))
    }

    /// Upstream `fm_app_config_load_from_profile(cfg, "default")`.
    pub fn load_from_profile() -> Self {
        let Some(path) = Self::conf_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::load_from_key_file(&raw)
    }

    /// Upstream `fm_app_config_load_from_key_file()`.
    pub fn load_from_key_file(raw: &str) -> Self {
        let mut cfg = Self::default();
        let sections = parse_ini_sections(raw);

        if let Some(sec) = sections.get("config") {
            if let Some(v) = sec.get("bm_open_method").and_then(|s| s.parse::<u8>().ok()) {
                cfg.bm_open_method = FmOpenMethod::from_u8(v);
            }
            if let Some(v) = sec.get("home_path").filter(|s| !s.is_empty()) {
                cfg.home_path = Some(v.clone());
            }
        }

        if let Some(sec) = sections.get("volume") {
            if let Some(v) = sec.get("mount_on_startup") {
                cfg.mount_on_startup = parse_bool(v);
            }
            if let Some(v) = sec.get("mount_removable") {
                cfg.mount_removable = parse_bool(v);
            }
            if let Some(v) = sec.get("autorun") {
                cfg.autorun = parse_bool(v);
            }
        }

        if let Some(sec) = sections.get("autorun") {
            for (k, v) in sec {
                let (dont_ask, app) = if let Some(rest) = v.strip_prefix('*') {
                    (true, rest)
                } else {
                    (false, v.as_str())
                };
                cfg.autorun_choices.insert(
                    k.clone(),
                    FmAutorunChoice {
                        dont_ask,
                        last_used: if app.is_empty() {
                            None
                        } else {
                            Some(app.to_string())
                        },
                    },
                );
            }
        }

        if let Some(sec) = sections.get("ui") {
            if let Some(v) = sec.get("always_show_tabs") {
                cfg.always_show_tabs = parse_bool(v);
            }
            if let Some(v) = sec.get("max_tab_chars").and_then(|s| s.parse::<u32>().ok()) {
                cfg.max_tab_chars = v.clamp(12, 80);
            }
            if let Some(v) = sec.get("win_width").and_then(|s| s.parse::<i32>().ok()) {
                cfg.win_width = v.max(640);
            }
            if let Some(v) = sec.get("win_height").and_then(|s| s.parse::<i32>().ok()) {
                cfg.win_height = v.max(400);
            }
            if let Some(v) = sec.get("maximized") {
                cfg.maximized = parse_bool(v);
            }
            if let Some(v) = sec.get("splitter_pos").and_then(|s| s.parse::<i32>().ok()) {
                cfg.splitter_pos = v.clamp(140, 480);
            }
            if let Some(v) = sec.get("media_in_new_tab") {
                cfg.media_in_new_tab = parse_bool(v);
            }
            if let Some(v) = sec.get("desktop_folder_new_win") {
                cfg.desktop_folder_new_win = parse_bool(v);
            }
            if let Some(v) = sec.get("change_tab_on_drop") {
                cfg.change_tab_on_drop = parse_bool(v);
            }
            if let Some(v) = sec.get("close_on_unmount") {
                cfg.close_on_unmount = parse_bool(v);
            }
            if let Some(v) = sec.get("focus_previous") {
                cfg.focus_previous = parse_bool(v);
            }
            if let Some(v) = sec.get("side_pane_mode") {
                let (mode, hidden) = FmSidePaneMode::parse_with_hidden(v);
                cfg.side_pane_mode = mode;
                cfg.show_side_pane = !hidden;
            }
            if let Some(v) = sec.get("view_mode") {
                cfg.view_mode = ViewMode::from_conf_str(v);
            }
            if let Some(v) = sec.get("show_hidden") {
                cfg.show_hidden = parse_bool(v);
            }
            if let Some(v) = sec.get("sort") {
                for tok in v.split(';').map(|s| s.trim().to_lowercase()) {
                    match tok.as_str() {
                        "ascending" | "descending" => cfg.sort_type = tok,
                        "nofoldersfirst" => cfg.dirs_first = false,
                        "name" | "mtime" | "size" | "type" | "ext" => cfg.sort_by = tok,
                        _ => {}
                    }
                }
            }
            if let Some(v) = sec.get("columns") {
                cfg.columns = v
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            if let Some(v) = sec.get("toolbar") {
                cfg.tb = FmToolbarConfig::parse(v);
            }
            if let Some(v) = sec.get("show_statusbar") {
                cfg.show_statusbar = parse_bool(v);
            }
            if let Some(v) = sec.get("pathbar_mode_buttons") {
                cfg.pathbar_mode_buttons = parse_bool(v);
            }
            if let Some(v) = sec.get("show_info_panel") {
                cfg.show_info_panel = parse_bool(v);
            }
            if let Some(v) = sec.get("bg_alpha").and_then(|s| s.parse::<f64>().ok()) {
                cfg.bg_alpha = v.clamp(0.25, 1.0);
            }
            if let Some(v) = sec.get("theme_mode") {
                cfg.theme_mode = ThemeMode::from_conf_str(v);
            }
        }

        if let Some(sec) = sections.get("typer") {
            if let Some(v) = sec.get("theme_mode") {
                cfg.theme_mode = ThemeMode::from_conf_str(v);
            }
            if let Some(v) = sec.get("single_click_open") {
                cfg.single_click_open = parse_bool(v);
            }
            if let Some(v) = sec.get("remember_view_props") {
                cfg.remember_view_props = parse_bool(v);
            }
            if let Some(v) = sec.get("expandable_folders") {
                cfg.expandable_folders = parse_bool(v);
            }
            if let Some(v) = sec.get("start_on_home") {
                cfg.start_on_home = parse_bool(v);
            }
            if let Some(v) = sec.get("natural_sort") {
                cfg.natural_sort = parse_bool(v);
            }
            if let Some(v) = sec.get("case_sensitive_sort") {
                cfg.case_sensitive_sort = parse_bool(v);
            }
            if let Some(v) = sec.get("icon_size_px").and_then(|s| s.parse::<u32>().ok()) {
                cfg.icon_size_px = v.clamp(24, 96);
            }
            if let Some(v) = sec
                .get("compact_icon_size_px")
                .and_then(|s| s.parse::<u32>().ok())
            {
                cfg.compact_icon_size_px = v.clamp(16, 48);
            }
            if let Some(v) = sec.get("show_icon_thumbnails") {
                cfg.show_icon_thumbnails = parse_bool(v);
            }
            if let Some(v) = sec.get("show_col_size") {
                cfg.show_col_size = parse_bool(v);
            }
            if let Some(v) = sec.get("show_col_type") {
                cfg.show_col_type = parse_bool(v);
            }
            if let Some(v) = sec.get("show_col_modified") {
                cfg.show_col_modified = parse_bool(v);
            }
            if let Some(v) = sec.get("show_col_permissions") {
                cfg.show_col_permissions = parse_bool(v);
            }
            if let Some(v) = sec.get("date_format") {
                cfg.date_format = DateFormat::from_conf_str(v);
            }
            if let Some(v) = sec.get("use_si_units") {
                cfg.use_si_units = parse_bool(v);
            }
            if let Some(v) = sec.get("show_full_path_in_title") {
                cfg.show_full_path_in_title = parse_bool(v);
            }
            if let Some(v) = sec.get("preview_images_in_info") {
                cfg.preview_images_in_info = parse_bool(v);
            }
            if let Some(v) = sec.get("preview_text_in_info") {
                cfg.preview_text_in_info = parse_bool(v);
            }
            if let Some(v) = sec.get("sidebar_compact_default") {
                cfg.sidebar_compact_default = parse_bool(v);
            }
            if let Some(v) = sec
                .get("sidebar_auto_collapse_width")
                .and_then(|s| s.parse::<i32>().ok())
            {
                cfg.sidebar_auto_collapse_width = if v <= 0 { 0 } else { v.clamp(600, 1400) };
            }
            if let Some(v) = sec
                .get("info_auto_hide_width")
                .and_then(|s| s.parse::<i32>().ok())
            {
                cfg.info_auto_hide_width = if v <= 0 { 0 } else { v.clamp(500, 1300) };
            }
            if let Some(v) = sec
                .get("terminal_height_px")
                .and_then(|s| s.parse::<i32>().ok())
            {
                cfg.terminal_height_px = v.clamp(120, 450);
            }
            if let Some(v) = sec.get("show_trash_count_in_sidebar") {
                cfg.show_trash_count_in_sidebar = parse_bool(v);
            }
            if let Some(v) = sec.get("show_home_recent_dirs") {
                cfg.show_home_recent_dirs = parse_bool(v);
            }
            if let Some(v) = sec.get("show_home_recent_files") {
                cfg.show_home_recent_files = parse_bool(v);
            }
            if let Some(v) = sec
                .get("max_recent_files")
                .and_then(|s| s.parse::<u32>().ok())
            {
                cfg.max_recent_files = v.clamp(5, 30);
            }
            if let Some(v) = sec.get("confirm_trash") {
                cfg.confirm_trash = parse_bool(v);
            }
            if let Some(v) = sec.get("confirm_delete") {
                cfg.confirm_delete = parse_bool(v);
            }
            if let Some(v) = sec.get("confirm_close_multi_tabs") {
                cfg.confirm_close_multi_tabs = parse_bool(v);
            }
        }

        if let Some(sec) = sections.get("desktop") {
            let d = &mut cfg.desktop_section;
            if let Some(v) = sec.get("wallpaper_mode") {
                d.wallpaper_mode = FmWallpaperMode::by_name(v);
            }
            if let Some(v) = sec.get("wallpaper") {
                d.wallpaper = v.clone();
            }
            if let Some(v) = sec.get("wallpaper_common") {
                d.wallpaper_common = parse_bool(v);
            }
            if let Some(v) = sec.get("desktop_bg") {
                d.desktop_bg = v.clone();
            }
            if let Some(v) = sec.get("desktop_fg") {
                d.desktop_fg = v.clone();
            }
            if let Some(v) = sec.get("desktop_shadow") {
                d.desktop_shadow = v.clone();
            }
            if let Some(v) = sec.get("desktop_font") {
                d.desktop_font = v.clone();
            }
            if let Some(v) = sec.get("show_wm_menu") {
                d.show_wm_menu = parse_bool(v);
            }
            if let Some(v) = sec.get("show_documents") {
                d.show_documents = parse_bool(v);
            }
            if let Some(v) = sec.get("show_trash") {
                d.show_trash = parse_bool(v);
            }
            if let Some(v) = sec.get("show_mounts") {
                d.show_mounts = parse_bool(v);
            }
        }

        cfg
    }

    /// Upstream `fm_app_config_save_profile(cfg, "default")`.
    pub fn save_profile(&self) -> Result<()> {
        let Some(path) = Self::conf_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| TypeRError::io(parent, e))?;
        }

        let mut buf = String::with_capacity(1024);
        buf.push_str("[config]\n");
        buf.push_str(&format!("bm_open_method={}\n", self.bm_open_method as u8));
        if let Some(home) = &self.home_path {
            if !home.is_empty() {
                buf.push_str(&format!("home_path={}\n", home));
            }
        }

        buf.push_str("\n[volume]\n");
        buf.push_str(&format!("mount_on_startup={}\n", b_to_i(self.mount_on_startup)));
        buf.push_str(&format!("mount_removable={}\n", b_to_i(self.mount_removable)));
        buf.push_str(&format!("autorun={}\n", b_to_i(self.autorun)));

        if !self.autorun_choices.is_empty() {
            buf.push_str("\n[autorun]\n");
            for (k, choice) in &self.autorun_choices {
                if !choice.dont_ask && choice.last_used.is_none() {
                    continue;
                }
                buf.push_str(&format!(
                    "{}={}{}\n",
                    k,
                    if choice.dont_ask { "*" } else { "" },
                    choice.last_used.as_deref().unwrap_or("")
                ));
            }
        }

        buf.push_str("\n[ui]\n");
        buf.push_str(&format!("always_show_tabs={}\n", b_to_i(self.always_show_tabs)));
        buf.push_str(&format!("max_tab_chars={}\n", self.max_tab_chars));
        buf.push_str(&format!("win_width={}\n", self.win_width));
        buf.push_str(&format!("win_height={}\n", self.win_height));
        if self.maximized {
            buf.push_str("maximized=1\n");
        }
        buf.push_str(&format!("splitter_pos={}\n", self.splitter_pos));
        buf.push_str(&format!("media_in_new_tab={}\n", b_to_i(self.media_in_new_tab)));
        buf.push_str(&format!("desktop_folder_new_win={}\n", b_to_i(self.desktop_folder_new_win)));
        buf.push_str(&format!("change_tab_on_drop={}\n", b_to_i(self.change_tab_on_drop)));
        buf.push_str(&format!("close_on_unmount={}\n", b_to_i(self.close_on_unmount)));
        buf.push_str(&format!("focus_previous={}\n", b_to_i(self.focus_previous)));
        buf.push_str(&format!(
            "side_pane_mode={}{}\n",
            if self.show_side_pane { "" } else { "hidden;" },
            self.side_pane_mode.as_conf_str()
        ));
        buf.push_str(&format!("view_mode={}\n", self.view_mode.as_conf_str()));
        buf.push_str(&format!("show_hidden={}\n", b_to_i(self.show_hidden)));
        let mut sort_tokens = vec![self.sort_by.as_str(), self.sort_type.as_str()];
        if !self.dirs_first {
            sort_tokens.push("nofoldersfirst");
        }
        buf.push_str(&format!("sort={};\n", sort_tokens.join(";")));
        if !self.columns.is_empty() {
            buf.push_str(&format!("columns={};\n", self.columns.join(";")));
        }
        buf.push_str(&format!("toolbar={}\n", self.tb.serialize()));
        buf.push_str(&format!("show_statusbar={}\n", b_to_i(self.show_statusbar)));
        buf.push_str(&format!("pathbar_mode_buttons={}\n", b_to_i(self.pathbar_mode_buttons)));
        buf.push_str(&format!("show_info_panel={}\n", b_to_i(self.show_info_panel)));
        buf.push_str(&format!("bg_alpha={:.2}\n", self.bg_alpha));

        buf.push_str("\n[typer]\n");
        buf.push_str(&format!("theme_mode={}\n", self.theme_mode.as_conf_str()));
        buf.push_str(&format!("single_click_open={}\n", b_to_i(self.single_click_open)));
        buf.push_str(&format!("remember_view_props={}\n", b_to_i(self.remember_view_props)));
        buf.push_str(&format!("expandable_folders={}\n", b_to_i(self.expandable_folders)));
        buf.push_str(&format!("start_on_home={}\n", b_to_i(self.start_on_home)));
        buf.push_str(&format!("natural_sort={}\n", b_to_i(self.natural_sort)));
        buf.push_str(&format!("case_sensitive_sort={}\n", b_to_i(self.case_sensitive_sort)));
        buf.push_str(&format!("icon_size_px={}\n", self.icon_size_px));
        buf.push_str(&format!("compact_icon_size_px={}\n", self.compact_icon_size_px));
        buf.push_str(&format!("show_icon_thumbnails={}\n", b_to_i(self.show_icon_thumbnails)));
        buf.push_str(&format!("show_col_size={}\n", b_to_i(self.show_col_size)));
        buf.push_str(&format!("show_col_type={}\n", b_to_i(self.show_col_type)));
        buf.push_str(&format!("show_col_modified={}\n", b_to_i(self.show_col_modified)));
        buf.push_str(&format!("show_col_permissions={}\n", b_to_i(self.show_col_permissions)));
        buf.push_str(&format!("date_format={}\n", self.date_format.as_conf_str()));
        buf.push_str(&format!("use_si_units={}\n", b_to_i(self.use_si_units)));
        buf.push_str(&format!("show_full_path_in_title={}\n", b_to_i(self.show_full_path_in_title)));
        buf.push_str(&format!("preview_images_in_info={}\n", b_to_i(self.preview_images_in_info)));
        buf.push_str(&format!("preview_text_in_info={}\n", b_to_i(self.preview_text_in_info)));
        buf.push_str(&format!("sidebar_compact_default={}\n", b_to_i(self.sidebar_compact_default)));
        buf.push_str(&format!("sidebar_auto_collapse_width={}\n", self.sidebar_auto_collapse_width));
        buf.push_str(&format!("info_auto_hide_width={}\n", self.info_auto_hide_width));
        buf.push_str(&format!("terminal_height_px={}\n", self.terminal_height_px));
        buf.push_str(&format!("show_trash_count_in_sidebar={}\n", b_to_i(self.show_trash_count_in_sidebar)));
        buf.push_str(&format!("show_home_recent_dirs={}\n", b_to_i(self.show_home_recent_dirs)));
        buf.push_str(&format!("show_home_recent_files={}\n", b_to_i(self.show_home_recent_files)));
        buf.push_str(&format!("max_recent_files={}\n", self.max_recent_files));
        buf.push_str(&format!("confirm_trash={}\n", b_to_i(self.confirm_trash)));
        buf.push_str(&format!("confirm_delete={}\n", b_to_i(self.confirm_delete)));
        buf.push_str(&format!("confirm_close_multi_tabs={}\n", b_to_i(self.confirm_close_multi_tabs)));

        let d = &self.desktop_section;
        buf.push_str("\n[desktop]\n");
        buf.push_str(&format!("wallpaper_mode={}\n", d.wallpaper_mode.as_name()));
        buf.push_str(&format!("wallpaper_common={}\n", b_to_i(d.wallpaper_common)));
        if !d.wallpaper.is_empty() {
            buf.push_str(&format!("wallpaper={}\n", d.wallpaper));
        }
        buf.push_str(&format!("desktop_bg={}\n", d.desktop_bg));
        buf.push_str(&format!("desktop_fg={}\n", d.desktop_fg));
        buf.push_str(&format!("desktop_shadow={}\n", d.desktop_shadow));
        buf.push_str(&format!("show_wm_menu={}\n", b_to_i(d.show_wm_menu)));
        buf.push_str(&format!("show_documents={}\n", b_to_i(d.show_documents)));
        buf.push_str(&format!("show_trash={}\n", b_to_i(d.show_trash)));
        buf.push_str(&format!("show_mounts={}\n", b_to_i(d.show_mounts)));

        fs::write(&path, buf).map_err(|e| TypeRError::io(&path, e))
    }

    /// Upstream `fm_app_config_get_config_for_path()` reading `<dir>/.directory`.
    pub fn get_config_for_path(dir: &Path) -> Option<FmFolderConfig> {
        let dot_dir = dir.join(".directory");
        let raw = fs::read_to_string(dot_dir).ok()?;
        let sections = parse_ini_sections(&raw);
        let sec = sections.get("file manager")?;
        Some(FmFolderConfig {
            view_mode: sec.get("view_mode").map(|s| ViewMode::from_conf_str(s)),
            show_hidden: sec.get("show_hidden").map(|s| parse_bool(s)),
            sort_by: sec.get("sort_by").cloned(),
            sort_type: sec.get("sort_type").cloned(),
        })
    }

    /// Writes per-folder view/sort settings into `<dir>/.directory` `[File Manager]`,
    /// preserving any unrelated existing sections or keys.
    pub fn save_config_for_path(
        dir: &Path,
        view_mode: ViewMode,
        show_hidden: bool,
        sort_by: &str,
        sort_type: &str,
    ) -> Result<()> {
        let dot_dir = dir.join(".directory");
        let existing = fs::read_to_string(&dot_dir).unwrap_or_default();
        let mut out_lines: Vec<String> = Vec::new();
        let mut in_fm = false;
        let mut wrote_fm = false;

        let fm_entries = [
            ("view_mode", view_mode.as_conf_str()),
            ("show_hidden", if show_hidden { "1" } else { "0" }),
            ("sort_by", sort_by),
            ("sort_type", sort_type),
        ];

        for line in existing.lines() {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                if in_fm && !wrote_fm {
                    for (k, v) in fm_entries {
                        out_lines.push(format!("{}={}", k, v));
                    }
                    wrote_fm = true;
                }
                let sec_name = t[1..t.len() - 1].trim().to_lowercase();
                if sec_name == "file manager" {
                    in_fm = true;
                    out_lines.push("[File Manager]".to_string());
                    continue;
                } else {
                    in_fm = false;
                }
            } else if in_fm {
                if let Some((k, _)) = t.split_once('=') {
                    let key_low = k.trim().to_lowercase();
                    if matches!(
                        key_low.as_str(),
                        "view_mode" | "show_hidden" | "sort_by" | "sort_type"
                    ) {
                        continue;
                    }
                }
            }
            out_lines.push(line.to_string());
        }

        if !wrote_fm {
            if !in_fm {
                if !out_lines.is_empty() && !out_lines.last().map(|s| s.is_empty()).unwrap_or(true)
                {
                    out_lines.push(String::new());
                }
                out_lines.push("[File Manager]".to_string());
            }
            for (k, v) in fm_entries {
                out_lines.push(format!("{}={}", k, v));
            }
        }

        let mut content = out_lines.join("\n");
        content.push('\n');
        fs::write(&dot_dir, content).map_err(|e| TypeRError::io(&dot_dir, e))
    }
}

/// System GTK `settings.ini` reader.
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
    #[allow(dead_code)]
    pub toolbar_style: ToolbarStyle,
    pub compact_density: bool,
    pub accent_hex: String,
    pub raw_ini: String,
}

impl Default for GtkConfig {
    fn default() -> Self {
        Self {
            source_path: None,
            theme_name: String::new(),
            prefer_dark_theme: None,
            font_name: String::new(),
            font_size_px: 0,
            icon_theme_name: String::new(),
            cursor_theme_name: String::new(),
            enable_animations: true,
            toolbar_style: ToolbarStyle::Icons,
            compact_density: false,
            accent_hex: String::new(),
            raw_ini: default_gtk_ini().to_string(),
        }
    }
}

pub fn default_gtk_ini() -> &'static str {
    "# Reads system GTK settings by default; add [Settings] overrides below.\n\
# [Settings]\n\
# gtk-application-prefer-dark-theme=true\n"
}

impl GtkConfig {
    pub fn load_system() -> Self {
        let mut merged_sections: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut chosen_source: Option<PathBuf> = None;
        let mut raw_ini = String::new();

        if let Some(cfg_dir) = dirs::config_dir() {
            // Read GTK3 first, then let GTK4 override per-key
            for path in [
                cfg_dir.join("gtk-3.0").join("settings.ini"),
                cfg_dir.join("gtk-4.0").join("settings.ini"),
            ] {
                if let Ok(raw) = fs::read_to_string(&path) {
                    let secs = parse_ini_sections(&raw);
                    for (sec_name, kv) in secs {
                        let dst = merged_sections.entry(sec_name).or_default();
                        for (k, v) in kv {
                            dst.insert(k, v);
                        }
                    }
                    chosen_source = Some(path);
                    raw_ini = raw;
                }
            }
        }

        if let Some(src) = chosen_source {
            let mut merged_text = String::from("[Settings]\n");
            if let Some(kv) = merged_sections.get("settings") {
                for (k, v) in kv {
                    merged_text.push_str(&format!("{}={}\n", k, v));
                }
            }
            let mut cfg = Self::parse_ini(&merged_text);
            cfg.source_path = Some(src);
            cfg.raw_ini = raw_ini;
            return cfg;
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
        let sections = parse_ini_sections(raw);
        let kv = sections.get("settings").cloned().unwrap_or_default();

        let theme_name = kv.get("gtk-theme-name").cloned().unwrap_or_default();

        let prefer_dark_theme = match kv
            .get("gtk-application-prefer-dark-theme")
            .map(|s| s.to_lowercase())
            .as_deref()
        {
            Some("1") | Some("true") | Some("yes") => Some(true),
            Some("0") | Some("false") | Some("no") => Some(false),
            _ => {
                if theme_name.to_lowercase().contains("dark") {
                    Some(true)
                } else {
                    None
                }
            }
        };

        let (font_name, font_size_px) = match kv.get("gtk-font-name") {
            Some(spec) if !spec.trim().is_empty() => parse_font_spec(spec),
            _ => (String::new(), 0),
        };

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

        let compact_density = kv
            .get("gtk-compact-mode")
            .map(|v| parse_bool(v))
            .unwrap_or(false)
            || theme_name.to_lowercase().contains("compact");

        let accent_hex = kv
            .get("gtk-accent-color")
            .cloned()
            .or_else(|| {
                if theme_name.is_empty() {
                    None
                } else {
                    accent_for_theme_opt(&theme_name).map(|s| s.to_string())
                }
            })
            .unwrap_or_default();

        Self {
            source_path: None,
            theme_name,
            prefer_dark_theme,
            font_name,
            font_size_px,
            icon_theme_name: kv.get("gtk-icon-theme-name").cloned().unwrap_or_default(),
            cursor_theme_name: kv.get("gtk-cursor-theme-name").cloned().unwrap_or_default(),
            enable_animations,
            toolbar_style,
            compact_density,
            accent_hex,
            raw_ini: raw.to_string(),
        }
    }

    pub fn save_to_file(&self) -> Result<()> {
        let target = if let Some(src) = &self.source_path {
            src.clone()
        } else if let Some(cfg_dir) = dirs::config_dir() {
            cfg_dir.join("gtk-4.0").join("settings.ini")
        } else {
            return Ok(());
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| TypeRError::io(parent, e))?;
        }
        fs::write(&target, &self.raw_ini).map_err(|e| TypeRError::io(&target, e))
    }

    pub fn resolve_is_dark(&self, mode: ThemeMode, system_dark: bool) -> bool {
        match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => self.prefer_dark_theme.unwrap_or(system_dark),
        }
    }
}

fn parse_ini_sections(raw: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current = String::from("default");
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            current = t[1..t.len() - 1].trim().to_lowercase();
            sections.entry(current.clone()).or_default();
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    sections
}

fn parse_bool(s: &str) -> bool {
    matches!(
        s.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn b_to_i(b: bool) -> u8 {
    if b { 1 } else { 0 }
}

fn parse_font_spec(spec: &str) -> (String, u8) {
    let parts: Vec<&str> = spec.split_whitespace().collect();
    if parts.len() >= 2 {
        if let Ok(pt_size) = parts[parts.len() - 1].parse::<f32>() {
            let px_size = (pt_size * 96.0 / 72.0).round().clamp(11.0, 22.0) as u8;
            let name = parts[..parts.len() - 1].join(" ");
            return (
                if name.is_empty() {
                    "system-ui".to_string()
                } else {
                    name
                },
                px_size,
            );
        }
    }
    (spec.trim().to_string(), 13)
}

fn accent_for_theme_opt(name: &str) -> Option<&'static str> {
    let low = name.to_lowercase();
    if low.contains("breeze") {
        Some("#3daee9")
    } else if low.contains("nord") {
        Some("#5e81ac")
    } else if low.contains("gruvbox") {
        Some("#d79921")
    } else if low.contains("catppuccin") {
        Some("#89b4fa")
    } else if low.contains("yaru") || low.contains("mint") {
        Some("#e95420")
    } else if low.contains("dracula") {
        Some("#bd93f9")
    } else {
        None
    }
}

fn accent_for_theme(name: &str) -> &'static str {
    accent_for_theme_opt(name).unwrap_or("#3584e4")
}

/// Reads both `color-scheme` and `accent-color` from the XDG Desktop Portal over
/// a single D-Bus connection so startup never pays double IPC latency.
pub fn query_system_portal_appearance() -> (bool, Option<String>) {
    let mut prefers_dark = std::env::var("GTK_THEME")
        .map(|t| t.to_lowercase().contains("dark"))
        .unwrap_or(false);
    let mut accent_hex = None;

    if let Ok(conn) = zbus::blocking::Connection::session() {
        if let Ok(msg) = conn.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "color-scheme"),
        ) {
            if let Ok(variant) = msg.body().deserialize::<zbus::zvariant::OwnedValue>() {
                if let Ok(val) = u32::try_from(variant) {
                    prefers_dark = val == 1;
                }
            }
        }

        if let Ok(msg) = conn.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "accent-color"),
        ) {
            if let Ok(variant) = msg.body().deserialize::<zbus::zvariant::OwnedValue>() {
                let val: &zbus::zvariant::Value<'_> = &variant;
                if let zbus::zvariant::Value::Structure(s) = val {
                    let fields = s.fields();
                    if fields.len() == 3 {
                        if let (
                            zbus::zvariant::Value::F64(r),
                            zbus::zvariant::Value::F64(g),
                            zbus::zvariant::Value::F64(b),
                        ) = (&fields[0], &fields[1], &fields[2])
                        {
                            if (0.0..=1.0).contains(r)
                                && (0.0..=1.0).contains(g)
                                && (0.0..=1.0).contains(b)
                            {
                                let ru = (r * 255.0).round() as u8;
                                let gu = (g * 255.0).round() as u8;
                                let bu = (b * 255.0).round() as u8;
                                accent_hex = Some(format!("#{:02x}{:02x}{:02x}", ru, gu, bu));
                            }
                        }
                    }
                }
            }
        }
    }

    (prefers_dark, accent_hex)
}

