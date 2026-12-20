import { useEffect, useState } from "react";

export type Platform = "windows" | "macos" | "other";

export interface ReleaseInfo {
  version: string | null;
  windowsUrl: string;
  macosUrl: string;
  releaseUrl: string;
}

const RELEASES_LATEST_API =
  "https://api.github.com/repos/blairmcalpine/blink/releases/latest";
const RELEASES_FALLBACK_URL =
  "https://github.com/blairmcalpine/blink/releases/latest";

const FALLBACK_RELEASE: ReleaseInfo = {
  version: null,
  windowsUrl: RELEASES_FALLBACK_URL,
  macosUrl: RELEASES_FALLBACK_URL,
  releaseUrl: RELEASES_FALLBACK_URL,
};

interface GitHubAsset {
  name: string;
  browser_download_url: string;
}

interface GitHubRelease {
  tag_name?: string;
  html_url?: string;
  assets?: GitHubAsset[];
}

export function detectPlatform(): Platform {
  if (typeof navigator === "undefined") {
    return "other";
  }
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes("win")) {
    return "windows";
  }
  if (ua.includes("mac")) {
    return "macos";
  }
  return "other";
}

export function useLatestRelease(): ReleaseInfo {
  const [release, setRelease] = useState<ReleaseInfo>(FALLBACK_RELEASE);

  useEffect(() => {
    const controller = new AbortController();

    async function load() {
      try {
        const res = await fetch(RELEASES_LATEST_API, {
          headers: { Accept: "application/vnd.github+json" },
          signal: controller.signal,
        });
        if (!res.ok) {
          return;
        }
        const data = (await res.json()) as GitHubRelease;
        const assets = Array.isArray(data.assets) ? data.assets : [];
        const msi = assets.find((a) => a.name.endsWith(".msi"));
        const dmg = assets.find((a) => a.name.endsWith(".dmg"));
        const releaseUrl = data.html_url || RELEASES_FALLBACK_URL;

        setRelease({
          version: data.tag_name ?? null,
          windowsUrl: msi?.browser_download_url ?? releaseUrl,
          macosUrl: dmg?.browser_download_url ?? releaseUrl,
          releaseUrl,
        });
      } catch {
        // Keep the fallback link to GitHub Releases if rate-limited or offline.
      }
    }

    void load();
    return () => controller.abort();
  }, []);

  return release;
}
