//! Pure release parsing, version comparison, asset selection, and SHA-256
//! verification for GitHub Releases auto-updates.

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

/// Allowed prefix for release asset download URLs from this repository.
const ALLOWED_ASSET_PREFIX: &str = "https://github.com/blairmcalpine/blink/releases/download/";

/// GitHub API response fields used to check for a newer release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Release {
    /// Tag name such as `v1.0.2`.
    pub(crate) tag_name: String,
    /// Uploaded release assets.
    #[serde(default)]
    pub(crate) assets: Vec<ReleaseAsset>,
}

/// A single asset attached to a GitHub Release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct ReleaseAsset {
    /// File name such as `blink-1.0.2-x86_64.msi`.
    pub(crate) name: String,
    /// Direct download URL.
    pub(crate) browser_download_url: String,
}

/// The target platform whose release asset to download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    /// Windows installer (`.msi`).
    #[cfg(any(windows, test))]
    Windows,
    /// macOS app archive (`.zip`).
    #[cfg(any(target_os = "macos", test))]
    MacOs,
}

impl Platform {
    /// The asset extension for this platform.
    const fn extension(self) -> &'static str {
        match self {
            #[cfg(any(windows, test))]
            Self::Windows => ".msi",
            #[cfg(any(target_os = "macos", test))]
            Self::MacOs => ".zip",
        }
    }

    /// Fixed local file name used when staging the downloaded asset so the
    /// remote asset name is never joined onto a local path.
    #[cfg(any(windows, target_os = "macos", test))]
    pub(crate) const fn local_file_name(self) -> &'static str {
        match self {
            #[cfg(any(windows, test))]
            Self::Windows => "blink-update.msi",
            #[cfg(any(target_os = "macos", test))]
            Self::MacOs => "blink-update.zip",
        }
    }
}

/// A verified newer release ready to download or install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpdateInfo {
    /// Version string without a leading `v`, e.g. `1.0.2`.
    pub(crate) version: String,
    /// Installer or archive asset.
    pub(crate) asset: ReleaseAsset,
    /// Companion `.sha256` checksum asset.
    pub(crate) checksum_asset: ReleaseAsset,
}

/// Outcome of comparing the running version against the latest release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CheckResult {
    /// The running version is already current.
    UpToDate,
    /// A newer release has valid assets for this platform.
    Available(UpdateInfo),
    /// A newer release exists, but its assets for this platform are missing or invalid.
    Incomplete {
        /// Version string without a leading `v`.
        version: String,
    },
}

/// Parses a `v?MAJOR.MINOR.PATCH` version string.
pub(crate) fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let stripped = raw.trim().strip_prefix('v').unwrap_or_else(|| raw.trim());
    let mut parts = stripped.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub(crate) fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Returns `true` when `url` is an HTTPS download URL for a release asset of
/// this repository.
pub(crate) fn is_allowed_release_url(url: &str) -> bool {
    url.starts_with(ALLOWED_ASSET_PREFIX) && !url.contains("..")
}

/// Selects the installer/archive asset and its matching `.sha256` asset for
/// `platform`, ensuring both URLs point to HTTPS assets of this repository.
pub(crate) fn select_assets(
    assets: &[ReleaseAsset],
    platform: Platform,
) -> Option<(&ReleaseAsset, &ReleaseAsset)> {
    let ext = platform.extension();
    let asset = assets.iter().find(|item| {
        item.name.ends_with(ext)
            && is_safe_asset_name(&item.name)
            && is_allowed_release_url(&item.browser_download_url)
    })?;
    let checksum_name = format!("{}.sha256", asset.name);
    let checksum = assets.iter().find(|item| {
        item.name == checksum_name && is_allowed_release_url(&item.browser_download_url)
    })?;
    Some((asset, checksum))
}

fn is_safe_asset_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.contains('\\') && !name.contains("..")
}

/// Compares `release` against `current_version` and validates its assets for
/// `platform`.
pub(crate) fn check_release(
    current_version: &str,
    release: &Release,
    platform: Platform,
) -> CheckResult {
    if !is_newer(current_version, &release.tag_name) {
        return CheckResult::UpToDate;
    }
    let version = release
        .tag_name
        .trim()
        .strip_prefix('v')
        .unwrap_or_else(|| release.tag_name.trim())
        .to_owned();
    let Some((asset, checksum_asset)) = select_assets(&release.assets, platform) else {
        return CheckResult::Incomplete { version };
    };
    CheckResult::Available(UpdateInfo {
        version,
        asset: asset.clone(),
        checksum_asset: checksum_asset.clone(),
    })
}

