# Universal Linux Uninstaller — Architecture

## 1. Purpose and Design Goals

Universal Linux Uninstaller is an offline, open-source (GPL-3.0) desktop and CLI utility written in Rust that discovers, inspects, safely uninstalls, and cleans residual files for Linux applications regardless of how they were installed.

It directly solves the failure mode where desktop software centers display:

> *Cannot Uninstall: Could not determine how the application was installed.*

Core design principles:

- **Evidence-driven, never guess-driven**: every application record, file association, and removal action carries structured provenance (`InstallationMethod`, `OwnershipConfidence`, and human-readable `OwnershipEvidence`).
- **Least privilege**: the GUI and CLI always run unprivileged. Privileged actions are isolated to a dedicated `privileged-helper` crate executed via Polkit (`pkexec` / `org.freedesktop.PolicyKit1`) that independently validates every request before execution.
- **No fabricated data**: missing metadata (version, publisher, install date, sizes) is represented as `Option<T>` and rendered as unavailable.
- **Safe by construction**: no shell interpolation, no blind `rm -rf`, canonical path validation, symlink/mount/traversal guards, protected root and essential-package allow/deny policies, and dry-run support using the exact same planning pipeline.
- **Modular workspace**: discovery, adapters, ownership analysis, scanning, safety checks, uninstall execution, backups, persistence, privilege escalation, CLI, and GTK4/Libadwaita GUI live in separate crates.

## 2. Target Environment Snapshot

Measured read-only on the development machine:

| Component | Detected Value |
|---|---|
| OS | Ubuntu 26.04.1 LTS (Resolute Raccoon) |
| Kernel | `7.0.0-48-generic` (`x86_64`) |
| Desktop / Protocol | `ubuntu:GNOME` on Wayland |
| GNOME Shell | `50.1` |
| CPU / RAM | 12 logical CPUs / 10 GiB RAM reported |
| Rust Toolchain | `rustc 1.97.1`, `cargo 1.97.1`, `clippy`, `rustfmt` |
| C / Packaging | `gcc 15.2.0`, `pkg-config 2.5.1`, `dpkg-buildpackage 1.23.7` |
| Runtime Libraries | `libgtk-4-1 4.22.4`, `libadwaita-1-0 1.9.1`, `libglib2.0-0t64 2.88.0`, `libsqlite3-0 3.46.1`, `libdbus-1-3 1.16.2`, `libpolkit-gobject-1-0 127` |
| Missing `-dev` Headers | `libgtk-4-dev`, `libadwaita-1-dev`, `libglib2.0-dev`, `libsqlite3-dev`, `libdbus-1-dev`, `libpolkit-gobject-1-dev` |
| Available Managers | `apt`, `apt-get`, `dpkg`, `dpkg-query`, `flatpak` (1 system app), `snap` (30 snaps), `pip`/`pip3`, `npm` (nvm v24.22.0), `cargo`, `wine` (`~/.wine` present), `pkexec`, `systemctl` |
| Unavailable Managers | `dnf`, `rpm`, `pacman`, `yay`, `paru`, `zypper`, `pipx` |

> **Note on dependencies**: `rusqlite` uses the `bundled` feature during Phase 1 so compilation requires zero system `-dev` installs. `zbus` is pure Rust and does not require `libdbus-1-dev`. Compiling the native GTK4/Libadwaita GUI (`crates/gui`) requires `libgtk-4-dev` and `libadwaita-1-dev` (and `libglib2.0-dev`), which will only be installed after explicit user approval.

## 3. Workspace Layout

