# MindSet OS — Auto-start X11 Kiosk on TTY1 after passwordless autologin
if [ -z "${DISPLAY:-}" ] && [ "$(tty 2>/dev/null || true)" = "/dev/tty1" ]; then
    export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
    mkdir -p "$XDG_RUNTIME_DIR"
    chmod 0700 "$XDG_RUNTIME_DIR" 2>/dev/null || true

    # Ensure Plymouth releases DRM master before Xorg claims the display
    if command -v plymouth >/dev/null 2>&1; then
        plymouth quit --wait >/dev/null 2>&1 || true
    fi

    # Clear stale X11 locks from any abrupt VM power-off
    rm -f /tmp/.X0-lock /tmp/.X11-unix/X0 2>/dev/null || true

    # Launch X11 cleanly; surface real diagnostic logs instead of silent black loop if Xorg exits
    startx -- -keeptty > /tmp/mindset-xorg.log 2>&1
    X_RC=$?

    printf '\033[2J\033[H'
    echo "========================================================================"
    echo "  MindSet OS — X11 Session Exited (status: $X_RC)"
    echo "========================================================================"
    echo "Recent /tmp/mindset-xorg.log:"
    tail -n 20 /tmp/mindset-xorg.log 2>/dev/null || true
    echo "------------------------------------------------------------------------"
    echo "Recent /tmp/mindset-os.log:"
    tail -n 15 /tmp/mindset-os.log 2>/dev/null || true
    echo "------------------------------------------------------------------------"
    read -r -p "Press [Enter] to retry desktop, or type 'bash' for maintenance shell: " _ms_choice
    if [ "$_ms_choice" = "bash" ]; then
        exec bash -l
    fi
    exec startx -- -keeptty
fi
