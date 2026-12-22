use lu_core::CoreError;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Typed, shell-free IPC request accepted by `linux-uninstaller-helper` over stdin.
/// Every request is independently re-validated against `lu-safety`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PrivilegedRequest {
    ValidatePackageRemoval {
        package: String,
    },
    ValidatePathDeletion {
        path: PathBuf,
    },
    RemoveAptPackage {
        package: String,
        #[serde(default)]
        purge: bool,
    },
    RemoveSnapPackage {
        package: String,
        #[serde(default)]
        purge: bool,
    },
    RemoveVerifiedPath {
        path: PathBuf,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivilegedResponse {
    pub ok: bool,
    pub message: String,
}

fn check_dpkg_flags(pkg: &str) -> Result<(bool, bool), CoreError> {
    let Ok(out) = Command::new("dpkg-query")
        .args(["-W", "-f=${Essential}|${Protected}", "--", pkg])
        .env("LC_ALL", "C")
        .output()
    else {
        return Ok((false, false));
    };
    if !out.status.success() {
        return Ok((false, false));
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let mut parts = s.trim().split('|');
    let essential = parts.next().unwrap_or("") == "yes";
    let protected = parts.next().unwrap_or("") == "yes";
    Ok((essential, protected))
}

fn remove_path_safely(path: &Path) -> Result<String, CoreError> {
    let validated = lu_safety::validate_deletion_path(path, None)?;
    // Enforce conservative system-scope allowlist: helper only deletes verified leaf targets
    // inside /opt/<app> or /usr/local/... or desktop entries under /usr/share/applications/*.desktop.
    let allowed = (validated.starts_with("/opt/") && validated.components().count() >= 3)
        || (validated.starts_with("/usr/local/") && validated.components().count() >= 4)
        || (validated.starts_with("/usr/share/applications/")
            && validated.extension().and_then(|e| e.to_str()) == Some("desktop"));
    if !allowed {
        return Err(CoreError::SafetyRejected(format!(
            "Privileged helper refuses to directly delete path outside allowed roots: {}",
            validated.display()
        )));
    }
    let meta = std::fs::symlink_metadata(&validated).map_err(|source| CoreError::Io {
        path: validated.display().to_string(),
        source,
    })?;
    if meta.file_type().is_symlink() || meta.is_file() {
        std::fs::remove_file(&validated).map_err(|source| CoreError::Io {
            path: validated.display().to_string(),
            source,
        })?;
    } else if meta.is_dir() {
        std::fs::remove_dir_all(&validated).map_err(|source| CoreError::Io {
            path: validated.display().to_string(),
            source,
        })?;
    }
    if validated.exists() || std::fs::symlink_metadata(&validated).is_ok() {
        return Err(CoreError::UninstallFailed(format!(
            "Verification failed: path still exists: {}",
            validated.display()
        )));
    }
    Ok(format!("Verified removed path: {}", validated.display()))
}

fn handle(req: PrivilegedRequest) -> Result<String, CoreError> {
    match req {
        PrivilegedRequest::ValidatePackageRemoval { package } => {
            lu_safety::validate_package_identifier(&package)?;
            let (ess, prot) = check_dpkg_flags(&package)?;
            if let Some(reason) = lu_safety::is_protected_package(&package, ess, prot) {
                return Err(CoreError::SafetyRejected(reason));
            }
            Ok(format!(
                "Package '{package}' passed privileged safety validation"
            ))
        }
        PrivilegedRequest::ValidatePathDeletion { path } => {
            let canonical = lu_safety::validate_deletion_path(&path, None)?;
            Ok(format!(
                "Path '{}' passed privileged safety validation",
                canonical.display()
            ))
        }
        PrivilegedRequest::RemoveAptPackage { package, purge } => {
            lu_safety::validate_package_identifier(&package)?;
            let (ess, prot) = check_dpkg_flags(&package)?;
            if let Some(reason) = lu_safety::is_protected_package(&package, ess, prot) {
                return Err(CoreError::SafetyRejected(reason));
            }
            if lu_safety::is_dpkg_locked() {
                return Err(CoreError::UninstallFailed(
                    "dpkg/apt lock is currently held by another process".into(),
                ));
            }
            let subcmd = if purge { "purge" } else { "remove" };
            let out = Command::new("apt-get")
                .args([subcmd, "-y", "--", &package])
                .env("DEBIAN_FRONTEND", "noninteractive")
                .env("LC_ALL", "C")
                .output()
                .map_err(|e| CoreError::UninstallFailed(format!("apt-get failed to start: {e}")))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let stdout = String::from_utf8_lossy(&out.stdout);
                let detail = if !stderr.trim().is_empty() {
                    stderr.trim()
                } else {
                    stdout.trim()
                };
                return Err(CoreError::UninstallFailed(format!(
                    "apt-get {subcmd} failed: {detail}"
                )));
            }
            // Post-uninstall verification via dpkg-query
            if let Ok(chk) = Command::new("dpkg-query")
                .args(["-W", "-f=${db:Status-Abbrev}", "--", &package])
                .env("LC_ALL", "C")
                .output()
            {
                let st = String::from_utf8_lossy(&chk.stdout);
                if chk.status.success() && st.trim().starts_with("ii") {
                    return Err(CoreError::UninstallFailed(format!(
                        "Verification failed: package '{package}' is still installed (status: {})",
                        st.trim()
                    )));
                }
            }
            Ok(format!(
                "Verified removed DEB package '{package}' via apt-get {subcmd}"
            ))
        }
        PrivilegedRequest::RemoveSnapPackage { package, purge } => {
            lu_safety::validate_package_identifier(&package)?;
            let mut args = vec!["remove"];
            if purge {
                args.push("--purge");
            }
            args.push(&package);
            let out = Command::new("snap")
                .args(&args)
                .env("LC_ALL", "C")
                .output()
                .map_err(|e| CoreError::UninstallFailed(format!("snap failed to start: {e}")))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                return Err(CoreError::UninstallFailed(format!(
                    "snap remove failed: {}",
                    stderr.trim()
                )));
            }
            if let Ok(chk) = Command::new("snap").args(["list", &package]).output()
                && chk.status.success()
            {
                return Err(CoreError::UninstallFailed(format!(
                    "Verification failed: snap '{package}' is still listed"
                )));
            }
            Ok(format!("Verified removed snap '{package}'"))
        }
        PrivilegedRequest::RemoveVerifiedPath { path } => remove_path_safely(&path),
    }
}

fn main() {
    let mut input = String::new();
    if let Err(err) = std::io::stdin().read_to_string(&mut input) {
        let resp = PrivilegedResponse {
            ok: false,
            message: format!("failed to read stdin: {err}"),
        };
        println!("{}", serde_json::to_string(&resp).unwrap());
        std::process::exit(1);
    }

    let req: PrivilegedRequest = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(err) => {
            let resp = PrivilegedResponse {
                ok: false,
                message: format!("invalid request JSON: {err}"),
            };
            println!("{}", serde_json::to_string(&resp).unwrap());
            std::process::exit(2);
        }
    };

    let resp = match handle(req) {
        Ok(message) => PrivilegedResponse { ok: true, message },
        Err(err) => PrivilegedResponse {
            ok: false,
            message: err.to_string(),
        },
    };
    println!("{}", serde_json::to_string(&resp).unwrap());
    if !resp.ok {
        std::process::exit(3);
    }
}
