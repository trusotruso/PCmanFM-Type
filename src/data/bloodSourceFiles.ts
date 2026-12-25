export interface BloodSourceFile {
  name: string;
  path: string; // relative inside /pcmanfm-typeb/
  content: string;
}

export const BLOOD_SOURCE_FILES: BloodSourceFile[] = [
  {
    name: 'README.md',
    path: 'README.md',
    content: `# PCmanFM-TypeB

A visually indistinguishable clone of PCManFM + Dolphin written in **Blood** to break away from Qt's runtime weight and styling quirks.

## Key Capabilities

- **Native System GTK Config Reader** — parses \`$XDG_CONFIG_HOME/gtk-3.0/settings.ini\` and \`gtk-4.0/settings.ini\` directly at startup (theme name, dark preference, font family & size, icon theme, animation flag, toolbar style).
- **Compositor Background-Only Opacity** — lowers window surface RGBA alpha (\`0.25\`–\`1.0\`) via layer-shell/GTK CSS while keeping Cairo/Pango glyphs and icons at \`1.0\` full contrast.
- **KDE Connect Integration** — typed \`KdeConnect\` effect capability wrapping D-Bus \`org.kde.kdeconnect\`, remote SFTP browse/mount, battery telemetry, ping/ring, and file sharing with transfer progress.
- **Windows-Style Type-Ahead Jump** — keystrokes inside a focused file view immediately jump to matching entries instead of opening search. Repeated single-key presses cycle matches; rapid multi-char typing matches prefixes with an 800ms reset window.
- **Dolphin Power Layout** — Split View (\`F3\`), multi-tab browsing (\`Ctrl+T\`), editable breadcrumbs (\`Ctrl+L\`), inline tree disclosure in Details view, Information/Preview panel (\`F11\`), bottom Filter bar (\`Ctrl+I\`), and synced Terminal drawer (\`F4\`).

## Build & Check

\`\`\`sh
blood check
blood test
blood build --release
./target/release/pcmanfm-typeb --opacity=0.88
\`\`\`
`,
  },
  {
    name: 'blood.toml',
    path: 'blood.toml',
    content: `[package]
name = "pcmanfm-typeb"
version = "0.1.0"
edition = "2026"
license = "GPL-2.0-or-later"
description = "GTK-native PCManFM + Dolphin clone written in Blood"

[dependencies]
gtk4 = "0.9"
pango = "0.19"
dbus_zbus = "4.2"

[capabilities]
required = ["std.sys.Fs", "std.sys.Env", "std.sys.Clock", "gtk.Shell", "kdeconnect.Daemon"]

[build]
target = "native-linux"
opt_level = 3
`,
  },
  {
    name: 'main.blood',
    path: 'src/main.blood',
    content: `module main

import gtk_config
import kdeconnect
import typeahead
import vfs
import window

pub fn main() -> () needs {
    std.sys.Fs,
    std.sys.Env,
    std.sys.Clock,
    gtk.Shell,
    kdeconnect.Daemon,
} fails {
    std.sys.IoError,
    window.UiError,
} {
    let config = gtk_config.load_system_gtk_config()?
    let home = std.sys.Env.get("HOME") ?? "/home/user"
    let start_path = vfs.normalize_path(home)

    let initial_entries = vfs.list_dir(start_path, false)?
    let devices = kdeconnect.list_devices() ?? []

    let mut app = window.AppWindow.new(
        title: "PCmanFM-TypeB",
        gtk_cfg: move config,
        initial_path: start_path,
        initial_entries: move initial_entries,
        devices: move devices,
        bg_alpha: 0.88,
        blur_px: 14,
    )?

    app.register_shortcut("F3", window.Action.ToggleSplitView)
    app.register_shortcut("F4", window.Action.ToggleTerminal)
    app.register_shortcut("F11", window.Action.ToggleInfoPanel)
    app.register_shortcut("Ctrl+H", window.Action.ToggleHidden)
    app.register_shortcut("Ctrl+L", window.Action.EditLocationBar)
    app.register_shortcut("Ctrl+T", window.Action.NewTab)
    app.register_shortcut("Ctrl+I", window.Action.ToggleFilterBar)
    app.register_shortcut("Ctrl+Z", window.Action.Undo)

    // Keystrokes in a focused file view run Windows-style jump instead of search
    app.on_pane_printable_key(|pane, ch, now_ms| {
        let hit = pane.typeahead.handle_key(ch, pane.visible_names(), pane.selected_index(), now_ms)
        match hit {
            Option.Some(idx) => pane.select_and_scroll(idx),
            Option.None => (),
        }
    })

    app.on_opacity_change(|alpha| {
        // Background-only RGBA channel; Pango text and icons remain crisp at alpha 1.0
        app.set_background_alpha(alpha.clamp(0.25, 1.0))?
    })

    app.run()?
}
`,
  },
  {
    name: 'gtk_config.blood',
    path: 'src/gtk_config.blood',
    content: `module gtk_config

pub enum ToolbarStyle {
    Icons,
    BothHoriz,
    Text,
}

pub struct GtkConfig {
    pub theme_name: str,
    pub prefer_dark_theme: Option<bool>,
    pub font_name: str,
    pub font_size_px: u8,
    pub icon_theme_name: str,
    pub cursor_theme_name: str,
    pub enable_animations: bool,
    pub toolbar_style: ToolbarStyle,
    pub accent_hex: str,
}

pub fn default_config() -> GtkConfig {
    GtkConfig {
        theme_name: "Adwaita",
        prefer_dark_theme: Option.None,
        font_name: "system-ui",
        font_size_px: 13,
        icon_theme_name: "Papirus",
        cursor_theme_name: "Bibata-Modern-Classic",
        enable_animations: true,
        toolbar_style: ToolbarStyle.Icons,
        accent_hex: "#3584e4",
    }
}

pub fn load_system_gtk_config() -> GtkConfig needs { std.sys.Fs, std.sys.Env } fails { std.sys.IoError } {
    let xdg = std.sys.Env.get("XDG_CONFIG_HOME")
        ?? "\${std.sys.Env.get("HOME") ?? "/home/user"}/.config"

    let gtk4_path = "\${xdg}/gtk-4.0/settings.ini"
    let gtk3_path = "\${xdg}/gtk-3.0/settings.ini"

    let raw = if std.sys.Fs.exists(gtk4_path) {
        std.sys.Fs.read_text(gtk4_path)?
    } else if std.sys.Fs.exists(gtk3_path) {
        std.sys.Fs.read_text(gtk3_path)?
    } else {
        return default_config()
    }

    parse_settings_ini(raw)
}

pub fn parse_settings_ini(raw: str) -> GtkConfig {
    let mut cfg = default_config()

    for line in raw.lines() {
        let trimmed = line.trim()
        if trimmed.is_empty() || trimmed.starts_with("#") || trimmed.starts_with("[") {
            continue
        }
        let pair = trimmed.split_once("=")
        match pair {
            Option.Some((k, v)) => apply_key(&mut cfg, k.trim().to_lower(), v.trim()),
            Option.None => (),
        }
    }

    cfg
}

fn apply_key(cfg: &mut GtkConfig, key: str, value: str) -> () {
    match key {
        "gtk-theme-name" => {
            cfg.theme_name = value
            cfg.accent_hex = accent_for_theme(value)
        }
        "gtk-application-prefer-dark-theme" => {
            cfg.prefer_dark_theme = match value.to_lower() {
                "1" | "true" | "yes" => Option.Some(true),
                "0" | "false" | "no" => Option.Some(false),
                _ => Option.None,
            }
        }
        "gtk-font-name" => {
            let (name, size) = parse_font_spec(value)
            cfg.font_name = name
            cfg.font_size_px = size
        }
        "gtk-icon-theme-name" => cfg.icon_theme_name = value,
        "gtk-cursor-theme-name" => cfg.cursor_theme_name = value,
        "gtk-enable-animations" => {
            let low = value.to_lower()
            cfg.enable_animations = !(low == "0" || low == "false" || low == "no")
        }
        "gtk-toolbar-style" => {
            let low = value.to_lower()
            cfg.toolbar_style = if low.contains("both") {
                ToolbarStyle.BothHoriz
            } else if low.contains("text") {
                ToolbarStyle.Text
            } else {
                ToolbarStyle.Icons
            }
        }
        _ => (),
    }
}

fn accent_for_theme(theme_name: str) -> str {
    let low = theme_name.to_lower()
    if low.contains("breeze") { "#3daee9" }
    else if low.contains("nord") { "#5e81ac" }
    else if low.contains("gruvbox") { "#d79921" }
    else if low.contains("catppuccin") { "#89b4fa" }
    else if low.contains("yaru") || low.contains("mint") { "#e95420" }
    else { "#3584e4" }
}

fn parse_font_spec(spec: str) -> (str, u8) {
    let parts = spec.split_whitespace()
    if parts.len() < 2 {
        return (spec, 13)
    }
    let last = parts[parts.len() - 1]
    let size = std.num.parse_u8(last) ?? 13
    let name = parts[0..parts.len() - 1].join(" ")
    (name, size.clamp(11, 16))
}
`,
  },
  {
    name: 'typeahead.blood',
    path: 'src/typeahead.blood',
    content: `module typeahead

// Windows Explorer-style jump-to-file state machine.
// Printable keys never open search; they cycle or match prefixes inside the active pane.
pub struct TypeAheadBuffer {
    pub prefix: str,
    pub last_key_ms: u64,
    pub reset_window_ms: u64,
}

impl TypeAheadBuffer {
    pub fn new() -> TypeAheadBuffer {
        TypeAheadBuffer {
            prefix: "",
            last_key_ms: 0,
            reset_window_ms: 800,
        }
    }

    pub fn clear(&mut self) -> () {
        self.prefix = ""
        self.last_key_ms = 0
    }

    pub fn handle_key(
        &mut self,
        ch: str,
        names: &[str],
        current_index: Option<usize>,
        now_ms: u64,
    ) -> Option<usize> {
        if names.is_empty() {
            return Option.None
        }

        let needle = ch.to_lower()
        let expired = now_ms - self.last_key_ms > self.reset_window_ms

        // Repeated single key cycles forward through all items starting with that letter
        let is_repeat_single = !expired && self.prefix == needle && needle.len() == 1

        if expired || is_repeat_single {
            self.prefix = needle
        } else {
            self.prefix = "\${self.prefix}\${needle}"
        }
        self.last_key_ms = now_ms

        if is_repeat_single {
            let start = match current_index {
                Option.Some(i) => (i + 1) % names.len(),
                Option.None => 0,
            }
            return find_wrap(names, self.prefix, start)
        }

        let found = find_wrap(names, self.prefix, 0)
        if found.is_none() && self.prefix.len() > 1 {
            // Fall back to jumping by the newest key alone
            self.prefix = needle
            let next_start = match current_index {
                Option.Some(i) => (i + 1) % names.len(),
                Option.None => 0,
            }
            return find_wrap(names, needle, next_start)
        }
        found
    }
}

fn find_wrap(names: &[str], prefix: str, start: usize) -> Option<usize> {
    let total = names.len()
    for offset in 0..total {
        let idx = (start + offset) % total
        if names[idx].to_lower().starts_with(prefix) {
            return Option.Some(idx)
        }
    }
    Option.None
}
`,
  },
  {
    name: 'kdeconnect.blood',
    path: 'src/kdeconnect.blood',
    content: `module kdeconnect

pub enum DeviceKind {
    Phone,
    Laptop,
    Tablet,
    Handheld,
}

pub struct Device {
    pub id: str,
    pub name: str,
    pub kind: DeviceKind,
    pub online: bool,
    pub paired: bool,
    pub mounted: bool,
    pub battery: u8,
    pub charging: bool,
    pub ip: str,
}

pub struct TransferProgress {
    pub device_id: str,
    pub file_name: str,
    pub bytes_sent: u64,
    pub bytes_total: u64,
}

pub fn list_devices() -> Vec<Device> needs { kdeconnect.Daemon } fails { std.sys.IoError } {
    kdeconnect.Daemon.dbus_list_paired()
}

pub fn ping_device(device_id: str) -> () needs { kdeconnect.Daemon } fails { std.sys.IoError } {
    kdeconnect.Daemon.dbus_send_ping(device_id, "Ping from PCmanFM-TypeB")
}

pub fn mount_sftp(device_id: str) -> str needs { kdeconnect.Daemon, std.sys.Fs } fails { std.sys.IoError } {
    let mount_point = kdeconnect.Daemon.sftp_mount(device_id)?
    mount_point
}

pub fn share_file(
    device_id: str,
    local_path: str,
    on_progress: fn(TransferProgress) -> (),
) -> () needs { kdeconnect.Daemon, std.sys.Fs } fails { std.sys.IoError } {
    let meta = std.sys.Fs.stat(local_path)?
    let fd = std.sys.Fs.open(local_path, std.sys.OpenHow.ReadOnly)?
    defer std.sys.Fs.close_quiet(move fd)

    kdeconnect.Daemon.share_stream(device_id, fd, meta.size, |sent| {
        on_progress(TransferProgress {
            device_id,
            file_name: meta.name,
            bytes_sent: sent,
            bytes_total: meta.size,
        })
    })?
}
`,
  },
  {
    name: 'vfs.blood',
    path: 'src/vfs.blood',
    content: `module vfs

pub enum EntryKind {
    Folder,
    File,
    Symlink,
}

pub enum SortField {
    Name,
    Size,
    Modified,
    Type,
}

pub struct DirEntry {
    pub name: str,
    pub path: str,
    pub kind: EntryKind,
    pub size: u64,
    pub modified_ms: u64,
    pub permissions: str,
    pub hidden: bool,
}

pub fn normalize_path(raw: str) -> str {
    if raw.is_empty() {
        return "/"
    }
    let mut parts: Vec<str> = []
    for seg in raw.split("/") {
        match seg {
            "" | "." => (),
            ".." => { parts.pop() },
            s => parts.push(s),
        }
    }
    "/\${parts.join("/")}"
}

pub fn list_dir(path: str, show_hidden: bool) -> Vec<DirEntry> needs { std.sys.Fs } fails { std.sys.IoError } {
    let raw = std.sys.Fs.read_dir(path)?
    raw.filter(|entry| show_hidden || !entry.name.starts_with("."))
       .collect()
}

pub fn sort_entries(entries: &mut [DirEntry], field: SortField, asc: bool, dirs_first: bool) -> () {
    entries.sort_by(|a, b| {
        if dirs_first && a.kind != b.kind {
            if a.kind == EntryKind.Folder { return -1 }
            if b.kind == EntryKind.Folder { return 1 }
        }
        let ord = match field {
            SortField.Name => a.name.to_lower().cmp(b.name.to_lower()),
            SortField.Size => a.size.cmp(b.size),
            SortField.Modified => a.modified_ms.cmp(b.modified_ms),
            SortField.Type => extension(a.name).cmp(extension(b.name)),
        }
        if asc { ord } else { -ord }
    })
}

fn extension(name: str) -> str {
    match name.rsplit_once(".") {
        Option.Some((_, ext)) => ext.to_lower(),
        Option.None => "",
    }
}
`,
  },
  {
    name: 'window.blood',
    path: 'src/window.blood',
    content: `module window

import gtk_config
import kdeconnect
import typeahead
import vfs

pub enum Action {
    ToggleSplitView,
    ToggleTerminal,
    ToggleInfoPanel,
    ToggleHidden,
    EditLocationBar,
    NewTab,
    ToggleFilterBar,
    Undo,
}

pub struct PaneState {
    pub path: str,
    pub entries: Vec<vfs.DirEntry>,
    pub selected: Option<usize>,
    pub expanded_folders: Vec<str>,
    pub filter_text: str,
    pub typeahead: typeahead.TypeAheadBuffer,
}

pub struct AppWindow {
    pub title: str,
    pub gtk_cfg: gtk_config.GtkConfig,
    pub bg_alpha: f32,
    pub blur_px: u8,
    pub split_view: bool,
    pub show_terminal: bool,
    pub show_info_panel: bool,
    pub show_hidden: bool,
    pub left: PaneState,
    pub right: PaneState,
    pub devices: Vec<kdeconnect.Device>,
}

impl AppWindow {
    // Emits GTK4 CSS targeting only background-color RGBA so glyphs remain at alpha 1.0
    pub fn build_opacity_css(&self) -> str {
        let base_rgb = if self.gtk_cfg.prefer_dark_theme ?? true {
            "26, 30, 37"
        } else {
            "245, 246, 248"
        }
        let surface_rgb = if self.gtk_cfg.prefer_dark_theme ?? true {
            "31, 36, 44"
        } else {
            "255, 255, 255"
        }

        "
        window.pcmanfm-typeb {
            background-color: rgba(\${base_rgb}, \${self.bg_alpha});
            font-family: \${self.gtk_cfg.font_name};
            font-size: \${self.gtk_cfg.font_size_px}px;
        }
        .fm-surface {
            background-color: rgba(\${surface_rgb}, \${self.bg_alpha});
        }
        .fm-label, .fm-icon {
            opacity: 1.0;
        }
        "
    }

    pub fn set_background_alpha(&mut self, alpha: f32) -> () needs { gtk.Shell } fails { UiError } {
        self.bg_alpha = alpha.clamp(0.25, 1.0)
        gtk.Shell.apply_css(self.build_opacity_css())?
    }
}
`,
  },
];
