//! One-shot GitHub Releases update check and seamless install helpers,
//! called only by the short-lived `--settings` process.

use std::fs;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context as _, bail};
use blink_sys::ErrorChain;
use tempfile::TempDir;

use crate::update::{
    CheckResult, Platform, Release, UpdateInfo, check_release, parse_sha256, verify_sha256,
};

/// GitHub API endpoint for the latest published release.
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/blairmcalpine/blink/releases/latest";

/// User-Agent sent to GitHub (required by the GitHub REST API).
const USER_AGENT: &str = concat!("blink/", env!("CARGO_PKG_VERSION"));

/// HTTP connection timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// HTTP response header timeout.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(15);

/// Maximum total duration for a release metadata check.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum total duration for downloading an update asset.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// Maximum redirects allowed when fetching GitHub release assets.
const MAX_REDIRECTS: u32 = 5;

/// Maximum size accepted for a release installer or archive (256 MiB).
const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;

/// Maximum size accepted for a `.sha256` file (64 KiB).
const MAX_CHECKSUM_BYTES: u64 = 64 * 1024;

/// Implements [`blink_ui::AppUpdater`] for the `--settings` process.
#[derive(Default)]
pub(crate) struct SettingsUpdater {
    available: Mutex<Option<UpdateInfo>>,
}

impl blink_ui::AppUpdater for SettingsUpdater {
    fn check(&self) -> Option<String> {
        match fetch_latest_update() {
            Ok(CheckResult::Available(info)) => {
                tracing::info!(version = %info.version, "update available");
                let version = info.version.clone();
                if let Ok(mut slot) = self.available.lock() {
                    *slot = Some(info);
                }
                Some(version)
            }
            Ok(CheckResult::UpToDate) => {
                tracing::debug!("blink is up to date");
                None
            }
            Ok(CheckResult::Incomplete { version }) => {
                tracing::warn!(
                    %version,
                    "newer release found, but platform assets or checksums are missing or invalid"
                );
                None
            }
            Err(error) => {
                tracing::warn!(error = %ErrorChain(error.as_ref()), "update check failed");
                None
            }
        }
    }

    fn install(&self) -> Result<(), String> {
        let info = self
            .available
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .ok_or_else(|| "No update information is available.".to_owned())?;
        let target_pid = std::env::var(crate::ENGINE_PID_ENV)
            .ok()
            .and_then(|raw| raw.parse::<u32>().ok())
            .unwrap_or_else(std::process::id);
        download_and_install(&info, target_pid).map_err(|error| {
            let message = ErrorChain(error.as_ref()).to_string();
            tracing::error!(error = message, "update install failed");
            message
        })
    }
}

const fn current_platform() -> Platform {
    #[cfg(windows)]
    {
        Platform::Windows
    }
    #[cfg(target_os = "macos")]
    {
        Platform::MacOs
    }
}

fn http_agent(global_timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(MAX_REDIRECTS)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_global(Some(global_timeout))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build();
    config.into()
}

fn fetch_latest_update() -> anyhow::Result<CheckResult> {
    let agent = http_agent(CHECK_TIMEOUT);
    let mut response = agent
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", USER_AGENT)
        .call()
        .context("cannot reach GitHub Releases")?;
    let release: Release = response
        .body_mut()
        .read_json()
        .context("cannot parse GitHub Releases response")?;
    Ok(check_release(
        env!("CARGO_PKG_VERSION"),
        &release,
        current_platform(),
    ))
}

fn download_bytes(url: &str, limit: u64) -> anyhow::Result<Vec<u8>> {
    let agent = http_agent(DOWNLOAD_TIMEOUT);
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .with_context(|| format!("cannot download {url}"))?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .with_context(|| format!("cannot read download from {url}"))
}

fn download_and_install(info: &UpdateInfo, target_pid: u32) -> anyhow::Result<()> {
    let exe = std::env::current_exe().context("cannot locate running blink executable")?;
    let platform = current_platform();

    // Preflight macOS destination before downloading so read-only DMGs or
    // unwriteable folders fail quickly without downloading tens of MB.
    #[cfg(target_os = "macos")]
    let app_path = preflight_macos_app(&exe)?;

    tracing::info!(version = %info.version, asset = %info.asset.name, "downloading update");
    let checksum_bytes = download_bytes(
        &info.checksum_asset.browser_download_url,
        MAX_CHECKSUM_BYTES,
    )?;
    let checksum_text =
        std::str::from_utf8(&checksum_bytes).context("checksum file is not valid UTF-8")?;
    let expected =
        parse_sha256(checksum_text).context("checksum file does not contain a valid SHA-256")?;

    let payload = download_bytes(&info.asset.browser_download_url, MAX_ASSET_BYTES)?;
    if !verify_sha256(&payload, &expected) {
        bail!("downloaded update failed SHA-256 verification");
    }

    let temp_dir = tempfile::Builder::new()
        .prefix("blink-update-")
        .tempdir()
        .context("cannot create update temp directory")?;
    let asset_path = temp_dir.path().join(platform.local_file_name());
    {
        use std::io::Write as _;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&asset_path)
            .context("cannot create downloaded update file")?;
        file.write_all(&payload)
            .context("cannot write downloaded update")?;
        file.sync_all()
            .context("cannot flush downloaded update to disk")?;
    }

    #[cfg(windows)]
    spawn_windows_installer(temp_dir, &asset_path, &exe, target_pid)?;
    #[cfg(target_os = "macos")]
    spawn_macos_installer(temp_dir, &asset_path, &app_path, target_pid)?;
    Ok(())
}

