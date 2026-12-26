#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Pictures of every screen (app/demo/demo.js) in a nested KWin: .cache/pictures
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD ui=$PWD/.cache/demo-ui out=$PWD/.cache/pictures
rm -rf "$ui" "$out"; mkdir -p "$out"; cp -r app/ui "$ui"; cp app/demo/demo.js "$ui/"
sed -i 's|<script src="main.js">|<script src="demo.js"></script>\n&|' "$ui/index.html"
rm -rf .cache/appdir; (cd .cache && ../dist/MustardOS-R36S-Installer-*.AppImage --appimage-extract > /dev/null && mv squashfs-root appdir)
# the same program with the demo page, in its own target folder
./dev.sh env TAURI_CONFIG='{"build":{"frontendDist":"../.cache/demo-ui"}}' \
    cargo build -q --release -p mustardos-r36s-installer
cp .cache/target/release/mustardos-r36s-installer .cache/appdir/usr/bin/
exec timeout 60 dbus-run-session kwin_wayland --virtual --width 560 --height 740 --exit-with-session "$root/scripts/pictures-shoot.sh" > .cache/kwin.log 2>&1
