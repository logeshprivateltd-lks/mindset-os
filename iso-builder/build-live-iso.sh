#!/usr/bin/env bash
# ==============================================================================
# MindSet OS — One-Command Debian 13 (Trixie) Tails-Style Live USB ISO Builder
# ==============================================================================
# Compiles MindSet OS (x86_64 release), strips debug symbols, stages binaries
# into the live chroot overlay, and builds mindset-os-live-amd64.hybrid.iso.
#
# Usage:
#   ./iso-builder/build-live-iso.sh            # Standard fast zstd Live USB ISO
#   ./iso-builder/build-live-iso.sh --toram    # Appends 'toram' if ISO < 2.5 GB
# ==============================================================================
set -euo pipefail

TORAM=0
SKIP_MODEL=0
MINDSET_OLLAMA_MODEL="${MINDSET_OLLAMA_MODEL:-qwen2.5:1.5b}"
for arg in "$@"; do
    case "$arg" in
        --toram)
            TORAM=1
            ;;
        --skip-model)
            SKIP_MODEL=1
            ;;
        -h|--help)
            cat << 'EOF'
Usage: ./iso-builder/build-live-iso.sh [OPTIONS]

Options:
  --toram       Append 'toram' to --bootappend-live and verify ISO < 2.5 GB for RAM boot.
  --skip-model  Bundle Ollama binary without pre-pulling the offline LLM model (fast UI test builds).
  -h, --help    Show this help message.
EOF
            exit 0
            ;;
        *)
            echo "ERROR: Unknown option '$arg'. Use --help for usage." >&2
            exit 1
            ;;
    esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
ISO_DIR="$SCRIPT_DIR"
CHROOT_BIN_DIR="$ISO_DIR/config/includes.chroot/usr/local/bin"
ISO_NAME="mindset-os-live"
ISO_FILE="${ISO_NAME}-amd64.hybrid.iso"
TORAM_MAX_BYTES=2684354560 # 2.5 GiB (2.5 * 1024^3)

echo "========================================================================"
echo "  MindSet OS — Debian 13 (Trixie) Live USB ISO Builder"
echo "========================================================================"

# ------------------------------------------------------------------------------
# 1. Safety & Environment Checks (Linux + Native ext4/btrfs/xfs Required)
# ------------------------------------------------------------------------------
OS_NAME="$(uname -s || true)"
if [ "$OS_NAME" != "Linux" ]; then
    echo "ERROR: This script must run on native Linux (detected OS: $OS_NAME)." >&2
    echo "Copy this repository to a native Linux ext4 directory such as ~/mindsetos and re-run." >&2
    exit 1
fi

FS_TYPE="$(stat -f -c %T "$WORKSPACE_ROOT" 2>/dev/null || df -PT "$WORKSPACE_ROOT" | awk 'NR==2 {print $2}' || echo unknown)"
FS_TYPE_LC="$(printf '%s' "$FS_TYPE" | tr '[:upper:]' '[:lower:]')"
MOUNT_SOURCE="$(df -PT "$WORKSPACE_ROOT" 2>/dev/null | awk 'NR==2 {print $1}' || true)"

