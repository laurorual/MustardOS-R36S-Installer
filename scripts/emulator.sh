#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Tests only: an Android phone without a window, with a card (a file) in a USB
# reader, in a container (packaging/emulator.Containerfile).
#   scripts/emulator.sh start            the phone
#   scripts/emulator.sh usb              then this, once
#   scripts/emulator.sh card CARD.img    copies a card into the phone (/data/card.img)
#   scripts/emulator.sh plug | unplug    the reader, with that card in it
#   scripts/emulator.sh take | put       only the card, the reader stays
#   scripts/emulator.sh adb ARGS...      e.g. adb install /src/dist/X.apk
#   scripts/emulator.sh picture FILE     its screen as PNG
#   scripts/emulator.sh stop
set -euo pipefail
cd "$(dirname "$0")/.."
name=r36s-emulator
adb() { podman exec "$name" /opt/android/platform-tools/adb "$@"; }
case ${1:-} in
start)
    podman run -d --name "$name" --device /dev/kvm --security-opt label=disable --userns=keep-id --group-add keep-groups \
        -v "$PWD:/src" -e HOME=/tmp/home -e ANDROID_AVD_HOME=/tmp/avd localhost/r36s-installer-emulator sh -c '
        mkdir -p /tmp/home /tmp/avd/t.avd
        printf "avd.ini.encoding=UTF-8\npath=/tmp/avd/t.avd\ntarget=android-35\n" > /tmp/avd/t.ini
        printf "%s\n" abi.type=x86_64 hw.cpu.arch=x86_64 hw.cpu.ncore=4 hw.ramSize=3072 hw.lcd.width=1080 hw.lcd.height=2340 hw.lcd.density=420 \
            hw.keyboard=yes hw.gpu.enabled=yes tag.id=google_apis disk.dataPartition.size=9G \
            image.sysdir.1=system-images/android-35/google_apis/x86_64/ > /tmp/avd/t.avd/config.ini
        exec /opt/android/emulator/emulator -avd t -no-window -no-audio -no-boot-anim -no-snapshot -writable-system -no-metrics -gpu swangle_indirect \
            -memory 3072 -partition-size 9000' >/dev/null
    timeout 60 podman exec "$name" /opt/android/platform-tools/adb wait-for-device || { podman logs "$name" 2>&1 | tail -20; exit 1; }
    for _ in $(seq 45); do [ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ] && echo booted && exit 0; sleep 2; done
    echo 'still starting'; exit 1 ;;
usb) # after start: the virtual phone doesn't say it has a USB port; about 1 min
    boot() { sleep 8; adb wait-for-device; until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 2; done; }
    root() { adb root >/dev/null; sleep 3; adb wait-for-device; adb remount >/dev/null 2>&1 || :; }
    boot; root; adb reboot; boot; root
    adb shell 'echo "<permissions><feature name=\"android.hardware.usb.host\"/></permissions>" > /vendor/etc/permissions/android.hardware.usb.host.xml
        settings put system screen_off_timeout 1800000; setprop sys.boot_completed 0; stop; sleep 2; start'
    boot; adb shell 'setenforce 0; pm list features | grep usb.host' ;;
card) # only the parts with data
    tar -cS --transform 's,.*,card.img,' "$2" | podman exec -i "$name" /opt/android/platform-tools/adb exec-in tar -x -C /data
    until adb shell '[ -f /data/card.img ] && ! pidof tar'; do sleep 1; done ;;
plug) # Linux's own USB storage on its virtual port: QEMU's reader hangs on a
      # short answer to a whole-packet request, which no real one does
    adb shell 'cd /config/usb_gadget; echo "" > g1/UDC 2>/dev/null; [ -d reader ] || {
        mkdir -p reader/strings/0x409 reader/configs/c.1 reader/functions/mass_storage.0; cd reader
        echo 0x058f > idVendor; echo 0x6366 > idProduct; echo 0001 > strings/0x409/serialnumber
        echo "Test Reader" > strings/0x409/product; echo Test > strings/0x409/manufacturer
        echo 1 > functions/mass_storage.0/lun.0/removable; ln -s "$PWD/functions/mass_storage.0" configs/c.1/; cd ..; }
        echo /data/card.img > reader/functions/mass_storage.0/lun.0/file; echo dummy_udc.0 > reader/UDC; sleep 2; lsusb' ;;
unplug) adb shell 'echo "" > /config/usb_gadget/reader/UDC' ;;
take) adb shell 'echo > /config/usb_gadget/reader/functions/mass_storage.0/lun.0/forced_eject' ;;
put) adb shell 'echo /data/card.img > /config/usb_gadget/reader/functions/mass_storage.0/lun.0/file' ;;
adb) shift; adb "$@" ;;
picture) adb exec-out screencap -p > "$2" ;;
stop) podman rm -f -t 2 "$name" ;;
*) sed -n '3,13p' "$0"; exit 2 ;;
esac
