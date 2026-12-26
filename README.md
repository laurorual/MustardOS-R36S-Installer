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

## Building

`podman build -t localhost/r36s-installer-build -f packaging/build.Containerfile packaging`, then:

| Command | What |
|---|---|
| `./dev.sh cargo test --release -p r36s-card` | the engine's tests |
| `scripts/test-real-images.sh DIR RAW_SHA256` | the engine on real releases, cards as files |
| `scripts/test-linux-card.sh DIR` | the Linux card access, on a loop device |
| `scripts/appimage.sh` | the AppImage, in `dist/` |
| `scripts/pictures.sh` | pictures of every screen |

`engine/` is the card engine (no interface), `app/` the Tauri window.

## Licence

GPL-2.0-or-later.
