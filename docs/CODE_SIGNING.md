# Code signing policy

## Current status: not signed

blink releases are **not code-signed yet**. blink has applied to
[SignPath Foundation](https://signpath.org) for free code signing for open
source projects, and that application is still pending.

Until releases are signed, Windows treats the installer as coming from an
unknown publisher:

- Your browser may say the file **isn't commonly downloaded** or **could harm
  your device**. Choose the option to keep the file.
- When you run it, Microsoft Defender SmartScreen shows **Windows protected
  your PC** and lists the publisher as **Unknown publisher**. Choose
  **More info**, then **Run anyway**.

These warnings mean the file has no signature, not that anything harmful was
found. To check that your download matches the release, compare its checksum
with the `.sha256` file published next to the installer:

```powershell
Get-FileHash blink-<version>-x86_64.msi
```

The warnings will stop once releases are signed and the certificate builds a
reputation with SmartScreen. This page will be updated when that happens.

## What will be signed

Once approved, signing will be provided free by
[SignPath.io](https://about.signpath.io), with a certificate from
[SignPath Foundation](https://signpath.org).

Only `blink-<version>-x86_64.msi` and its `blink.exe` will be signed: built
from this repo's release tag on GitHub-hosted runners by
`.github/workflows/package-windows.yml`, then signed by
`.github/workflows/release.yml` in the same run. No third-party binaries or
external builds will be signed.
See the [artifact configuration](../packaging/windows/signpath-artifact-configuration.xml).

## Team roles

| Role | Members |
| --- | --- |
| Committers and reviewers | [Blair McAlpine](https://github.com/blairmcalpine) |
| Approvers | [Blair McAlpine](https://github.com/blairmcalpine) |

Changes reach `main` only via PRs that pass CI. Approvers will manually
approve each signing request in SignPath. All team members use multi-factor
authentication on GitHub and SignPath.

## Privacy policy

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or
operating it.

blink makes no network connections. Clips, configuration, and logs stay on
the local machine.
