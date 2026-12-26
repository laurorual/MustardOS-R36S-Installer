#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The Tauri command (cargo-tauri) into .cache/tools, checked. Once per clone.
set -euo pipefail
cd "$(dirname "$0")/.."
v=2.13.1 sum=a7ce5f42f83c7c6d943b64497969a36d496ca7a10f5be1c4e231e4c29684a245
[ -x .cache/tools/cargo-tauri ] && exit 0
mkdir -p .cache/tools
curl -fsSL -o .cache/tools/tauri-cli.tgz "https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v$v/cargo-tauri-x86_64-unknown-linux-gnu.tgz"
echo "$sum  .cache/tools/tauri-cli.tgz" | sha256sum -c
tar -xzf .cache/tools/tauri-cli.tgz -C .cache/tools
