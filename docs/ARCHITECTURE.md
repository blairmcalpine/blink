# Architecture

The pre-alpha pipeline is implemented. Resolve items marked **needs hardware
verification** on Windows with a GPU; **to confirm before implementation**
marks license or tooling checks. Verify, record the result, and update this
document in the same change.

## Pipeline overview

```mermaid
flowchart LR
  Hotkey[blink-app hotkey] --> Ring
  DXGI["blink-capture DXGI Desktop Duplication (D3D11 texture)"] --> NVENC["blink-encode NVENC / AMF H.264"]
  NVENC --> Ring["blink-ring encoded packet ring buffer (last N seconds, GOP-aligned)"]
  WASAPI["blink-audio WASAPI loopback"] --> Mix["mix on the QPC grid"]
  Mic["blink-audio WASAPI microphone"] --> Mix
  Mix --> AAC["AAC encode (Media Foundation MFT)"] --> Ring
  Ring -->|on hotkey| Mux["blink-mux MP4 writer"] --> File[clip.mp4]
  Tray["Tray icon (main process)"] -->|Settings item| Settings["blink.exe --settings (egui window)"]
  Settings -->|"writes config.toml, exits"| Config[("config.toml")]
  Config -->|reload off hot path| Hotkey
```

Frames stay on the GPU (D3D11 → NV12 → NVENC/AMF). The ring holds only H.264 and
AAC packets, so minutes cost megabytes, not gigabytes. Saving cuts at an IDR and
remuxes to MP4 without touching capture or encode.

## Crate layout and unsafe policy

| Crate | Role | `unsafe` policy |
| --- | --- | --- |
| `crates/blink-app` | Binary. Hotkey registration, configuration, wiring, `tracing` setup. | `#![forbid(unsafe_code)]` |
| `crates/blink-ring` | Platform-agnostic encoded-packet ring buffer, GOP-aligned eviction. | `#![forbid(unsafe_code)]`, tests run under Miri |
| `crates/blink-mux` | Platform-agnostic MP4 muxing, including the `pasp` box for stretch. | `#![forbid(unsafe_code)]` |
| `crates/blink-config` | Shared config types and load/save, used by both processes. | `#![forbid(unsafe_code)]` |
| `crates/blink-ui` | egui/eframe settings window for the `--settings` process. | `#![forbid(unsafe_code)]` |
| `crates/blink-capture` | DXGI Desktop Duplication and D3D11 device management. | `unsafe` allowed; every block needs `// SAFETY:` |
| `crates/blink-audio` | WASAPI loopback and microphone capture, their mix, and AAC encode through a Media Foundation MFT. | `unsafe` allowed; every block needs `// SAFETY:` |
| `crates/blink-encode` | Hardware H.264 encode backends (NVENC, AMD AMF, macOS VideoToolbox). | `unsafe` allowed; every block needs `// SAFETY:` |
| `crates/blink-sys` | QPC, thread priority/background mode, single-instance mutex and settings event, tray message pump, async in-memory WAV playback, start at sign-in; portable `Backoff`, `ErrorChain`, and replacing/no-replace renames. | `unsafe` allowed; every block needs `// SAFETY:` |

