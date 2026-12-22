use lu_core::CoreError;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::PathBuf;

/// Typed, shell-free IPC request accepted by `linux-uninstaller-helper` over stdin.
/// Every request is independently re-validated against `lu-safety`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PrivilegedRequest {
    ValidatePackageRemoval { package: String },
    ValidatePathDeletion { path: PathBuf },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivilegedResponse {
    pub ok: bool,
    pub message: String,
}

fn handle(req: PrivilegedRequest) -> Result<String, CoreError> {
    match req {
        PrivilegedRequest::ValidatePackageRemoval { package } => {
            lu_safety::validate_package_identifier(&package)?;
            if let Some(reason) = lu_safety::is_protected_package(&package, false, false) {
                return Err(CoreError::SafetyRejected(reason));
            }
            Ok(format!(
                "Package '{package}' passed privileged safety validation (execution staged in Phase 2)"
            ))
        }
        PrivilegedRequest::ValidatePathDeletion { path } => {
            let canonical = lu_safety::validate_deletion_path(&path, None)?;
            Ok(format!(
                "Path '{}' passed privileged safety validation (execution staged in Phase 2)",
                canonical.display()
            ))
        }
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
