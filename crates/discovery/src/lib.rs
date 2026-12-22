use lu_adapters::{AptDebAdapter, default_adapters, manual::collect_desktop_entries};
use lu_core::{
    AdapterAvailability, ApplicationRecord, DiscoveryContext, EvidenceItem, InstallationMethod,
    OwnershipConfidence, PackageAdapter, ResidualItem, ResidualKind, Result, XdgPaths,
};
use std::collections::HashMap;
use std::path::Path;

pub struct AdapterStatus {
    pub name: &'static str,
    pub method: InstallationMethod,
    pub availability: AdapterAvailability,
}

pub struct DiscoveryEngine {
    adapters: Vec<Box<dyn PackageAdapter>>,
}

impl Default for DiscoveryEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscoveryEngine {
    pub fn new() -> Self {
        Self {
            adapters: default_adapters(),
        }
    }

    pub fn adapter_statuses(&self) -> Vec<AdapterStatus> {
        self.adapters
            .iter()
            .map(|a| AdapterStatus {
                name: a.name(),
                method: a.method(),
                availability: a.is_available(),
            })
            .collect()
    }

    pub fn adapter_for(&self, method: InstallationMethod) -> Option<&dyn PackageAdapter> {
        self.adapters
            .iter()
            .find(|a| a.method() == method)
            .map(|b| b.as_ref())
    }

    /// Runs every available adapter and correlates `.desktop` entries onto matching apps
    /// without merging records from different installation methods.
    pub fn scan_all(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        let mut all_apps = Vec::new();
        for adapter in &self.adapters {
            if ctx.is_cancelled() {
                break;
            }
            if !adapter.is_available().is_available() {
                continue;
            }
            match adapter.discover(ctx) {
                Ok(found) => {
                    tracing::info!(
                        adapter = adapter.name(),
                        count = found.len(),
                        "adapter discovery completed"
                    );
                    all_apps.extend(found);
                }
                Err(err) => {
                    tracing::warn!(adapter = adapter.name(), error = %err, "adapter discovery failed");
                }
            }
        }

        // Correlate desktop metadata onto Flatpak and Snap entries.
        let xdg = XdgPaths::detect();
        let desktop_entries = collect_desktop_entries(&xdg);
        let mut flatpak_desktops: HashMap<String, Vec<_>> = HashMap::new();
        let mut snap_desktops: HashMap<String, Vec<_>> = HashMap::new();
        for entry in &desktop_entries {
            if let Some(fid) = &entry.flatpak_id {
                flatpak_desktops.entry(fid.clone()).or_default().push(entry);
            }
            if let Some(sname) = &entry.snap_name {
                snap_desktops.entry(sname.clone()).or_default().push(entry);
            }
        }

        for app in &mut all_apps {
            if matches!(
                app.method,
                InstallationMethod::FlatpakSystem | InstallationMethod::FlatpakUser
            ) && let Some(pkg) = &app.package_id
                && let Some(matches) = flatpak_desktops.get(pkg)
            {
                for d in matches {
                    if !app.desktop_entries.contains(&d.path) {
                        app.desktop_entries.push(d.path.clone());
                    }
                    if app.icon.is_none() {
                        app.icon = d.icon.clone();
                    }
                }
            }
            if app.method == InstallationMethod::Snap
                && let Some(pkg) = &app.package_id
                && let Some(matches) = snap_desktops.get(pkg)
            {
                for d in matches {
                    if !app.desktop_entries.contains(&d.path) {
                        app.desktop_entries.push(d.path.clone());
                    }
                    if let Some(exe) = d.primary_executable()
                        && app.executable_path.is_none()
                    {
                        app.executable_path = Some(Path::new(exe).to_path_buf());
                    }
                }
            }
        }

        all_apps.sort_by_key(|a| a.name.to_lowercase());
        Ok(all_apps)
    }

    /// Detects read-only residual items: dpkg `rc` configs, orphaned `.desktop` entries,
    /// broken autostart entries, and broken symlinks in `~/.local/bin`.
    pub fn find_residuals(&self) -> Vec<ResidualItem> {
        let mut items = Vec::new();
        let xdg = XdgPaths::detect();

        // 1. Residual DEB package configs (`rc`).
        items.extend(AptDebAdapter::find_residual_configs());

        // 2. Broken / orphaned desktop entries.
        for entry in collect_desktop_entries(&xdg) {
            if entry.is_broken {
                let sz = std::fs::metadata(&entry.path).ok().map(|m| m.len());
                items.push(ResidualItem {
                    id: format!("orphan-desktop:{}", entry.path.display()),
                    kind: ResidualKind::OrphanedDesktopEntry,
                    path: Some(entry.path.clone()),
                    identifier: entry.desktop_id.clone(),
                    description: entry
                        .broken_reason
                        .unwrap_or_else(|| "Referenced executable missing".into()),
                    confidence: OwnershipConfidence::Verified,
                    size_bytes: sz,
                    evidence: vec![EvidenceItem {
                        source: "desktop-entry-validator".into(),
                        detail: format!("Parsed {}", entry.path.display()),
                    }],
                });
            }
        }

        // 3. Broken autostart entries.
        for dir in xdg.autostart_dirs() {
            if !dir.is_dir() {
                continue;
            }
            if let Ok(read_dir) = std::fs::read_dir(&dir) {
                for entry in read_dir.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                        continue;
                    }
                    if let Ok(parsed) = lu_core::parse_desktop_file(&p)
                        && parsed.is_broken
                    {
                        items.push(ResidualItem {
                            id: format!("broken-autostart:{}", p.display()),
                            kind: ResidualKind::BrokenAutostart,
                            path: Some(p.clone()),
                            identifier: parsed.desktop_id,
                            description: parsed
                                .broken_reason
                                .unwrap_or_else(|| "Autostart executable missing".into()),
                            confidence: OwnershipConfidence::Verified,
                            size_bytes: std::fs::metadata(&p).ok().map(|m| m.len()),
                            evidence: vec![EvidenceItem {
                                source: "autostart-validator".into(),
                                detail: format!("Parsed {}", p.display()),
                            }],
                        });
                    }
                }
            }
        }

        // 4. Broken symlinks in user local bin.
        let local_bin = xdg.home.join(".local/bin");
        for link in lu_scanner::find_broken_symlinks(&local_bin, 2) {
            items.push(ResidualItem {
                id: format!("broken-symlink:{}", link.display()),
                kind: ResidualKind::BrokenSymlink,
                path: Some(link.clone()),
                identifier: link
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                description: format!("Dangling symlink at {}", link.display()),
                confidence: OwnershipConfidence::Verified,
                size_bytes: None,
                evidence: vec![EvidenceItem {
                    source: "symlink-check".into(),
                    detail: "symlink_metadata succeeded, target metadata failed".into(),
                }],
            });
        }

        items
    }
}
