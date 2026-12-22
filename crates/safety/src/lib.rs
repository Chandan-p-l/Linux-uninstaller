use lu_core::{CoreError, Result};
use std::path::{Component, Path, PathBuf};

/// Roots whose direct or recursive deletion is unconditionally forbidden.
pub const PROTECTED_ROOTS: &[&str] = &[
    "/", "/boot", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/home", "/var", "/dev",
    "/proc", "/sys", "/run", "/tmp", "/root", "/opt", "/srv", "/media", "/mnt",
];

/// Virtual filesystem prefixes that must never be scanned or deleted.
pub const VIRTUAL_FS_PREFIXES: &[&str] = &["/proc", "/sys", "/dev", "/run/systemd"];

/// Top-level user directories containing irreplaceable personal data.
pub const PROTECTED_USER_SUBDIRS: &[&str] = &[
    "Documents",
    "Desktop",
    "Downloads",
    "Pictures",
    "Videos",
    "Music",
    "Templates",
    "Public",
    ".ssh",
    ".gnupg",
    ".pki",
    ".password-store",
];

/// Sensitive browser/credential config roots that must never be auto-deleted.
pub const PROTECTED_DATA_SUBDIRS: &[&str] = &[
    ".mozilla",
    ".config/google-chrome",
    ".config/chromium",
    ".config/BraveSoftware",
    ".config/microsoft-edge",
    ".config/Bitwarden",
    ".config/1Password",
];

/// Essential Debian/Ubuntu package names and prefixes that cannot be uninstalled by this tool.
const PROTECTED_PACKAGE_EXACT: &[&str] = &[
    "base-files",
    "base-passwd",
    "bash",
    "coreutils",
    "dash",
    "dbus",
    "debianutils",
    "diffutils",
    "dpkg",
    "apt",
    "apt-utils",
    "e2fsprogs",
    "findutils",
    "gdm3",
    "gnome-shell",
    "grep",
    "gzip",
    "hostname",
    "init",
    "init-system-helpers",
    "libc6",
    "libgcc-s1",
    "libstdc++6",
    "linux-base",
    "login",
    "mount",
    "mutter",
    "ncurses-base",
    "network-manager",
    "passwd",
    "perl-base",
    "polkitd",
    "sed",
    "sudo",
    "systemd",
    "systemd-sysv",
    "tar",
    "udev",
    "ubuntu-desktop",
    "ubuntu-minimal",
    "util-linux",
    "xwayland",
];

const PROTECTED_PACKAGE_PREFIXES: &[&str] = &[
    "linux-image-",
    "linux-headers-",
    "linux-modules-",
    "grub-",
    "shim-",
    "libapt-pkg",
    "nvidia-driver-",
];