/// Parses a hex SHA-256 digest from the first whitespace-separated token in
/// `contents` (standard `sha256sum` format).
pub(crate) fn parse_sha256(contents: &str) -> Option<[u8; 32]> {
    let hex = contents.split_whitespace().next()?;
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0_u8; 32];
    let (chunks, _) = hex.as_bytes().as_chunks::<2>();
    for (slot, chunk) in out.iter_mut().zip(chunks) {
        let pair = std::str::from_utf8(chunk).ok()?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

/// Computes the SHA-256 digest of `bytes` and compares it to `expected`.
pub(crate) fn verify_sha256(bytes: &[u8], expected: &[u8; 32]) -> bool {
    let digest = Sha256::digest(bytes);
    digest.as_slice() == expected
}

/// Extracts the macOS `.app` bundle path from an executable path inside
/// `<App>.app/Contents/MacOS/<bin>`.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn macos_app_bundle(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    let macos = exe.parent()?;
    if macos.file_name()? != "MacOS" {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name()? != "Contents" {
        return None;
    }
    let app = contents.parent()?;
    if !app
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    {
        return None;
    }
    Some(app.to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn asset(name: &str) -> ReleaseAsset {
        ReleaseAsset {
            name: name.to_owned(),
            browser_download_url: format!("{ALLOWED_ASSET_PREFIX}v1.0.2/{name}"),
        }
    }

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("1.0.1"), Some((1, 0, 1)));
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("  v0.10.20  "), Some((0, 10, 20)));
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
        assert_eq!(parse_version("v1.2.3-rc1"), None);
        assert_eq!(parse_version("invalid"), None);
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("1.0.1", "v1.0.2"));
        assert!(is_newer("1.0.1", "v1.1.0"));
        assert!(is_newer("1.0.1", "v2.0.0"));
        assert!(!is_newer("1.0.1", "v1.0.1"));
        assert!(!is_newer("1.0.2", "v1.0.1"));
        assert!(!is_newer("1.0.1", "v1.0.2-beta.1"));
    }

    #[test]
    fn validates_release_urls() {
        assert!(is_allowed_release_url(&format!(
            "{ALLOWED_ASSET_PREFIX}v1.0.2/blink-universal.zip"
        )));
        assert!(!is_allowed_release_url(
            "http://github.com/blairmcalpine/blink/releases/download/v1.0.2/blink-universal.zip"
        ));
        assert!(!is_allowed_release_url(
            "https://github.com/other/repo/releases/download/v1.0.2/blink-universal.zip"
        ));
        assert!(!is_allowed_release_url(&format!(
            "{ALLOWED_ASSET_PREFIX}v1.0.2/../blink-universal.zip"
        )));
    }

    #[test]
    fn selects_platform_assets_with_matching_checksum() {
        let assets = vec![
            asset("blink-1.0.2-x86_64.msi"),
            asset("blink-1.0.2-x86_64.msi.sha256"),
            asset("blink-universal.dmg"),
            asset("blink-universal.dmg.sha256"),
            asset("blink-universal.zip"),
            asset("blink-universal.zip.sha256"),
        ];
        let (win, win_sum) = select_assets(&assets, Platform::Windows).unwrap();
        assert_eq!(win.name, "blink-1.0.2-x86_64.msi");
        assert_eq!(win_sum.name, "blink-1.0.2-x86_64.msi.sha256");

        let (mac, mac_sum) = select_assets(&assets, Platform::MacOs).unwrap();
        assert_eq!(mac.name, "blink-universal.zip");
        assert_eq!(mac_sum.name, "blink-universal.zip.sha256");

        let no_checksum = vec![asset("blink-universal.zip")];
        assert!(select_assets(&no_checksum, Platform::MacOs).is_none());

        let traversal = vec![
            asset("../blink-universal.zip"),
            asset("../blink-universal.zip.sha256"),
        ];
        assert!(select_assets(&traversal, Platform::MacOs).is_none());

        let foreign = vec![
            ReleaseAsset {
                name: "blink-universal.zip".to_owned(),
                browser_download_url: "https://example.com/blink-universal.zip".to_owned(),
            },
            ReleaseAsset {
                name: "blink-universal.zip.sha256".to_owned(),
                browser_download_url: "https://example.com/blink-universal.zip.sha256".to_owned(),
            },
        ];
        assert!(select_assets(&foreign, Platform::MacOs).is_none());
    }

    #[test]
    fn checks_release_only_when_newer_and_complete() {
        let release = Release {
            tag_name: "v1.0.2".to_owned(),
            assets: vec![
                asset("blink-universal.zip"),
                asset("blink-universal.zip.sha256"),
            ],
        };
        assert!(matches!(
            check_release("1.0.1", &release, Platform::MacOs),
            CheckResult::Available(info) if info.version == "1.0.2"
        ));
        assert_eq!(
            check_release("1.0.2", &release, Platform::MacOs),
            CheckResult::UpToDate
        );
        assert_eq!(
            check_release("1.0.1", &release, Platform::Windows),
            CheckResult::Incomplete {
                version: "1.0.2".to_owned()
            }
        );
    }

    #[test]
    fn parses_and_verifies_sha256() {
        let payload = b"blink-update";
        let expected_hex = "05118cf5a438f04d0c0bd3395149ba94235fe6c63ce1769d135b63575aa75a4c";
        let expected = parse_sha256(&format!("{expected_hex}  blink-universal.zip\n")).unwrap();
        assert!(verify_sha256(payload, &expected));
        assert!(!verify_sha256(b"other", &expected));
        assert!(parse_sha256("too-short").is_none());
        assert!(parse_sha256(&"z".repeat(64)).is_none());
    }

    #[test]
    fn extracts_macos_app_bundle() {
        let app = macos_app_bundle(Path::new("/Applications/blink.app/Contents/MacOS/blink"));
        assert_eq!(app.as_deref(), Some(Path::new("/Applications/blink.app")));
        assert!(macos_app_bundle(Path::new("/tmp/target/release/blink")).is_none());
    }
}
