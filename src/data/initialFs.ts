import type { FsNode, KdeDevice } from '../types/fs';
import { BLOOD_SOURCE_FILES } from './bloodSourceFiles';
import { RUST_TYPER_FILES } from './rustSourceFiles';
import { DEFAULT_GTK_CSS, DEFAULT_GTK_INI } from '../utils/gtkConfig';
import { detectMimeCategory, joinPath, parentPath } from '../utils/fsHelpers';

const NOW = Date.now();
const HOUR = 3600_000;
const DAY = 24 * HOUR;

export const WALLPAPER_DARK_URL = '/src/assets/images/wallpaper_linux_dark_1798196944280.jpg';
export const WALLPAPER_LIGHT_URL = '/src/assets/images/wallpaper_linux_light_1798196945942.jpg';
export const PHOTO_ALPINE_URL = '/src/assets/images/photo_alpine_ridge_1798196946499.jpg';
export const PHOTO_DESK_URL = '/src/assets/images/photo_linux_desk_1798196945931.jpg';

let idCounter = 1;
function mkId(): string {
  return `n_${idCounter++}`;
}

function addFolder(
  map: Record<string, FsNode>,
  path: string,
  modifiedOffset = DAY,
  perms = 'drwxr-xr-x',
  owner = 'user'
): void {
  const name = path === '/' ? '/' : path.slice(path.lastIndexOf('/') + 1);
  const parent = path === '/' ? '' : parentPath(path);
  map[path] = {
    id: mkId(),
    name,
    path,
    parentPath: parent,
    kind: 'folder',
    size: 4096,
    modified: NOW - modifiedOffset,
    permissions: perms,
    owner,
    group: owner,
    hidden: name.startsWith('.') && name !== '/',
    mime: 'folder',
  };
}

function addFile(
  map: Record<string, FsNode>,
  path: string,
  opts: {
    content?: string;
    size?: number;
    modifiedOffset?: number;
    perms?: string;
    owner?: string;
    imageUrl?: string;
    imageDimensions?: string;
  } = {}
): void {
  const name = path.slice(path.lastIndexOf('/') + 1);
  const parent = parentPath(path);
  const content = opts.content;
  const size = opts.size ?? (content ? new Blob([content]).size : 2048);
  map[path] = {
    id: mkId(),
    name,
    path,
    parentPath: parent,
    kind: 'file',
    size,
    modified: NOW - (opts.modifiedOffset ?? 3 * HOUR),
    permissions: opts.perms ?? '-rw-r--r--',
    owner: opts.owner ?? 'user',
    group: opts.owner ?? 'user',
    hidden: name.startsWith('.'),
    mime: detectMimeCategory(name, 'file'),
    content,
    imageUrl: opts.imageUrl,
    imageDimensions: opts.imageDimensions,
  };
}

