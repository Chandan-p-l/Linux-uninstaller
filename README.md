# Universal Linux Uninstaller

[![CI](https://github.com/Chandan-p-l/Linux-uninstaller/actions/workflows/ci.yml/badge.svg)](https://github.com/Chandan-p-l/Linux-uninstaller/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

An offline, open-source (**GPL-3.0**) universal Linux application uninstaller built in **Rust**.

It solves the common desktop error:

> *Cannot Uninstall: Could not determine how the application was installed.*

Discover, inspect, safely plan removals, and detect residual files across **APT/DEB**, **Flatpak** (system & user), **Snap**, **AppImage**, manual **`/opt`** bundles, **Cargo**, **NPM global**, **Python pip (user)**, and **broken/orphaned desktop entries** — with evidence-based file ownership verification and strict system protection.

**Repository:** <https://github.com/Chandan-p-l/Linux-uninstaller>  
**Download Page:** <https://linux-uninstaller.vercel.app> (auto-deployed from [`website/`](website/) via [`vercel.json`](vercel.json))

## Download & Install (No Source Code Required)

### Option 1: Ubuntu / Debian (`.deb`)

Download `linux-uninstaller_0.3.0-1_amd64.deb` from [GitHub Releases](https://github.com/Chandan-p-l/Linux-uninstaller/releases):

```bash
sudo apt install ./linux-uninstaller_0.3.0-1_amd64.deb
```

Launch **Universal Linux Uninstaller** from your GNOME application grid (or run `linux-uninstaller-gui` / `linux-uninstaller`). It ships with a native GTK4 + Libadwaita desktop app backed by the offline Rust engine.

Cleanly uninstall anytime:

```bash
sudo apt remove linux-uninstaller
```

### Option 2: Checksummed Installer Script

```bash
curl -fsSL https://raw.githubusercontent.com/Chandan-p-l/Linux-uninstaller/main/scripts/install.sh | bash
```

### Option 3: Portable Archive (`.tar.gz`)

```bash
tar -xzf linux-uninstaller-0.3.0-x86_64-unknown-linux-gnu.tar.gz
install -m 755 linux-uninstaller-*/bin/linux-uninstaller ~/.local/bin/
```

### Build Packages Locally

```bash
bash scripts/build-deb.sh
```

Generates inside `dist/`:
- `linux-uninstaller_0.3.0-1_amd64.deb` (~1.9 MB)
- `linux-uninstaller-0.3.0-x86_64-unknown-linux-gnu.tar.gz` (~2.4 MB)
- `SHA256SUMS`

## Quick Start

```bash
linux-uninstaller adapters
linux-uninstaller scan
linux-uninstaller list
linux-uninstaller list --source manual
linux-uninstaller info manual:system:opt-audiorelay
linux-uninstaller uninstall manual:system:opt-audiorelay --complete --dry-run
linux-uninstaller leftovers
linux-uninstaller history
```

Add `--json` to any command for structured scriptable output.

## Documentation & Website

- [Dedicated Website](website/) — configured for direct deployment on Vercel via [`vercel.json`](vercel.json)
- GitHub Actions: [`.github/workflows/ci.yml`](.github/workflows/ci.yml) (format, clippy, tests) & [`.github/workflows/release.yml`](.github/workflows/release.yml) (`.deb`, `.tar.gz`, `SHA256SUMS` on `v*` tags)
- [Architecture](docs/ARCHITECTURE.md)
- [Security Model](docs/SECURITY.md)
- [Implementation Plan](docs/IMPLEMENTATION_PLAN.md)
- [Progress](docs/PROGRESS.md)

## License

GNU General Public License v3.0 (GPL-3.0-or-later). See [LICENSE](LICENSE).
