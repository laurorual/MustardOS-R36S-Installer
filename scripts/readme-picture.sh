#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The READMEs' pictures: the program with the demo page (a made-up card), in a
# nested KWin.   scripts/readme-picture.sh v1.3.4  -> docs/app.png, docs/app.pt-BR.png
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${NESTED:-}" ]; then
    ui=$PWD/.cache/demo-ui
    rm -rf "$ui" .cache/appdir .cache/still; mkdir -p .cache/still; cp -r app/ui "$ui"; cp app/demo/demo.js "$ui/"
    sed -i "s|<script src=\"main.js\">|<script>window.STILL = '$1'</script>\n<script src=\"demo.js\"></script>\n&|" "$ui/index.html"
    (cd .cache && ../dist/MustardOS-R36S-Installer-x86_64.AppImage --appimage-extract > /dev/null && mv squashfs-root appdir)
    ./dev.sh env TAURI_CONFIG='{"build":{"frontendDist":"../.cache/demo-ui"}}' cargo build -q --release -p mustardos-r36s-installer
    cp .cache/target/release/mustardos-r36s-installer .cache/appdir/usr/bin/
    NESTED=1 timeout 30 dbus-run-session kwin_wayland --virtual --xwayland --width 700 --height 860 --exit-with-session "$PWD/$0" > .cache/kwin.log 2>&1 || true
    python3 -c "
from PIL import Image
for n in ('app', 'app.pt-BR'):
    Image.open(f'.cache/still/{n}.png').save(f'docs/{n}.png', optimize=True)"
    ls -la docs/app*.png
    exit
fi
GDK_BACKEND=x11 timeout 14 .cache/appdir/AppRun > .cache/demo.log 2>&1 &
sleep 5; spectacle -b -n -a -o "$PWD/.cache/still/app.png"
sleep 5; spectacle -b -n -a -o "$PWD/.cache/still/app.pt-BR.png"