export function createInitialLocalFs(): Record<string, FsNode> {
  const fs: Record<string, FsNode> = {};

  // Root structure
  addFolder(fs, '/', 30 * DAY, 'drwxr-xr-x', 'root');
  addFolder(fs, '/etc', 20 * DAY, 'drwxr-xr-x', 'root');
  addFolder(fs, '/home', 20 * DAY, 'drwxr-xr-x', 'root');
  addFolder(fs, '/usr', 25 * DAY, 'drwxr-xr-x', 'root');
  addFolder(fs, '/usr/share', 25 * DAY, 'drwxr-xr-x', 'root');
  addFolder(fs, '/usr/share/themes', 15 * DAY, 'drwxr-xr-x', 'root');

  addFile(fs, '/etc/os-release', {
    owner: 'root',
    modifiedOffset: 18 * DAY,
    content: `NAME="Arch Linux"
PRETTY_NAME="Arch Linux"
ID=arch
BUILD_ID=rolling
ANSI_COLOR="38;2;23;147;209"
HOME_URL="https://archlinux.org/"
`,
  });
  addFile(fs, '/etc/fstab', {
    owner: 'root',
    modifiedOffset: 28 * DAY,
    content: `# Static information about the filesystems.
UUID=4e7b-9c2a  /           btrfs  defaults,compress=zstd:1  0 0
UUID=812f-00b1  /home       btrfs  defaults,compress=zstd:1  0 0
UUID=A41C-99D2  /boot/efi   vfat   umask=0077                0 1
`,
  });
  addFile(fs, '/etc/hostname', {
    owner: 'root',
    modifiedOffset: 28 * DAY,
    content: 'workstation\n',
  });

  // Home directories
  addFolder(fs, '/home/user', 10 * 60_000);
  addFolder(fs, '/home/user/Desktop', 2 * DAY);
  addFolder(fs, '/home/user/Documents', 4 * HOUR);
  addFolder(fs, '/home/user/Downloads', 25 * 60_000);
  addFolder(fs, '/home/user/Music', 6 * DAY);
  addFolder(fs, '/home/user/Pictures', 2 * HOUR);
  addFolder(fs, '/home/user/Projects', 15 * 60_000);
  addFolder(fs, '/home/user/Templates', 14 * DAY);
  addFolder(fs, '/home/user/Videos', 9 * DAY);

  // Hidden config directories
  addFolder(fs, '/home/user/.config', 30 * 60_000);
  addFolder(fs, '/home/user/.config/gtk-3.0', 20 * 60_000);
  addFolder(fs, '/home/user/.config/gtk-4.0', 18 * 60_000);
  addFolder(fs, '/home/user/.config/pcmanfm', 1 * DAY);
  addFolder(fs, '/home/user/.config/kdeconnect', 3 * DAY);
  addFolder(fs, '/home/user/.local', 5 * DAY);
  addFolder(fs, '/home/user/.local/share', 5 * DAY);

  addFile(fs, '/home/user/.bashrc', {
    modifiedOffset: 5 * DAY,
    content: `# ~/.bashrc
export EDITOR=nvim
export XDG_CONFIG_HOME="$HOME/.config"
alias ll='ls -la --color=auto'
alias fm='pcmanfm-typeb --opacity=0.88 &'
PS1='\\u@\\h:\\w\\$ '
`,
  });

  addFile(fs, '/home/user/.profile', {
    modifiedOffset: 12 * DAY,
    content: `export QT_QPA_PLATFORMTHEME=gtk3
export GDK_BACKEND=wayland,x11
`,
  });

  addFile(fs, '/home/user/.config/gtk-3.0/settings.ini', {
    modifiedOffset: 22 * 60_000,
    content: DEFAULT_GTK_INI,
  });

  addFile(fs, '/home/user/.config/gtk-3.0/gtk.css', {
    modifiedOffset: 22 * 60_000,
    content: DEFAULT_GTK_CSS,
  });

  addFile(fs, '/home/user/.config/gtk-4.0/settings.ini', {
    modifiedOffset: 18 * 60_000,
    content: DEFAULT_GTK_INI,
  });

  addFile(fs, '/home/user/.config/gtk-4.0/gtk.css', {
    modifiedOffset: 18 * 60_000,
    content: DEFAULT_GTK_CSS,
  });

  addFile(fs, '/home/user/.config/pcmanfm/default.conf', {
    modifiedOffset: 1 * DAY,
    content: `[config]
bm_open_method=0
show_hidden=false
dirs_first=true
opacity=0.88
blur=14
typeahead_mode=windows_jump
`,
  });

  addFile(fs, '/home/user/README.md', {
    modifiedOffset: 40 * 60_000,
    content: `# Welcome to PCManFM + Dolphin

Key shortcuts you can try right now:
- **Type any letter** in a focused pane to jump straight to matching files (Windows-style; repeat the key to cycle).
- **F3** — Toggle Dolphin Split View (dual panes).
- **F4** — Toggle embedded Terminal synced to the active pane.
- **F11** — Toggle right-side Information & Preview panel.
- **Ctrl+T** — Open a new tab.
- **Ctrl+L** — Edit the path bar directly.
- **Ctrl+I** or **/** — Show the live Filter bar.
- **Ctrl+H** — Show / hide dotfiles (\`.config\`, \`.bashrc\`, ...).
- **F2** — Rename selected item.
- **Del** — Move to Trash.
- **Ctrl+Z** — Undo last file operation.

Also check \`~/Projects/PCmanFM-TypeB\` for the standalone **Blood** language clone reading system GTK config!
`,
  });

  // Desktop
  addFile(fs, '/home/user/Desktop/pcmanfm-typeb.desktop', {
    modifiedOffset: 2 * DAY,
    perms: '-rwxr-xr-x',
    content: `[Desktop Entry]
Type=Application
Name=PCmanFM-TypeB
Comment=GTK-native file manager written in Blood
Exec=pcmanfm-typeb --opacity=0.88
Icon=system-file-manager
Categories=System;FileManager;
`,
  });
  addFile(fs, '/home/user/Desktop/notes.txt', {
    modifiedOffset: 1 * DAY,
    content: `Todo:
- Verify GTK4 layer-shell blur on Sway & Hyprland
- Test KDE Connect send over Wi-Fi 6
- Benchmark typeahead cycling with 10k entries
`,
  });

  // Documents
  addFile(fs, '/home/user/Documents/architecture-notes.md', {
    modifiedOffset: 4 * HOUR,
    content: `# Why PCmanFM-TypeB drops Qt

1. Respects system GTK \`settings.ini\` directly without \`qt6ct\` / \`Kvantum\` mismatch layers.
2. Uses Blood's typed capability system (\`needs { std.sys.Fs, gtk.Shell, kdeconnect.Daemon }\`).
3. Background-only RGBA opacity keeps Cairo/Pango text razor-sharp at 30% alpha.
4. Windows-style type-ahead jump replaces search-on-type hijack.
`,
  });
  addFile(fs, '/home/user/Documents/dotfiles-checklist.txt', {
    modifiedOffset: 2 * DAY,
    content: `[x] ~/.config/gtk-3.0/settings.ini
[x] ~/.config/gtk-4.0/settings.ini
[x] ~/.config/pcmanfm/default.conf
[ ] ~/.config/hypr/hyprland.conf (opacity rules)
[ ] ~/.config/kdeconnect/config
`,
  });
  addFile(fs, '/home/user/Documents/budget-2026.csv', {
    modifiedOffset: 5 * DAY,
    content: `month,category,amount_usd
2026-10,Hardware,149.00
2026-11,Domains,24.00
2026-11,Backups,12.00
2026-12,Coffee,48.50
`,
  });
  addFile(fs, '/home/user/Documents/delta-report.pdf', {
    modifiedOffset: 7 * DAY,
    size: 482_110,
    content: 'PDF binary placeholder preview — 12 pages.',
  });
  addFile(fs, '/home/user/Documents/deploy-script.sh', {
    modifiedOffset: 10 * HOUR,
    perms: '-rwxr-xr-x',
    content: `#!/usr/bin/env bash
set -euo pipefail
echo "Building PCmanFM-TypeB..."
blood build --release
install -Dm755 target/release/pcmanfm-typeb ~/.local/bin/pcmanfm-typeb
echo "Installed to ~/.local/bin/pcmanfm-typeb"
`,
  });

  // Downloads
  addFile(fs, '/home/user/Downloads/archlinux-2026.12.01-x86_64.iso', {
    modifiedOffset: 1 * DAY,
    size: 1_248_576_000,
    content: 'ISO 9660 bootable image.',
  });
  addFile(fs, '/home/user/Downloads/blood-0.9.4-linux-x64.tar.zst', {
    modifiedOffset: 3 * HOUR,
    size: 44_810_240,
    content: 'Compressed Blood compiler toolchain archive.',
  });
  addFile(fs, '/home/user/Downloads/debug-log.txt', {
    modifiedOffset: 45 * 60_000,
    content: `[02:41:11] gtk_config: loaded ~/.config/gtk-4.0/settings.ini
[02:41:11] theme: Adwaita (prefer_dark=auto)
[02:41:12] kdeconnect: paired devices discovered (3)
[02:41:14] compositor: bg_alpha=0.88 blur=14px
`,
  });
  addFile(fs, '/home/user/Downloads/data-dump.json', {
    modifiedOffset: 8 * HOUR,
    content: JSON.stringify(
      {
        compositor: 'wayland',
        gtkTheme: 'Adwaita',
        typeahead: 'windows-jump',
        kdeConnectDevices: 3,
      },
      null,
      2
    ),
  });
  addFile(fs, '/home/user/Downloads/dotfiles-backup.tar.gz', {
    modifiedOffset: 2 * DAY,
    size: 8_421_100,
    content: 'Tar gzip dotfiles snapshot.',
  });

  // Pictures (with real generated images!)
  addFile(fs, '/home/user/Pictures/alpine-ridge.jpg', {
    modifiedOffset: 2 * HOUR,
    size: 1_842_300,
    imageUrl: PHOTO_ALPINE_URL,
    imageDimensions: '1600 × 1200',
  });
  addFile(fs, '/home/user/Pictures/desk-setup.jpg', {
    modifiedOffset: 6 * HOUR,
    size: 1_510_820,
    imageUrl: PHOTO_DESK_URL,
    imageDimensions: '1600 × 1200',
  });
  addFile(fs, '/home/user/Pictures/wallpaper-dark-topo.jpg', {
    modifiedOffset: 1 * DAY,
    size: 2_390_440,
    imageUrl: WALLPAPER_DARK_URL,
    imageDimensions: '2560 × 1440',
  });
  addFile(fs, '/home/user/Pictures/wallpaper-light-mist.jpg', {
    modifiedOffset: 1 * DAY,
    size: 2_120_100,
    imageUrl: WALLPAPER_LIGHT_URL,
    imageDimensions: '2560 × 1440',
  });

  // Music & Videos
  addFile(fs, '/home/user/Music/ambient-rain-loop.flac', {
    modifiedOffset: 6 * DAY,
    size: 28_900_440,
    content: 'FLAC lossless audio stream.',
  });
  addFile(fs, '/home/user/Music/late-night-synth.mp3', {
    modifiedOffset: 10 * DAY,
    size: 9_420_100,
    content: 'MP3 audio stream.',
  });
  addFile(fs, '/home/user/Videos/screencast-opacity-demo.mkv', {
    modifiedOffset: 9 * DAY,
    size: 62_140_800,
    content: 'Matroska video container.',
  });

  // Projects -> PCmanFM-TypeB (Blood programming language clone!)
  addFolder(fs, '/home/user/Projects/PCmanFM-TypeB', 15 * 60_000);
  addFolder(fs, '/home/user/Projects/PCmanFM-TypeB/src', 15 * 60_000);

  for (const file of BLOOD_SOURCE_FILES) {
    addFile(fs, joinPath('/home/user/Projects/PCmanFM-TypeB', file.path), {
      modifiedOffset: 15 * 60_000,
      content: file.content,
    });
  }

  // Projects -> PCmanFM-TypeR (Complete Rust + GTK4 application!)
  addFolder(fs, '/home/user/Projects/PCmanFM-TypeR', 2 * 60_000);
  addFolder(fs, '/home/user/Projects/PCmanFM-TypeR/src', 2 * 60_000);
  addFolder(fs, '/home/user/Projects/PCmanFM-TypeR/src/ui', 2 * 60_000);

  for (const file of RUST_TYPER_FILES) {
    addFile(fs, joinPath('/home/user/Projects/PCmanFM-TypeR', file.relPath), {
      modifiedOffset: 2 * 60_000,
      content: file.content,
    });
  }

  return fs;
}

