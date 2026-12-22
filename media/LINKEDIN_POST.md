# LinkedIn Launch Post & Video Production Notes

## Ready-to-Paste LinkedIn Post

Ever seen this error on Ubuntu / GNOME?

> *“Cannot Uninstall: Could not determine how the application was installed.”*

I got tired of guessing which files belonged to `/opt` apps, manual archives, AppImages, Flatpaks, Snaps, pip packages, or broken `.desktop` entries — so I started building **Universal Linux Uninstaller** in **Rust**.

What’s already working in **v0.1.0**:
- Real offline discovery across **APT/DEB, Flatpak, Snap, AppImage, `/opt` bundles, Cargo, NPM global, Python pip (user), and broken desktop entries**
- Tested read-only on Ubuntu 26.04.1 LTS: **2,964 real application records** discovered and cached in a private SQLite DB
- Three-tier ownership evidence engine (**Verified / Probable / Uncertain**) — never blindly deletes files by name matching
- Hard safety guardrails blocking protected roots (`/`, `/etc`, `/usr`, `~/.ssh`), `systemd`, kernels, and package-manager-owned files
- **1.8 MB** installable `.deb` package + portable `.tar.gz` + SHA-256 checksums + automated GitHub Actions CI/Release/Pages
- Dedicated static download website (light & dark mode, zero external CDNs)

**GitHub:** https://github.com/Chandan-p-l/Linux-uninstaller  
**Download Page:** https://chandan-p-l.github.io/Linux-uninstaller/

Next on the roadmap:
- Phase 2: Live safe removal execution + Polkit `O_NOFOLLOW` TOCTOU hardening + sandboxed security tests
- Phase 3: Native GTK4 + Libadwaita desktop GUI

Feedback, issues, and contributors are very welcome!

#Rust #Linux #OpenSource #Ubuntu #GNOME #SystemsProgramming #DevTools

---

## Video Treatment & Reference Notes (`/edit-reference-reels`)

- **Output:** `media/linux-uninstaller-linkedin.mp4` (`1080×1350` 4:5 portrait, `30 fps`, `30.0 s`, H.264 `yuv420p`, AAC 48 kHz stereo)
- **Target loudness:** `-14.5 LUFS` integrated, true peak `<= -1.2 dBTP` (via FFmpeg `loudnorm`)
- **Reference cues applied:**
  - `006` (Story/Demo): Opens directly on the concrete problem, cuts to real measured proof, ends on a clean hold.
  - `071` (List structure): Numbered `01 / 04` to `04 / 04` header badges with consistent divider geometry.
  - `011` & `020` (Typography): Disciplined sans + mono hierarchy (`Liberation Sans Bold`, `Adwaita Sans`, `DejaVu Sans Mono`), pop-and-settle easing.
  - `098` (UI screen): Real headless-Chrome capture of the redesigned website scrolling smoothly inside a browser frame.
  - `092` & `096` (Audio): Synthesized copyright-free ambient pulse + short UI ticks/chimes leaving space around transitions.
