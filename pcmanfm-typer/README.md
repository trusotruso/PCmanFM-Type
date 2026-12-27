# PCmanFM-TypeR

A Rust + GTK4 translation of **PCManFM**'s architecture and profile config (`~/.config/pcmanfm/default/pcmanfm.conf` and `~/.config/gtk-3.0/bookmarks`), extended with **KDE Dolphin** power features, **KDE Connect** D-Bus integration, **Windows-style type-ahead jump navigation**, native **system GTK config** loading (`gtk-4.0/settings.ini` & `gtk-3.0/settings.ini`), and a **background-only RGBA opacity slider** that keeps text and icons sharp at full contrast.

## PCManFM C → Rust Module Map

| Upstream `lxde/pcmanfm` | `pcmanfm-typer` (Rust) |
|---|---|
| `src/app-config.c` / `.h` (`FmAppConfig`, `.directory`) | `src/app_config.rs` (`FmWallpaperMode`, `FmOpenMethod`, `FmDesktopConfig`, `FmToolbarConfig`, `FmAutorunChoice`, `FmFolderConfig`, `pcmanfm.conf` load/save + `bg_alpha` & `GtkConfig`) |
| `src/connect-server.c` (`ConnectDlg`) | `src/connect_server.rs` (`sftp://`, `ftp://`, `dav://`, `davs://` dialog, port defaults 22/21/80/443, anonymous vs user validation, URI builder) |
| `src/volume-manager.c` | `src/volume_manager.rs` (GVFS / `gio::VolumeMonitor` real mounted drives in sidebar) |
| `src/tab-page.c` / `.h` (`FmTabPage`, `FmStatusTextType`) | `src/tab_page.rs` (tab/split container, status text slots, truncated tab titles) |
| `src/main-win-ui.c` & `src/main-win.c` / `.h` | `src/ui/window.rs` (toolbar, `F5`/`Ctrl+R`, `Alt+Left`/`Alt+Right`/`Alt+Up`/`Alt+Home`, `Alt+D`, `Ctrl+E`, `Ctrl+B`, `Ctrl+D`, `Ctrl+1/2/3`, `F10`, plus Dolphin `F3`/`F4`/`F9`/`F11`) |
| `libfm` GTK bookmarks | `src/bookmarks.rs` (read & append `~/.config/gtk-3.0/bookmarks`) |
| `src/pref.c` | `src/ui/dialogs.rs` |
| Folder view / side pane | `src/ui/file_pane.rs` (also applies per-folder `.directory` overrides), `src/ui/sidebar.rs`, `src/ui/breadcrumb.rs` |
| TypeR additions | `src/theme.rs` (background-only alpha), `src/typeahead.rs` (Windows jump), `src/kdeconnect.rs` (`zbus` D-Bus), `src/ui/info_panel.rs`, `src/ui/terminal.rs`, `src/history.rs` |

> **Upstream translation scope:** `app_config.rs`, `connect_server.rs`, `volume_manager.rs`, `tab_page.rs`, `bookmarks.rs`, and the accelerators in `ui/window.rs` were translated directly from upstream `lxde/pcmanfm`. GTK2/`libfm` internals are adapted to GTK4/Rust, and desktop-icon management (`desktop.c`) is not ported.

## System Dependencies

- **Arch Linux**: `sudo pacman -S rust gtk4 glib2 base-devel pkgconf`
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

## Install Script

To build in release mode, auto-enable VTE PTY support if installed, and install the binary + desktop launcher:

```sh
cd pcmanfm-typer
./install.sh            # user install (~/.local/bin)
./install.sh --system   # system-wide install (/usr/local/bin)
./install.sh --uninstall
```

