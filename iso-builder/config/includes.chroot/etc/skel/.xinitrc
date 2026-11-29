#!/bin/sh
# ==============================================================================
# MindSet OS — Plug-and-Play X11 Kiosk Session (.xinitrc)
# ==============================================================================
# Launches frameless fullscreen MindSet OS over minimal Openbox with:
# - Clean Plymouth DRM handoff & X11 background/pointer initialization (no black screen)
# - DPMS & screen blanking disabled for continuous hardware showcase
# - Software 2D framebuffer (ICED_BACKEND=tiny-skia) automatically engaged inside VMs
#   or nomodeset so Mesa lavapipe/llvmpipe never black-screens on VirtualBox VMSVGA
# - Resilient auto-recovery loop logging stdout/stderr to /tmp/mindset-os.log
# ==============================================================================

export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
export LC_ALL="C.UTF-8"
export LANG="C.UTF-8"
export RUST_BACKTRACE=1
export XDG_SESSION_TYPE="x11"
export WINIT_UNIX_BACKEND="x11"
export MINDSET_LIVE_DEMO="1"
export XCURSOR_SIZE="${XCURSOR_SIZE:-24}"

if [ -z "${XDG_RUNTIME_DIR:-}" ]; then
    export XDG_RUNTIME_DIR="/run/user/$(id -u)"
fi
mkdir -p "$XDG_RUNTIME_DIR" "$HOME/.local/share/mindset-os/vault" \
    "$HOME/.local/share/mindset-os/capsules" "$HOME/.mindset_data"
chmod 0700 "$XDG_RUNTIME_DIR" 2>/dev/null || true

# Release Plymouth if still holding DRM master
if command -v plymouth >/dev/null 2>&1; then
    plymouth quit --wait >/dev/null 2>&1 || true
fi

# Start DBus session bus if needed for webkit/x11 desktop integration
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ] && command -v dbus-launch >/dev/null 2>&1; then
    eval "$(dbus-launch --sh-syntax)" >/dev/null 2>&1 || true
fi

# Keep display awake permanently during live hardware demos
if command -v xset >/dev/null 2>&1; then
    xset s off >/dev/null 2>&1 || true
    xset -dpms >/dev/null 2>&1 || true
    xset s noblank >/dev/null 2>&1 || true
fi

# Initialize best mode only if Xorg lacks an active mode & set obsidian root + visible cursor immediately
if command -v xrandr >/dev/null 2>&1; then
    if ! xrandr --current 2>/dev/null | grep -q '\*'; then
        xrandr --auto >/dev/null 2>&1 || true
    fi
fi
if command -v xsetroot >/dev/null 2>&1; then
    xsetroot -solid "#090b12" -cursor_name left_ptr >/dev/null 2>&1 || true
fi

# Ensure PipeWire audio stack is up cleanly for rodio
if command -v pipewire >/dev/null 2>&1 && ! pgrep -x pipewire >/dev/null 2>&1; then
    pipewire >/tmp/pipewire.log 2>&1 &
    sleep 0.2
    command -v wireplumber >/dev/null 2>&1 && wireplumber >/tmp/wireplumber.log 2>&1 &
    command -v pipewire-pulse >/dev/null 2>&1 && pipewire-pulse >/tmp/pipewire-pulse.log 2>&1 &
fi

# Seed user Openbox frameless appliance config if missing
OPENBOX_CFG="$HOME/.config/openbox/rc.xml"
if [ ! -f "$OPENBOX_CFG" ] && [ -f "/etc/skel/.config/openbox/rc.xml" ]; then
    mkdir -p "$HOME/.config/openbox"
    cp -f "/etc/skel/.config/openbox/rc.xml" "$OPENBOX_CFG"
fi

start_openbox() {
    if [ -f "$OPENBOX_CFG" ]; then
        openbox --config-file "$OPENBOX_CFG" >/tmp/openbox.log 2>&1 &
    else
        openbox >/tmp/openbox.log 2>&1 &
    fi
    OPENBOX_PID=$!

    # Wait briefly for Openbox EWMH registration so maximized placement never races
    i=0
    while [ "$i" -lt 25 ]; do
        if command -v xprop >/dev/null 2>&1 && xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | grep -q "window id"; then
            break
        fi
        if ! kill -0 "$OPENBOX_PID" 2>/dev/null; then
            break
        fi
        sleep 0.1
        i=$((i + 1))
    done
}

# Seed user XRender compositor config (prevents tear/glimpse during softbuffer repaints)
PICOM_CFG="$HOME/.config/picom/picom.conf"
if [ ! -f "$PICOM_CFG" ] && [ -f "/etc/skel/.config/picom/picom.conf" ]; then
    mkdir -p "$HOME/.config/picom"
    cp -f "/etc/skel/.config/picom/picom.conf" "$PICOM_CFG"
fi

