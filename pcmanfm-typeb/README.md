# PCmanFM-TypeB

A visually indistinguishable clone of PCManFM + Dolphin written in **Blood** to break away from Qt's runtime weight and styling quirks.

## Key Capabilities

- **Native System GTK Config Reader** — parses `$XDG_CONFIG_HOME/gtk-3.0/settings.ini` and `gtk-4.0/settings.ini` directly at startup (theme name, dark preference, font family & size, icon theme, animation flag, toolbar style).
- **Compositor Background-Only Opacity** — lowers window surface RGBA alpha (`0.25`–`1.0`) via layer-shell/GTK CSS while keeping Cairo/Pango glyphs and icons at `1.0` full contrast.
- **KDE Connect Integration** — typed `KdeConnect` effect capability wrapping D-Bus `org.kde.kdeconnect`, remote SFTP browse/mount, battery telemetry, ping/ring, and file sharing with transfer progress.
- **Windows-Style Type-Ahead Jump** — keystrokes inside a focused file view immediately jump to matching entries instead of opening search. Repeated single-key presses cycle matches; rapid multi-char typing matches prefixes with an 800ms reset window.
- **Dolphin Power Layout** — Split View (`F3`), multi-tab browsing (`Ctrl+T`), editable breadcrumbs (`Ctrl+L`), inline tree disclosure in Details view, Information/Preview panel (`F11`), bottom Filter bar (`Ctrl+I`), and synced Terminal drawer (`F4`).

## Build & Check

```sh
blood check
blood test
blood build --release
./target/release/pcmanfm-typeb --opacity=0.88
```
