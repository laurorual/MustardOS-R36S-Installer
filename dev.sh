#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run a command in the build container: ./dev.sh cargo test
# Everything it downloads or builds stays in .cache/ (safe to delete).
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p .cache/cargo .cache/target
exec podman run --rm -e APP_RELEASES -e APPIMAGE_EXTRACT_AND_RUN=1 -e XDG_CACHE_HOME=/src/.cache/xdg --security-opt label=disable --userns=keep-id \
    -v "$PWD:/src" -w "${DEV_DIR:-/src}" \
    -e CARGO_HOME=/src/.cache/cargo -e CARGO_TARGET_DIR=/src/.cache/target \
    localhost/r36s-installer-build "$@"
