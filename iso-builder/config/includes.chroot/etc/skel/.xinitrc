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
# on VMSVGA. Use systemd-detect-virt --vm --quiet to switch seamlessly between VMs
# (CPU tiny-skia + software GL) and bare-metal Live USBs (hardware wgpu Vulkan/GL).
VIRT_ENV="none"
IS_VM=0
if command -v systemd-detect-virt >/dev/null 2>&1 && systemd-detect-virt --vm --quiet; then
    IS_VM=1
    VIRT_ENV="$(systemd-detect-virt --vm 2>/dev/null || echo vm)"
elif grep -qw "nomodeset" /proc/cmdline 2>/dev/null; then
    IS_VM=1
    VIRT_ENV="nomodeset"
fi

if [ "$IS_VM" -eq 1 ]; then
    export ICED_BACKEND="tiny-skia"
    export MINDSET_RENDER_PROFILE="vm"
    export LIBGL_ALWAYS_SOFTWARE="1"
    export MESA_LOADER_DRIVER_OVERRIDE="llvmpipe"
    export LP_NUM_THREADS="${LP_NUM_THREADS:-2}"
    export MINDSET_LOW_OVERHEAD="1"
else
    unset ICED_BACKEND
    export MINDSET_RENDER_PROFILE="native"
fi

export OLLAMA_HOST="127.0.0.1:11434"
export OLLAMA_MODELS="/opt/mindset/ollama/models"
export OLLAMA_NUM_PARALLEL="1"
export OLLAMA_MAX_LOADED_MODELS="1"

if [ -x /usr/local/bin/ollama ]; then
    if ! curl -sf --max-time 1 "http://127.0.0.1:11434/api/tags" >/dev/null 2>&1; then
        /usr/local/bin/ollama serve >/tmp/mindset-ollama.log 2>&1 &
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
        echo " VIRTHOST=$VIRT_ENV | PROFILE=${MINDSET_RENDER_PROFILE:-unset} | ICED_BACKEND=${ICED_BACKEND:-unset} | BIN=$APP_BIN"
        echo "=================================================================="
    } >> /tmp/mindset-os.log

    EXIT_CODE=0
    "$APP_BIN" --maximized --skip-boot >> /tmp/mindset-os.log 2>&1 || EXIT_CODE=$?

    echo "[MindSet X11] Process exited with code=$EXIT_CODE at $(date)" >> /tmp/mindset-os.log
    if [ "$EXIT_CODE" -eq 42 ]; then
        echo "[MindSet X11] Hot-reload requested (exit 42); restarting immediately." >> /tmp/mindset-os.log
        sleep 0.1
        continue
    fi
    CRASH_COUNT=$((CRASH_COUNT + 1))

    # Automatically fall back to crash-proof 2D tiny-skia framebuffer after non-zero exit failure
    if [ "$EXIT_CODE" -ne 0 ]; then
        export ICED_BACKEND="tiny-skia"
        export MINDSET_RENDER_PROFILE="vm"
        export LIBGL_ALWAYS_SOFTWARE="1"
        export MESA_LOADER_DRIVER_OVERRIDE="llvmpipe"
        export LP_NUM_THREADS="2"
        export MINDSET_LOW_OVERHEAD="1"
    fi

    if [ "$CRASH_COUNT" -ge 5 ]; then
        echo "[MindSet X11] Repeated exits ($CRASH_COUNT). Displaying diagnostic dialog." >> /tmp/mindset-os.log
        if command -v xmessage >/dev/null 2>&1; then
            xmessage -center -buttons "Retry MindSet OS:0,Exit Session:1" -file /tmp/mindset-os.log || true
        fi
        CRASH_COUNT=0
    fi

    sleep 1
done
