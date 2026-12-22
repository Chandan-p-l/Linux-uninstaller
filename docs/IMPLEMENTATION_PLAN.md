# Universal Linux Uninstaller — Implementation Plan

## 1. Initial MVP Acceptance Criteria (Phase 1)

Phase 1 is complete when all of the following are verified on this Ubuntu 26.04.1 machine (read-only against real system software):

1. Clean multi-crate Rust workspace compiles with `cargo build --workspace` (excluding `gui` until GTK4/Libadwaita `-dev` packages are approved and installed).
2. `cargo clippy` and `cargo fmt --check` pass cleanly across all built crates.
3. Core domain types (`ApplicationRecord`, `AppId`, `InstallationMethod`, `FileAssociation`, `OwnershipConfidence`, `RemovalPlan`, `PackageAdapter`) are defined with zero placeholder/mock records.
4. Real read-only discovery adapters work on the live system:
   - **APT / DEB** (`dpkg-query` + `dpkg -L` file ownership + Essential/Priority protection metadata).
   - **Flatpak** (system & user scopes).
   - **Snap** (`snap list` + metadata).
   - **Desktop entries** (`/usr/share/applications`, `/usr/local/share/applications`, `~/.local/share/applications`, XDG data dirs) with safe, non-executing `Exec=` parsing and detection of **broken/orphaned entries**.
   - **Manual / `/opt` & portable** discovery (including detecting AudioRelay-style apps in `/opt/<app>` correlated with their `.desktop` entry).
   - **AppImage** discovery (`~/Applications`, `~/.local/bin`, user-configured dirs).
   - **Cargo**, **NPM global**, and **Pip** user/global package discovery.
   - Graceful availability reporting for `RpmDnf`, `PacmanAur`, `Pipx`.
5. SQLite cache (`crates/database`) persists and reloads discovered applications with restrictive permissions (`0700`/`0600`) and fast cached reads.
6. Safety crate (`crates/safety`) enforces protected roots, essential package checks, canonical path/traversal/symlink guards, and unit tests pass.
7. CLI (`linux-uninstaller`) provides working `scan`, `list`, `info <app-id>`, `leftovers`, `history`, and `uninstall <app-id> --dry-run` commands using the real core engine and live discovered apps.
8. Zero destructive commands executed against real installed applications on this host.

## 2. Phase Breakdown

### Phase 1 — Architecture, Core Workspace & Discovery (Current)
- [x] Read-only environment & toolchain inspection.
- [x] Write `ARCHITECTURE.md`, `SECURITY.md`, `IMPLEMENTATION_PLAN.md`, `PROGRESS.md`.
- [ ] Scaffold 12-crate workspace (`core`, `safety`, `scanner`, `ownership`, `adapters`, `discovery`, `database`, `backup`, `uninstall`, `privileged-helper`, `cli`, `gui`).
- [ ] Implement safe `.desktop` parser (`Exec=` tokenizer, icon/comment/categories/NoDisplay/StartupWMClass).
- [ ] Implement APT/DEB, Flatpak (system+user), Snap, Desktop/Manual/`/opt`, AppImage, Cargo, NPM, Pip, BrokenDesktopEntry adapters.
- [ ] Implement correlation engine (keeping different install methods distinct).
- [ ] Implement `crates/safety` baseline policies + unit tests.
- [ ] Implement `crates/database` SQLite schema & caching.
- [ ] Implement `crates/scanner` bounded WalkDir scanner + hardlink-deduplicated size calculator.
- [ ] Implement `crates/ownership` evidence-based classifier (`Verified`, `Probable`, `Uncertain`).
- [ ] Implement `crates/uninstall` removal-plan generator + dry-run engine.
- [ ] Implement `crates/cli` (`scan`, `list`, `info`, `leftovers`, `uninstall --dry-run`, `history`, `backup`, `restore`).
- [ ] Verify end-to-end against live read-only system & unit/integration tests.

### Phase 2 — Safe Uninstallation Engine & Privileged Helper
- [ ] Full APT/DEB `apt-get -s remove` simulation & reverse-dependency check.
- [ ] Package-manager lock detection (`/var/lib/dpkg/lock-frontend`, `/var/lib/apt/lists/lock`).
- [ ] Normal Uninstall and Complete Uninstall execution pipelines.
- [ ] `privileged-helper` Polkit policy XML + JSON IPC + independent safety re-validation + `openat`/`O_NOFOLLOW` TOCTOU protection.
- [ ] Post-uninstallation verification & history recording.
- [ ] Destructive integration & security tests strictly inside `tempfile` sandboxes (symlink attack, traversal, protected package, dry-run integrity, failed/interrupted uninstall).

### Phase 3 — Native GTK4 + Libadwaita GUI
- [ ] *Gate*: obtain explicit user approval to install `libgtk-4-dev`, `libadwaita-1-dev`, and `libglib2.0-dev` (optionally `libsqlite3-dev`).
- [ ] Build Libadwaita `NavigationSplitView` shell with light/dark & system accent support.
- [ ] Installed Applications page (search, sort, source/scope/size filters, multi-select, real icons).
- [ ] Application Details view (metadata, paths, files, ownership evidence, storage breakdown, deps, actions).
- [ ] Uninstallation Preview dialog (file-level checkboxes, preserved data, safety warnings, backup toggle).
- [ ] Progress view with real operation stages (indeterminate bars when unmeasurable).

### Phase 4 — Advanced Cleaning, Backup & Storage Analyzer
- [ ] Force Uninstall workflow (evidence-based removal for missing uninstallers / broken metadata / manual apps).
- [ ] Residual Cleaner (leftover configs, orphan `.desktop`, broken symlinks, unused caches, dpkg `rc` state, unused Flatpak runtimes).
- [ ] Storage Analyzer (logical vs allocated disk usage, hardlink & shared-runtime deduplication).
- [ ] Backup & Restore engine (restrictive permissions, metadata preservation, external target support, traversal-safe restore).
- [ ] Batch uninstallation queue.

### Phase 5 — System Integration
- [ ] Startup Manager (XDG autostart + systemd user services enable/disable).
- [ ] Running Applications manager (PID attribution via executable path, graceful SIGTERM only).
- [ ] Optional GNOME Shell 50.x extension in `integrations/gnome-extension/`.
- [ ] External storage mount tracking & graceful disconnect handling.
- [ ] Wine prefix discovery, Tar/Zip/ShellScript/SourceCompiled adapters.

### Phase 6 — Production Release
- [ ] Full security audit & threat-model review.
- [ ] Performance benchmarking (size, idle RAM, cached load < 2s).
- [ ] Debian `.deb` packaging (`packaging/debian/`), desktop entry, icon, Polkit policy, clean self-uninstall test.
- [ ] Draft `packaging/rpm/` and `packaging/arch/` templates.
- [ ] Final `TESTING.md`, `PROGRESS.md`, and release notes.

## 3. Approval Gates

Explicit user approval is required before:
1. Running `sudo apt install` (e.g., `libgtk-4-dev`, `libadwaita-1-dev`, `libglib2.0-dev`).
2. Installing Polkit policy files or binaries into system paths (`/usr`, `/etc`).
3. Installing/enabling the GNOME Shell extension.
4. Executing any real uninstall or destructive test outside temporary test sandboxes.
