#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run a command in the Android build container (packaging/android.Containerfile),
# in app/: ./android.sh cargo-tauri android build --apk --target aarch64
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p .cache/cargo .cache/target .cache/gradle .cache/home
exec podman run --rm -e PASS -e APP_RELEASES --security-opt label=disable --userns=keep-id -v "$PWD:/src" -w /src/app \
    -e CARGO_HOME=/src/.cache/cargo -e CARGO_TARGET_DIR=/src/.cache/target -e GRADLE_USER_HOME=/src/.cache/gradle \
    -e HOME=/src/.cache/home -e PATH=/src/.cache/tools:/opt/cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    localhost/r36s-installer-android "$@"
