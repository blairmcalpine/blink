<p align="center">
  <img src="docs/icon.png" width="128" alt="">
</p>

<h1 align="center">blink</h1>

<p align="center">The fastest, simplest screen clipper.</p>

https://github.com/user-attachments/assets/82d2706e-12d0-4805-ba24-6f0bdc62e124

blink sits in the system tray and keeps the last 30 seconds of your screen,
game audio, and microphone. Press **F8** and that moment is saved as an MP4.
It records on your graphics card's dedicated video encoder with no overlay or
browser engine—[see how it compares](#performance).

## Requirements

- **Windows:** Windows 10 or 11 (64-bit) with an NVIDIA GPU (driver 531.61 or newer) or an AMD GPU (driver with AMF 1.4.24 or newer)
- **macOS:** macOS 13 (Ventura) or newer (universal binary: Apple Silicon & Intel)

## Install

### Windows
1. Download `blink-<version>-x86_64.msi` from the
   [latest release](https://github.com/blairmcalpine/blink/releases/latest).
   Because blink isn't code-signed yet, your browser may say the download isn't
   commonly downloaded; keep the file.
2. Run it (no administrator rights are needed). If Windows shows **Windows
   protected your PC** with an **Unknown publisher** (because blink isn't
   code-signed yet), choose **More info**, then **Run anyway**.
   [More about signing](docs/CODE_SIGNING.md).

### macOS
1. Download `blink-universal.dmg` from the
   [latest release](https://github.com/blairmcalpine/blink/releases/latest).
2. Drag `blink.app` to **Applications** and open it.
3. Because blink isn't code-signed yet, macOS says it could not verify
   **blink** is free of malware. Click **Done**, open **System Settings >
   Privacy & Security**, and click **Open Anyway** next to **blink** (or run
   `xattr -dr com.apple.quarantine /Applications/blink.app`).
4. Grant **Screen Recording** permission when macOS prompts, then reopen if
   asked. After updating an unsigned build, you may need to toggle **Screen
   Recording** off and back on. On MacBooks where `F8` is mapped to Play/Pause,
   use **`Fn+F8`** or change the hotkey in **Settings**.

## Use

- Press **F8** to save a clip. A chime means it saved; a lower tone means
  it failed.
- Clips go to `Videos\blink` on Windows and `~/Movies/blink` on macOS.
- Click/right-click the tray icon to save a clip, open your clips, or open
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
