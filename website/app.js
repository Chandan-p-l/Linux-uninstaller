const CONFIG = {
  repo: "Chandan-p-l/Linux-uninstaller",
  version: "0.1.0",
  debVersion: "0.1.0-1",
};

const REPO_URL = `https://github.com/${CONFIG.repo}`;
const RELEASES_URL = `${REPO_URL}/releases`;

const TERMINAL_SAMPLES = {
  scan: {
    cmd: "linux-uninstaller scan",
    out: `Discovered 2964 application record(s).
  APT / DEB                  2907
  Broken Desktop Entry       3
  Flatpak (System)           1
  Manual / /opt              9
  NPM Global                 1
  Python pip                 13
  Snap                       30
Cache updated: ~/.local/share/linux-uninstaller/state.db`,
  },
  info: {
    cmd: "linux-uninstaller info manual:system:opt-audiorelay",
    out: `Name:            AudioRelay
Method:          Manual / /opt
Scope:           System
Package ID:      audiorelay
Executable:      /opt/audiorelay/bin/AudioRelay
Install Dir:     /opt/audiorelay
Installed Size:  95.9 MiB
Source:          /opt (dpkg:audiorelay)
Confidence:      Verified
Evidence:
  - [desktop-entry] audiorelay-AudioRelay.desktop -> /opt/audiorelay
  - [dpkg-query -S] Owned by DEB package 'audiorelay'`,
  },
  dryrun: {
    cmd: "linux-uninstaller uninstall manual:system:opt-audiorelay --complete --dry-run",
    out: `Removal Plan for AudioRelay [mode: Complete]
Requires privilege: yes (Polkit)
Warnings:
  * Registered to DEB package 'audiorelay'. Prefer 'apt:system:audiorelay'.
  * /opt/audiorelay skipped from direct file deletion
Probable Files Requiring Review (1):
  ? ~/.cache/audiorelay (exact identifier match in XDG cache dir)
[DRY-RUN] Needs review before removal: ~/.cache/audiorelay`,
  },
  leftovers: {
    cmd: "linux-uninstaller leftovers",
    out: `Detected residual items:
  [DEB Residual Config   ] chatgpt                        Removed package, config remains
  [DEB Residual Config   ] infinitary                     Removed package, config remains
  [DEB Residual Config   ] libts0t64                      Removed package, config remains
  [Orphaned Desktop Entry] ...                            Referenced executable missing
  (Kernel & bootloader rc entries are flagged for safety review.)`,
  },
  safety: {
    cmd: "linux-uninstaller uninstall apt:system:systemd --normal --dry-run",
    out: `Removal Plan for systemd (apt:system:systemd) [mode: Normal]
BLOCKED BY SAFETY POLICY:
  ! Package 'systemd' is a protected core system package

$ echo '{"action":"validate_path_deletion","path":"/etc"}' | linux-uninstaller-helper
{"ok":false,"message":"safety policy rejected operation: Refusing to delete protected system root: /etc"}`,
  },
};

const INSTALL_METHODS = {
  deb: {
    title: "Ubuntu / Debian (.deb)",
    desc: "Recommended for Ubuntu 26.04 LTS, Debian, Linux Mint, and Pop!_OS. Installs the CLI, Polkit helper, desktop entry, and icon cleanly — removable anytime via APT.",
    commands: [
      `sudo apt install ./linux-uninstaller_${CONFIG.debVersion}_amd64.deb`,
      "sudo apt remove linux-uninstaller   # Clean self-uninstall anytime",
    ],
    foot: "Includes SHA256SUMS verification on GitHub Releases.",
    ctaLabel: "Download latest .deb",
    ctaKey: "deb",
  },
  script: {
    title: "One-line Checksummed Installer",
    desc: "Fetches the latest GitHub Release, verifies its SHA-256 hash against SHA256SUMS, and installs the .deb (Debian/Ubuntu) or portable binary (~/.local/bin).",
    commands: [
      `curl -fsSL https://raw.githubusercontent.com/${CONFIG.repo}/main/scripts/install.sh | bash`,
    ],
    foot: "Refuses to install if SHA256SUMS is missing or verification fails.",
    ctaLabel: "Inspect install.sh",
    ctaHref: `${REPO_URL}/blob/main/scripts/install.sh`,
  },
  tar: {
    title: "Portable Archive (.tar.gz)",
    desc: "Use on Fedora, Arch Linux, openSUSE, or any x86_64 distro without root or system package modifications.",
    commands: [
      `tar -xzf linux-uninstaller-${CONFIG.version}-x86_64-unknown-linux-gnu.tar.gz`,
      "install -m 755 linux-uninstaller-*/bin/linux-uninstaller ~/.local/bin/",
    ],
    foot: "Self-contained binary (~4.7 MB stripped) with bundled SQLite.",
    ctaLabel: "Download .tar.gz",
    ctaKey: "tar",
  },
  source: {
    title: "Build from Source & Package",
    desc: "Clone the Rust workspace and produce your own .deb, .tar.gz, and SHA256SUMS without needing sudo.",
    commands: [
      `git clone git@github.com:${CONFIG.repo}.git && cd Linux-uninstaller`,
      "bash scripts/build-deb.sh",
    ],
    foot: "Requires Rust 1.85+ (tested on 1.97.1) and dpkg-deb.",
    ctaLabel: "Browse source",
    ctaHref: REPO_URL,
  },
};

