#!/usr/bin/env bash
# ==============================================================================
# MindSet OS — Patch Manifest & Offline Demo UI Patch Generator
# ==============================================================================
# Usage:
#   ./iso-builder/generate-patch-manifest.sh [VERSION] [BASE_URL] [OUT_DIR]
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

VERSION="${1:-2.0.1}"
BASE_URL="${2:-https://updates.mindset-os.org/releases/v${VERSION}}"
OUT_DIR="${3:-$WORKSPACE_ROOT/dist-updates}"
RELEASE_DATE="$(date -u +%Y-%m-%d)"

BIN_PATH="$WORKSPACE_ROOT/target/release/mindset-os"
if [ ! -f "$BIN_PATH" ]; then
    echo "ERROR: Release binary not found at $BIN_PATH" >&2
    echo "Build it first with: cargo build --release --bin mindset-os" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"

BIN_SHA256="$(sha256sum "$BIN_PATH" | awk '{print $1}')"
BIN_SIZE="$(stat -c %s "$BIN_PATH" 2>/dev/null || wc -c < "$BIN_PATH" | tr -d ' ')"

cat > "$OUT_DIR/demo-ui-patch.json" << EOF
{
  "version": "${VERSION}",
  "accent_color": "Teal",
  "corner_radius": 12.0,
  "ui_scale": 1.0,
  "i18n_overrides": {},
  "extra_blocked_domains": ["twitch.tv", "discord.com"]
}
EOF

UI_SHA256="$(sha256sum "$OUT_DIR/demo-ui-patch.json" | awk '{print $1}')"

cat > "$OUT_DIR/manifest.json" << EOF
{
  "latest_version": "${VERSION}",
  "channel": "stable",
  "release_date": "${RELEASE_DATE}",
  "patch_type": "SystemBinaryPatch",
  "changelog": [
    "Zero-restart UI hot-patch support",
    "1-second atomic binary swap & rollback"
  ],
  "ui_patch": {
    "url": "${BASE_URL}/demo-ui-patch.json",
    "sha256": "${UI_SHA256}"
  },
  "linux_binary": {
    "url": "${BASE_URL}/mindset-os",
    "sha256": "${BIN_SHA256}",
    "size_bytes": ${BIN_SIZE}
  },
  "windows_binary": null
}
EOF

echo "Generated:"
echo "  $OUT_DIR/manifest.json (linux sha256=$BIN_SHA256, size=$BIN_SIZE)"
echo "  $OUT_DIR/demo-ui-patch.json (sha256=$UI_SHA256)"
