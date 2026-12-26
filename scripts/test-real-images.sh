#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The engine on real release images, with cards that are sparse files.
#   scripts/test-real-images.sh DIR RAW_SHA256
# DIR holds v1.3.2.1 and v1.3.3 (.img.xz, .p2.img.sha256); RAW_SHA256 is
# v1.3.3's raw image hash (the port's build manifest). The two halves run at
# the same time. Needs ~6 GB free; removes its files.
set -euo pipefail
dir=$(realpath "$1") raw=$2 n=MustardOS-R36S-port
bin=$(realpath "$(dirname "$0")/../.cache/target/release/r36s-card")
w=$(mktemp -d "$dir/work.XXXX"); trap 'rm -rf "$w"' EXIT
sum() { sha256sum | cut -d' ' -f1; }
span() { dd if="$1" bs=1M iflag=skip_bytes,count_bytes skip=$(($2 * 512)) count=$(($3 * 512)) status=none; } # FILE SECTOR COUNT
sums() { # FILE: before p2, p2, after p2 (hashed at the same time)
    span "$1" 0 "${p2[0]}" | sum > "$1.0" & span "$1" "${p2[@]}" | sum > "$1.1" & span "$1" "${p3[@]}" | sum > "$1.2" & wait
    cat "$1".[012]
}
is() { [ "$2" = "$3" ] || { echo "FAIL $1: $2, expected $3"; exit 1; }; echo "ok $1"; }
p1=(32768 204800) p2=(262144 2097152) p3=(2359296 2555904)
card() { rm -f "$1"; truncate -s 2400M "$1"; }

models() { # install, then every model against the card's own select-model.sh
    local c=$w/a
    card "$c"
    "$bin" install "$dir/$n-v1.3.3.img.xz" "$c" > /dev/null 2>&1
    is 'install = the raw image' "$(span "$c" 0 4456448 | sum)" "$raw"
    mkdir "$w/p1"; mcopy -n -i "$c@@16M" ::models.txt ::select-model.sh '::uboot-*.dtb' ::rk3326-muos-r35s-panel0-uboot.dtb "$w/p1/"
    local i=0 id
    while IFS=$'\t' read -r id _; do
        i=$((i + 1))
        echo "$i" | sh "$w/p1/select-model.sh" > /dev/null
        "$bin" model "$c" "$id" 2> /dev/null
        for f in model.txt rk3326-muos-r35s-panel0-uboot.dtb; do
            mcopy -o -n -i "$c@@16M" "::$f" "$w/got"; cmp "$w/got" "$w/p1/$f" || { echo "FAIL model $id: $f"; return 1; }
        done
    done < "$w/p1/models.txt"
    span "$c" "${p1[@]}" > "$w/p1.img"; fsck.fat -n "$w/p1.img" > "$w/fsck" || { cat "$w/fsck"; return 1; }
    echo "ok $i models = select-model.sh, p1 clean"
}
update() { # v1.3.2.1 with files on p3 -> v1.3.3 -> back
    local c=$w/b
    card "$c"
    "$bin" install "$dir/$n-v1.3.2.1.img.xz" "$c" > /dev/null 2>&1
    head -c 20M /dev/urandom | dd of="$c" bs=1M seek=1800 conv=notrunc status=none
    local a0 c0 s0
    { read -r a0; read -r s0; read -r c0; } < <(sums "$c")
    is 'p2 in .img.xz = the published p2 (v1.3.2.1)' "$s0" "$(cut -d' ' -f1 "$dir/$n-v1.3.2.1.p2.img.sha256")"
    is 'version read' "$("$bin" info "$c" | grep -o 'v1\.[0-9.]*')" v1.3.2.1
    "$bin" update "$dir/$n-v1.3.3.img.xz" "$c" "$w/back" > /dev/null 2>&1
    is 'p2 = the published p2 (v1.3.3), nothing else changed' "$(sums "$c" | xargs)" "$a0 $(cut -d' ' -f1 "$dir/$n-v1.3.3.p2.img.sha256") $c0"
    is 'older image refused' "$("$bin" update "$dir/$n-v1.3.2.1.img.xz" "$c" "$w/no" 2>&1 | grep -o OlderThanCard)" OlderThanCard
    echo "   saved copy: $(du -h "$w/back/previous-system.zst" | cut -f1)"
    "$bin" restore "$c" "$w/back" > /dev/null 2>&1
    is 'the way back, p3 kept' "$(sums "$c" | xargs)" "$a0 $s0 $c0"
}
models & m=$!
update & u=$!
wait $m && wait $u && echo "ALL OK"
