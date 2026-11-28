# MindSet OS — Debian 13 ("Trixie") Derivative `.iso` Builder

Builds a reproducible, bootable **Debian 13 ("Trixie") x86_64 Tails-style Live ISO** (`mindset-os-live-amd64.hybrid.iso`) using upstream Debian `live-build` with fast `zstd` SquashFS compression, `noswap` + internal-drive automount protection, and direct autologin into the Pure-Rust MindSet OS graphical shell (`labwc` / `openbox` fallback + `mindset-shell`).

## Architecture

- **Bootloader:** Hybrid UEFI (`grub-efi`) + Legacy BIOS (`syslinux` / `isolinux`)
- **Base OS:** Debian 13 (`trixie`) `amd64` with `main contrib non-free non-free-firmware`, `--debian-installer none`, `noswap`
- **Minimal Graphics Stack:** `xorg`, `xinit`, `openbox`, `x11-xserver-utils`, `dbus-x11`, `labwc`, `greetd`, `mesa-vulkan-drivers`, `libgl1-mesa-dri`, `vulkan-tools`, `firmware-linux-nonfree`
- **Core Services & Media:** `NetworkManager`, `pipewire`, `pipewire-pulse`, `wireplumber`, `alsa-utils`, `ca-certificates`, `fonts-noto`, `fonts-noto-core`, `fonts-lohit-taml`
- **Internal Drive Protection:** `/etc/udev/rules.d/80-no-automount-internal.rules` + `/etc/polkit-1/rules.d/10-no-automount-internal.rules`

## Automated Build on GitHub Actions

Every push to `master` or `main` (and manual `workflow_dispatch`) triggers [`.github/workflows/build-iso.yml`](../.github/workflows/build-iso.yml), which:
1. Spins up a native `debian:trixie` container so Rust release binaries link strictly against Debian 13 `glibc`.
2. Executes `cargo build --release --bin mindset-shell --bin mindset-os -p mindset-focus-guard`.
3. Runs `./build-iso.sh` inside `iso-builder/`.
4. Verifies hybrid El-Torito boot tables (`xorriso`), runs headless QEMU smoke boot, and uploads `mindset-os-live-amd64.hybrid.iso` + `.sha256` + `build.log`.

## Manual Local Build (Debian 13 Host / Ext4 Only)

```bash
# On native ext4/btrfs Linux filesystem with >= 20 GB free space:
sudo apt-get update && sudo apt-get install -y live-build debootstrap xorriso squashfs-tools qemu-system-x86
cargo build --release --bin mindset-shell --bin mindset-os -p mindset-focus-guard
cd iso-builder
sudo ./build-iso.sh
```

## Boot Verification in QEMU/KVM

```bash
qemu-system-x86_64 -enable-kvm -m 4096 -smp 4 \
  -vga virtio -display gtk,gl=on \
  -cdrom mindset-os-live-amd64.hybrid.iso
```

## Flash to USB Drive

```bash
# Linux dd (replace /dev/sdX with target USB block device):
sudo dd if=mindset-os-live-amd64.hybrid.iso of=/dev/sdX bs=4M status=progress oflag=sync
```
Or copy `mindset-os-live-amd64.hybrid.iso` directly onto a Ventoy USB partition.
