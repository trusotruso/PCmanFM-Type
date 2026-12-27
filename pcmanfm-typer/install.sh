#!/usr/bin/env bash
set -euo pipefail

APP_ID="io.github.pcmanfm.TypeR"
BIN_NAME="pcmanfm-typer"

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

SYSTEM_INSTALL=false
UNINSTALL=false
VTE_MODE="auto" # auto | on | off

usage() {
    cat <<EOF
Usage: $(basename "$0") [OPTIONS]

Build and install PCmanFM-TypeR.

Options:
  --user        Install for current user (~/.local/bin, default)
  --system      Install system-wide (/usr/local/bin, uses sudo if needed)
  --vte         Build with libvte PTY terminal support (--features vte-terminal)
  --no-vte      Build without libvte PTY support
  --uninstall   Remove installed binary and desktop entry
  -h, --help    Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --user)
            SYSTEM_INSTALL=false
            ;;
        --system)
            SYSTEM_INSTALL=true
            ;;
        --vte)
            VTE_MODE="on"
            ;;
        --no-vte)
            VTE_MODE="off"
            ;;
        --uninstall)
            UNINSTALL=true
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
    shift
done

if $SYSTEM_INSTALL; then
    PREFIX="/usr/local"
    BIN_DIR="$PREFIX/bin"
    APP_DIR="$PREFIX/share/applications"
else
    PREFIX="${HOME}/.local"
    BIN_DIR="$PREFIX/bin"
    APP_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/applications"
fi

TARGET_BIN="$BIN_DIR/$BIN_NAME"
DESKTOP_FILE="$APP_DIR/$APP_ID.desktop"

run_priv() {
    if $SYSTEM_INSTALL && [[ ${EUID:-$(id -u)} -ne 0 ]]; then
        sudo "$@"
    else
        "$@"
    fi
}

if $UNINSTALL; then
    echo "Uninstalling $BIN_NAME..."
    run_priv rm -f "$TARGET_BIN" "$DESKTOP_FILE"
    if command -v update-desktop-database >/dev/null 2>&1 && [[ -d "$APP_DIR" ]]; then
        run_priv update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    echo "Removed $TARGET_BIN and $DESKTOP_FILE."
    exit 0
fi

# Check required build tools & GTK4 headers
missing=()
command -v cargo >/dev/null 2>&1 || missing+=("rust / cargo")
command -v pkg-config >/dev/null 2>&1 || missing+=("pkgconf / pkg-config")
if command -v pkg-config >/dev/null 2>&1 && ! pkg-config --exists gtk4; then
    missing+=("gtk4 development headers")
fi

if [[ ${#missing[@]} -gt 0 ]]; then
    echo "Missing required dependencies: ${missing[*]}" >&2
    echo "Install them first:" >&2
    echo "  Arch Linux:    sudo pacman -S rust gtk4 glib2 base-devel pkgconf" >&2
    echo "  Debian/Ubuntu: sudo apt install cargo rustc libgtk-4-dev build-essential pkg-config" >&2
    echo "  Fedora:        sudo dnf install cargo rust gtk4-devel gcc pkg-config" >&2
    exit 1
fi

CARGO_ARGS=(build --release)
if [[ "$VTE_MODE" == "on" ]]; then
    if ! pkg-config --exists vte-2.91-gtk4; then
        echo "Error: --vte requested, but vte-2.91-gtk4 was not found via pkg-config." >&2
        exit 1
    fi
    CARGO_ARGS+=(--features vte-terminal)
elif [[ "$VTE_MODE" == "auto" ]] && pkg-config --exists vte-2.91-gtk4; then
    echo "Detected vte-2.91-gtk4; enabling full PTY terminal support."
    CARGO_ARGS+=(--features vte-terminal)
fi

echo "Building $BIN_NAME (${CARGO_ARGS[*]})..."
cargo "${CARGO_ARGS[@]}"

BUILT_BIN="$SCRIPT_DIR/target/release/$BIN_NAME"
if [[ ! -x "$BUILT_BIN" ]]; then
    echo "Error: expected binary not found at $BUILT_BIN" >&2
    exit 1
fi

echo "Installing binary to $TARGET_BIN..."
run_priv install -Dm755 "$BUILT_BIN" "$TARGET_BIN"

TMP_DESKTOP="$(mktemp)"
trap 'rm -f "$TMP_DESKTOP"' EXIT
cat > "$TMP_DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=PCManFM-TypeR
GenericName=File Manager
Comment=Browse files and manage connected devices
Exec=$TARGET_BIN %U
Icon=system-file-manager
Terminal=false
StartupNotify=true
Categories=System;FileTools;FileManager;
MimeType=inode/directory;
Keywords=file;manager;folders;directory;
EOF

echo "Installing desktop entry to $DESKTOP_FILE..."
run_priv install -Dm644 "$TMP_DESKTOP" "$DESKTOP_FILE"

if command -v update-desktop-database >/dev/null 2>&1; then
    run_priv update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

echo
echo "Installed $BIN_NAME successfully!"
echo "  Binary:  $TARGET_BIN"
echo "  Desktop: $DESKTOP_FILE"

if ! $SYSTEM_INSTALL && [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
    echo
    echo "Note: $BIN_DIR is not in your PATH."
    echo "Add it to your shell config (~/.bashrc or ~/.zshrc):"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
fi
