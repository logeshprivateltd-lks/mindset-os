#!/bin/bash
# MindSet OS Strict OS-Level Focus Guard Installer for Debian 13 ("Trixie")
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
    echo "ERROR: Run as root (sudo ./install.sh)"
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "==> [Focus Guard] Installing read-only root policy & blocklists..."
mkdir -p /etc/mindset-os/focus-guard/blocklists /var/lib/mindset-focus-guard /var/log/mindset-focus-guard /run/mindset-focus-guard
cp -f "$SCRIPT_DIR/etc/mindset-os/focus-guard/policy.toml" /etc/mindset-os/focus-guard/policy.toml
cp -f "$SCRIPT_DIR/etc/mindset-os/focus-guard/edu_channels.toml" /etc/mindset-os/focus-guard/edu_channels.toml
cp -f "$SCRIPT_DIR/etc/mindset-os/focus-guard/blocklists/"*.txt /etc/mindset-os/focus-guard/blocklists/

chown -R root:root /etc/mindset-os/focus-guard
chmod 0755 /etc/mindset-os/focus-guard /etc/mindset-os/focus-guard/blocklists
chmod 0644 /etc/mindset-os/focus-guard/*.toml /etc/mindset-os/focus-guard/blocklists/*.txt

echo "==> [Focus Guard] Installing nftables anti-bypass rules & tmpfiles..."
mkdir -p /etc/nftables.d /etc/tmpfiles.d /etc/systemd/system /etc/sudoers.d /etc/apparmor.d /usr/share/applications
cp -f "$SCRIPT_DIR/etc/nftables.d/mindset-focus-guard.nft" /etc/nftables.d/mindset-focus-guard.nft
chmod 0644 /etc/nftables.d/mindset-focus-guard.nft

if [ ! -f /etc/nftables.conf ]; then
    printf '#!/usr/sbin/nft -f\nflush ruleset\n' > /etc/nftables.conf
fi
if ! grep -q '/etc/nftables.d/\*.nft' /etc/nftables.conf 2>/dev/null; then
    printf '\ninclude "/etc/nftables.d/*.nft"\n' >> /etc/nftables.conf
fi

cp -f "$SCRIPT_DIR/etc/tmpfiles.d/mindset-focus-guard.conf" /etc/tmpfiles.d/mindset-focus-guard.conf
systemd-tmpfiles --create /etc/tmpfiles.d/mindset-focus-guard.conf || true

cp -f "$SCRIPT_DIR/etc/systemd/system/mindset-focus-guard.service" /etc/systemd/system/mindset-focus-guard.service
chmod 0644 /etc/systemd/system/mindset-focus-guard.service

cp -f "$SCRIPT_DIR/etc/sudoers.d/mindset-focus-guard" /etc/sudoers.d/mindset-focus-guard
chown root:root /etc/sudoers.d/mindset-focus-guard
chmod 0440 /etc/sudoers.d/mindset-focus-guard

cp -f "$SCRIPT_DIR/etc/apparmor.d/usr.local.bin.ms-runner" /etc/apparmor.d/usr.local.bin.ms-runner
if command -v apparmor_parser >/dev/null 2>&1 && [ -d /sys/kernel/security/apparmor ]; then
    apparmor_parser -r /etc/apparmor.d/usr.local.bin.ms-runner || true
fi

echo "==> [Focus Guard] Locking DNS (/etc/resolv.conf -> 127.0.0.1) & disabling systemd-resolved stub..."
systemctl disable --now systemd-resolved 2>/dev/null || true
systemctl mask systemd-resolved 2>/dev/null || true
if [ -d /run/systemd/system ]; then
    chattr -i /etc/resolv.conf 2>/dev/null || true
fi
rm -f /etc/resolv.conf
printf 'nameserver 127.0.0.1\noptions edns0\n' > /etc/resolv.conf
chmod 0444 /etc/resolv.conf
if [ -d /run/systemd/system ]; then
    chattr +i /etc/resolv.conf 2>/dev/null || true
fi

# Configure NetworkManager not to overwrite our read-only 127.0.0.1 resolv.conf
mkdir -p /etc/NetworkManager/conf.d
cat << 'EOF' > /etc/NetworkManager/conf.d/10-focus-guard-dns.conf
[main]
dns=none
systemd-resolved=false
EOF

echo "==> [Focus Guard] Routing x-www-browser & xdg-open strictly through ms-runner..."
cp -f "$SCRIPT_DIR/etc/xdg/applications/ms-runner.desktop" /usr/share/applications/ms-runner.desktop
if [ -x /usr/local/bin/ms-runner ] && command -v update-alternatives >/dev/null 2>&1; then
    update-alternatives --install /usr/bin/x-www-browser x-www-browser /usr/local/bin/ms-runner 250 || true
    update-alternatives --set x-www-browser /usr/local/bin/ms-runner || true
fi
if command -v xdg-mime >/dev/null 2>&1; then
    xdg-mime default ms-runner.desktop x-scheme-handler/http || true
    xdg-mime default ms-runner.desktop x-scheme-handler/https || true
fi

# Harden /tmp mount with noexec on persistent systems when running outside chroot
if [ -d /run/systemd/system ] && [ -f /etc/fstab ] && ! grep -q '/tmp.*noexec' /etc/fstab; then
    printf 'tmpfs /tmp tmpfs defaults,noexec,nosuid,nodev 0 0\n' >> /etc/fstab || true
fi

if [ -d /run/systemd/system ]; then
    systemctl daemon-reload
    systemctl enable --now nftables.service || true
    systemctl enable --now mindset-focus-guard.service || true
    nft -f /etc/nftables.d/mindset-focus-guard.nft || true
else
    systemctl enable nftables.service 2>/dev/null || true
    systemctl enable mindset-focus-guard.service 2>/dev/null || true
fi

echo "==> [Focus Guard] Installation complete."
