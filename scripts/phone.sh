#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Tests only: a real phone over Wi-Fi (Android 11+: Developer options >
# Wireless debugging). Its USB port stays free for the card reader.
#   scripts/phone.sh pair IP:PORT CODE    "Pair device with pairing code"
#   scripts/phone.sh connect IP:PORT      the address on the main screen
#   scripts/phone.sh adb ARGS...
#   scripts/phone.sh stop                 disconnects, and forgets the phone
set -euo pipefail
cd "$(dirname "$0")/.."
name=r36s-phone
adb() { podman exec -i "$name" /opt/android/platform-tools/adb "$@"; }
up() {
    mkdir -p .cache/phone # the pairing stays until stop
    podman container exists "$name" || podman run -d --rm --name "$name" --network host --security-opt label=disable --userns=keep-id -v "$PWD:/src" \
        -e HOME=/src/.cache/phone -e ANDROID_ADB_SERVER_PORT=5099 localhost/r36s-installer-android sleep infinity > /dev/null
}
case ${1:-} in
pair | connect) up; adb "$@" ;;
adb) shift; adb "$@" ;;
stop) podman rm -f -t 1 "$name"; rm -rf .cache/phone ;;
*) sed -n '3,9p' "$0"; exit 2 ;;
esac
