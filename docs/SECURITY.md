# Universal Linux Uninstaller — Security Model & Risk Analysis

## 1. Threat Model & Assets

The uninstaller performs high-impact operations (package removal and file deletion) that can permanently destroy user data or render the operating system unbootable if flawed.

Primary threats:

1. **Over-broad deletion**: deleting unrelated user documents, browser profiles, project files, shared libraries, or system files due to naive name matching.
2. **Symlink & TOCTOU attacks**: replacing a candidate file/directory with a symlink pointing to `/` or `/etc` between scan/preview time and deletion time.
3. **Path traversal**: crafted package IDs, desktop filenames, or backup manifests containing `..`, NUL bytes, or absolute escapes.
4. **Command injection**: crafted `.desktop` `Exec=` fields, package names, or app names interpolated into a shell command.
5. **Privilege escalation**: running the GTK4 GUI as root, trusting unvalidated GUI inputs in the privileged helper, or leaking credentials/environment variables through `pkexec`.
6. **Essential/system breakage**: removing the Linux kernel, bootloader, systemd, libc, dpkg/apt, display manager, desktop shell, network stack, or GPU drivers.
7. **Package-manager corruption**: racing with running `apt`/`dpkg`/`snap`/`flatpak` transactions or deleting package-manager-owned files directly instead of calling the manager.
8. **External storage disconnect / mount traversal**: following mount points into unrelated drives or crashing when an external volume disappears mid-scan.
9. **Backup exposure**: storing copied user configuration/credentials world-readable.
10. **Arbitrary code execution via `.desktop` files**: evaluating `Exec=` lines or running untrusted `uninstall.sh` scripts silently.

## 2. Security Controls & Invariants

### 2.1 Zero Shell Interpolation
- Every subprocess invocation uses `std::process::Command` with discrete argument slices.
- `sh -c` / `bash -c` are forbidden in production code.
- Arguments beginning with `-` that come from dynamic identifiers are rejected or separated with `--` where supported.
- `.desktop` `Exec=` lines are parsed by a dedicated pure-Rust tokenizer; they are never executed.

### 2.2 Protected System Roots & Essential Packages
- Recursive or direct deletion of the following roots (and any ancestor of them) is unconditionally blocked:
  `/`, `/boot`, `/etc`, `/usr`, `/bin`, `/sbin`, `/lib`, `/lib64`, `/home`, `/var`, `/dev`, `/proc`, `/sys`, `/run`, `/tmp`, `/root`, `/opt`.
- The safety engine distinguishes between:
  - **Deleting a protected root or top-level system directory** (always rejected).
  - **A verified package manager removing its own registered files inside `/usr` or `/etc`** (delegated to the package manager, never raw `unlink`/`rm`).
  - **Deleting a verified leaf application directory strictly beneath `/opt/<app>`** (allowed only when depth ≥ 2, canonicalized, non-symlink root, not a mount point, and verified to belong exclusively to that application).
- Protected package rules block removal of:
  - Packages marked `Essential: yes` or `Protected: yes` in dpkg.
  - Core kernel packages (`linux-image-*`, `linux-base`, `linux-headers-*`, `initramfs-tools`).
  - Bootloaders (`grub*`, `shim*`, `efibootmgr`).
  - Init & core runtime (`systemd`, `udev`, `dbus`, `libc6`, `libstdc++6`, `libgcc-s1`, `coreutils`, `bash`, `sudo`, `polkitd`).
  - Package managers (`dpkg`, `apt`, `apt-get`, `libapt-pkg*`).
  - Desktop/display/network/graphics stacks (`gnome-shell`, `gdm3`, `mutter`, `xwayland`, `network-manager`, `nvidia-driver-*`, `mesa-*`).