start_picom() {
    command -v picom >/dev/null 2>&1 || return 0
    if [ -f "$PICOM_CFG" ]; then
        picom --config "$PICOM_CFG" >/tmp/picom.log 2>&1 &
    else
        picom --backend xrender >/tmp/picom.log 2>&1 &
    fi
    PICOM_PID=$!
    sleep 0.15
}

start_openbox
start_picom

# Configure renderer backend carefully:
# NOTE: Mesa's software Vulkan ICD (lavapipe) makes `vulkaninfo --summary` return 0
# inside VirtualBox/QEMU, which would otherwise trigger broken Vulkan/GL swapchains
# on VMSVGA. Always use pure CPU `tiny-skia` software framebuffer inside VMs/nomodeset!
VIRT_ENV="none"
if command -v systemd-detect-virt >/dev/null 2>&1; then
    VIRT_ENV="$(systemd-detect-virt 2>/dev/null || echo none)"
fi

NOMODESET=0
if grep -qw "nomodeset" /proc/cmdline 2>/dev/null; then
    NOMODESET=1
fi

if [ "$VIRT_ENV" != "none" ] || [ "$NOMODESET" -eq 1 ]; then
    export ICED_BACKEND="tiny-skia"
    export LIBGL_ALWAYS_SOFTWARE="1"
    export MESA_LOADER_DRIVER_OVERRIDE="llvmpipe"
    export LP_NUM_THREADS="${LP_NUM_THREADS:-2}"
    export MINDSET_LOW_OVERHEAD="1"
else
    HW_VULKAN=false
    if command -v vulkaninfo >/dev/null 2>&1; then
        VK_OUT="$(vulkaninfo --summary 2>/dev/null || true)"
        if [ -n "$VK_OUT" ] && ! printf '%s\n' "$VK_OUT" | grep -qiE "llvmpipe|lavapipe|swiftshader|TYPE_CPU"; then
            HW_VULKAN=true
        fi
    fi

    if [ "$HW_VULKAN" = true ]; then
        export WGPU_BACKEND="${WGPU_BACKEND:-vulkan}"
        export ICED_BACKEND="${ICED_BACKEND:-wgpu,tiny-skia}"
    else
        export WGPU_BACKEND="${WGPU_BACKEND:-gl}"
        export ICED_BACKEND="${ICED_BACKEND:-wgpu,tiny-skia}"
    fi
fi

# Locate MindSet OS desktop shell binary
APP_BIN=""
for candidate in /usr/local/bin/mindset-os /opt/mindset-os/bin/mindset-os /usr/local/bin/mindset-shell; do
    if [ -x "$candidate" ]; then
        APP_BIN="$candidate"
        break
    fi
done

if [ -z "$APP_BIN" ]; then
    echo "CRITICAL: /usr/local/bin/mindset-os binary not found!" >> /tmp/mindset-os.log
    if command -v xmessage >/dev/null 2>&1; then
        xmessage -center "MindSet OS Error: /usr/local/bin/mindset-os binary missing. Check ISO staging."
    fi
    exec openbox
fi

# Resilient restart loop: keep logs and recover automatically within 1s if exited
CRASH_COUNT=0
while true; do
    if [ -z "${OPENBOX_PID:-}" ] || ! kill -0 "$OPENBOX_PID" 2>/dev/null; then
        start_openbox
    fi
    if command -v picom >/dev/null 2>&1 && { [ -z "${PICOM_PID:-}" ] || ! kill -0 "$PICOM_PID" 2>/dev/null; }; then
        start_picom
    fi

    {
        echo "=================================================================="
        echo " MindSet OS Launch: $(date) | attempt=$((CRASH_COUNT + 1))"
        echo " VIRTHOST=$VIRT_ENV | ICED_BACKEND=${ICED_BACKEND:-unset} | WGPU_BACKEND=${WGPU_BACKEND:-unset} | BIN=$APP_BIN"
        echo "=================================================================="
    } >> /tmp/mindset-os.log

    EXIT_CODE=0
    "$APP_BIN" --maximized --skip-boot >> /tmp/mindset-os.log 2>&1 || EXIT_CODE=$?

    echo "[MindSet X11] Process exited with code=$EXIT_CODE at $(date)" >> /tmp/mindset-os.log
    CRASH_COUNT=$((CRASH_COUNT + 1))

    # Automatically fall back to crash-proof 2D tiny-skia framebuffer after any exit failure
    export ICED_BACKEND="tiny-skia"
    export LIBGL_ALWAYS_SOFTWARE="1"
    export MESA_LOADER_DRIVER_OVERRIDE="llvmpipe"
    export LP_NUM_THREADS="2"
    export MINDSET_LOW_OVERHEAD="1"

    if [ "$CRASH_COUNT" -ge 5 ]; then
        echo "[MindSet X11] Repeated exits ($CRASH_COUNT). Displaying diagnostic dialog." >> /tmp/mindset-os.log
        if command -v xmessage >/dev/null 2>&1; then
            xmessage -center -buttons "Retry MindSet OS:0,Exit Session:1" -file /tmp/mindset-os.log || true
        fi
        CRASH_COUNT=0
    fi

    sleep 1
done