```text
linux-uninstaller/
├── Cargo.toml                  # Virtual workspace manifest
├── Cargo.lock
├── README.md
├── LICENSE                     # GPL-3.0
├── crates/
│   ├── core/                   # Shared domain models, traits, desktop-entry parser, XDG paths, errors
│   ├── safety/                 # Protected paths/packages, canonicalization, traversal/symlink/mount checks
│   ├── scanner/                # Bounded WalkDir scanning, cancellation, storage & hardlink deduplication
│   ├── ownership/              # Evidence scoring: Verified / Probable / Uncertain classification
│   ├── adapters/               # Independent per-method adapters implementing PackageAdapter
│   ├── discovery/              # Orchestrator, correlation across desktop entries & adapters, orphan detection
│   ├── database/               # SQLite cache, uninstall history, backup metadata via rusqlite
│   ├── backup/                 # Restrictive-permission archive backups, manifests, restore engine
│   ├── uninstall/              # Removal-plan generator, Normal/Complete/Force executor, dry-run & verification
│   ├── privileged-helper/      # Polkit-gated helper with independent policy & request validation
│   ├── cli/                    # `linux-uninstaller` CLI built on core engine
│   └── gui/                    # Native GTK4 + Libadwaita desktop app (gated on dev headers)
├── resources/                  # Icons, CSS styles, Blueprint/UI definitions
├── integrations/
│   └── gnome-extension/        # Optional GNOME Shell 50.x right-click extension
├── packaging/
│   ├── debian/                 # .deb packaging, Polkit policy, .desktop entry
│   ├── rpm/                    # Future Fedora/RHEL packaging
│   └── arch/                   # Future Arch PKGBUILD
├── tests/                      # Fixtures, integration tests, security tests
├── scripts/
└── docs/
    ├── ARCHITECTURE.md
    ├── SECURITY.md
    ├── IMPLEMENTATION_PLAN.md
    ├── TESTING.md
    └── PROGRESS.md
```

## 4. Core Domain Model (`crates/core`)

- **`AppId`**: Deterministic, namespaced identifier (`"<method>:<scope>:<key>"`, e.g., `apt:system:firefox`, `flatpak:user:org.example.App`, `snap:system:vlc`, `manual:system:opt-audiorelay`, `orphan-desktop:user:broken.desktop`). Applications installed through different methods remain distinct records.
- **`InstallationMethod`**: Enum covering all 18 planned methods (`AptDeb`, `FlatpakSystem`, `FlatpakUser`, `Snap`, `AppImage`, `RpmDnf`, `PacmanAur`, `ManualArchive`, `TarZip`, `ShellScript`, `SourceCompiled`, `Wine`, `Pip`, `Pipx`, `NpmGlobal`, `Cargo`, `ExternalStorage`, `Portable`, `BrokenDesktopEntry`).
- **`InstallScope`**: `User`, `System`, `External`, `Unknown`.
- **`ApplicationRecord`**: Full metadata struct with `Option<T>` for unavailable fields (name, icon, version, publisher, description, executable path, install directory, package ID, logical/allocated sizes, config/cache/data sizes, install date, desktop shortcuts, services, processes, dependencies, installation source, ownership confidence, evidence list, discovery timestamp).
- **`DesktopEntry`**: Safe, non-executing parser for `.desktop` files conforming to freedesktop Desktop Entry Spec, including proper `Exec=` tokenization (`%f`, `%F`, `%u`, `%U`, quoting, backslash escaping) without invoking a shell or running binaries.
- **`FileAssociation`**: `(path, category, confidence: Verified | Probable | Uncertain, evidence: Vec<EvidenceItem>, size_logical, size_allocated, owner_source)`.
- **`RemovalPlan`**: Immutable, serializable plan generated identically for dry-run, CLI, and GUI previews (`app_id`, `mode: Normal | Complete | Force`, `package_operations`, `files_to_remove`, `files_requiring_review`, `preserved_data`, `dependencies_affected`, `estimated_bytes`, `warnings`, `requires_privilege`, `safety_blocked_reasons`).
- **`PackageAdapter` trait**: Uniform async/sync interface implemented by every adapter:
  1. `method() -> InstallationMethod`
  2. `is_available() -> AdapterAvailability`
  3. `discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>>`
  4. `inspect(&self, app_id: &AppId) -> Result<ApplicationRecord>`
  5. `owned_files(&self, app: &ApplicationRecord) -> Result<Vec<FileAssociation>>`
  6. `dependencies(&self, app: &ApplicationRecord) -> Result<DependencyReport>`
  7. `plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan>`
  8. `uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult>`
  9. `verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport>`

## 5. Data Flow

