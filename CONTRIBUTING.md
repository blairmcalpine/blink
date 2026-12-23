# Contributing to blink

blink captures with DXGI desktop duplication, encodes with NVENC (NVIDIA) or
AMF (AMD), and saves a clip by remuxing already-encoded packets without
re-encoding. `cargo check`, `cargo test`, and `cargo clippy` also work on
macOS and Linux through platform gating.

- [Architecture](docs/ARCHITECTURE.md): design, crate layout, unsafe and
  performance rules. Items marked **needs hardware verification** there are
  still open.
- [Benchmarking](docs/BENCHMARKING.md): measuring in-game impact.
- [Code signing](docs/CODE_SIGNING.md): signing policy, team roles, and privacy.

## Prerequisites

### Rust

Install [rustup](https://rustup.rs). The first `cargo` command installs the
toolchain pinned in `rust-toolchain.toml`; don't change it in a feature PR.
For Miri only:

```sh
rustup toolchain install nightly
```

### Development tools

| Tool | Purpose |
| --- | --- |
| `just` | Task runner; the single entry point for fmt, lint, test, and docs |
| `cargo-nextest` | Test runner used by `just test` |
| `cargo-deny` | License, advisory, ban, and source checks |
| `cargo-machete` | Unused dependency detection |
| `cargo-about` | Generates `THIRD-PARTY-NOTICES.txt` (install with `--features cli`) |
| `cargo-xwin` | Lints Windows code from macOS or Linux |
| `taplo-cli` | TOML formatting and checking |
| `typos-cli` | Spell checking |
| `lefthook` | Local git hooks |

```sh
cargo install --locked just cargo-nextest cargo-deny cargo-machete cargo-xwin \
  taplo-cli typos-cli lefthook
cargo install --locked --features cli cargo-about
```

LLVM for `cargo-xwin` (Windows headers and C build dependencies):

- macOS: `brew install llvm` and put `llvm-config` on `PATH`
- Linux: install `clang`, `lld`, and `llvm` from your package manager
- Windows: not needed; native `cargo clippy` covers the Windows target

Enable hooks once per clone:

```sh
lefthook install
```

Pre-commit: `cargo fmt --check`, `taplo fmt --check`, `typos`.
Pre-push: `just lint test`.

### Windows-specific work

`cargo xwin clippy --target x86_64-pc-windows-msvc` only typechecks; C build
scripts can fail (e.g. `bindgen` needs libclang). `windows-latest` CI is
authoritative for Windows runs. Capture, encode, and audio cannot run on macOS;
state that in the PR and list hardware tests.

## Workflow

Run `just check` before opening a PR; it must pass the same checks as CI.

### Recipes

| Recipe | What it does |
| --- | --- |
| `just fmt` | Format Rust and TOML |
| `just fmt-check` | Fail if Rust code is not formatted |
| `just taplo-check` | Fail if TOML files are not formatted |
| `just typos` | Spell-check the repository |
| `just lint` | Host clippy plus Windows clippy through `cargo xwin`, both `-D warnings` |
| `just lint-host` | Clippy for the host target only |
| `just lint-windows` | Clippy for `x86_64-pc-windows-msvc` only |
| `just test` | `cargo nextest` on the host. Windows-only tests run in CI |
| `just miri` | Run `blink-ring` tests under Miri (nightly) |
| `just deny` | Licenses, advisories, dependency bans, and sources |
| `just doc` | Build docs with `RUSTDOCFLAGS=-D warnings` |
| `just machete` | Detect unused dependencies |
| `just notices-check` | Fail if `THIRD-PARTY-NOTICES.txt` is out of date |
| `just notices` | Regenerate `THIRD-PARTY-NOTICES.txt`; run it after any dependency change |
| `just icon` | Regenerate `crates/blink-app/assets/blink.ico` and `docs/icon.png` after changing the icon drawing in `blink_ui::icon` |
| `just check` | All of the above except `just fmt`, `just notices`, and `just icon` |

## Code rules

Follow [hard rules](AGENTS.md#hard-rules) and read the
[performance rules](docs/ARCHITECTURE.md#performance-rules) before touching
capture, encode, ring, or mux.

- Use `#[expect(clippy::unwrap_used, reason = "...")]` only if the type system
  cannot express the invariant. Stale `#[expect]` suppressions error.
- No per-frame capture/encode logs at default levels; log state changes,
  retries, and failures. `error = %ErrorChain(&error)` (`blink_sys::ErrorChain`)
  includes the source chain and HRESULT.

## Benchmarks

Hot-path PRs need before/after [benchmarks](docs/BENCHMARKING.md) in the
description. Hosted CI has no NVIDIA or AMD GPU; use the PR template's manual
hardware checklist.

## Toolchain bumps

Use a dedicated PR; Dependabot does not update `rust-toolchain.toml`.

1. Set `channel` in `rust-toolchain.toml` to the exact stable version.
2. Update `rust-version` in `[workspace.package]` only if raising MSRV.
3. Fix new lints; use `#[expect]` only for false positives.
4. Run `just check` and confirm the MSRV CI job.

## Dependency updates

Dependabot opens weekly Cargo and GitHub Actions PRs.
`.github/workflows/dependabot.yml` commits regenerated notices to Cargo PRs and
enables squash auto-merge, so they land once required checks pass. A failing
check leaves the PR open for a human fix.

The workflow needs the `RELEASE_PLZ_TOKEN` PAT stored as a Dependabot secret
(`gh secret set RELEASE_PLZ_TOKEN --app dependabot`), separate from the
Actions secret of the same name. Without it, the notices commit never runs CI
and auto-merges to `main` skip release-plz and Pages.

## Pull requests

- Keep PRs focused and draft until ready. Fill in the checklist and smoke tests.
- Use a [Conventional Commit](https://www.conventionalcommits.org/) title, e.g.
  `feat: add a clip-saved sound` or `fix(capture): recover from a TDR`. CI checks
  titles, which become squash commit messages and drive release versions.
  Individual commits need no specific format.
- Unless you explicitly state otherwise, any contribution intentionally
  submitted for inclusion in the work by you, as defined in the Apache-2.0
  license, shall be dual licensed as MIT or Apache-2.0, without any additional
  terms or conditions.

## Releasing

[release-plz](https://release-plz.dev) uses `release-plz.toml` and
`.github/workflows/release.yml` on every push to `main`. The latest `v{version}`
tag defines the release; all crates share a version and none publish to crates.io.

1. release-plz opens or updates `chore: release v{version}`. Conventional
   Commits since the last tag drive the version bump and `CHANGELOG.md`.
   In `0.x`, breaking changes bump minor; others bump patch. Edit generated
   wording in the release PR if needed.
2. Merge to tag the merge commit `v{version}` and draft a GitHub release
   using the new changelog entry.
3. The workflow builds the tagged MSI on `windows-latest`, attaches it and
   `.sha256`, then publishes. Releases are currently unsigned; once signing is
   set up, the workflow signs the MSI first and SignPath waits up to one hour
   for maintainer approval.

### Code signing

Releases are **not signed yet**: SignPath Foundation approval is pending
([policy](docs/CODE_SIGNING.md)), and the `SIGNPATH_*` repository variables
are unset, so the publish job skips signing. Until then, users see
SmartScreen's **Unknown publisher** warning. After approval:

1. In SignPath, link the project to the GitHub.com trusted build system and
   paste `packaging/windows/signpath-artifact-configuration.xml` into its
   default artifact configuration. Keep the two in sync.
2. Create an API token for a user with submitter rights on the release signing
   policy, and store it as the `SIGNPATH_API_TOKEN` repository secret.
3. Set the `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, and
   `SIGNPATH_SIGNING_POLICY_SLUG` repository variables.

Write `.sha256` after signing because signing changes the MSI bytes.

Packaging failure leaves a draft. For transient failures, **Re-run failed jobs**
(re-running all jobs skips the existing tag). To finish later, run Release from
Actions with the draft tag (e.g. `v1.2.3`) to package and publish without
release-plz. For a code fix, delete the draft and tag and merge the fix; the
next push to `main` releases that version again.

### Building the installer

On Windows, install pinned Rust, Visual Studio C++ build tools, the .NET SDK,
and WiX Toolset 5 (see `packaging/windows/build-msi.ps1`):

```powershell
./packaging/windows/build-exe.ps1
./packaging/windows/build-msi.ps1
```

MSI output: `dist/`. `.github/workflows/package-windows.yml` uploads it on
packaging PRs (`blink-app`, manifests, lockfile, `packaging/`), pushes to
`main`, and manual Actions runs. Only this workflow builds and ICE-validates
`blink.wxs`; check it after installer changes.

### Installer options

Set these in the options dialog or via `msiexec /i blink.msi /qn`:

| Property | Default | Effect when `1` |
| --- | --- | --- |
| `STARTMENUSHORTCUT` | `1` | Adds the Start menu shortcut |
| `AUTOSTART` | `1` | Writes blink's value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` |

Values other than `1` skip the option. If omitted, first installs and upgrades
from 0.0.x enable both. Later upgrades and repairs use the last shortcut
choice (`HKCU\Software\blink\Installer`) and whether a Run value named `blink`
exists. An existing value pointing to another copy is retargeted to installed `blink.exe`.

- **Start blink when I sign in** uses the Run value, not config
  (`blink_sys::read_autostart` and `write_autostart`). Upgrades don't restore
  a removed value; transitive `Autostart` makes repairs respect current state.
  A value targeting another `blink.exe` reads as off; checking the box points
  it at the running copy.
- Windows Startup can disable blink via `Explorer\StartupApproved\Run`
  without changing Run. blink shows unchecked with a note; enabling in
  Settings removes the disabled entry.
- Full uninstall deletes both values via `reg.exe` (`WixQuietExec`), regardless
  of who created them. Deletes don't roll back, so a failed uninstall can leave
  blink installed but not starting at sign-in. Upgrades skip deletes, rewrite
  existing Run values, and retain disabled Startup entries.
