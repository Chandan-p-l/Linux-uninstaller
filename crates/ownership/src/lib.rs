use lu_core::{
    ApplicationRecord, EvidenceItem, FileAssociation, FileCategory, OwnershipConfidence, XdgPaths,
};
use std::collections::HashSet;
use std::path::PathBuf;

/// Finds probable XDG configuration, cache, and data directories matching an application.
/// Never classifies fuzzy/substring matches as `Verified` or `Probable` for automatic removal.
pub fn find_xdg_associations(app: &ApplicationRecord, xdg: &XdgPaths) -> Vec<FileAssociation> {
    let mut results = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let candidates = exact_identifier_candidates(app);

    let roots = [
        (
            &xdg.config_home,
            FileCategory::Configuration,
            "XDG config dir",
        ),
        (&xdg.cache_home, FileCategory::Cache, "XDG cache dir"),
        (&xdg.data_home, FileCategory::AppData, "XDG data dir"),
        (&xdg.state_home, FileCategory::Log, "XDG state dir"),
    ];

    for (root, category, label) in roots {
        if !root.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let entry_name = entry.file_name().to_string_lossy().into_owned();
            let entry_lower = entry_name.to_ascii_lowercase();
            let path = entry.path();
            if seen.contains(&path) {
                continue;
            }
            // Skip protected browser/credential roots unconditionally.
            if lu_safety::validate_deletion_path(&path, Some(&xdg.home)).is_err() {
                continue;
            }

            if let Some(matched) = candidates.iter().find(|c| entry_lower == **c) {
                let sz = lu_scanner::measure_path(&path, 5_000, None);
                results.push(FileAssociation {
                    path: path.clone(),
                    category,
                    confidence: OwnershipConfidence::Probable,
                    evidence: vec![EvidenceItem {
                        source: "xdg-exact-match".into(),
                        detail: format!("Exact identifier match '{matched}' in {label}"),
                    }],
                    size_logical: Some(sz.logical_bytes),
                    size_allocated: Some(sz.allocated_bytes),
                    managed_by_package_manager: false,
                });
                seen.insert(path);
            } else if entry_lower.len() >= 5
                && candidates.iter().any(|c| {
                    c.len() >= 5
                        && (entry_lower.contains(c.as_str()) || c.contains(entry_lower.as_str()))
                })
            {
                let sz = lu_scanner::measure_path(&path, 1_000, None);
                results.push(FileAssociation {
                    path: path.clone(),
                    category,
                    confidence: OwnershipConfidence::Uncertain,
                    evidence: vec![EvidenceItem {
                        source: "xdg-partial-match".into(),
                        detail: format!(
                            "Partial filename similarity '{entry_name}' in {label}; review manually"
                        ),
                    }],
                    size_logical: Some(sz.logical_bytes),
                    size_allocated: Some(sz.allocated_bytes),
                    managed_by_package_manager: false,
                });
                seen.insert(path);
            }
        }
    }

    // Flatpak per-app sandbox directory (~/.var/app/<app-id>) is Verified ownership.
    if let Some(pkg_id) = app.package_id.as_deref()
        && matches!(
            app.method,
            lu_core::InstallationMethod::FlatpakSystem | lu_core::InstallationMethod::FlatpakUser
        )
    {
        let flatpak_data = xdg.home.join(".var/app").join(pkg_id);
        if flatpak_data.exists() && seen.insert(flatpak_data.clone()) {
            let sz = lu_scanner::measure_path(&flatpak_data, 10_000, None);
            results.push(FileAssociation {
                path: flatpak_data,
                category: FileCategory::AppData,
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "flatpak-app-id".into(),
                    detail: format!("Exact Flatpak sandbox directory for {pkg_id}"),
                }],
                size_logical: Some(sz.logical_bytes),
                size_allocated: Some(sz.allocated_bytes),
                managed_by_package_manager: false,
            });
        }
    }

    // Snap user data directory (~/snap/<snap-name>) is Verified ownership.
    if let Some(pkg_id) = app.package_id.as_deref()
        && matches!(app.method, lu_core::InstallationMethod::Snap)
    {
        let snap_data = xdg.home.join("snap").join(pkg_id);
        if snap_data.exists() && seen.insert(snap_data.clone()) {
            let sz = lu_scanner::measure_path(&snap_data, 10_000, None);
            results.push(FileAssociation {
                path: snap_data,
                category: FileCategory::AppData,
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "snap-name".into(),
                    detail: format!("Exact Snap user data directory for {pkg_id}"),
                }],
                size_logical: Some(sz.logical_bytes),
                size_allocated: Some(sz.allocated_bytes),
                managed_by_package_manager: false,
            });
        }
    }

    results
}

