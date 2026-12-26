#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The Linux card access end to end on a loop device (no card is touched):
#   scripts/test-linux-card.sh DIR     DIR holds v1.3.2.1 and v1.3.3 (.img.xz)
# Run it in a desktop session: the system asks for your password, for the
# test disk and again when it is opened.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(realpath "$1") bin=.cache/loop-cards/release/r36s-card n=MustardOS-R36S-port
# only this build of the terminal tool takes a loop device for a card
./dev.sh cargo build -q --release -p r36s-card --features loop-cards --target-dir .cache/loop-cards
f=$(realpath -m .cache/loopcard.img) back=$(mktemp -d .cache/back.XXXX)
[ -f "$f" ] || { truncate -s 2400M "$f"; "$bin" install "$dir/$n-v1.3.2.1.img.xz" "$f" 2> /dev/null; }
loop=$(udisksctl loop-setup -f "$f" | grep -o '/dev/loop[0-9]*')
trap 'for p in "$loop"p*; do udisksctl unmount -b "$p" > /dev/null 2>&1 || :; done; udisksctl loop-delete -b "$loop" || :; rm -rf "$back"' EXIT
sleep 2
udisksctl mount -b "${loop}p1" # as a desktop does by itself
"$bin" list
"$bin" list | grep -q 'ours: true' || { echo 'FAIL: the test disk is not listed as our card'; exit 1; }
echo "== update";  "$bin" update "$dir/$n-v1.3.3.img.xz" "$loop" "$back"
"$bin" info "$loop" | grep version -A1
echo "== model";   "$bin" model "$loop" r36s-v12-2023-08-18-panel-4
echo "== restore"; "$bin" restore "$loop" "$back"
"$bin" info "$loop" | grep version -A1
echo "== install"; "$bin" install "$dir/$n-v1.3.3.img.xz" "$loop"
"$bin" finish "$loop"
echo "ALL OK"
