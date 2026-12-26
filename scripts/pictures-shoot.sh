#!/usr/bin/env bash
# Called by pictures.sh inside the nested session. The AppImage's libraries
# run the demo program (the host has no WebKitGTK).
cd "$(dirname "$0")/.."
timeout 42 .cache/appdir/AppRun > .cache/demo.log 2>&1 &
sleep 5.2
for i in 0 1 2 3 4 5 6 7 8 9 10 11; do spectacle -b -n -f -o "$PWD/.cache/pictures/$i.png" > /dev/null 2>&1; sleep 2.4; done