const MODES = {
  normal: {
    title: "Normal Uninstall",
    desc: "Removes the application strictly via its official package manager or verified procedure while keeping your preferences and personal data intact.",
    cmd: "linux-uninstaller uninstall <app-id> --normal --dry-run",
    rules: [
      ["Package binaries", "Removed by package manager"],
      ["User settings & configs", "Preserved"],
      ["XDG cache & app data", "Preserved"],
      ["Uncertain name matches", "Never touched"],
    ],
  },
  complete: {
    title: "Complete Uninstall",
    desc: "Removes the application and surfaces verified sandbox dirs plus probable XDG configs/caches for explicit per-item review. Uncertain matches stay unselected.",
    cmd: "linux-uninstaller uninstall <app-id> --complete --dry-run",
    rules: [
      ["Package binaries", "Removed (e.g. purge / --delete-data)"],
      ["Verified sandbox dirs", "Included in plan"],
      ["Probable XDG dirs", "Requires explicit user review"],
      ["Uncertain matches", "Unselected (manual only)"],
    ],
  },
  force: {
    title: "Force Uninstall",
    desc: "Designed for broken metadata, missing executables, orphaned shortcuts, or manual installs — while keeping every safety root and essential-package guardrail enforced.",
    cmd: "linux-uninstaller uninstall <app-id> --force --dry-run",
    rules: [
      ["Protected roots & OS", "Still strictly blocked"],
      ["Broken dpkg metadata", "Suggests repair step first"],
      ["Orphaned shortcuts", "Verified removal plan"],
      ["Name-based blind wipes", "Never allowed"],
    ],
  },
};

const SAFETY_TARGETS = {
  etc: {
    path: "/etc",
    status: "blocked",
    label: "Blocked",
    reason: "Protected system root. Direct or recursive deletion is unconditionally refused in both planner and privileged helper.",
    rule: '{"ok":false,"message":"Refusing to delete protected system root: /etc"}',
  },
  systemd: {
    path: "apt:system:systemd",
    status: "blocked",
    label: "Blocked",
    reason: "Core init system package. Removing it would render the system unbootable, so removal is rejected independently of GUI/CLI flags.",
    rule: "SAFETY POLICY: Package 'systemd' is a protected core system package",
  },
  kernel: {
    path: "linux-image-7.0.0-48-generic",
    status: "blocked",
    label: "Blocked",
    reason: "Matches protected kernel prefix 'linux-image-'. Kernel, initramfs, and bootloader packages are guarded from removal.",
    rule: "SAFETY POLICY: Matches protected system prefix 'linux-image-'",
  },
  ssh: {
    path: "~/.ssh",
    status: "blocked",
    label: "Blocked",
    reason: "Top-level protected user directory containing private keys and credentials. Never eligible for deletion.",
    rule: "SAFETY POLICY: Refusing to delete protected user directory: ~/.ssh",
  },
  audiorelay: {
    path: "/opt/audiorelay",
    status: "delegated",
    label: "Delegated to APT",
    reason: "Valid leaf path under /opt, but dpkg-query -S reports ownership by DEB package 'audiorelay'. Raw deletion is skipped; APT removal is recommended instead.",
    rule: "WARN: Owned by DEB package 'audiorelay'. Prefer 'apt:system:audiorelay'.",
  },
  cache: {
    path: "~/.cache/audiorelay",
    status: "review",
    label: "Probable — Review",
    reason: "Exact identifier match inside XDG cache dir. Not auto-deleted — shown explicitly for user approval in Complete mode.",
    rule: "CONFIDENCE: Probable (xdg-exact-match) · Requires user review",
  },
  traversal: {
    path: "/opt/app/../etc",
    status: "blocked",
    label: "Blocked",
    reason: "Contains parent-directory traversal ('..'). Rejected before any filesystem mutation or symlink resolution.",
    rule: "SAFETY POLICY: Path traversal ('..') rejected: /opt/app/../etc",
  },
};

