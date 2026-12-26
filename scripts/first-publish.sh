#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Once, by the repository's owner: makes the Android signing key, stores it in
# the GitHub repository's secrets and sends the code. GitHub then
# tests the engine on Linux and Windows. Needs `gh auth login`.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=laurorual/MustardOS-R36S-Installer key=${KEY_DIR:-$HOME/.config/r36s-installer}
mkdir -p "$key"; chmod 700 "$key"
if [ ! -s "$key/app.keystore" ]; then
    (umask 077; head -c 24 /dev/urandom | base64 | tr -d '/+=\n' > "$key/password")
    PASS=$(cat "$key/password") ./android.sh keytool -genkeypair -keystore /src/.cache/new.keystore -storepass:env PASS -alias app \
        -keyalg RSA -keysize 4096 -validity 20000 -dname 'CN=MustardOS R36S Installer'
    install -m 600 .cache/new.keystore "$key/app.keystore"; rm -f .cache/new.keystore
fi
gh repo edit "$repo" --description 'Installs and updates MustardOS for R36S/R35S (unofficial port) from a PC or an Android phone'
git remote get-url origin > /dev/null 2>&1 || git remote add origin "https://github.com/$repo.git"
base64 -w0 "$key/app.keystore" | gh secret set KEYSTORE_BASE64 -R "$repo"
gh secret set KEYSTORE_PASS -R "$repo" < "$key/password"
git push -u origin main
echo "Sent. Tests: https://github.com/$repo/actions"
echo "KEEP A COPY of $key (key and password): without it, phones can't update the app."
