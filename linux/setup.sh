#!/usr/bin/env bash
# Transcribber on CachyOS / Arch (KDE Plasma, Wayland): installs deps, builds, installs, sets up typing.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> Packages"
pkgs=(base-devel webkit2gtk-4.1 libayatana-appindicator alsa-lib ydotool wl-clipboard)
command -v cargo >/dev/null || pkgs+=(rust)
sudo pacman -S --needed --noconfirm "${pkgs[@]}"

echo "==> Typing permission (ydotool needs /dev/uinput)"
echo 'KERNEL=="uinput", GROUP="input", MODE="0660", OPTIONS+="static_node=uinput"' \
  | sudo tee /etc/udev/rules.d/80-uinput.rules >/dev/null
sudo usermod -aG input "$USER"
sudo udevadm control --reload
sudo modprobe uinput || true
sudo udevadm trigger --name-match=uinput || true
sudo setfacl -m "u:$USER:rw" /dev/uinput || true   # works now, before the group applies at next login
mkdir -p "$HOME/.config/systemd/user"
cat > "$HOME/.config/systemd/user/transcribber-ydotoold.service" <<UNIT
[Unit]
Description=ydotoold for Transcribber typing
[Service]
ExecStart=/usr/bin/ydotoold
Restart=on-failure
[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload
systemctl --user disable --now ydotool.service 2>/dev/null || true
systemctl --user enable --now transcribber-ydotoold.service
systemctl --user restart transcribber-ydotoold.service

echo "==> Build (a few minutes)"
(cd src-tauri && cargo build --release)
install -Dm755 src-tauri/target/release/transcribber "$HOME/.local/bin/transcribber"
install -Dm644 src-tauri/icons/icon.png "$HOME/.local/share/icons/hicolor/256x256/apps/transcribber.png"

echo "==> App menu entry + Meta+H shortcut"
apps="$HOME/.local/share/applications"
mkdir -p "$apps"
cat > "$apps/transcribber.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Transcribber
Exec=$HOME/.local/bin/transcribber
Icon=transcribber
Categories=Utility;
DESKTOP
cat > "$apps/transcribber-toggle.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Transcribber: start/stop dictation
Exec=$HOME/.local/bin/transcribber --toggle
Icon=transcribber
NoDisplay=true
X-KDE-Shortcuts=Meta+H
DESKTOP
if command -v kwriteconfig6 >/dev/null; then
  kwriteconfig6 --file kglobalshortcutsrc --group services --group transcribber-toggle.desktop \
    --key _launch "Meta+H"
fi
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

echo
echo "Done. Start it:  ~/.local/bin/transcribber   (or Transcribber in the app menu)"
echo "Dictate: click a window, press Meta+H, speak, press Meta+H again."
echo "If Meta+H does nothing: System Settings > Keyboard > Shortcuts > search 'Transcribber' and set a key."
