# MustardOS R36S Installer

<p align="center"><img src="docs/app.png" width="440" alt="The app on Linux, ready to update a card"></p>

[Português (Brasil)](README.pt-BR.md)

Puts [MustardOS for R36S/R35S](https://github.com/laurorual/MustardOS-R36S-port)
on a microSD card, and updates a card that already has it. Put the card in,
press the button, wait.

> **Unofficial port. Not made, approved or supported by the MustardOS team.**
> Ask for help only in this repository's issues.

## Download

From the [latest release](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest):

| Your device | File | How to open it |
|---|---|---|
| Linux PC | [x86_64.AppImage](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest/download/MustardOS-R36S-Installer-x86_64.AppImage) | Allow it to run (file properties → Executable), then open it. It asks for your password when it writes. |
| Windows 10 or 11 PC (experimental) | [windows-setup.exe](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest/download/MustardOS-R36S-Installer-windows-setup.exe) | If "Windows protected your PC" appears: More info → Run anyway. It asks for the administrator. |
| Android phone (8 or newer) | [android.apk](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest/download/MustardOS-R36S-Installer-android.apk) | Allow installing from this source. You need a USB card reader: the phone's own card slot doesn't work. |

The app looks for new versions of itself when it opens and offers to update.
The round arrow at the top looks again.

## Install

1. Keep the console's original card as it is, and use another one of 8 GB or
   more. **Everything on it will be erased.**
2. Put the card in the reader and press **Install**.
3. Choose your console. Not sure? Start with "Original R35S or R36S".
4. Wait for "All done!", put the card in slot 1 and turn the console on.

The screen stays black? Put the card back in the reader, choose **Change the
console model** and try another one. Nothing has to be installed again.

## Update

Put the console's card in the reader and press **Update**. Your games, saves
and settings stay. The previous version is saved on your PC or phone first; to
have it back, put the card in again and choose **Go back**.

No internet, or you want another version? "Use a file I already
downloaded" takes the `.img.xz` file of any release.

## It didn't work?

The app writes a log of its last operation: `MustardOS-R36S-Installer-log.txt`,
in your Downloads folder (on Android 8 and 9 the error screen says where).
Attach it when you [open an issue](https://github.com/laurorual/MustardOS-R36S-Installer/issues).
It has the versions of the app, the system and the image, the card, each step
and the error; no folder names, volume names or serial numbers. The next
operation starts it again.

## More

[How it works, and building it](docs/BUILDING.md) · Licence:
[GPL-2.0-or-later](LICENSE)
