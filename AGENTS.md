# AGENTS.md

blink records Windows game clips with minimal in-game FPS loss. Read
[Architecture](docs/ARCHITECTURE.md) before changing capture, encode, ring, or mux.

## Layout

All crates live under `crates/`; see [crate roles and unsafe policy](docs/ARCHITECTURE.md#crate-layout-and-unsafe-policy).

## Commands

- Run `just check` (CI checks) before finishing; it must pass.
- `just fmt`, `just lint` (host + Windows clippy via `cargo xwin`), `just test`,
  `just miri`, `just deny`, `just doc`, `just machete`.
- After dependency changes, run `just notices` for `THIRD-PARTY-NOTICES.txt`;
  after icon drawing changes, run `just icon` for `crates/blink-app/assets/blink.ico`
 and `docs/icon.png`.
  Stale notices or icon fail `just check`. See [recipes](CONTRIBUTING.md#recipes).
- Use Conventional Commit PR titles (`feat: ...`, `fix(capture): ...`) for
  release-plz versioning; see [Releasing](CONTRIBUTING.md#releasing).

Do not change `rust-toolchain.toml`, the lint table, or `clippy.toml` to make code pass.

## Hard rules

- No `unwrap`, `expect`, `panic!`, `todo!`, or `unimplemented!` outside tests.
  Libraries return `thiserror` errors; `anyhow` is only for `blink-app`.
- Every `unsafe` block has a `// SAFETY:` comment explaining why it is sound,
  and contains exactly one unsafe operation. `unsafe fn` bodies still need
  explicit `unsafe` blocks. `unsafe` is only allowed in the four FFI crates
  (`blink-capture`, `blink-audio`, `blink-encode`, `blink-sys`).
- Suppress a lint only with `#[expect(lint, reason = "...")]`, never `#[allow]`.
- All output goes through `tracing`. No `println!`, `eprintln!`, or `dbg!`.
- No `as` casts; use `From`/`TryFrom`. No panicking indexing in `blink-ring` or
  `blink-mux`; use `get` and iterators.
- Windows code stays behind `#[cfg(windows)]`, with dependencies under
  `[target.'cfg(windows)'.dependencies]`, so the workspace builds on macOS and
  Linux. Off Windows an FFI crate exports only its portable items (config,
  errors, pure logic). The entry points of `blink-capture` (`create_device`)
  and `blink-audio` (`AudioCapture`) also have stubs that return an
  `Unsupported` error; `blink-encode` and `blink-sys` have none. Do not add
  new stubs without a portable caller.
- Every public item has a doc comment.
- The engine process links eframe/egui (one binary) but must never initialize
  or run it. UI runs only in the short-lived `blink.exe --settings` child
  process, through `blink_ui::run`.
- Performance (details in `docs/ARCHITECTURE.md`): the GPU path is zero-copy
  with no CPU readback; no NVENC features that run on CUDA cores; no per-frame
  allocation; capture and encode threads never block on I/O or wait on muxing.
