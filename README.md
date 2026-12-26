# MustardOS R36S Installer

Puts [MustardOS for R36S/R35S](https://github.com/laurorual/MustardOS-R36S-port)
(an unofficial port) on a microSD card, and updates a card that already has
it, keeping games, saves and settings. Linux, Windows (experimental) and
Android (in progress).

Put the card in, press the button, wait.

## How it works

- One file, the release's `.img.xz`, installs and updates. An update writes
  the system partition only. Everything written is read back and compared.
- Before an update, the current system is saved on the PC or phone; if you
  want it back, put the card in again and choose "Go back".
- Linux: the card is opened through UDisks2, which asks for your password.
  The app itself never runs as root.
- Windows: the app asks for the administrator when it opens, locks the card's
  volumes while it writes and ejects the card at the end.
- Android: the app drives a USB card reader itself (no root); the phone's own
  card slot can't be written without root.

## Building

`podman build -t localhost/r36s-installer-build -f packaging/build.Containerfile packaging`
and `scripts/tools.sh`, then:

| Command | What |
|---|---|
| `./dev.sh cargo test --release -p r36s-card` | the engine's tests |
| `scripts/test-real-images.sh DIR RAW_SHA256` | the engine on real releases, cards as files |
| `scripts/test-linux-card.sh DIR` | the Linux card access, on a loop device |
| `scripts/test-windows-card.ps1` | the Windows card access, on a virtual disk (GitHub Actions runs it) |
| `scripts/apk.sh` | the Android app, in `dist/` (container: `packaging/android.Containerfile`) |
| `scripts/emulator.sh` | the Android app on a virtual phone with a USB reader |
| `scripts/appimage.sh` | the AppImage, in `dist/` |
| `scripts/pictures.sh` | pictures of every screen |

The Windows installer is built by GitHub Actions. A tag `vX.Y.Z` builds the
three apps into a draft release; it needs the Android signing key in the
secrets `KEYSTORE_BASE64` and `KEYSTORE_PASS` (phones only update an app
signed with the same key: keep a copy of it).

`engine/` is the card engine (no interface), `app/` the Tauri window.

## Licence

GPL-2.0-or-later.