let releaseAssets = { deb: null, tar: null, sums: null };
let typingTimer = null;

function playTerminal(key) {
  const sample = TERMINAL_SAMPLES[key];
  const cmdEl = document.getElementById("termCmd");
  const outEl = document.getElementById("termOut");
  if (!sample) return;

  if (typingTimer) clearInterval(typingTimer);
  cmdEl.textContent = "";
  outEl.textContent = "";

  let i = 0;
  typingTimer = setInterval(() => {
    cmdEl.textContent += sample.cmd[i] || "";
    i += 1;
    if (i >= sample.cmd.length) {
      clearInterval(typingTimer);
      typingTimer = null;
      outEl.textContent = sample.out;
    }
  }, 16);
}

function setupTerminal() {
  const tabs = document.querySelectorAll(".shell-tab");
  let current = "scan";
  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      tabs.forEach((t) => {
        t.classList.remove("active");
        t.setAttribute("aria-selected", "false");
      });
      tab.classList.add("active");
      tab.setAttribute("aria-selected", "true");
      current = tab.dataset.cmd;
      playTerminal(current);
    });
  });
  document.getElementById("replayBtn").addEventListener("click", () => playTerminal(current));
  // Show initial output immediately on load for instant readability.
  document.getElementById("termCmd").textContent = TERMINAL_SAMPLES.scan.cmd;
  document.getElementById("termOut").textContent = TERMINAL_SAMPLES.scan.out;
}

function escapeHtml(s) {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function renderInstall(key) {
  const item = INSTALL_METHODS[key];
  const panel = document.getElementById("installPanel");
  const href = item.ctaHref || releaseAssets[item.ctaKey] || `${RELEASES_URL}/latest`;

  panel.innerHTML = `
    <div>
      <h3>${escapeHtml(item.title)}</h3>
      <p>${escapeHtml(item.desc)}</p>
      ${item.commands
        .map(
          (c, idx) => `
        <div class="cmd-row">
          <code id="inst-cmd-${idx}">${escapeHtml(c)}</code>
          <button type="button" class="copy-btn" data-copy-target="inst-cmd-${idx}">Copy</button>
        </div>`
        )
        .join("")}
    </div>
    <div class="install-foot">
      <span>${escapeHtml(item.foot)}</span>
      <a class="link-arrow" href="${href}" target="_blank" rel="noopener noreferrer">${escapeHtml(item.ctaLabel)} →</a>
    </div>
  `;

  panel.querySelectorAll("[data-copy-target]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const target = document.getElementById(btn.dataset.copyTarget);
      if (!target) return;
      try {
        await navigator.clipboard.writeText(target.textContent.trim().split("   #")[0]);
        const prev = btn.textContent;
        btn.textContent = "Copied";
        setTimeout(() => { btn.textContent = prev; }, 1400);
      } catch {
        btn.textContent = "Select";
      }
    });
  });
}

function setupInstallHub() {
  const tabs = document.querySelectorAll(".install-tab");
  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      tabs.forEach((t) => {
        t.classList.remove("active");
        t.setAttribute("aria-selected", "false");
      });
      tab.classList.add("active");
      tab.setAttribute("aria-selected", "true");
      renderInstall(tab.dataset.install);
    });
  });
  renderInstall("deb");
}

