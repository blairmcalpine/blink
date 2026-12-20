## Summary

<!-- What changed? -->

## Why

<!-- Problem or design decision; link related issues. -->

## Checklist

- [ ] `just check` passes locally.
- [ ] New `unsafe` blocks explain soundness with `// SAFETY:`.
- [ ] No `unwrap`, `expect`, or `panic` outside tests; no new `#[allow]`.
- [ ] Windows code is gated by `#[cfg(windows)]`.
- [ ] Docs and `CHANGELOG.md` cover behavior or design changes.
- [ ] Hot-path changes include before/after benchmarks below.

## Benchmark numbers

<!-- Paste results from docs/BENCHMARKING.md for capture, color conversion, encode, ring, muxing, thread priority, or per-frame allocation changes. -->

## Manual smoke test

For capture, encode, audio, or mux changes, run affected checks on hardware;
hosted CI has no NVIDIA or AMD GPU.

- [ ] Windows 10 or 11 with NVIDIA or AMD: blink starts and reports the encoder available.
- [ ] Hotkey saves to the configured folder; the full clip plays in sync.
- [ ] A long clip has no dropped or duplicated audio or drift.
- [ ] Fullscreen CS2 at stretched 4:3: alt-tab out and back twice, save, and verify playback and stretch (with `stretch_to`).
- [ ] FPS is within a few percent of baseline or matches the reported results.
- [ ] No unexpected logs or hot-path logs at default-enabled levels.

### Environment

| Field | Value |
| --- | --- |
| Windows version and build | |
| GPU model | |
| GPU driver version | |
| blink commit | |
