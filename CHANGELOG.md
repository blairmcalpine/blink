# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.1](https://github.com/blairmcalpine/blink/compare/v1.1.0...v1.1.1) - 2026-12-23

### Other

- *(deps)* bump sha2 from 0.10.9 to 0.11.3 ([#49](https://github.com/blairmcalpine/blink/pull/49))
- tighten copy across docs, site, and comments ([#53](https://github.com/blairmcalpine/blink/pull/53))

## [1.1.0](https://github.com/blairmcalpine/blink/compare/v1.0.1...v1.1.0) - 2026-12-20

### Added

- add settings-triggered seamless auto-update via GitHub Releases ([#45](https://github.com/blairmcalpine/blink/pull/45))
- open settings by default on launch, keep autostart silent ([#43](https://github.com/blairmcalpine/blink/pull/43))

## [1.0.0](https://github.com/blairmcalpine/blink/compare/v0.0.6...v1.0.0) - 2026-12-20

### Added

- *(encode)* add AMD AMF H.264 encoder alongside NVENC ([#40](https://github.com/blairmcalpine/blink/pull/40))
- add macOS support (ScreenCaptureKit, VideoToolbox, AudioToolbox) ([#38](https://github.com/blairmcalpine/blink/pull/38))

## [0.0.6](https://github.com/blairmcalpine/blink/compare/v0.0.5...v0.0.6) - 2026-12-19

### Added

- refresh the settings window, icon, and README ([#32](https://github.com/blairmcalpine/blink/pull/32))
- default the save hotkey to F8 ([#34](https://github.com/blairmcalpine/blink/pull/34))

### Other

- *(deps)* bump tray-icon from 0.26.1 to 0.28.0 ([#30](https://github.com/blairmcalpine/blink/pull/30))
- *(deps)* bump global-hotkey from 0.10.0 to 0.11.0 ([#29](https://github.com/blairmcalpine/blink/pull/29))
- *(deps)* bump windows from 0.62.2 to 0.101.0 ([#27](https://github.com/blairmcalpine/blink/pull/27))
- update Cargo.toml dependencies
- *(deps)* bump eframe from 0.37.0 to 0.38.0 ([#28](https://github.com/blairmcalpine/blink/pull/28))

## [0.0.5](https://github.com/blairmcalpine/blink/compare/v0.0.4...v0.0.5) - 2026-12-05

### Added

- *(audio)* add output and input device selection and volume controls ([#24](https://github.com/blairmcalpine/blink/pull/24))

## [0.0.4](https://github.com/blairmcalpine/blink/compare/v0.0.3...v0.0.4) - 2026-11-26

### Added

- *(app)* open settings when launched from the installer, Start menu, or again ([#19](https://github.com/blairmcalpine/blink/pull/19))

### Other

- cut idle RAM and GPU work (block ring, zero-copy saves, NV12 conversion) ([#20](https://github.com/blairmcalpine/blink/pull/20))
- skip unaffected jobs and stop PR runs from evicting caches ([#17](https://github.com/blairmcalpine/blink/pull/17))

## [0.0.3](https://github.com/blairmcalpine/blink/compare/v0.0.2...v0.0.3) - 2026-11-22

### Added

- *(audio)* record the microphone and mix it into clip audio ([#12](https://github.com/blairmcalpine/blink/pull/12))
- *(installer)* add start at sign-in and an installer options screen ([#14](https://github.com/blairmcalpine/blink/pull/14))
- *(app)* play a sound when a clip is saved ([#8](https://github.com/blairmcalpine/blink/pull/8))

### Fixed

- *(sys)* validate save sound WAVs fully and warm up playback ([#11](https://github.com/blairmcalpine/blink/pull/11))

### Other

- *(capture)* pace acquisition to the clip frame rate ([#9](https://github.com/blairmcalpine/blink/pull/9))

## [0.0.2](https://github.com/blairmcalpine/blink/compare/v0.0.1...v0.0.2) - 2026-11-22

### Fixed

- *(capture)* stop the duplication rebuild loop and black frames ([#6](https://github.com/blairmcalpine/blink/pull/6))

## [0.0.1]

### Added

- `blink-capture`: DXGI Desktop Duplication into a pool of GPU textures, with
  device-loss and mode-change recovery.
- `blink-encode`: NVENC H.264 encoding straight from the captured D3D11
  textures through hand-written bindings, with periodic and on-demand IDRs.
- `blink-audio`: WASAPI loopback capture of system audio, a QPC-anchored
  timeline that fills silence and corrects drift, and AAC-LC encoding through
  the Media Foundation encoder.
- `blink-ring`: the preallocated encoded-packet ring with whole-GOP eviction
  and GOP-aligned clip cuts, tested under Miri.
- `blink-mux`: a hand-written faststart MP4 writer for variable-frame-rate
  H.264 and AAC, including the `pasp` box for stretched output.
- `blink-config`: the shared TOML config with validation and atomic saves.
- `blink-ui`: the egui settings window, run in a separate `--settings`
  process.
- `blink-sys`: shared Win32 plumbing (QPC clock, thread priority, single
  instance, message pump) plus retry backoff, error-chain rendering, and
  rename helpers.
- `blink-app`: the tray app that wires the pipeline together, with the save
  hotkey, live settings reload, clip saving off the hot path, and file logging
  with crash reports.
- A per-user Windows installer (MSI) that needs no administrator rights, and
  an icon, version information, and application manifest embedded in
  `blink.exe`, which links the C runtime statically.
- Releases cut by release-plz from Conventional Commit titles, with the MSI
  and its SHA-256 checksum attached to each GitHub release.
- Strict workspace lints, `just` recipes, `lefthook` hooks, and CI covering
  formatting, clippy on the host and Windows target, tests, Miri, dependencies,
  and documentation.
- Design documentation (`docs/ARCHITECTURE.md`) and the benchmarking procedure
  (`docs/BENCHMARKING.md`).
- Open-source scaffolding: dual MIT/Apache-2.0 license, README, contributing
  guide, security policy, and issue and pull request templates.