Only the four FFI crates may use `unsafe`. Denied lints:
`undocumented_unsafe_blocks`, `missing_safety_doc`, `multiple_unsafe_ops_per_block`,
and `unsafe_op_in_unsafe_fn`. See [hard rules](../AGENTS.md#hard-rules).
`blink-ring` and `blink-mux` deny indexing and slicing crate-wide because they
handle potentially untrusted buffers.

## Cross-platform buildability and macOS backend

Windows and macOS are supported runtimes. With [platform FFI gated](../AGENTS.md#hard-rules),
`cargo check`, `cargo test`, and `cargo clippy` work across the workspace on
macOS, Linux, and Windows. Stubs on Linux report `Unsupported`; they are not a
silent fallback.
`cargo xwin clippy --target x86_64-pc-windows-msvc` typechecks but never links or
runs; C build scripts can fail without libclang. `windows-latest` and `macos-latest`
CI jobs are authoritative.

### macOS pipeline

The macOS backend mirrors Windows' zero-copy hardware-encode architecture for
both Apple Silicon (`aarch64-apple-darwin`) and Intel (`x86_64-apple-darwin`):

- **Capture (`blink-capture/src/mac.rs`):** `ScreenCaptureKit` (`SCStream`)
  outputs NV12 (`kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange`)
  `IOSurface`-backed `CVPixelBuffer`s directly, with no CPU readback or color
  conversion pass.
- **Encode (`blink-encode/src/mac/`):** `VideoToolbox` (`VTCompressionSession`)
  with hardware acceleration required, `RealTime = true`,
  `AllowFrameReordering = false`, High profile, CBR-like `DataRateLimits`,
  `PixelAspectRatio` for `stretch_to`, forced 1 s IDRs, and reusable
  AVCC-to-Annex B conversion. SPS/PPS are synced to the ring after the first
  IDR per mode change.
- **Audio (`blink-audio/src/mac/`):** Audio-only `ScreenCaptureKit` `SCStream`
  (macOS 13+, 48 kHz stereo) feeding the shared `Mix` / `Timeline`, encoded to
  raw AAC-LC via `AudioToolbox` `AudioConverter`.
- **System (`blink-sys`):** `CLOCK_UPTIME_RAW` (matching
  `CMClockGetHostTimeClock()`), `QOS_CLASS_UTILITY` / `QOS_CLASS_BACKGROUND` +
  `IOPOL_THROTTLE`, `flock` single instance, file-based wake event,
  `NSApplication` event pump, async `NSSound` chimes, and per-user
  `LaunchAgent` autostart (`~/Library/LaunchAgents/com.blink.recorder.plist`).
- **Packaging (`scripts/package-macos.sh`):** Universal `blink.app` (`lipo`) and
  `blink-universal.dmg`, supporting ad-hoc signing locally and Developer ID +
  `notarytool` notarization in releases.

## Architecture decisions

### Clock

Video, WASAPI, and save requests share Windows Query Performance Counter
(`qpc_now` in `blink-sys`); `QpcClock` converts counts to 100 ns `Timestamp`
ticks. The ring stores PTS per packet. Do not use another clock or infer
timestamps from arrival order.

### Variable frame rate

Encode only desktop content changes and periodic IDR refreshes. The MP4 uses
per-sample durations from consecutive capture timestamps, not repeated frames.
[Paced capture](#paced-capture) puts PTS on the nearest QPC slot. During motion
frames are one interval apart; a static or slower desktop leaves gaps in whole
intervals. Accumulated updates can put video up to one interval behind audio;
mid-slot frames are stamped within half an interval (8.3 ms at 60 fps), so
video leads by at most that. ITU-R BT.1359 thresholds are about 45 ms audio lead
and 125 ms audio lag.

**Needs hardware verification**: check timestamps in real players, editors,
and share targets.

### Audio gaps

WASAPI loopback emits nothing during silence. Fill silent or stalled gaps up to
60 s with QPC-timed digital silence (a few bytes per AAC frame). Longer gaps,
typically sleep, drain the encoder and start a segment at the next real PTS.
A spanning clip, unlikely in practice, needs an edit list or audio starting
after the jump.

### Microphone and audio controls

**Record microphone** defaults on and mixes into one AAC track. It is disabled
when system audio is off, including on upgrade from a config with audio off.

- **Endpoints:** `audio_device` and `mic_device` default to `None`: follow
  Windows' `eConsole` endpoint, checking every second. A selected endpoint
  saves `IMMDevice::GetId`, uses `IMMDeviceEnumerator::GetDevice`, checks
  `DEVICE_STATE_ACTIVE` and data flow, skips default polling, and retries
  unplugged devices with backoff. Only `blink.exe --settings` enumerates
  active endpoints, once at startup, without activating clients.
  Windows communications ducking can lower game audio if the same mic is
  also the default communications endpoint (common even with `eConsole`).
- **Bluetooth:** Opening an HFP mic switches A2DP playback to low-quality mono
  while open. Read `PKEY_Device_EnumeratorName` from the property store without
  activating the endpoint. If the default mic is `BTHHFENUM`, skip it, record
  desktop audio only, warn once, show the tooltip, and recheck every second.
  Switching to a wired default opens it; switching back closes it. Never fall
  back to a non-default mic. Explicit HFP output or mic selection shows a
  quality note and opens the endpoint.
- **Format:** Like loopback, shared mode uses `AUTOCONVERTPCM | SRC_DEFAULT_QUALITY`
  for conversion (including mono or 44.1 kHz) to 48 kHz stereo.
- **Mix:** Independent `audio_volume` and `mic_volume` span `0..=200%`, default
  `100%`. Gain is `(percent / 100)^2`: muted at 0%, −12 dB at 50%, exact unity at
  100%, +12 dB at 200%. `mic_volume` at 0% skips device open, wait, and privacy
  prompt. Sum matching chunks through a soft clipper (transparent to −1 dBFS,
  `tanh` knee above). With no active mic (off, silent, muted), unity desktop
  audio passes bit-exact without per-sample math; 0% emits a static silent buffer.
- **Sync:** Separate `Timeline`s fill, slew, and segment on the desktop grid,
  yielding matching 1024-frame chunks. Each slews against QPC independently
  at 20 ms (briefly 50 ms hard limit); relative skew can reach about twice that
  without accumulating. On desktop segment changes, rebuild the mic timeline
  from the oldest waiting desktop chunk. Place mic packets contiguously if PTS
  is more than 200 ms ahead of desktop or 60 s behind the mic timeline.
- **Latency:** Never block on the mic. A fixed queue (40 chunks, 853 ms, enough
  for a 500 ms WASAPI drain, no allocation after start) releases desktop chunks
  when the mic chunk arrives, passes them on its timeline, or 200 ms after
  chunk end (loop checks can add 20 ms). Encode without mic if unmatched.
  Mic fills gaps 150 ms behind real time, later than loopback. Normal delivery
  adds about one device period; a stall can exceed the save's 200 ms settle time,
  leaving audio slightly shorter than video.
- **Failure:** Desktop audio survives missing/blocked/removed/switched mics.
  Retry up to 10 s backoff and follow default changes. Open failure warns once
  per cause (repeats at debug); loss or switch logs at info, so an unplug warns
  only via failed reopen. Loss within one second of opening waits out backoff.
  The tray tooltip reports missing, blocked, or unavailable mics.

**Needs hardware verification**:

- Game-audio ducking for the default communications mic (Sound > Communications).
- `BTHHFENUM` for Bluetooth headset mics; `USB`, `HDAUDIO`, etc. otherwise
  (open log); no profile switch on property read; Bluetooth LE Audio and
  vendor stack enumeration; HFP quality downgrade while mic is open.
- Privacy denial as `E_ACCESSDENIED`, mono 44.1 kHz conversion, and mic delivery
  within 200 ms.

### GOP structure

Both NVENC and AMF use an infinite/disabled GOP. Force an IDR after one second of PTS (not frames),
on the first frame after resize, or on `PushOutcome::DroppedAwaitingKeyframe`.
Repeat SPS/PPS on each IDR. On a static screen, the capture loop re-encodes its
last texture when the encoder says an IDR is due.

Evict whole GOPs so retained packets never reference an evicted frame. Start
clips at the nearest IDR at or before `now - N` (up to one GOP longer than requested).

### Codecs

H.264 for player, editor, and sharing compatibility; HEVC is post-v1. Windows'
Media Foundation AAC MFT adds no licensing burden or bundled binary.

### NVENC loading

Use `LoadLibrary` for `nvEncodeAPI64.dll` from the installed driver; redistribute
no NVIDIA code or binaries. Use only permissively licensed headers; never vendor
SDK samples. **To confirm before implementation** (license): whether
`nv-codec-headers`-style headers can be used under their own license rather than
the SDK EULA. See the [binding header notice](../crates/blink-encode/src/nvenc/ffi/README.md#license).

### AMD AMF loading

On AMD GPUs (`0x1002`), `blink-encode/src/amf` loads `amfrt64.dll` from System32
via `LoadLibraryExW` (`LOAD_LIBRARY_SEARCH_SYSTEM32`), initializes an
`AMFContext` on the capture `ID3D11Device`, and drives `AMFVideoEncoderVCE_AVC`
with zero-copy `CreateSurfaceFromDX11Native` surfaces (NV12 preferred, BGRA
fallback). Bindings are hand-written from the MIT-licensed AMF `v1.5.3` C
headers; see [`amf/ffi/README.md`](../crates/blink-encode/src/amf/ffi/README.md).

**Needs hardware verification**:

- Dynamic `ReInit` vs component recreate on resolution changes (stretched 4:3
  CS2 and alt-tab).
- BT.709 studio-range color signaling on both NV12 and BGRA fallback paths.
- `AMF_VIDEO_ENCODER_EXTRADATA` availability immediately after `Init()` vs
  first-IDR SPS/PPS fallback.
- Synchronous `SubmitInput` + `QueryOutput` latency and FPS deltas at 1440p/4K.
- `AMF_VIDEO_ENCODER_FORCE_PICTURE_TYPE` IDR adherence with `IDRPeriod = 0`.

### Why this capture path

NVIDIA recommends Desktop Duplication + NVENC on Windows. NvFBC is deprecated
and restricted on GeForce; game hooks inject into the game and risk anti-cheat
for little measurable gain; `Windows.Graphics.Capture` offers no speed gain here.

### HDR

Post-v1: capture FP16 via `IDXGIOutput5::DuplicateOutput1`, then tone-map to SDR
or encode HDR end to end. The clock and ring work as-is; muxer and player
compatibility need work.

## Performance rules

Minimal in-game FPS loss takes precedence. These rules are review criteria;
change a rule first in a separate PR with benchmark numbers.

1. **GPU-only, one pass.** `VideoProcessorBlt` converts BGRA to BT.709 studio
   range NV12 via the D3D11 video processor, with driver auto-processing off,
   into one owned texture
   (`blink-capture`, `TEXTURE_POOL_SIZE` = 1). `NvEncRegisterResource` registers
   NV12 as-is. No readback, scaling, or custom shader. DXGI reuses its surface
   across `AcquireNextFrame`: it cannot stay mapped past that call. Bind flags
   are uncertain, and its identity changes each session, churning registrations.
   One owned texture suffices for synchronous encode; async needs one per
   in-flight frame. Pre-conversion avoids a copy and NVENC's CUDA RGB conversion.
   At 2560x1440 it reads 14.7 MB and writes 5.5 MB per frame (1.2 GB/s at 60 fps);
   NVENC holds 5.5 MB. NVIDIA likely runs the conversion on the 3D engine.
   Unsupported driver, failed conversion, or odd NV12 dimensions fall back to
   one `CopyResource` into BGRA, then NVENC conversion.
   **Needs hardware verification**: compare capture-on/off 3D and video-processing
   engine deltas at 1440p and 4K; check colors against BGRA with SMPTE bars.
2. **No CUDA-core NVENC features.** Preset P1 to P3, no lookahead, single pass,
   no CUDA adaptive quality; use CBR or VBR at a sensible bitrate. Only the
   BGRA fallback may use CUDA RGB conversion.
3. **Capture at clip FPS.** Sleep until the next slot; acquire the coalesced
   update once. At 60 fps on 240 Hz that is one acquire, conversion, and encode
   per four refreshes, not four.
4. **Skip unchanged frames.** On timeout or pointer-only updates, hold the
   previous frame; only the once-per-second IDR refresh encodes during stasis.
5. **CPU discipline.** Fixed threads at below-normal priority, preallocated
   buffers, recycled ring blocks, no per-frame allocation. Save and mux at
   low priority; capture and encode never wait on them or block on I/O.
6. **Native resolution by default.** No scaling pass; downscaling is opt-in.
7. **Measure.** Hot-path PRs need before/after [benchmarks](BENCHMARKING.md).

## Resolution changes

Fullscreen CS2 at stretched 4:3 exercises this path at launch and on alt-tab.

### Capture recovery

- A mode change causes `DXGI_ERROR_ACCESS_LOST`. Recreate duplication on the
  same D3D11 device with short backoff (several losses can arrive while the mode
  settles); NVENC and texture registrations survive, with reconfiguration on
  resize. The gap lasts a fraction of a second.
- For unrecoverable errors such as device removal, rebuild the device,
  duplicator, and encoder. Reset backoff only after 10 s of encoding.
- One duplication per process per output: drop the old session on every path
  before `DuplicateOutput`, which returns `E_INVALIDARG` if a reference remains.
- Copy only `LastPresentTime != 0`. Pointer-only surfaces may not contain the
  desktop and are black in a new session. At startup or resize, wait for
  content; if none arrives within 1 s, re-duplicate with backoff up to 8 s.

### Paced capture

`FramePacer` in `blink-capture` permits one frame per `1 / fps` QPC slot from
zero. Sleep until the next slot without calling `AcquireNextFrame`. DXGI
coalesces updates while no frame is held (`DXGI_OUTDUPL_FRAME_INFO::AccumulatedFrames`);
the next acquire gets the latest image, even just before the desktop went quiet.
No redelivery is needed; a 144 Hz desktop costs one acquire per slot, not 144/s.

- **Idle:** Wait for content or the caller's 100 ms poll timeout (for static
  IDRs). Take content immediately; waiting for the next slot can add an interval.
- **PTS:** Choose the nearest slot start, strictly after the prior frame. A
  take in the second half claims the next slot, not beyond. Normal motion
  produces `1 / fps` spacing and an IDR every `fps` frames.
- **Refresh:** After timeout or session creation, reserve the current slot so
  the next frame's PTS follows any current-time IDR.
- **Pointer-only:** Never copy; defer acquisition until the next slot.
  Accumulated content sets `LastPresentTime`, so pointer motion cannot hide it.
- **Overrun:** Use the nearest later slot; count skipped slots as `late_slots`.
  Never burst to catch up.
- **Missing image:** Check for content at the next slot without waiting. If
  absent, recreate duplication: the first content update carries the entire
  desktop. This is the only resync fallback and is not expected in normal use.

On Rust 1.100, `std::thread::sleep` uses `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`
on Windows 10 1803 and later, coarse `Sleep` on older versions. Every 60 s log
`copied`, `coalesced` (folded updates), `unchanged_slots`, `pointer_only`,
`late_slots`, `no_image`, `resyncs`, and new-session diagnostics.

`Pacing` in `decision.rs` owns pacing, staleness, empty-session checks, and
counters around `AcquireNextFrame`. Tests use the same decisions with a
simulated desktop and engine: content, pointer-only and imageless updates,
IDR refreshes, pointer-only first frames, and overruns. Session loss and retry
are Windows-only and unsimulated.

A phase-locked fractional desktop rate (30 Hz into 60 fps) near a slot boundary
or midpoint can alternate gaps of one and three intervals rather than two
while jitter straddles the boundary.

**Needs hardware verification**: slot acquisition immediately returns the
latest accumulated image, and `late_slots` stays near zero in a CPU-bound game
with below-normal capture priority.

### Encoder reconfiguration

Set NVENC's maximum dimensions to native resolution. On size changes, call
`NvEncReconfigureEncoder` with forced IDR; do not recreate the encoder.

**Needs hardware verification**: smaller sizes work without renegotiating
`NV_ENC_CAPS` or buffer formats.

### Ring segments

A resize starts a new segment. Clips use only the current segment because
most players handle mid-track resolution changes poorly. After alt-tab a
clip can be shorter than N seconds; tell the user, don't trim or merge segments.

### Stretched look at zero cost

`stretch_to` (off by default; e.g. `1920x1080`) sets display size. On resize,
recompute sample aspect ratio `stretch_w * height : stretch_h * width`
(1280x960 → 1920x1080 gives 4:3; native desktop returns to square pixels after
alt-tab). NVENC derives H.264 VUI from display aspect ratio; MP4 stores `pasp`.
Only metadata changes: no scaling pass or extra per-frame work.

**Needs hardware verification**: Desktop Duplication reports game mode
(e.g. 1280x960), not a pre-scaled native image, under full-panel, aspect-ratio,
and no-scaling GPU settings. Revisit `stretch_to` if the compositor pre-scales.

## Ring memory

- Allocate 4 MiB payload blocks on demand (1/16 capacity below 64 MiB) and free
  with GOP eviction. Byte capacity is a limit, not a reservation: memory
  follows buffered media. Above the Windows heap's 1016 KiB `VirtualAlloc`
  threshold, freed blocks return to the OS.
- Reuse about one second of evicted blocks (`capacity / seconds kept` plus
  one block). A full steady stream stops allocating; the reserve stays after
  motion stops. If allocation fails, evict oldest media and retry.
- Never split a payload across blocks. Unused tails cost about `size² / 8 MiB`
  per payload: at 20 Mbit/s, about 1% with 600 KB keyframes or 8% with 1.5 MB
  keyframes, plus partly used end blocks. Recommend 25% capacity headroom.
- Size the packet index at `fps + 64` entries per second kept.

## Saving a clip

- Keep clip length plus 3 s. Wait 200 ms after the hotkey for pending video and
  audio; slack keeps new packets from evicting the start IDR before cutting.
- Cut without copying media: briefly lock to record packet and block references.
  The next push opens a fresh block instead of writing to a shared block.
  Evicted referenced blocks survive until the clip drops; worst-case memory is
  ring capacity plus two outstanding clips, not a second copy of each clip.
- Separate cut and writer threads so cutting never waits on disk. Write in
  Windows background mode (lowest CPU and I/O priority), without the ring lock,
  to a hidden `.partial`; rename on completion and clean leftovers at startup.
- Cut a second press during writing right away; ignore further presses.

### Save sound

- The tray plays a rising two-note success chime (250 ms) or lower falling
  pair on failure (300 ms). Both lead with 40 ms of silence for idle A2DP wakeup.
  Read `save_sound` (default on) per result; a new result cuts off playback.
- `blink-app`'s `chime` renders integer sine/envelope audio at startup, with
  no shipped or licensed asset: 16-bit mono 24 kHz WAVs (~14 KB and 16 KB).
  `blink_sys::play_wav` checks RIFF length and all chunk sizes against a `'static`
  slice, then passes it to winmm `PlaySoundW` with `SND_MEMORY | SND_ASYNC`;
  winmm reads it on its own thread. No allocation or work on capture, encode,
  or save threads. `IAudioClient` would add a thread and device handling.
- Winmm's first call sets up its thread and device (tens to hundreds of ms).
  Play 10 ms of silence at startup if enabled, and when turned on.
- No `SND_SYSTEM`: volume uses blink's mixer entry, not system sounds. The
  chime plays on the default output and may enter the WASAPI ring; disable
  the sound to keep it out of clips.

**Needs hardware verification**: `SND_ASYNC` returns without waiting for playback, warmup
eliminates first-save stalls, 40 ms suffices for Bluetooth, and chime volume
sits below typical game audio.

## Settings UI

The engine links but never initializes eframe/egui. An idle Win32 message loop
drives `tray-icon`; Settings spawns `blink.exe --settings`. The child shows a
fixed-size egui OpenGL (glow) window, repaints only on input, and exits on close
so no UI GPU context stays resident while gaming. egui is MIT/Apache-2.0 and
also runs on macOS/Linux. glow is smaller than wgpu and NVIDIA/AMD drivers provide
OpenGL; raw Win32 would be slightly lighter but Windows-only and require `unsafe`.

- `blink.exe` (including installer **Launch blink** and the Start menu
  shortcut) starts the engine and opens Settings. `blink.exe --silent`
  (autostart entries on Windows and macOS) starts the engine without opening
  Settings. A second `blink.exe` sees the held `Local\blink-engine` mutex,
  signals `Local\blink-open-settings` (unless started with `--silent`), then
  exits. The tray polls each tick and opens Settings if not already open.
  Create the event before taking the mutex so the second copy can signal.
- Settings expose output folder, clip length (seconds), hotkey, FPS,
  quality/bitrate, audio and mic toggles/devices/volumes, `stretch_to`, and
  save sound.
- Settings IPC is just `%APPDATA%\blink\config.toml` (temp write then rename)
  and child exit. Reload off the hot path on exit, including hand edits.
  Log and ignore invalid files; keep the prior config.
- FPS, video/audio bitrate, audio toggle, and `stretch_to` restart capture,
  encoder, audio, and ring. So do output device/volume and mic toggle while
  audio is on, and input device/volume while both audio and mic are on. Suspend
  the save hotkey while Settings is open; re-register on exit. Clip length
  swaps in an empty resized ring live. Output folder and sound apply to the next save.
- `blink-config` shares config types and load/save. `blink-app` calls
  `blink_ui::run(config_path)` only in the `--settings` child; it returns save
  or cancel. Unchanged Save does not rewrite. Open parseable files without
  validation; validate the draft each frame, show errors inline, and disable
  Save until valid. For parse errors, show a native error without opening
  Settings or overwriting the file.
- `blink-ui` forbids `unsafe`. eframe enables only glow, bundled egui fonts,
  and system clipboard (no wgpu, accessibility, or Wayland). Release UI crates
  use `opt-level = "s"`; engine crates retain default speed optimization.
  cargo-about (`just notices`) generates `THIRD-PARTY-NOTICES.txt`; CI checks
  freshness, and releases ship it beside `blink.exe`, including font notices.

Hotkey recording matches `global-hotkey` registration: Windows virtual-key
codes and X11 keysyms prefer layout meaning (AZERTY A → A), falling back to
US position for non-Latin keys (e.g. Cyrillic). macOS prefers position.
Numpad digits record as digits, firing only if numpad codes are registered.
Ctrl+C/X/V (Cmd on macOS) stay available for text edits, not recording.
Track Super key presses directly (egui lacks a Windows-key modifier outside
macOS); reserved keys such as Win+L and Win+D never reach egui.

## Decisions settled during implementation

- `crates/blink-encode/src/nvenc/ffi` declares only the NVENC API in use. No
  build-time generation or libclang; see the header version in
  [`ffi/README.md`](../crates/blink-encode/src/nvenc/ffi/README.md).
- `blink-mux` writes MP4 directly to control `pasp` and variable frame durations.