#[cfg(windows)]
fn spawn_windows_installer(
    temp_dir: TempDir,
    msi_path: &std::path::Path,
    exe: &std::path::Path,
    target_pid: u32,
) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt as _;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script_path = temp_dir.path().join("install.ps1");
    let script = r#"param(
  [int]$ProcessId,
  [string]$MsiPath,
  [string]$ExePath,
  [string]$TempDir
)
try {
  Wait-Process -Id $ProcessId -ErrorAction SilentlyContinue
  $proc = Start-Process -FilePath "msiexec.exe" -ArgumentList @('/i', $MsiPath, '/qn') -Wait -PassThru
  if ($proc.ExitCode -eq 0 -or $proc.ExitCode -eq 3010) {
    Start-Process -FilePath $ExePath -ArgumentList @('--silent') | Out-Null
  }
} finally {
  Remove-Item -LiteralPath $TempDir -Recurse -Force -ErrorAction SilentlyContinue
}
"#;
    fs::write(&script_path, script).context("cannot write Windows update helper script")?;

    let dir_path = temp_dir.path().to_path_buf();
    let pid = target_pid.to_string();
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .args(["-ProcessId", &pid, "-MsiPath"])
        .arg(msi_path)
        .arg("-ExePath")
        .arg(exe)
        .arg("-TempDir")
        .arg(&dir_path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("cannot launch the MSI update helper")?;

    // Transfer cleanup ownership to the detached helper only after spawn succeeded.
    let _ = temp_dir.keep();
    Ok(())
}

#[cfg(target_os = "macos")]
fn preflight_macos_app(exe: &std::path::Path) -> anyhow::Result<PathBuf> {
    let app_path = crate::update::macos_app_bundle(exe)
        .context("auto-update on macOS requires running from a blink.app bundle")?;
    let parent = app_path
        .parent()
        .context("cannot determine parent folder of blink.app")?;
    let probe = tempfile::NamedTempFile::new_in(parent).context(
        "cannot write to the folder containing blink.app; move blink.app to Applications first",
    )?;
    drop(probe);
    Ok(app_path)
}

#[cfg(target_os = "macos")]
fn spawn_macos_installer(
    temp_dir: TempDir,
    zip_path: &std::path::Path,
    app_path: &std::path::Path,
    target_pid: u32,
) -> anyhow::Result<()> {
    let parent = app_path
        .parent()
        .context("cannot determine parent folder of blink.app")?;
    // Stage the extracted bundle beside blink.app so `mv` stays on one volume.
    let stage_dir = tempfile::Builder::new()
        .prefix(".blink-update-")
        .tempdir_in(parent)
        .context("cannot create update staging directory beside blink.app")?;

    let status = Command::new("ditto")
        .args(["-x", "-k"])
        .arg(zip_path)
        .arg(stage_dir.path())
        .status()
        .context("cannot extract update archive with ditto")?;
    if !status.success() {
        bail!("ditto exited with {status}");
    }

    let new_app = stage_dir.path().join("blink.app");
    if !new_app.is_dir() {
        bail!("extracted update archive does not contain blink.app");
    }

    let pid = target_pid.to_string();
    let backup_app = stage_dir.path().join("blink-previous.app");
    // Swap via a backup copy so a failed move restores the working bundle.
    let script = r#"
pid="$1"
target="$2"
replacement="$3"
backup="$4"
stage_dir="$5"
temp_dir="$6"
while kill -0 "$pid" 2>/dev/null; do
  sleep 0.2
done
if ! mv "$target" "$backup"; then
  rm -rf "$stage_dir" "$temp_dir"
  exit 1
fi
if ! mv "$replacement" "$target"; then
  mv "$backup" "$target" || true
  rm -rf "$stage_dir" "$temp_dir"
  exit 1
fi
rm -rf "$stage_dir" "$temp_dir"
open "$target" --args --silent
"#;
    Command::new("/bin/sh")
        .args(["-c", script, "blink-updater"])
        .arg(&pid)
        .arg(app_path)
        .arg(&new_app)
        .arg(&backup_app)
        .arg(stage_dir.path())
        .arg(temp_dir.path())
        .spawn()
        .context("cannot launch macOS update helper")?;

    // Transfer cleanup ownership to the detached helper only after spawn succeeded.
    let _ = stage_dir.keep();
    let _ = temp_dir.keep();
    Ok(())
}