function renderMode(key) {
  const mode = MODES[key];
  const card = document.getElementById("modeCard");
  card.innerHTML = `
    <div>
      <h3>${escapeHtml(mode.title)}</h3>
      <p>${escapeHtml(mode.desc)}</p>
      <div class="cmd-row"><code>${escapeHtml(mode.cmd)}</code></div>
    </div>
    <div class="mode-rules">
      ${mode.rules
        .map(([k, v]) => `<div class="mode-rule"><strong>${escapeHtml(k)}</strong><span>${escapeHtml(v)}</span></div>`)
        .join("")}
    </div>
  `;
}

function setupModes() {
  const buttons = document.querySelectorAll(".mode-btn");
  buttons.forEach((btn) => {
    btn.addEventListener("click", () => {
      buttons.forEach((b) => {
        b.classList.remove("active");
        b.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active");
      btn.setAttribute("aria-selected", "true");
      renderMode(btn.dataset.mode);
    });
  });
  renderMode("normal");
}

function renderVerdict(key) {
  const t = SAFETY_TARGETS[key];
  const card = document.getElementById("verdictCard");
  card.innerHTML = `
    <div class="verdict-head">
      <span class="verdict-path">${escapeHtml(t.path)}</span>
      <span class="verdict-badge ${t.status}">${escapeHtml(t.label)}</span>
    </div>
    <p>${escapeHtml(t.reason)}</p>
    <div class="verdict-rule">${escapeHtml(t.rule)}</div>
  `;
}

function setupSafetyInspector() {
  const chips = document.querySelectorAll("#targetChips .chip");
  chips.forEach((chip) => {
    chip.addEventListener("click", () => {
      chips.forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      renderVerdict(chip.dataset.target);
    });
  });
  renderVerdict("etc");
}

function setupThemeToggle() {
  const toggle = document.getElementById("themeToggle");
  const root = document.documentElement;
  const saved = localStorage.getItem("lu-theme");
  if (saved === "light" || saved === "dark") {
    root.setAttribute("data-theme", saved);
  }
  toggle.addEventListener("click", () => {
    const isDark =
      root.getAttribute("data-theme") === "dark" ||
      (!root.getAttribute("data-theme") && window.matchMedia("(prefers-color-scheme: dark)").matches);
    const next = isDark ? "light" : "dark";
    root.setAttribute("data-theme", next);
    localStorage.setItem("lu-theme", next);
  });
}

async function hydrateGitHub() {
  try {
    const repoRes = await fetch(`https://api.github.com/repos/${CONFIG.repo}`);
    if (repoRes.ok) {
      const repoData = await repoRes.json();
      if (typeof repoData.stargazers_count === "number") {
        const starEl = document.getElementById("ghStars");
        starEl.textContent = `★ ${repoData.stargazers_count}`;
        starEl.hidden = false;
      }
    }
  } catch {
    // Offline fallback.
  }

  try {
    const relRes = await fetch(`https://api.github.com/repos/${CONFIG.repo}/releases/latest`);
    if (!relRes.ok) return;
    const data = await relRes.json();
    const assets = Array.isArray(data.assets) ? data.assets : [];
    const deb = assets.find((a) => a.name.endsWith(".deb"));
    const tar = assets.find((a) => a.name.endsWith(".tar.gz"));
    const sums = assets.find((a) => a.name === "SHA256SUMS");
    releaseAssets = {
      deb: deb?.browser_download_url || null,
      tar: tar?.browser_download_url || null,
      sums: sums?.browser_download_url || null,
    };
    if (data.tag_name) {
      document.getElementById("navVersion").textContent = data.tag_name;
    }
    if (releaseAssets.deb) {
      document.querySelectorAll('[data-gh="deb"]').forEach((el) => {
        el.setAttribute("href", releaseAssets.deb);
      });
      INSTALL_METHODS.deb.commands[0] = `sudo apt install ./${deb.name}`;
      const active = document.querySelector(".install-tab.active");
      if (active?.dataset.install === "deb") renderInstall("deb");
    }
  } catch {
    // Offline or no releases published yet.
  }
}

setupTerminal();
setupInstallHub();
setupModes();
setupSafetyInspector();
setupThemeToggle();
hydrateGitHub();
