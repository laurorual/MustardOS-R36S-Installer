#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Tests only: this version and a newer one (0.2.0), both looking for updates
# at http://127.0.0.1:8099 (python3 -m http.server 8099 -d .cache/update).
#   scripts/build-update-test.sh   -> .cache/update/{old,new}/, .cache/update/latest
set -euo pipefail
cd "$(dirname "$0")/.."
export APP_RELEASES=http://127.0.0.1:8099/latest
cp Cargo.toml .cache/Cargo.toml.keep; cp Cargo.lock .cache/Cargo.lock.keep; mv dist .cache/dist.keep
trap 'mv .cache/Cargo.toml.keep Cargo.toml; mv .cache/Cargo.lock.keep Cargo.lock; rm -rf dist; mv .cache/dist.keep dist' EXIT
rm -rf .cache/update
for which in new old; do
    [ $which = old ] && cp .cache/Cargo.toml.keep Cargo.toml || sed -i 's/^version = .*/version = "0.2.0"/' Cargo.toml
    mkdir -p ".cache/update/$which"
    scripts/appimage.sh > /dev/null; scripts/apk.sh "${1:-aarch64}" > /dev/null
    mv dist/* ".cache/update/$which/"
done
python3 - << 'P'
import hashlib, json, pathlib
d = pathlib.Path('.cache/update')
files = [{'name': f.name, 'size': f.stat().st_size, 'digest': 'sha256:' + hashlib.sha256(f.read_bytes()).hexdigest(),
          'browser_download_url': f'http://127.0.0.1:8099/new/{f.name}'} for f in sorted((d / 'new').iterdir())]
(d / 'latest').write_text(json.dumps({'tag_name': 'v0.2.0', 'assets': files}))
P
ls -la .cache/update/*