/// Returns true if a path points to a virtual filesystem that should be skipped during scans.
pub fn is_virtual_fs_path(path: &Path) -> bool {
    VIRTUAL_FS_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

/// Returns true if a package is protected by policy or dpkg Essential/Protected flags.
pub fn is_protected_package(
    pkg_name: &str,
    essential_flag: bool,
    protected_flag: bool,
) -> Option<String> {
    if essential_flag {
        return Some(format!("Package '{pkg_name}' is marked Essential by dpkg"));
    }
    if protected_flag {
        return Some(format!("Package '{pkg_name}' is marked Protected by dpkg"));
    }
    let base = pkg_name.split(':').next().unwrap_or(pkg_name);
    if PROTECTED_PACKAGE_EXACT.contains(&base) {
        return Some(format!(
            "Package '{pkg_name}' is a protected core system package"
        ));
    }
    for prefix in PROTECTED_PACKAGE_PREFIXES {
        if base.starts_with(prefix) {
            return Some(format!(
                "Package '{pkg_name}' matches protected system prefix '{prefix}'"
            ));
        }
    }
    None
}

/// Checks whether a candidate deletion target is safe from root deletion, traversal,
/// NUL bytes, and top-level user-data directory wipes.
pub fn validate_deletion_path(path: &Path, home_dir: Option<&Path>) -> Result<PathBuf> {
    let raw = path.to_string_lossy();
    if raw.is_empty() || raw.contains('\0') {
        return Err(CoreError::SafetyRejected(
            "Empty or NUL-containing path".into(),
        ));
    }
    if !path.is_absolute() {
        return Err(CoreError::SafetyRejected(format!(
            "Deletion target must be absolute: {raw}"
        )));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(CoreError::SafetyRejected(format!(
            "Path traversal ('..') rejected: {raw}"
        )));
    }

    // Check against protected roots directly before resolving symlinks.
    for root in PROTECTED_ROOTS {
        if path == Path::new(root) {
            return Err(CoreError::SafetyRejected(format!(
                "Refusing to delete protected system root: {raw}"
            )));
        }
    }

    // Prevent deleting `/opt/<dir>` ancestors or top-level `/usr/<dir>` like `/usr/bin`, `/usr/lib`.
    let depth = path.components().count(); // root counts as 1
    if path.starts_with("/usr") && depth <= 3 {
        return Err(CoreError::SafetyRejected(format!(
            "Refusing to delete top-level /usr directory: {raw}"
        )));
    }
    if path.starts_with("/etc") && depth <= 2 {
        return Err(CoreError::SafetyRejected(format!(
            "Refusing to delete protected /etc root: {raw}"
        )));
    }
    if path.starts_with("/var") && depth <= 3 {
        return Err(CoreError::SafetyRejected(format!(
            "Refusing to delete top-level /var directory: {raw}"
        )));
    }

    // Refuse symlink inspection escape if target exists.
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            // Deleting a broken symlink itself is permitted only if it is not a protected root,
            // which we already checked. Never follow it to validate/delete its target.
            return Ok(path.to_path_buf());
        }
        let canonical = std::fs::canonicalize(path).map_err(|source| CoreError::Io {
            path: raw.into_owned(),
            source,
        })?;
        for root in PROTECTED_ROOTS {
            if canonical == Path::new(root) {
                return Err(CoreError::SafetyRejected(format!(
                    "Canonical path resolves to protected root: {}",
                    canonical.display()
                )));
            }
        }
        if let Some(home) = home_dir {
            if canonical == home {
                return Err(CoreError::SafetyRejected(
                    "Refusing to delete user home directory".into(),
                ));
            }
            for sub in PROTECTED_USER_SUBDIRS {
                if canonical == home.join(sub) {
                    return Err(CoreError::SafetyRejected(format!(
                        "Refusing to delete protected user directory: {}",
                        canonical.display()
                    )));
                }
            }
            for sub in PROTECTED_DATA_SUBDIRS {
                if canonical.starts_with(home.join(sub)) {
                    return Err(CoreError::SafetyRejected(format!(
                        "Refusing to delete protected browser/credential directory: {}",
                        canonical.display()
                    )));
                }
            }
        }
        return Ok(canonical);
    }

    // Non-existent path still checked against home directory rules.
    if let Some(home) = home_dir {
        if path == home {
            return Err(CoreError::SafetyRejected(
                "Refusing to delete user home directory".into(),
            ));
        }
        for sub in PROTECTED_USER_SUBDIRS {
            if path == home.join(sub) {
                return Err(CoreError::SafetyRejected(format!(
                    "Refusing to delete protected user directory: {raw}"
                )));
            }
        }
        for sub in PROTECTED_DATA_SUBDIRS {
            if path.starts_with(home.join(sub)) {
                return Err(CoreError::SafetyRejected(format!(
                    "Refusing to delete protected browser/credential directory: {raw}"
                )));
            }
        }
    }

    Ok(path.to_path_buf())
}

/// Validates a relative path component inside a backup archive to block zip-slip / traversal.
pub fn validate_archive_member_path(rel_path: &Path) -> Result<()> {
    if rel_path.is_absolute() {
        return Err(CoreError::SafetyRejected(format!(
            "Absolute path in archive rejected: {}",
            rel_path.display()
        )));
    }
    if rel_path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(CoreError::SafetyRejected(format!(
            "Traversal path in archive rejected: {}",
            rel_path.display()
        )));
    }
    Ok(())
}

