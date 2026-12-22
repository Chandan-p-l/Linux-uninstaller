# Universal Linux Uninstaller — Progress

Last updated: 2026-12-22

## Completed (Phase 1 — Verified)

- [x] Read-only environment inspection (Ubuntu 26.04.1 LTS, GNOME Shell 50.1, Wayland, Rust 1.97.1, package managers, runtime & dev library availability).
- [x] Architecture specification: [`docs/ARCHITECTURE.md`](ARCHITECTURE.md).
- [x] Security model & threat analysis: [`docs/SECURITY.md`](SECURITY.md).
- [x] Implementation plan & Phase 1 MVP acceptance criteria: [`docs/IMPLEMENTATION_PLAN.md`](IMPLEMENTATION_PLAN.md).
- [x] Multi-crate Rust workspace (`lu-core`, `lu-safety`, `lu-scanner`, `lu-ownership`, `lu-adapters`, `lu-discovery`, `lu-database`, `lu-backup`, `lu-uninstall`, `lu-privileged-helper`, `linux-uninstaller-cli`).
- [x] Safe, non-executing `.desktop` parser with `Exec=` tokenizer (strips field codes, treats shell metacharacters literally).
- [x] Safety policy crate protecting core roots, top-level `/usr`/`/var`/`/etc`, user personal/browser/credential dirs, traversal/NUL paths, option injection, and essential/kernel/bootloader/desktop packages.
- [x] Bounded WalkDir scanner with `(st_dev, st_ino)` hardlink deduplication, external mount discovery, and broken symlink detection.
- [x] Ownership engine separating `Verified` (Flatpak/Snap sandbox dirs), `Probable` (exact XDG matches), and `Uncertain` (partial matches).
- [x] SQLite cache (`rusqlite` bundled) with `0700` dir / `0600` file permissions, apps/scans/history/backups/settings tables.
- [x] Read-only discovery verified live on Ubuntu 26.04.1: **2,964 real records** discovered (2,907 APT/DEB, 30 Snap, 13 pip user, 9 `/opt` apps including AudioRelay & DaVinci Resolve, 3 broken desktop entries, 1 Flatpak system, 1 NPM global).
- [x] `linux-uninstaller` CLI (`adapters`, `scan`, `list`, `info`, `uninstall --dry-run`, `leftovers`, `history`, `backup`, `restore`) + `--json` output.
- [x] `linux-uninstaller-helper` typed JSON safety-validation IPC verified against `/etc` (blocked), `systemd` (blocked), and `/opt/audiorelay` (validated).
- [x] Unit tests (14/14 passing) and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- [x] Packaging & distribution setup: Debian `.deb` metadata, Polkit policy XML, `.desktop` entry, SVG icon, `scripts/build-deb.sh`, `scripts/install.sh`, `.gitignore`.
- [x] Built & verified release artifacts in `dist/`: `linux-uninstaller_0.1.0-1_amd64.deb` (**1.8 MB**, well under the 40 MB target), `linux-uninstaller-0.1.0-x86_64-unknown-linux-gnu.tar.gz` (**2.4 MB**), and `SHA256SUMS`.
- [x] GitHub Actions workflows (`.github/workflows/ci.yml`, `release.yml`, `pages.yml`).
- [x] Dedicated static download website in `website/` (responsive, light/dark mode, zero external dependencies, interactive terminal preview, copy-to-clipboard commands, auto-hydrates latest GitHub Release links).

## Pending

- [ ] Phase 2: Full Normal/Complete uninstall execution pipelines, Polkit policy XML + live `pkexec` integration, `openat`/`O_NOFOLLOW` TOCTOU protection, lock handling, sandboxed destructive tests in `tempfile`.
- [ ] Phase 3: Native GTK4 + Libadwaita GUI in `crates/gui` (awaiting user approval to install `libgtk-4-dev`, `libadwaita-1-dev`, and `libglib2.0-dev`).
- [ ] Phase 4: Force uninstall execution, residual cleaner execution (with protected filtering for kernel/bootloader `rc` entries), storage analyzer, full archive backup/restore, batch uninstall.
- [ ] Phase 5: Startup manager, running process attribution, optional GNOME Shell 50.1 extension, external drive disconnect handling, Wine/TarZip/ShellScript/SourceCompiled adapters.
- [ ] Phase 6: Security review, benchmarks, Debian `.deb` packaging, release docs.

## Known Issues / Notes

- `crates/gui` is intentionally excluded from the default workspace build until `libgtk-4-dev`, `libadwaita-1-dev`, and `libglib2.0-dev` are installed (runtime libraries are already present).
- `dnf`, `rpm`, `pacman`, `yay`, `paru`, `zypper`, and `pipx` are not installed on this host; their adapters gracefully report `unavailable`.
- `leftovers` currently lists all dpkg `rc` entries including old kernel/bootloader (`grub-pc`, `linux-image-*`) packages — Phase 4 cleanup must require extra warning/filtering before allowing purge.
- No destructive tests or uninstalls have been performed against real installed software on this machine.
