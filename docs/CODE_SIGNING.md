# Code signing policy

SignPath Foundation approval is pending. Until approval, release MSIs are
unsigned and Windows SmartScreen warns about an unknown publisher.

Free code signing provided by [SignPath.io](https://about.signpath.io),
certificate by [SignPath Foundation](https://signpath.org).

## What is signed

Only `blink-<version>-x86_64.msi` and its `blink.exe`: built from this repo's
release tag on GitHub-hosted runners by `.github/workflows/package-windows.yml`,
then signed by `.github/workflows/release.yml` in the same run. No third-party
binaries or external builds are signed.
See the [artifact configuration](../packaging/windows/signpath-artifact-configuration.xml).

## Team roles

| Role | Members |
| --- | --- |
| Committers and reviewers | [Blair McAlpine](https://github.com/blairmcalpine) |
| Approvers | [Blair McAlpine](https://github.com/blairmcalpine) |

Changes reach `main` only via PRs that pass CI. Approvers manually approve each
signing request in SignPath. All team members use multi-factor authentication
on GitHub and SignPath.

## Privacy policy

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or
operating it.

blink makes no network connections. Clips, configuration, and logs stay on
the local machine.
