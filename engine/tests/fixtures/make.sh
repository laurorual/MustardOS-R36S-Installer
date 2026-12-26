#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# The tests' p2 images: 8 MiB ext4 holding only the release name.
set -eu
cd "$(dirname "$0")"
for v in v1.2.1 v1.3.2.1 v1.3.3; do
    d=$(mktemp -d); mkdir "$d/etc"; echo "release=MustardOS-R36S-port-$v" > "$d/etc/muos-port-release"
    rm -f "$d.img"; truncate -s 8M "$d.img"
    mke2fs -q -t ext4 -O ^64bit,^metadata_csum_seed,^orphan_file -L ROOTFS -d "$d" "$d.img"
    xz -9 -c "$d.img" > "p2-$v.xz"; rm -rf "$d" "$d.img"
done
