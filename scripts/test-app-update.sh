#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Tests only, after build-update-test.sh: the older AppImage finds the newer
# one, takes its place and opens again. In a nested KWin and a home folder of
# its own. Pictures: .cache/update/linux/{1,2,3}.png
set -euo pipefail
cd "$(dirname "$0")/.."
t=$PWD/.cache/update/linux
if [ -z "${NESTED:-}" ]; then
    rm -rf "$t" || { sleep 2; rm -rf "$t"; }; mkdir -p "$t/home/.config" "$t/home/Downloads"
    echo 'XDG_DOWNLOAD_DIR="$HOME/Downloads"' > "$t/home/.config/user-dirs.dirs"
    # six operations before this one: the last four stay in the log
    for n in 1 2 3 4 5 6; do printf '2026-12-01 10:00:0%s  %s\n' $n "MustardOS R36S Installer v0.1.1, test" $n "Finished: OK"; done > "$t/home/Downloads/MustardOS-R36S-Installer-log.txt"
    # only this nested session lets xdotool click without asking
    printf '[Xwayland]\nXwaylandEisNoPrompt=true\n' > "$t/home/.config/kwinrc"
    cp .cache/update/old/*.AppImage "$t/Installer.AppImage"
    python3 -m http.server 8099 --bind 127.0.0.1 -d .cache/update > "$t/http.log" 2>&1 & server=$!
    trap 'kill $server' EXIT
    NESTED=1 HOME=$t/home XDG_CONFIG_HOME=$t/home/.config OUTER=${DISPLAY:-} timeout 80 dbus-run-session kwin_wayland --virtual --xwayland --width 560 --height 740 --exit-with-session "$PWD/$0" > "$t/kwin.log" 2>&1 || true
    grep -h GET "$t/http.log" || true
    cmp "$t/Installer.AppImage" .cache/update/new/*.AppImage && echo "replaced by the newer one"
    find "$t" -maxdepth 1 -type f; find "$t/home" -name 'app-v*'
    cat "$t/running" "$t"/home/Downloads/*-log.txt
    exit
fi
[ "$DISPLAY" != "$OUTER" ] || { echo "not the nested display"; exit 1; }
export HOME=$t/home GDK_BACKEND=x11
unset XDG_CACHE_HOME XDG_DATA_HOME XDG_CONFIG_HOME
shot() { spectacle -b -n -f -o "$t/$1.png" > /dev/null 2>&1; }
"$t/Installer.AppImage" > "$t/app.log" 2>&1 &
sleep 8; shot 1
read -r x y < <(tr , ' ' <<< "${CLICK:-280,333}")
xdotool mousemove "$x" "$y" sleep 1 mousemove_relative 3 2 sleep 0.5 mousedown 1 sleep 0.1 mouseup 1 sleep 0.5
shot 2
sleep 12; shot 3
{ for p in /proc/[0-9]*; do tr "\0" "\n" < $p/environ 2> /dev/null | grep -qx "HOME=$HOME" && tr "\0" " " < $p/cmdline && echo; done; } > "$t/running" 2> /dev/null || true
