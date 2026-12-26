#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The Linux AppImage: dist/MustardOS-R36S-Installer-VERSION-x86_64.AppImage
# Needs the Tauri CLI in .cache/tools (cargo-tauri, from its GitHub release).
set -euo pipefail
cd "$(dirname "$0")/.."
DEV_DIR=/src/app ./dev.sh /src/.cache/tools/cargo-tauri build --bundles appimage > .cache/appimage.log 2>&1 || { tail -20 .cache/appimage.log; exit 1; }
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist
cp ".cache/target/release/bundle/appimage/MustardOS R36S Installer_${v}_amd64.AppImage" "dist/MustardOS-R36S-Installer-$v-x86_64.AppImage"
ls -la dist/*.AppImage