IS_BAD_MOUNT=0
case "$WORKSPACE_ROOT" in
    /mnt/c|/mnt/c/*|/mnt/[a-z]|/mnt/[a-z]/*)
        IS_BAD_MOUNT=1
        ;;
esac
case "$FS_TYPE_LC" in
    vboxsf|ntfs|ntfs3|drvfs|9p|cifs|smb*|fuseblk|vfat|exfat|msdos)
        IS_BAD_MOUNT=1
        ;;
esac

if [ "$IS_BAD_MOUNT" -eq 1 ]; then
    cat >&2 << EOF
ERROR: Unsafe non-POSIX / Windows host mount detected!
  Path       : $WORKSPACE_ROOT
  Filesystem : $FS_TYPE ($MOUNT_SOURCE)

Building a Debian chroot on /mnt/c, vboxsf, ntfs, or drvfs breaks Linux symlinks,
dpkg setuid permissions, and ext4/SquashFS ownership, causing broken ISOs.

Copy the repository onto a native Linux ext4 path first:
  mkdir -p ~/mindsetos && cp -a "$WORKSPACE_ROOT/." ~/mindsetos/
  cd ~/mindsetos && ./iso-builder/build-live-iso.sh
EOF
    exit 1
fi

# Include user cargo bin in PATH if rustup is installed under ~/.cargo/bin
if [ -d "${HOME:-}/.cargo/bin" ]; then
    PATH="${HOME}/.cargo/bin:${PATH}"
    export PATH
fi

MISSING_TOOLS=()
for tool in cargo lb strip mksquashfs; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        MISSING_TOOLS+=("$tool")
    fi
done

if [ "${#MISSING_TOOLS[@]}" -gt 0 ]; then
    echo "ERROR: Missing required build tool(s): ${MISSING_TOOLS[*]}" >&2
    echo "Install missing packages on Debian/Ubuntu with:" >&2
    echo "  sudo apt update && sudo apt install -y cargo binutils live-build debootstrap xorriso squashfs-tools" >&2
    exit 1
fi

# ------------------------------------------------------------------------------
# 2. Compile & Stage Pure-Rust Release Binaries
# ------------------------------------------------------------------------------
echo "==> [1/4] Compiling MindSet OS release binaries from $WORKSPACE_ROOT..."
cd "$WORKSPACE_ROOT"
cargo build --release --bin mindset-os --bin mindset-shell

# Build Focus Guard companion binaries when headers/toolchain are available
STAGED_BINARIES=(mindset-os mindset-shell)
if cargo build --release -p mindset-focus-guard; then
    STAGED_BINARIES+=(mindset-focus-guard)
else
    echo "    [Note] Skipping optional mindset-focus-guard build."
fi
if cargo build --release -p focus-guard-daemon; then
    STAGED_BINARIES+=(focus-guard-daemon)
else
    echo "    [Note] Skipping optional focus-guard-daemon build."
fi
if command -v pkg-config >/dev/null 2>&1 && pkg-config --exists webkit2gtk-4.1 gtk+-3.0 2>/dev/null; then
    if cargo build --release -p ms-runner; then
        STAGED_BINARIES+=(ms-runner)
    fi
else
    echo "    [Note] libwebkit2gtk-4.1-dev / libgtk-3-dev not installed; skipping optional ms-runner binary."
fi

echo "==> [2/4] Stripping debug symbols & staging binaries into $CHROOT_BIN_DIR..."
mkdir -p "$CHROOT_BIN_DIR"
for bin_name in "${STAGED_BINARIES[@]}"; do
    SRC_BIN="$WORKSPACE_ROOT/target/release/$bin_name"
    if [ ! -f "$SRC_BIN" ]; then
        echo "ERROR: Expected release binary not found: $SRC_BIN" >&2
        exit 1
    fi
    strip "$SRC_BIN"
    cp -f "$SRC_BIN" "$CHROOT_BIN_DIR/$bin_name"
    chmod 0755 "$CHROOT_BIN_DIR/$bin_name"
done

# Stage default wallpaper assets and Focus Guard config if present in repo
if [ -f "$WORKSPACE_ROOT/assets/wallpaper.jpg" ]; then
    mkdir -p "$ISO_DIR/config/includes.chroot/usr/share/mindset-os" \
        "$ISO_DIR/config/includes.chroot/opt/mindset-os/assets"
    cp -f "$WORKSPACE_ROOT/assets/wallpaper.jpg" "$ISO_DIR/config/includes.chroot/usr/share/mindset-os/wallpaper.jpg"
    cp -f "$WORKSPACE_ROOT/assets/wallpaper.jpg" "$ISO_DIR/config/includes.chroot/opt/mindset-os/assets/wallpaper.jpg"
fi

if [ -d "$WORKSPACE_ROOT/packaging/debian/focus-guard" ]; then
    mkdir -p "$ISO_DIR/config/includes.chroot/opt/mindset-os/focus-guard"
    cp -rf "$WORKSPACE_ROOT/packaging/debian/focus-guard/." "$ISO_DIR/config/includes.chroot/opt/mindset-os/focus-guard/"
    chmod +x "$ISO_DIR/config/includes.chroot/opt/mindset-os/focus-guard/install.sh" \
        "$ISO_DIR/config/includes.chroot/opt/mindset-os/focus-guard/tests/pentest_bypass.sh" 2>/dev/null || true
    if [ -f "$WORKSPACE_ROOT/packaging/debian/focus-guard/firefox/policies.json" ]; then
        mkdir -p "$ISO_DIR/config/includes.chroot/etc/firefox/policies"
        cp -f "$WORKSPACE_ROOT/packaging/debian/focus-guard/firefox/policies.json" \
            "$ISO_DIR/config/includes.chroot/etc/firefox/policies/policies.json"
    fi
fi

# ------------------------------------------------------------------------------
# 2.5 Bundle Ollama Runtime & Pre-Pulled Offline LLM Model
# ------------------------------------------------------------------------------
OLLAMA_CACHE_DIR="$ISO_DIR/.cache"
OLLAMA_TARBALL="$OLLAMA_CACHE_DIR/ollama-linux-amd64.tar.zst"
OLLAMA_URL="https://github.com/ollama/ollama/releases/latest/download/ollama-linux-amd64.tar.zst"
CHROOT_LOCAL_DIR="$ISO_DIR/config/includes.chroot/usr/local"
OLLAMA_BIN="$CHROOT_LOCAL_DIR/bin/ollama"
ISO_MODELS_DIR="$ISO_DIR/config/includes.chroot/opt/mindset/ollama/models"

echo "==> [2.5/4] Bundling Ollama runtime into $CHROOT_LOCAL_DIR..."
mkdir -p "$OLLAMA_CACHE_DIR" "$CHROOT_LOCAL_DIR" "$ISO_MODELS_DIR"
if [ ! -f "$OLLAMA_TARBALL" ]; then
    echo "    Downloading $OLLAMA_URL..."
    curl -fL "$OLLAMA_URL" -o "$OLLAMA_TARBALL.tmp"
    mv -f "$OLLAMA_TARBALL.tmp" "$OLLAMA_TARBALL"
else
    echo "    Using cached $OLLAMA_TARBALL"
fi
tar --zstd -xf "$OLLAMA_TARBALL" -C "$CHROOT_LOCAL_DIR"
chmod 0755 "$OLLAMA_BIN"

TEMP_OLLAMA_PID=""
cleanup_temp_ollama() {
    if [ -n "${TEMP_OLLAMA_PID:-}" ] && kill -0 "$TEMP_OLLAMA_PID" 2>/dev/null; then
        kill "$TEMP_OLLAMA_PID" 2>/dev/null || true
        wait "$TEMP_OLLAMA_PID" 2>/dev/null || true
    fi
}
trap cleanup_temp_ollama EXIT

if [ "$SKIP_MODEL" -eq 0 ]; then
    echo "    Pre-pulling offline model '$MINDSET_OLLAMA_MODEL' into $ISO_MODELS_DIR..."
    OLLAMA_HOST="127.0.0.1:11435" OLLAMA_MODELS="$ISO_MODELS_DIR" "$OLLAMA_BIN" serve >/tmp/mindset-iso-ollama-pull.log 2>&1 &
    TEMP_OLLAMA_PID=$!

    i=0
    while [ "$i" -lt 15 ]; do
        if curl -sf --max-time 1 "http://127.0.0.1:11435/api/tags" >/dev/null 2>&1; then
            break
        fi
        sleep 1
        i=$((i + 1))
    done

    OLLAMA_HOST="127.0.0.1:11435" OLLAMA_MODELS="$ISO_MODELS_DIR" "$OLLAMA_BIN" pull "$MINDSET_OLLAMA_MODEL"
    cleanup_temp_ollama
    TEMP_OLLAMA_PID=""
else
    echo "    [--skip-model enabled] Skipping offline LLM model pre-pull."
fi

# ------------------------------------------------------------------------------
# 3. Configure & Build Debian 13 (Trixie) Hybrid ISO
# ------------------------------------------------------------------------------
echo "==> [3/4] Configuring & building Debian 13 hybrid ISO in $ISO_DIR..."
cd "$ISO_DIR"
chmod +x auto/* config/hooks/live/*

sudo lb clean --binary

BASE_BOOTAPPEND="boot=live components quiet splash locales=en_US.UTF-8 keyboard-layouts=us noswap"
if [ "$TORAM" -eq 1 ]; then
    echo "    [--toram enabled] Configuring instant RAM-speed boot parameter (toram)."
    sudo lb config --bootappend-live "$BASE_BOOTAPPEND toram"
else
    sudo lb config
fi

set +e
sudo lb build 2>&1 | tee build.log
BUILD_RC=${PIPESTATUS[0]}
set -e

if [ "$BUILD_RC" -ne 0 ]; then
    echo "ERROR: live-build failed (exit code $BUILD_RC). Inspect $ISO_DIR/build.log." >&2
    exit "$BUILD_RC"
fi

# ------------------------------------------------------------------------------
# 4. Verify ISO Output, Size Check (< 2.5 GB for --toram), & Ventoy USB Instructions
# ------------------------------------------------------------------------------
echo "==> [4/4] Verifying final hybrid ISO image..."
if [ ! -f "$ISO_DIR/$ISO_FILE" ]; then
    echo "ERROR: Expected ISO image was NOT produced: $ISO_DIR/$ISO_FILE" >&2
    echo "Check $ISO_DIR/build.log for details." >&2
    exit 1
fi

ISO_BYTES="$(stat -c %s "$ISO_DIR/$ISO_FILE")"
ISO_HUMAN="$(ls -lh "$ISO_DIR/$ISO_FILE" | awk '{print $5}')"

echo "========================================================================"
echo "  SUCCESS: Built $ISO_DIR/$ISO_FILE"
echo "  Size   : $ISO_HUMAN ($ISO_BYTES bytes)"
if [ "$ISO_BYTES" -ge "$TORAM_MAX_BYTES" ]; then
    echo "  WARNING : ISO is >= 2.5 GB ($ISO_HUMAN); skip '--toram' automatically on <= 4 GB RAM machines!" >&2
elif [ "$TORAM" -eq 1 ]; then
    echo "  RAM Boot (--toram) : OK — under 2.5 GB limit for instant RAM-speed execution."
else
    echo "  Tip    : ISO is under 2.5 GB; re-run with '--toram' for instant RAM-speed boot!"
fi
echo "------------------------------------------------------------------------"
echo "  Copy directly onto your Ventoy USB 3.0 drive:"
echo "    cp \"$ISO_DIR/$ISO_FILE\" /media/\$USER/Ventoy/"
echo "    sync"
echo "  (Or inspect mounted USB path with 'lsblk -f' and replace '/media/\$USER/Ventoy/')"
echo "========================================================================"