### 2.3 Canonical Path, Symlink & Mount-Point Guards
- Reject paths containing NUL bytes, non-absolute paths for deletion targets, or unresolved `..` segments.
- Verify targets with `symlink_metadata` (never blindly follow symlinks when deciding what to delete).
- Compare `st_dev` (device ID) against the parent/scan root to avoid crossing mount-point boundaries unexpectedly.
- Never delete across user home top-level protected folders (`~/Documents`, `~/Desktop`, `~/Downloads`, `~/Pictures`, `~/Videos`, `~/Music`, `~/.ssh`, `~/.gnupg`, `~/.mozilla`, `~/.config/google-chrome`, etc.) unless the specific file is an explicit, verified residual approved individually by the user.

### 2.4 Ownership Confidence Enforcement
- **Verified**: backed by package database (`dpkg -L`, `flatpak info --show-metadata`, `snap`), exact installation root manifest, or exact desktop-entry → executable link.
- **Probable**: exact app ID/reverse-DNS match inside XDG config/cache/data/state dirs. Always requires explicit user review and opt-in for removal.
- **Uncertain**: fuzzy/substring match or shared directory. Always unselected and excluded from automatic removal.

### 2.5 Privilege Separation (`privileged-helper`)
- GUI and CLI run unprivileged.
- Polkit policy (`org.linuxuninstaller.helper.policy`) authorizes narrowly scoped actions (`auth_admin_keep`).
- The helper executes with a sanitized `PATH` and stripped environment, parses a typed JSON `PrivilegedRequest`, and **re-runs the full `crates/safety` validation suite** independently of the caller.
- Arbitrary command execution or raw shell strings are impossible by API design.
- Operations are serialized with an advisory lock file and respect active dpkg/apt locks (`/var/lib/dpkg/lock-frontend`, `/var/lib/apt/lists/lock`).

### 2.6 Safe Backup & Storage Permissions
- Backup directory and SQLite state directory are created with mode `0700`; database files, manifests, and archives are created with mode `0600`.
- Restoring a backup validates every archive entry path against zip-slip / tar traversal before extraction.
- Backups explicitly record whether they contain user data only vs. package metadata, and never promise full binary rollback unless the installer archive exists.

### 2.7 Safe Scanning
- Virtual filesystems (`/proc`, `/sys`, `/dev`, `/run`, `/sys/fs/cgroup`, `tmpfs` system mounts) are skipped.
- Default scan uses explicit target directories with bounded recursion depth (`max_depth`) and file/entry limits.
- Unreadable directories and disconnected external mounts produce structured warnings, never panics or aborts of the whole scan.

## 3. Residual Risk Matrix

| Risk | Severity | Mitigation | Status |
|---|---|---|---|
| Destructive bug during tests | High | Tests run strictly in `tempfile` sandboxes & fixtures; real system used read-only unless explicitly approved | Active rule |
| Symlink swap between preview & delete (TOCTOU) | High | Re-check `symlink_metadata`, `st_dev`, `st_ino`, and open dirfds (`openat`/`O_NOFOLLOW`) in helper (Phase 2) | Planned in Phase 2 |
| Missing/ambiguous uninstall for manual `/opt` apps | Medium | Force Uninstall requires verified manifest/desktop+root evidence and explicit user confirmation | Planned in Phase 4 |
| Shared runtime/dependency removal | High | Inspect reverse dependencies (`apt-cache rdepends`, `flatpak`) before offering removal | Planned in Phase 2 |
| Untrusted vendor uninstall scripts | High | Never auto-execute; only show path & allow user to inspect | Active design |

## 4. Security Verification Plan

Dedicated tests in `crates/safety` and `tests/security/` cover:
- Rejecting every protected root (`/`, `/etc`, `/usr`, `/home`, `/opt`, etc.).
- Rejecting symlink attacks pointing from a temp app dir into a protected dir.
- Rejecting path traversal (`..` and NUL bytes).
- Blocking essential/kernel/bootloader/systemd/dpkg/gnome-shell package removal.
- Verifying `Exec=` parser never executes shell metacharacters (`$(...)`, `` `...` ``, `;`, `|`).
- Verifying dry-run never modifies filesystem state or timestamps.
- Verifying backup restore blocks `../` tar/path traversal entries.
