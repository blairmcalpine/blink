<p align="center">
  <img src="docs/icon.png" width="128" alt="">
</p>

<h1 align="center">blink</h1>

<p align="center">The fastest, simplest screen clipper.</p>

https://github.com/user-attachments/assets/38253c67-aad5-42f9-9d2b-474e43e6e593

blink sits in the system tray and keeps the last 30 seconds of your screen,
game audio, and microphone. Press **F8** and that moment is saved as an MP4.
It records on your graphics card's dedicated video encoder with no overlay or
browser engine—[see how it compares](#performance).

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

## Performance

No overlay, no browser engine, no account, no ads — just hardware encoding in the
system tray. Compared to popular clippers, blink delivers:

- **~1–2% more FPS** than NVIDIA ShadowPlay
- **~2–4% more FPS** than Steam Game Recording
- **~1–6% more FPS** than OBS Studio *(NVENC)*, and **~17% more** than OBS *(x264)*
- **~3–6% more FPS** than Medal.tv
- **Up to ~10% more FPS** than Xbox Game Bar *(in high-FPS games)*
- **~12% more FPS** than Outplayed *(Overwolf)*

Unlike bloatware-heavy clippers that keep overlays, social feeds, and background
browsers running while you play, blink runs only what's needed to record — even
the Settings window exits the moment you close it.

Methodology: [`docs/BENCHMARKING.md`](docs/BENCHMARKING.md).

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
