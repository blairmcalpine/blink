import { useState } from "react";
import { detectPlatform, useLatestRelease } from "./useLatestRelease";

const DEMO_VIDEO_URL =
  "https://github.com/user-attachments/assets/82d2706e-12d0-4805-ba24-6f0bdc62e124";
const GITHUB_URL = "https://github.com/blairmcalpine/blink";
const ISSUES_URL = "https://github.com/blairmcalpine/blink/issues";

const FPS_COMPARISONS = [
  { name: "NVIDIA ShadowPlay", gain: "+1–2%", bar: 18 },
  { name: "Steam Game Recording", gain: "+2–4%", bar: 32 },
  { name: "OBS Studio (NVENC)", gain: "+1–6%", bar: 44 },
  { name: "Medal.tv", gain: "+3–6%", bar: 48 },
  { name: "Xbox Game Bar", gain: "up to +10%", bar: 76 },
  { name: "Outplayed (Overwolf)", gain: "+12%", bar: 92 },
];

function WindowsIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M2 4.5 10.5 3.3v8.1H2V4.5Zm9.5-1.35L22 1.75V11.4H11.5V3.15ZM2 12.6h8.5v8.1L2 19.5V12.6Zm9.5 0H22v9.65l-10.5-1.4V12.6Z" />
    </svg>
  );
}

function AppleIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M16.365 1.43c0 1.14-.493 2.27-1.177 3.08-.744.9-1.99 1.57-2.987 1.57-.12 0-.23-.02-.3-.03-.01-.06-.04-.22-.04-.39 0-1.15.572-2.27 1.206-2.98.804-.94 2.142-1.64 3.248-1.68.03.13.05.28.05.43Zm4.565 15.71c-.03.07-.463 1.58-1.518 3.12-.945 1.34-1.94 2.71-3.43 2.71-1.517 0-1.9-.88-3.63-.88-1.698 0-2.302.91-3.67.91-1.377 0-2.332-1.26-3.428-2.8-1.287-1.82-2.323-4.63-2.323-7.28 0-4.28 2.797-6.55 5.552-6.55 1.448 0 2.675.95 3.6.95.865 0 2.222-1.01 3.902-1.01.613 0 2.886.06 4.374 2.19-.13.09-2.383 1.37-2.383 4.19 0 3.26 2.854 4.42 2.955 4.45Z" />
    </svg>
  );
}

function ArrowDownIcon() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M12 5v14" />
      <path d="m19 12-7 7-7-7" />
    </svg>
  );
}

