#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Tests only: build for the emulator, install, start.
cd "$(dirname "$0")/.." && scripts/apk.sh x86_64 && f=$(ls dist/*-android-x86_64.apk) &&
    scripts/emulator.sh adb install -r "/src/$f" | tail -1 && scripts/emulator.sh adb logcat -c &&
    scripts/emulator.sh adb shell am start -n io.github.laurorual.MustardOSR36SInstaller/.MainActivity