/// Checks if a package identifier matches safe naming rules (prevents option injection like `--foo`).
pub fn validate_package_identifier(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 256 {
        return Err(CoreError::SafetyRejected(
            "Invalid package identifier length".into(),
        ));
    }
    if id.starts_with('-') {
        return Err(CoreError::SafetyRejected(format!(
            "Package identifier cannot start with '-': {id}"
        )));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ':' | '@' | '/'))
    {
        return Err(CoreError::SafetyRejected(format!(
            "Package identifier contains disallowed characters: {id}"
        )));
    }
    Ok(())
}

/// Detects whether dpkg/apt currently holds a transaction lock (non-blocking check).
pub fn is_dpkg_locked() -> bool {
    let locks = [
        "/var/lib/dpkg/lock-frontend",
        "/var/lib/dpkg/lock",
        "/var/lib/apt/lists/lock",
    ];
    for lock in locks {
        let p = Path::new(lock);
        if !p.exists() {
            continue;
        }
        // Only check readability; actual flock check runs inside privileged helper.
        if let Ok(output) = std::process::Command::new("fuser").arg(lock).output()
            && !output.stdout.is_empty()
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_all_protected_roots() {
        for root in PROTECTED_ROOTS {
            assert!(
                validate_deletion_path(Path::new(root), None).is_err(),
                "expected {root} to be blocked"
            );
        }
    }

    #[test]
    fn blocks_path_traversal_and_nul() {
        assert!(validate_deletion_path(Path::new("/opt/app/../etc/passwd"), None).is_err());
        assert!(validate_deletion_path(Path::new("/opt/app\0bad"), None).is_err());
        assert!(validate_deletion_path(Path::new("relative/path"), None).is_err());
    }

    #[test]
    fn blocks_top_level_usr_and_allows_leaf_opt_app() {
        assert!(validate_deletion_path(Path::new("/usr/bin"), None).is_err());
        assert!(validate_deletion_path(Path::new("/usr/lib"), None).is_err());
        assert!(validate_deletion_path(Path::new("/opt"), None).is_err());
        assert!(validate_deletion_path(Path::new("/opt/audiorelay"), None).is_ok());
    }

    #[test]
    fn blocks_protected_user_dirs_and_browsers() {
        let home = Path::new("/home/alice");
        assert!(validate_deletion_path(Path::new("/home/alice/Documents"), Some(home)).is_err());
        assert!(validate_deletion_path(Path::new("/home/alice/.ssh"), Some(home)).is_err());
        assert!(
            validate_deletion_path(
                Path::new("/home/alice/.config/google-chrome/Default"),
                Some(home)
            )
            .is_err()
        );
        assert!(
            validate_deletion_path(Path::new("/home/alice/.config/my-sample-app"), Some(home))
                .is_ok()
        );
    }

    #[test]
    fn blocks_essential_and_kernel_packages() {
        assert!(is_protected_package("systemd", false, false).is_some());
        assert!(is_protected_package("linux-image-7.0.0-48-generic", false, false).is_some());
        assert!(is_protected_package("dpkg", true, false).is_some());
        assert!(is_protected_package("gnome-shell", false, false).is_some());
        assert!(is_protected_package("custom-foo", false, true).is_some());
        assert!(is_protected_package("vlc", false, false).is_none());
    }

    #[test]
    fn rejects_archive_traversal() {
        assert!(validate_archive_member_path(Path::new("../evil")).is_err());
        assert!(validate_archive_member_path(Path::new("/etc/shadow")).is_err());
        assert!(validate_archive_member_path(Path::new("config/app.toml")).is_ok());
    }

    #[test]
    fn rejects_option_injection_in_pkg_id() {
        assert!(validate_package_identifier("--purge").is_err());
        assert!(validate_package_identifier("foo;rm").is_err());
        assert!(validate_package_identifier("org.gnome.Calculator").is_ok());
        assert!(validate_package_identifier("libc6:amd64").is_ok());
    }
}