export function App() {
  const release = useLatestRelease();
  const detected = detectPlatform();
  const [setupOs, setSetupOs] = useState<"windows" | "macos">(
    detected === "macos" ? "macos" : "windows",
  );

  const primary =
    detected === "macos"
      ? { label: "Download for macOS", href: release.macosUrl, icon: <AppleIcon /> }
      : { label: "Download for Windows", href: release.windowsUrl, icon: <WindowsIcon /> };
  const secondary =
    detected === "macos"
      ? { label: "Windows .msi", href: release.windowsUrl }
      : { label: "macOS .dmg", href: release.macosUrl };

  return (
    <div className="shell">
      <header className="topbar">
        <a className="brand" href="#">
          <img src="./icon.png" alt="" width="24" height="24" />
          <span className="wordmark">blink</span>
          <span className="rec-badge">
            <span className="rec-dot" aria-hidden="true" />
            {release.version ?? "latest"}
          </span>
        </a>
        <nav className="nav" aria-label="Primary">
          <a href="#download">Download</a>
          <a href="#setup">Setup</a>
          <a href={GITHUB_URL} target="_blank" rel="noreferrer">
            GitHub ↗
          </a>
        </nav>
      </header>

      <main>
        <section className="hero">
          <div className="hero-copy">
            <p className="eyebrow">System tray screen clipper · Windows &amp; macOS</p>
            <h1>
              The fastest, simplest
              <br />
              screen clipper.
            </h1>
            <p className="lead">
              One keypress saves your screen, game audio, and mic as an MP4. Recorded straight on
              your GPU&apos;s hardware encoder — no overlay, no browser engine, no account.
            </p>
            <div className="actions">
              <a className="btn-primary" href={primary.href}>
                {primary.icon}
                <span>{primary.label}</span>
              </a>
              <a className="btn-ghost" href={secondary.href}>
                {secondary.label}
              </a>
            </div>
            <p className="hotkey-hint">
              Press <kbd>F8</kbd> anytime to save · free &amp; open source
            </p>
          </div>
        </section>

        <section className="demo" aria-label="Demo video">
          <div className="frame">
            <div className="frame-chrome">
              <div className="frame-dots" aria-hidden="true">
                <span />
                <span />
                <span />
              </div>
              <span className="frame-title">blink — instant replay</span>
              <span className="frame-spec">H.264 · AAC · MP4</span>
            </div>
            <video
              controls
              autoPlay
              muted
              loop
              playsInline
              preload="metadata"
              aria-label="blink demo video"
            >
              <source src={DEMO_VIDEO_URL} type="video/mp4" />
              <p className="video-fallback">
                Video unavailable.{" "}
                <a href={DEMO_VIDEO_URL} target="_blank" rel="noreferrer">
                  Open MP4 directly
                </a>
                .
              </p>
            </video>
          </div>
        </section>

        <section className="principles" aria-label="How it works">
          <div className="principle">
            <span className="index">01</span>
            <h2>Hardware encoded</h2>
            <p>Uses NVENC, AMF, or VideoToolbox directly. Even the settings window exits when closed.</p>
          </div>
          <div className="principle">
            <span className="index">02</span>
            <h2>Instant F8 replay</h2>
            <p>Keeps a rolling buffer in memory. Press F8 and a soft chime confirms your clip saved.</p>
          </div>
          <div className="principle">
            <span className="index">03</span>
            <h2>Nothing else</h2>
            <p>No sign-in, no cloud uploads, no ads, no social feed. Your MP4s stay on your drive.</p>
          </div>
        </section>

        <section className="bench" aria-label="FPS comparison">
          <div className="section-head">
            <span className="section-tag">Performance</span>
            <h2>Higher in-game FPS than the usual clippers</h2>
            <p>Measured advantage compared to popular screen-clipping tools.</p>
          </div>
          <div className="bench-rows">
            {FPS_COMPARISONS.map((row) => (
              <div className="bench-row" key={row.name}>
                <span className="bench-name">vs. {row.name}</span>
                <div className="bench-track" aria-hidden="true">
                  <div className="bench-fill" style={{ width: `${row.bar}%` }} />
                </div>
                <span className="bench-gain">{row.gain} FPS</span>
              </div>
            ))}
          </div>
        </section>

        <section id="download" className="downloads">
          <div className="section-head">
            <span className="section-tag">Download</span>
            <h2>Get blink</h2>
          </div>

          <div className="dl-split">
            <div className="dl-pane">
              <div className="dl-title">
                <WindowsIcon />
                <h3>Windows</h3>
                {release.version ? <span className="dl-ver">{release.version}</span> : null}
              </div>
              <p className="dl-req">
                Windows 10 or 11 (64-bit). NVIDIA GPU (driver 531.61+) or AMD GPU (AMF 1.4.24+).
              </p>
              <a className="btn-dl" href={release.windowsUrl}>
                <ArrowDownIcon />
                <span>Download .msi</span>
              </a>
              <span className="dl-foot">Per-user install · no admin rights needed</span>
            </div>

            <div className="dl-pane">
              <div className="dl-title">
                <AppleIcon />
                <h3>macOS</h3>
                {release.version ? <span className="dl-ver">{release.version}</span> : null}
              </div>
              <p className="dl-req">
                macOS 13 (Ventura) or newer. Universal binary for Apple Silicon &amp; Intel Macs.
              </p>
              <a className="btn-dl" href={release.macosUrl}>
                <ArrowDownIcon />
                <span>Download .dmg</span>
              </a>
              <span className="dl-foot">Drag blink.app into Applications</span>
            </div>
          </div>

          <p className="releases-link">
            Need checksums or an older version?{" "}
            <a href={release.releaseUrl} target="_blank" rel="noreferrer">
              Browse all GitHub Releases ↗
            </a>
          </p>
        </section>

        <section id="setup" className="setup">
          <div className="setup-top">
            <div>
              <span className="section-tag">First-time setup</span>
              <h2>One-time security prompt</h2>
              <p>
                blink isn&apos;t code-signed yet, so your OS asks once to confirm before opening it.
              </p>
            </div>
            <div className="tabs" role="tablist" aria-label="Operating system">
              <button
                type="button"
                role="tab"
                aria-selected={setupOs === "windows"}
                className={setupOs === "windows" ? "tab active" : "tab"}
                onClick={() => setSetupOs("windows")}
              >
                Windows
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={setupOs === "macos"}
                className={setupOs === "macos" ? "tab active" : "tab"}
                onClick={() => setSetupOs("macos")}
              >
                macOS
              </button>
            </div>
          </div>

          {setupOs === "windows" ? (
            <ol className="steps">
              <li>
                <span className="step-num">1</span>
                <div>
                  <strong>Run the installer</strong>
                  <p>
                    Open the downloaded <code>.msi</code> file. If your browser flags it as uncommon,
                    choose <em>Keep</em>.
                  </p>
                </div>
              </li>
              <li>
                <span className="step-num">2</span>
                <div>
                  <strong>Allow once in SmartScreen</strong>
                  <p>
                    If you see <em>Windows protected your PC</em>, click <strong>More info</strong>,
                    then <strong>Run anyway</strong>.
                  </p>
                </div>
              </li>
              <li>
                <span className="step-num">3</span>
                <div>
                  <strong>Press F8 to clip</strong>
                  <p>
                    Saved MP4s go straight to <code>Videos\blink</code>. Right-click the tray icon
                    to change settings.
                  </p>
                </div>
              </li>
            </ol>
          ) : (
            <ol className="steps">
              <li>
                <span className="step-num">1</span>
                <div>
                  <strong>Install to Applications</strong>
                  <p>
                    Open the <code>.dmg</code> and drag <strong>blink.app</strong> into your{" "}
                    <strong>Applications</strong> folder.
                  </p>
                </div>
              </li>
              <li>
                <span className="step-num">2</span>
                <div>
                  <strong>Click Open Anyway once</strong>
                  <p>
                    If macOS says it couldn&apos;t verify blink, click <strong>Done</strong>, open{" "}
                    <strong>System Settings → Privacy &amp; Security</strong>, and click{" "}
                    <strong>Open Anyway</strong>.
                  </p>
                </div>
              </li>
              <li>
                <span className="step-num">3</span>
                <div>
                  <strong>Allow Screen Recording</strong>
                  <p>
                    Grant Screen Recording permission when prompted. Clips save to{" "}
                    <code>~/Movies/blink</code> with <kbd>F8</kbd> (or <kbd>Fn+F8</kbd>).
                  </p>
                </div>
              </li>
            </ol>
          )}
        </section>
      </main>

      <footer className="footer">
        <span className="footer-left">blink · MIT / Apache-2.0</span>
        <div className="footer-right">
          <a href={GITHUB_URL} target="_blank" rel="noreferrer">
            Source
          </a>
          <a href={ISSUES_URL} target="_blank" rel="noreferrer">
            Issues
          </a>
          <a href={release.releaseUrl} target="_blank" rel="noreferrer">
            Releases
          </a>
        </div>
      </footer>
    </div>
  );
}
