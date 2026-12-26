#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The Android app: dist/MustardOS-R36S-Installer-VERSION-android.apk, for
# phones of 2017 on (64-bit ARM). Signed with KEYSTORE (password in
# KEYSTORE_PASS), or with a throwaway test key in .cache: Android only updates
# an app signed with the same key, so releases need the real one.
#   scripts/apk.sh [aarch64|x86_64]    (x86_64: for the emulator)
set -euo pipefail
cd "$(dirname "$0")/.."
target=${1:-aarch64}
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=MustardOS-R36S-Installer-$v-android.apk
[ "$target" = aarch64 ] || out=MustardOS-R36S-Installer-$v-android-$target.apk
IFS=. read -r major minor patch <<< "$v"
printf 'tauri.android.versionName=%s\ntauri.android.versionCode=%d\n' "$v" $((major * 1000000 + minor * 1000 + patch)) > app/gen/android/app/tauri.properties
./android.sh cargo-tauri android build --apk --target "$target" --ci > .cache/apk.log 2>&1 || { grep -n 'error\|went wrong' -A8 .cache/apk.log | head -40; exit 1; }
key=.cache/test.keystore pass=test-only
if [ -n "${KEYSTORE:-}" ]; then
    key=.cache/release.keystore pass=$KEYSTORE_PASS
    trap 'rm -f .cache/release.keystore' EXIT
    install -m 600 "$KEYSTORE" "$key"
elif [ ! -s "$key" ]; then
    ./android.sh keytool -genkeypair -keystore "/src/$key" -storepass "$pass" -alias app -keyalg RSA -keysize 3072 -validity 10000 -dname 'CN=Test' 2>/dev/null
fi
mkdir -p dist
PASS=$pass ./android.sh sh -c 'b=$(ls -d $ANDROID_HOME/build-tools/* | tail -1)
    $b/zipalign -f -P 16 4 gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk /src/.cache/aligned.apk &&
    $b/apksigner sign --ks "/src/$1" --ks-pass env:PASS --out "/src/dist/$2" /src/.cache/aligned.apk' sh "$key" "$out"
rm -f .cache/aligned.apk "dist/$out.idsig"
ls -la "dist/$out"
