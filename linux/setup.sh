#!/usr/bin/env bash
# Transcribber on CachyOS / Arch (KDE Plasma, Wayland): installs deps, downloads the prebuilt app,
# sets up typing. Nothing is compiled. Run:  curl -fsSL <raw url of this file> | bash
set -euo pipefail
REPO="https://github.com/OmiChrome/Transcribber"
BIN_URL="$REPO/releases/download/linux-latest/transcribber"
ICON_URL="$REPO/raw/main/src-tauri/icons/icon.png"

echo "==> Packages"
pkgs=(webkit2gtk-4.1 libayatana-appindicator alsa-lib openssl ydotool wl-clipboard curl)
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

echo "==> Download the app (prebuilt, no compiling)"
pkill -x transcribber 2>/dev/null || true
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/icons/hicolor/256x256/apps"
curl -fL --progress-bar -o "$HOME/.local/bin/transcribber" "$BIN_URL"
chmod +x "$HOME/.local/bin/transcribber"
curl -fsSL -o "$HOME/.local/share/icons/hicolor/256x256/apps/transcribber.png" "$ICON_URL" || true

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
