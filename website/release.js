"use strict";

// Keep the published ZIP and matching checksum current as new releases appear.
// Static links in index.html remain usable when GitHub's API is unavailable.
async function refreshRelease() {
  try {
    const response = await fetch("https://api.github.com/repos/LAP-Tutorials/flect/releases/latest", {
      headers: { Accept: "application/vnd.github+json" }
    });
    if (!response.ok) return;
    const release = await response.json();
    if (release.draft || release.prerelease || !Array.isArray(release.assets)) return;
    const zip = release.assets.find(asset => /^flect-v[0-9]+\.[0-9]+\.[0-9]+(?:-[\w.-]+)?-windows\.zip$/i.test(asset.name));
    if (!zip || typeof zip.size !== "number") return;
    const checksum = release.assets.find(asset => asset.name === zip.name + ".sha256");
    const downloadBase = "https://github.com/LAP-Tutorials/flect/releases/download/";
    if (!zip.browser_download_url.startsWith(downloadBase)) return;

    document.querySelectorAll("[data-download]").forEach(link => {
      link.href = zip.browser_download_url;
    });
    document.querySelectorAll("[data-version]").forEach(label => {
      label.textContent = release.tag_name;
    });
    document.querySelectorAll("[data-size]").forEach(label => {
      label.textContent = (zip.size / 1048576).toFixed(1) + " MiB";
    });
    document.querySelectorAll("[data-notes]").forEach(link => {
      link.href = "https://github.com/LAP-Tutorials/flect/releases/tag/" + encodeURIComponent(release.tag_name);
    });
    document.querySelectorAll("[data-checksum]").forEach(link => {
      if (checksum && checksum.browser_download_url.startsWith(downloadBase)) {
        link.href = checksum.browser_download_url;
      } else {
        link.hidden = true;
      }
    });
  } catch {
    // GitHub may be offline or rate-limited. Leave the verified fallback intact.
  }
}
refreshRelease();
