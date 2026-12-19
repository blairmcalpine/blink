<p align="center">
  <img src="docs/icon.png" width="128" alt="">
</p>

<h1 align="center">blink</h1>

<p align="center">A bare-bones screen clipper.</p>

<!-- Promo video: the github.com/user-attachments link for blink-promo-v2.mp4 goes here once uploaded. -->

blink sits in the system tray and keeps the last 30 seconds of your screen,
game audio, and microphone. Press **F8** and that moment is saved as an MP4.
It records with your graphics card's dedicated video encoder, so you shouldn't
notice it while you play.

## Requirements

- Windows 10 or 11 (64-bit). Only Windows is supported for now.
- An NVIDIA graphics card with driver 531.61 or newer

## Install

1. Download `blink-<version>-x86_64.msi` from the
   [latest release](https://github.com/blairmcalpine/blink/releases/latest).
2. Run it. No administrator rights are needed.

> [!NOTE]
> blink isn't code-signed yet, so Windows warns about it. Your browser may
> say the download isn't commonly downloaded; keep the file. When you run it,
> Windows shows **Windows protected your PC** with an **Unknown publisher**;
> choose **More info**, then **Run anyway**. This will go away once signing
> is approved. [More about signing](docs/CODE_SIGNING.md).

## Use

- Press **F8** to save a clip. A chime means it saved; a lower tone means
  it failed.
- Clips go to `Videos\blink`.
- Right-click the tray icon to save a clip, open your clips, or open
  **Settings**, where you can change the hotkey, clip length, folder, quality,
  and audio devices.

To uninstall, use **Settings > Apps > Installed apps** in Windows. Your clips
are kept.

## Known limitations

blink is early software and has not been tested on much hardware yet.

- Some older fullscreen games may record as a black screen.
- Switching display modes, such as alt-tabbing out of a fullscreen game, can
  leave a short gap in a clip.
- Protected video, such as some streaming services, can't be recorded.
- Laptops with two graphics chips may see a larger performance hit.
- The save chime can end up in the clip.

Found a problem? [Open an issue](https://github.com/blairmcalpine/blink/issues).

## License

MIT or Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE)). Third-party licenses are in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Want to help build blink?
See [CONTRIBUTING.md](CONTRIBUTING.md).
