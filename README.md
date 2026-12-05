# blink

blink is a Windows tray recorder. Press a hotkey to save the last N seconds of
screen, system audio, and microphone to an MP4 in your chosen folder. Saving
remuxes encoded packets without re-encoding; see [Architecture](docs/ARCHITECTURE.md).

- A chime confirms a save; a lower tone signals failure. Disable both with
  **Play a sound when a clip is saved**.
- **Record microphone** is on by default and mixes the mic into the system
  audio's single AAC track. Both devices follow Windows defaults unless selected
  in Settings; each volume is adjustable from 0–200%.
- **System default** skips Bluetooth hands-free microphones to avoid switching
  playback to low-quality mono. Check the tray tooltip; select a wired or USB
  mic in Settings or make it the Windows default.

## Status

Pre-alpha: the pipeline is implemented but lacks broad hardware testing.
Items marked **needs hardware verification** in [Architecture](docs/ARCHITECTURE.md) remain open.

## Requirements

- Windows 10 or Windows 11 (x86_64)
- An NVIDIA GPU with NVENC support
- An NVIDIA driver with `nvEncodeAPI64.dll`; blink loads it at runtime and
  redistributes no NVIDIA binaries.

## Install

Run `blink-<version>-x86_64.msi` from the
[latest release](https://github.com/blairmcalpine/blink/releases/latest).
The `.sha256` file contains the installer checksum. Installation is per user,
to `%LOCALAPPDATA%\Programs\blink`, with no administrator rights.

- The Start menu shortcut and start at sign-in default to on. The installer's
  final screen can launch blink and open Settings. The Start menu shortcut
  opens Settings even if blink is already running.
- To change startup later, use **Start blink when I sign in** in blink or turn
  it off in **Settings > Apps > Startup** in Windows. blink reflects that change.

For a quiet install, pass `0` to skip either option:

```powershell
msiexec /i blink-<version>-x86_64.msi /qn STARTMENUSHORTCUT=0 AUTOSTART=0
```

A quiet install never launches blink.

SignPath Foundation approval is pending. For unsigned MSIs, Microsoft Defender
SmartScreen may show **Unknown publisher**; choose **More info > Run anyway**.
See the [code signing policy](docs/CODE_SIGNING.md).

Upgrades keep shortcut and startup choices. Uninstall via **Settings > Apps >
Installed apps** to remove blink and stop it at sign-in. Settings
(`%APPDATA%\blink`), logs (`%LOCALAPPDATA%\blink\logs`), and clips remain.

## Building

Windows is the only runtime; `cargo check`, `cargo test`, and `cargo clippy`
also work on macOS and Linux through `cfg(windows)` gating.

```sh
just check
```

CI requires `just check`. See [CONTRIBUTING.md](CONTRIBUTING.md) for tools,
recipes, and toolchain bumps.

## Known limitations

- Older DX9 exclusive-fullscreen games may capture black. blink avoids
  injection into games because of anti-cheat risk.
- Display mode changes (game launch or alt-tab) cause brief gaps.
- DXGI cannot capture protected (DRM) content.
- Dual-GPU laptops with integrated-GPU display output incur a cross-adapter copy.
- Consumer NVENC session limits apply. No NVIDIA GPU means an error, not CPU encoding.
- Clips include the save chime if system audio captures it.

## Documentation

- [Architecture](docs/ARCHITECTURE.md): design, crate layout, unsafe and performance rules.
- [Benchmarking](docs/BENCHMARKING.md): measuring in-game impact.
- [Code signing](docs/CODE_SIGNING.md): signing policy, team roles, and privacy.

## Third-party

[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) ships next to `blink.exe`
with licenses and copyright notices for every compiled dependency, including
[egui](https://github.com/emilk/egui)'s embedded fonts: Ubuntu-Light (Ubuntu
Font Licence 1.0), Hack (MIT and Bitstream Vera licence), and egui-icons (MIT).

## License

Your choice of Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE),
<http://www.apache.org/licenses/LICENSE-2.0>) or MIT ([LICENSE-MIT](LICENSE-MIT),
<http://opensource.org/licenses/MIT>).

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