fn exact_identifier_candidates(app: &ApplicationRecord) -> Vec<String> {
    let mut set = HashSet::new();
    let push_if_valid = |s: &str, set: &mut HashSet<String>| {
        let lower = s.trim().to_ascii_lowercase();
        // Avoid overly generic short names matching unrelated folders.
        if lower.len() >= 3
            && !matches!(
                lower.as_str(),
                "app" | "bin" | "lib" | "usr" | "tmp" | "core" | "data" | "home" | "test" | "main"
            )
        {
            set.insert(lower);
        }
    };
    if let Some(pkg) = app.package_id.as_deref() {
        push_if_valid(pkg, &mut set);
        if let Some(last) = pkg.rsplit('.').next() {
            push_if_valid(last, &mut set);
        }
    }
    push_if_valid(&app.name, &mut set);
    push_if_valid(&app.name.replace(' ', "-"), &mut set);
    push_if_valid(&app.name.replace(' ', ""), &mut set);
    if let Some(dir) = app.install_dir.as_deref()
        && let Some(name) = dir.file_name().and_then(|n| n.to_str())
    {
        push_if_valid(name, &mut set);
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use lu_core::{AppId, InstallScope, InstallationMethod, StorageBreakdown};

    #[test]
    fn distinguishes_exact_probable_and_partial_uncertain() {
        let tmp = std::env::temp_dir().join(format!("lu-own-test-{}", std::process::id()));
        let cfg = tmp.join("config");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(cfg.join("audiorelay")).unwrap();
        std::fs::create_dir_all(cfg.join("audiorelay-backup-old")).unwrap();

        let xdg = XdgPaths {
            home: tmp.clone(),
            config_home: cfg.clone(),
            cache_home: tmp.join("cache"),
            data_home: tmp.join("data"),
            state_home: tmp.join("state"),
            data_dirs: vec![],
            app_data_dir: tmp.join("app"),
            backup_dir: tmp.join("backups"),
            db_path: tmp.join("state.db"),
        };

        let app = ApplicationRecord {
            id: AppId::new(
                InstallationMethod::ManualArchive,
                InstallScope::System,
                "opt-audiorelay",
            ),
            name: "AudioRelay".into(),
            icon: None,
            version: None,
            publisher: None,
            description: None,
            method: InstallationMethod::ManualArchive,
            scope: InstallScope::System,
            executable_path: None,
            install_dir: Some(PathBuf::from("/opt/audiorelay")),
            package_id: Some("audiorelay".into()),
            storage: StorageBreakdown::default(),
            install_date: None,
            services: vec![],
            processes: vec![],
            desktop_entries: vec![],
            dependencies: vec![],
            installation_source: None,
            confidence: OwnershipConfidence::Verified,
            evidence: vec![],
            is_protected: false,
            protection_reason: None,
            last_scanned_at: Utc::now(),
        };

        let found = find_xdg_associations(&app, &xdg);
        let exact = found
            .iter()
            .find(|f| f.path.ends_with("audiorelay"))
            .unwrap();
        let partial = found
            .iter()
            .find(|f| f.path.ends_with("audiorelay-backup-old"))
            .unwrap();
        assert_eq!(exact.confidence, OwnershipConfidence::Probable);
        assert_eq!(partial.confidence, OwnershipConfidence::Uncertain);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
