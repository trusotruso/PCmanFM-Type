# PCmanFM-TypeR

A complete Rust + GTK4 Linux file manager combining **PCManFM** speed, **KDE Dolphin** power features, **KDE Connect** D-Bus integration, **Windows-style type-ahead jump navigation**, native **system GTK config** loading (`gtk-4.0/settings.ini` & `gtk-3.0/settings.ini`), and a **background-only RGBA opacity slider** that keeps text and icons sharp at full contrast.

## System Dependencies

- **Arch Linux**: `sudo pacman -S gtk4 glib2 base-devel pkgconf`
- **Debian / Ubuntu**: `sudo apt install libgtk-4-dev build-essential pkg-config`
- **Fedora**: `sudo dnf install gtk4-devel gcc pkg-config`

Optional (for a full embedded PTY terminal drawer instead of the built-in command shell):
- Arch: `vte4`
- Debian/Ubuntu: `libvte-2.91-gtk4-dev`
- Fedora: `vte291-gtk4-devel`

## Build & Run

```sh
cd pcmanfm-typer
cargo test
cargo build --release
./target/release/pcmanfm-typer
```

With full VTE PTY terminal support:

```sh
cargo build --release --features vte-terminal
```

## Features

- **System GTK Config Reader**: Automatically reads `$XDG_CONFIG_HOME/gtk-4.0/settings.ini` (falling back to `gtk-3.0/settings.ini`), respects `GTK_THEME`, and adapts to `org.freedesktop.portal.Settings` color-scheme changes when `gtk-application-prefer-dark-theme` is unset.
- **Background-Only Opacity Slider (25%–100%)**: Rewrites only `background-color: rgba(..., alpha)` in GTK4 CSS so Pango text, icons, and hairline borders remain at `1.0` opacity. Double-click the label to reset to `100%`.
- **Windows-Style Type-Ahead Jump**: Typing printable characters in a focused pane never opens search—it immediately jumps selection to matching filenames. Repeating a single key cycles matches; typing rapidly matches prefixes within an 800ms window.
- **KDE Connect D-Bus Integration**: Lists paired devices over `org.kde.kdeconnect`, shows online/battery/charging state, mounts/unmounts SFTP storage directly into panes or Split View, rings/pings devices, and sends files via `share` plugin (right-click or Info panel).
- **Dolphin Features**: Split View (`F3`), Tabs (`Ctrl+T` / `Ctrl+W`), Editable Breadcrumb Bar (`Ctrl+L`), Details View inline folder expansion, Information & Preview Panel (`F11`), Bottom Filter Bar (`Ctrl+I` or `/`), Synced Terminal Drawer (`F4`), Undo/Redo (`Ctrl+Z`), FreeDesktop XDG Trash with Restore & Empty Trash, Drag-and-Drop moves, and interactive POSIX permissions editor.
- **Preferences & Live GTK Editor**: Edit and apply `settings.ini` directly from inside the app and persist window opacity, sort order, and hidden-file defaults to `~/.config/pcmanfm-typer/config.toml`.

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `a-z`, `0-9` (focused pane) | Windows-style jump to file (repeat key to cycle) |
| `F2` | Rename selected item |
| `F3` | Toggle Split View |
| `F4` | Toggle synced Terminal drawer |
| `F9` | Toggle Places / Directory Tree sidebar |
| `F10` | New folder |
| `F11` | Toggle Information & Preview panel |
| `Ctrl+H` | Show / hide dotfiles |
| `Ctrl+L` | Edit location path directly |
| `Ctrl+T` / `Ctrl+W` | New tab / close tab |
| `Ctrl+I` or `/` | Toggle live Filter bar |
| `Ctrl+1` / `2` / `3` | Icons / Compact / Details view |
| `Ctrl+C` / `X` / `V` | Copy / Cut / Paste |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / Redo |
| `Delete` | Move to Trash (or permanently delete in Trash) |
| `Backspace` | Go to parent directory |
