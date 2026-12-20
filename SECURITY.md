# Security Policy

## Supported versions

During pre-alpha, only the latest commit on `main` is supported. Fixes land on
`main` only; no backports.

## Reporting a vulnerability

Use this repository's GitHub **Security > Report a vulnerability** form. Do not
open a public issue or include exploit details in a PR. Include:

- The affected blink version or commit
- Windows version, GPU model, and GPU driver version (NVIDIA or AMD)
- A description of the issue and its impact
- Steps to reproduce, and a proof of concept if you have one

Expect an initial response within a few days. Allow the volunteers time to fix
the issue before disclosure. We credit reporters in the fix announcement
unless they opt out.

## Scope

blink captures the desktop, loads `nvEncodeAPI64.dll` (NVIDIA) or `amfrt64.dll`
(AMD) from the installed GPU driver, and writes MP4 files under the launching
user's privileges. In scope:

- External data parsing: decoder and muxer inputs, config files, and MP4 handling.
- Memory safety in the `unsafe` crates: `blink-capture`, `blink-audio`,
  `blink-encode`, and `blink-sys`.
- Clip output directory paths.

Out of scope: issues that require an already-compromised machine, and social
engineering.