```text
  [Adapters: APT/DEB, Flatpak, Snap, Desktop/Manual/Opt, AppImage, Cargo, NPM, Pip, Wine, ...]
                                      │
                                      ▼
  [DiscoveryOrchestrator] ── correlates desktop entries, /opt, ~/.local, XDG, external mounts
                                      │
                                      ▼
  [SQLite Cache (rusqlite)] ── fast (<2s) initial listing, history, backup manifests
                                      │
                ┌─────────────────────┴─────────────────────┐
                ▼                                           ▼
     [CLI (`linux-uninstaller`)]              [GTK4/Libadwaita GUI]
                │                                           │
                └─────────────────────┬─────────────────────┘
                                      ▼
        [Ownership Engine + Safety Validator + Removal Planner]
                                      │
                 ┌────────────────────┴────────────────────┐
                 ▼                                         ▼
       [Dry-run / User Preview]              [Backup Engine (optional)]
                                                           │
                                                           ▼
             [Unprivileged Ops]  ◄─────►  [Polkit privileged-helper (IPC JSON)]
                                                           │
                                                           ▼
                      [Post-Uninstall Verification + History Log]
```

## 6. Adapter Coverage Strategy

Only adapters that are implemented and tested are advertised as supported:

| Phase | Adapters | Status Policy |
|---|---|---|
| Phase 1 | `AptDeb` (dpkg-query / dpkg-deb), `FlatpakSystem`, `FlatpakUser`, `Snap`, `DesktopEntry` / `Manual` (`/opt`, `~/.local/bin`, custom dirs, AudioRelay-style), `AppImage`, `Cargo`, `NpmGlobal`, `Pip`, `BrokenDesktopEntry` | Real discovery, metadata, and file-listing implemented & tested read-only |
| Phase 1 (stubs reporting unavailable/unimplemented) | `RpmDnf`, `PacmanAur`, `Pipx` | Gracefully report availability without errors; marked as *not yet implemented* |
| Phase 2–4 | Removal plans, `Wine`, `SourceCompiled`, `TarZip`, `ShellScript`, `ExternalStorage`, `Portable` | Full ownership verification, safe uninstallation, and residual cleaning |

## 7. Persistence Schema (`crates/database`)

SQLite database stored at `$XDG_DATA_HOME/linux-uninstaller/state.db` (default `~/.local/share/linux-uninstaller/state.db`) with `0700` parent directory and `0600` file permissions:

- `schema_migrations`: versioned schema tracking.
- `applications`: cached `ApplicationRecord` rows keyed by `app_id`, JSON-serialized auxiliary arrays, `last_scanned_at`, `scan_id`.
- `scans`: scan run timestamps, duration, counts, cancellation state.
- `uninstall_history`: executed operations, mode, status, freed bytes, summary JSON, timestamp.
- `backups`: backup ID, `app_id`, destination path, manifest path, checksum, size, created timestamp.
- `settings`: user preferences (custom scan directories, scan depth, default backup path).

## 8. Process and Privilege Boundary

- The GUI and CLI run strictly as the invoking user (`uid != 0`).
- Read-only inspection commands (`dpkg-query`, `flatpak list`, `snap list`, `dpkg -L`, filesystem metadata) execute directly with explicit argv (`std::process::Command::new(...).args(...)`) and no shell.
- System-scope mutations (e.g., `apt-get remove`, `dpkg --purge`, `flatpak uninstall --system`, `snap remove`, removing verified root-owned files under `/opt` or `/usr/share/applications`) serialize a validated `PrivilegedRequest` over stdin/JSON to `linux-uninstaller-helper` invoked via Polkit (`pkexec`).
- `linux-uninstaller-helper` ignores untrusted environment variables, re-canonicalizes every path, re-checks protected roots and essential packages, verifies package-manager locks, refuses arbitrary shell commands, and logs every action.

## 9. GNOME Shell Integration & Performance Targets

- Optional extension in `integrations/gnome-extension/` targeting GNOME Shell 50.x, launching `linux-uninstaller-gui --app-desktop-id <id>` safely without modifying Shell files.
- Optimization targets (to be benchmarked in Phase 6, not assumed):
  - Installed binary/package size < 40 MB (excluding system libraries).
  - Idle RAM < 100 MB.
  - Cached list load < 2 s.
  - Background incremental scanning with `AtomicBool` cancellation and no idle daemon.
