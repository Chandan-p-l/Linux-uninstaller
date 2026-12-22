use chrono::{DateTime, Utc};
use lu_core::{ApplicationRecord, BackupRecord, CoreError, HistoryEntry, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub struct Database {
    conn: Connection,
}

impl Database {
    /// Opens or initializes the SQLite state database with restrictive permissions (0700 dir / 0600 file).
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| CoreError::Io {
                path: parent.display().to_string(),
                source,
            })?;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }

        let conn = Connection::open(path).map_err(|e| CoreError::Database(e.to_string()))?;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));

        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| CoreError::Database(e.to_string()))?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA foreign_keys = ON;
                 CREATE TABLE IF NOT EXISTS applications (
                     app_id TEXT PRIMARY KEY,
                     name TEXT NOT NULL,
                     method TEXT NOT NULL,
                     scope TEXT NOT NULL,
                     installed_bytes INTEGER,
                     record_json TEXT NOT NULL,
                     last_scanned_at TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_apps_method ON applications(method);
                 CREATE INDEX IF NOT EXISTS idx_apps_name ON applications(name COLLATE NOCASE);
                 CREATE TABLE IF NOT EXISTS scans (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     started_at TEXT NOT NULL,
                     finished_at TEXT NOT NULL,
                     app_count INTEGER NOT NULL,
                     cancelled INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS uninstall_history (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     app_id TEXT NOT NULL,
                     app_name TEXT NOT NULL,
                     method TEXT NOT NULL,
                     mode TEXT NOT NULL,
                     status TEXT NOT NULL,
                     freed_bytes INTEGER NOT NULL,
                     summary TEXT NOT NULL,
                     executed_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS backups (
                     id TEXT PRIMARY KEY,
                     app_id TEXT NOT NULL,
                     backup_path TEXT NOT NULL,
                     manifest_path TEXT NOT NULL,
                     size_bytes INTEGER NOT NULL,
                     contains_data_only INTEGER NOT NULL,
                     created_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS settings (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 );",
            )
            .map_err(|e| CoreError::Database(e.to_string()))
    }

    /// Replaces cached applications atomically with the results of a full scan.
    pub fn replace_applications(
        &mut self,
        apps: &[ApplicationRecord],
        started_at: DateTime<Utc>,
        cancelled: bool,
    ) -> Result<()> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| CoreError::Database(e.to_string()))?;

        if !cancelled {
            tx.execute("DELETE FROM applications", [])
                .map_err(|e| CoreError::Database(e.to_string()))?;
        }

        let mut stmt = tx
            .prepare(
                "INSERT OR REPLACE INTO applications
                 (app_id, name, method, scope, installed_bytes, record_json, last_scanned_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(|e| CoreError::Database(e.to_string()))?;

        for app in apps {
            let json =
                serde_json::to_string(app).map_err(|e| CoreError::Serialization(e.to_string()))?;
            stmt.execute(params![
                app.id.as_str(),
                app.name,
                app.method.slug(),
                app.scope.slug(),
                app.storage.installed_bytes_logical.map(|v| v as i64),
                json,
                app.last_scanned_at.to_rfc3339(),
            ])
            .map_err(|e| CoreError::Database(e.to_string()))?;
        }
        drop(stmt);

        tx.execute(
            "INSERT INTO scans (started_at, finished_at, app_count, cancelled)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                started_at.to_rfc3339(),
                Utc::now().to_rfc3339(),
                apps.len() as i64,
                i32::from(cancelled),
            ],
        )
        .map_err(|e| CoreError::Database(e.to_string()))?;

        tx.commit().map_err(|e| CoreError::Database(e.to_string()))
    }

    pub fn list_applications(&self) -> Result<Vec<ApplicationRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT record_json FROM applications ORDER BY name COLLATE NOCASE ASC")
            .map_err(|e| CoreError::Database(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| CoreError::Database(e.to_string()))?;

        let mut apps = Vec::new();
        for row in rows {
            let json = row.map_err(|e| CoreError::Database(e.to_string()))?;
            let rec: ApplicationRecord =
                serde_json::from_str(&json).map_err(|e| CoreError::Serialization(e.to_string()))?;
            apps.push(rec);
        }
        Ok(apps)
    }

    pub fn delete_application(&self, app_id: &str) -> Result<usize> {
        self.conn
            .execute(
                "DELETE FROM applications WHERE app_id = ?1",
                params![app_id],
            )
            .map_err(|e| CoreError::Database(e.to_string()))
    }

    pub fn get_application(&self, app_id: &str) -> Result<Option<ApplicationRecord>> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT record_json FROM applications WHERE app_id = ?1",
                params![app_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| CoreError::Database(e.to_string()))?;

        match json {
            Some(s) => serde_json::from_str(&s)
                .map(Some)
                .map_err(|e| CoreError::Serialization(e.to_string())),
            None => Ok(None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_history(
        &self,
        app_id: &str,
        app_name: &str,
        method: &str,
        mode: &str,
        status: &str,
        freed_bytes: u64,
        summary: &str,
    ) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO uninstall_history
                 (app_id, app_name, method, mode, status, freed_bytes, summary, executed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    app_id,
                    app_name,
                    method,
                    mode,
                    status,
                    freed_bytes as i64,
                    summary,
                    Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|e| CoreError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, app_id, app_name, method, mode, status, freed_bytes, summary, executed_at
                 FROM uninstall_history ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| CoreError::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let ts: String = row.get(8)?;
                let parsed = DateTime::parse_from_rfc3339(&ts)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());
                Ok(HistoryEntry {
                    id: row.get(0)?,
                    app_id: row.get(1)?,
                    app_name: row.get(2)?,
                    method: row.get(3)?,
                    mode: row.get(4)?,
                    status: row.get(5)?,
                    freed_bytes: row.get::<_, i64>(6)?.max(0) as u64,
                    summary: row.get(7)?,
                    executed_at: parsed,
                })
            })
            .map_err(|e| CoreError::Database(e.to_string()))?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| CoreError::Database(e.to_string()))
    }

    pub fn save_backup(&self, rec: &BackupRecord) -> Result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO backups
                 (id, app_id, backup_path, manifest_path, size_bytes, contains_data_only, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    rec.id,
                    rec.app_id,
                    rec.backup_path.display().to_string(),
                    rec.manifest_path.display().to_string(),
                    rec.size_bytes as i64,
                    i32::from(rec.contains_data_only),
                    rec.created_at.to_rfc3339(),
                ],
            )
            .map_err(|e| CoreError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn get_backup(&self, id: &str) -> Result<Option<BackupRecord>> {
        self.conn
            .query_row(
                "SELECT id, app_id, backup_path, manifest_path, size_bytes, contains_data_only, created_at
                 FROM backups WHERE id = ?1",
                params![id],
                |row| {
                    let ts: String = row.get(6)?;
                    Ok(BackupRecord {
                        id: row.get(0)?,
                        app_id: row.get(1)?,
                        backup_path: PathBuf::from(row.get::<_, String>(2)?),
                        manifest_path: PathBuf::from(row.get::<_, String>(3)?),
                        size_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                        contains_data_only: row.get::<_, i32>(5)? != 0,
                        created_at: DateTime::parse_from_rfc3339(&ts)
                            .map(|d| d.with_timezone(&Utc))
                            .unwrap_or_else(|_| Utc::now()),
                    })
                },
            )
            .optional()
            .map_err(|e| CoreError::Database(e.to_string()))
    }

    pub fn list_backups(&self, limit: usize) -> Result<Vec<BackupRecord>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, app_id, backup_path, manifest_path, size_bytes, contains_data_only, created_at
                 FROM backups ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| CoreError::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let ts: String = row.get(6)?;
                Ok(BackupRecord {
                    id: row.get(0)?,
                    app_id: row.get(1)?,
                    backup_path: PathBuf::from(row.get::<_, String>(2)?),
                    manifest_path: PathBuf::from(row.get::<_, String>(3)?),
                    size_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                    contains_data_only: row.get::<_, i32>(5)? != 0,
                    created_at: DateTime::parse_from_rfc3339(&ts)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                })
            })
            .map_err(|e| CoreError::Database(e.to_string()))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| CoreError::Database(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lu_core::{AppId, InstallScope, InstallationMethod, OwnershipConfidence, StorageBreakdown};

    #[test]
    fn round_trips_applications_and_history() {
        let mut db = Database::open_in_memory().unwrap();
        let app = ApplicationRecord {
            id: AppId::new(InstallationMethod::Snap, InstallScope::System, "vlc"),
            name: "VLC".into(),
            icon: Some("vlc".into()),
            version: Some("3.0.21".into()),
            publisher: Some("VideoLAN".into()),
            description: Some("Media player".into()),
            method: InstallationMethod::Snap,
            scope: InstallScope::System,
            executable_path: None,
            install_dir: None,
            package_id: Some("vlc".into()),
            storage: StorageBreakdown::default(),
            install_date: None,
            services: vec![],
            processes: vec![],
            desktop_entries: vec![],
            dependencies: vec![],
            installation_source: Some("snapcraft".into()),
            confidence: OwnershipConfidence::Verified,
            evidence: vec![],
            is_protected: false,
            protection_reason: None,
            last_scanned_at: Utc::now(),
        };

        db.replace_applications(std::slice::from_ref(&app), Utc::now(), false)
            .unwrap();
        let loaded = db.list_applications().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, app.id);

        db.record_history(
            app.id.as_str(),
            "VLC",
            "snap",
            "normal",
            "dry-run",
            0,
            "Planned removal",
        )
        .unwrap();
        assert_eq!(db.list_history(10).unwrap().len(), 1);
    }
}