export const INITIAL_KDE_DEVICES: KdeDevice[] = [
  {
    id: 'pixel9',
    name: 'Pixel 9 Pro',
    type: 'phone',
    online: true,
    paired: true,
    mounted: true,
    battery: 84,
    charging: false,
    ip: '192.168.1.42',
    mountPath: 'kdeconnect://pixel9',
    lastSeen: 'Connected now',
    reachableVia: 'Wi-Fi LAN · TLS',
  },
  {
    id: 'thinkpad',
    name: 'ThinkPad T14',
    type: 'laptop',
    online: true,
    paired: true,
    mounted: true,
    battery: 62,
    charging: true,
    ip: '192.168.1.57',
    mountPath: 'kdeconnect://thinkpad',
    lastSeen: 'Connected now',
    reachableVia: 'Wi-Fi LAN · TLS',
  },
  {
    id: 'steamdeck',
    name: 'Steam Deck',
    type: 'handheld',
    online: false,
    paired: true,
    mounted: false,
    battery: 41,
    charging: false,
    ip: '192.168.1.88',
    mountPath: 'kdeconnect://steamdeck',
    lastSeen: '2 hours ago',
    reachableVia: 'Unreachable',
  },
];

export function createInitialDeviceFs(): Record<string, Record<string, FsNode>> {
  const pixel: Record<string, FsNode> = {};
  addFolder(pixel, 'kdeconnect://pixel9', 10 * 60_000, 'drwxr-xr-x', 'phone');
  addFolder(pixel, 'kdeconnect://pixel9/DCIM', 2 * HOUR, 'drwxr-xr-x', 'phone');
  addFolder(pixel, 'kdeconnect://pixel9/Download', 45 * 60_000, 'drwxr-xr-x', 'phone');
  addFolder(pixel, 'kdeconnect://pixel9/Documents', 1 * DAY, 'drwxr-xr-x', 'phone');
  addFile(pixel, 'kdeconnect://pixel9/DCIM/IMG_20261224_1642.jpg', {
    owner: 'phone',
    modifiedOffset: 3 * HOUR,
    size: 3_412_000,
    imageUrl: PHOTO_ALPINE_URL,
    imageDimensions: '4080 × 3072',
  });
  addFile(pixel, 'kdeconnect://pixel9/Download/transit-ticket.pdf', {
    owner: 'phone',
    modifiedOffset: 5 * HOUR,
    size: 184_320,
    content: 'Mobile ticket PDF received from Pixel 9 Pro.',
  });
  addFile(pixel, 'kdeconnect://pixel9/Documents/shopping-list.txt', {
    owner: 'phone',
    modifiedOffset: 1 * DAY,
    content: `- USB-C PD cable (2m)
- Keycap puller
- Thermal paste
`,
  });

  const thinkpad: Record<string, FsNode> = {};
  addFolder(thinkpad, 'kdeconnect://thinkpad', 5 * 60_000, 'drwxr-xr-x', 'user');
  addFolder(thinkpad, 'kdeconnect://thinkpad/Public', 4 * HOUR, 'drwxr-xr-x', 'user');
  addFolder(thinkpad, 'kdeconnect://thinkpad/Notes', 1 * DAY, 'drwxr-xr-x', 'user');
  addFile(thinkpad, 'kdeconnect://thinkpad/Public/desk-reference.jpg', {
    owner: 'user',
    modifiedOffset: 6 * HOUR,
    size: 1_510_820,
    imageUrl: PHOTO_DESK_URL,
    imageDimensions: '1600 × 1200',
  });
  addFile(thinkpad, 'kdeconnect://thinkpad/Notes/sway-opacity.conf', {
    owner: 'user',
    modifiedOffset: 2 * HOUR,
    content: `# Sway / Wayland window rules
for_window [app_id="pcmanfm-typeb"] opacity 0.92
# Prefer native background alpha instead so text stays crisp
`,
  });
  addFile(thinkpad, 'kdeconnect://thinkpad/Public/shared-build.tar.zst', {
    owner: 'user',
    modifiedOffset: 2 * DAY,
    size: 19_204_800,
    content: 'Compiled TypeB artifact from ThinkPad T14.',
  });

  const steamdeck: Record<string, FsNode> = {};
  addFolder(steamdeck, 'kdeconnect://steamdeck', 2 * HOUR, 'drwxr-xr-x', 'deck');
  addFolder(steamdeck, 'kdeconnect://steamdeck/Screenshots', 3 * DAY, 'drwxr-xr-x', 'deck');

  return {
    pixel9: pixel,
    thinkpad,
    steamdeck,
  };
}
