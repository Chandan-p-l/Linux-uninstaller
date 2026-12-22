use chrono::Utc;
use lu_core::{BackupRecord, CoreError, Result};
use serde::{Deserialize, Serialize};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub backup_id: String,
    pub app_id: String,
    pub source_paths: Vec<PathBuf>,
    pub contains_data_only: bool,
    pub created_at: String,
}

/// Validates every target path inside a backup manifest before attempting restore.
pub fn validate_restore_manifest(manifest: &BackupManifest, home_dir: Option<&Path>) -> Result<()> {
    for p in &manifest.source_paths {
        lu_safety::validate_deletion_path(p, home_dir)?;
    }
    Ok(())
}

/// Ensures the backup root directory exists with mode `0700`.
pub fn ensure_backup_dir(backup_root: &Path) -> Result<()> {
    std::fs::create_dir_all(backup_root).map_err(|source| CoreError::Io {
        path: backup_root.display().to_string(),
        source,
    })?;
    std::fs::set_permissions(backup_root, std::fs::Permissions::from_mode(0o700)).map_err(
        |source| CoreError::Io {
            path: backup_root.display().to_string(),
            source,
        },
    )?;
    Ok(())
}

/// Writes a metadata-only backup manifest snapshot with restrictive permissions (`0600`).
/// Full tarball archiving/extraction is scheduled for Phase 4.
pub fn write_metadata_snapshot(
    backup_root: &Path,
    app_id: &str,
    source_paths: Vec<PathBuf>,
) -> Result<BackupRecord> {
    ensure_backup_dir(backup_root)?;
    let now = Utc::now();
    let backup_id = format!("bk-{}", now.format("%Y%m%d%H%M%S"));
    let manifest_path = backup_root.join(format!("{backup_id}.manifest.json"));
    let manifest = BackupManifest {
        backup_id: backup_id.clone(),
        app_id: app_id.to_string(),
        source_paths,
        contains_data_only: true,
        created_at: now.to_rfc3339(),
    };
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| CoreError::Serialization(e.to_string()))?;
    std::fs::write(&manifest_path, json.as_bytes()).map_err(|source| CoreError::Io {
        path: manifest_path.display().to_string(),
        source,
    })?;
    std::fs::set_permissions(&manifest_path, std::fs::Permissions::from_mode(0o600)).map_err(
        |source| CoreError::Io {
            path: manifest_path.display().to_string(),
            source,
        },
    )?;

    Ok(BackupRecord {
        id: backup_id,
        app_id: app_id.to_string(),
        backup_path: manifest_path.clone(),
        manifest_path,
        size_bytes: json.len() as u64,
        contains_data_only: true,
        created_at: now,
    })
}
