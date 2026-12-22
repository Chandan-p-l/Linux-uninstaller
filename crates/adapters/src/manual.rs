use chrono::Utc;
use lu_core::{
    AdapterAvailability, AppId, ApplicationRecord, CoreError, DependencyReport, DiscoveryContext,
    EvidenceItem, ExecutionResult, FileAssociation, FileCategory, InstallScope, InstallationMethod,
    OwnershipConfidence, PackageAdapter, RemovalPlan, Result, StorageBreakdown, UninstallMode,
    VerificationReport, XdgPaths, parse_desktop_file,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Discovers manually installed applications under `/opt/<app>` (e.g., AudioRelay-style bundles)
/// and correlates them with `.desktop` entries.
pub struct ManualOptAdapter;

impl PackageAdapter for ManualOptAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::ManualArchive
    }

    fn name(&self) -> &'static str {
        "Manual / /opt"
    }

    fn is_available(&self) -> AdapterAvailability {
        if Path::new("/opt").is_dir() {
            AdapterAvailability::Available {
                detail: "/opt".into(),
            }
        } else {
            AdapterAvailability::Unavailable {
                reason: "/opt directory does not exist".into(),
            }
        }
    }

    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        let opt = Path::new("/opt");
        if !opt.is_dir() {
            return Ok(Vec::new());
        }
        let xdg = XdgPaths::detect();
        let desktop_entries = collect_desktop_entries(&xdg);
        let now = Utc::now();
        let mut apps = Vec::new();
        let Ok(read_dir) = std::fs::read_dir(opt) else {
            return Ok(Vec::new());
        };

        for entry in read_dir.flatten() {
            if ctx.is_cancelled() {
                break;
            }
            let dir_path = entry.path();
            if !dir_path.is_dir() {
                continue;
            }
            let folder_name = entry.file_name().to_string_lossy().into_owned();
            // Skip containerd runtime dir (managed by containerd/docker system package).
            if folder_name == "containerd" {
                continue;
            }

            let matched_desktops: Vec<_> = desktop_entries
                .iter()
                .filter(|d| {
                    d.primary_executable()
                        .map(|exe| Path::new(exe).starts_with(&dir_path))
                        .unwrap_or(false)
                        || d.icon
                            .as_deref()
                            .map(|ic| Path::new(ic).starts_with(&dir_path))
                            .unwrap_or(false)
                })
                .collect();

            // Check whether dpkg actually owns this /opt directory; if so, still keep it visible
            // with provenance note rather than hiding it, or label it appropriately.
            let dpkg_owned = is_dpkg_owned(&dir_path);

            let display_name = matched_desktops
                .first()
                .map(|d| d.name.clone())
                .unwrap_or_else(|| folder_name.clone());
            let icon = matched_desktops.first().and_then(|d| d.icon.clone());
            let desc = matched_desktops.first().and_then(|d| d.comment.clone());
            let exe = matched_desktops
                .first()
                .and_then(|d| d.primary_executable().map(PathBuf::from));
            let size = lu_scanner::measure_path(&dir_path, 25_000, Some(&ctx.cancel));

            let mut evidence = vec![EvidenceItem {
                source: "filesystem".into(),
                detail: format!("Application directory located at {}", dir_path.display()),
            }];
            for d in &matched_desktops {
                evidence.push(EvidenceItem {
                    source: "desktop-entry".into(),
                    detail: format!("{} references {}", d.path.display(), dir_path.display()),
                });
            }
            if let Some(pkg) = &dpkg_owned {
                evidence.push(EvidenceItem {
                    source: "dpkg-query -S".into(),
                    detail: format!("Owned by DEB package '{pkg}'"),
                });
            }

            apps.push(ApplicationRecord {
                id: AppId::new(
                    InstallationMethod::ManualArchive,
                    InstallScope::System,
                    &format!("opt-{folder_name}"),
                ),
                name: display_name,
                icon,
                version: None,
                publisher: None,
                description: desc,
                method: InstallationMethod::ManualArchive,
                scope: InstallScope::System,
                executable_path: exe,
                install_dir: Some(dir_path),
                package_id: dpkg_owned.clone(),
                storage: StorageBreakdown {
                    installed_bytes_logical: Some(size.logical_bytes),
                    installed_bytes_allocated: Some(size.allocated_bytes),
                    config_bytes: None,
                    cache_bytes: None,
                    data_bytes: None,
                },
                install_date: None,
                services: Vec::new(),
                processes: Vec::new(),
                desktop_entries: matched_desktops.iter().map(|d| d.path.clone()).collect(),
                dependencies: Vec::new(),
                installation_source: Some(if let Some(pkg) = dpkg_owned {
                    format!("/opt (dpkg:{pkg})")
                } else {
                    "/opt (untracked manual install)".into()
                }),
                confidence: if matched_desktops.is_empty() {
                    OwnershipConfidence::Probable
                } else {
                    OwnershipConfidence::Verified
                },
                evidence,
                is_protected: false,
                protection_reason: None,
                last_scanned_at: now,
            });
        }
        Ok(apps)
    }

    fn owned_files(&self, app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
        let mut out = Vec::new();
        if let Some(dir) = &app.install_dir {
            let sz = lu_scanner::measure_path(dir, 25_000, None);
            out.push(FileAssociation {
                path: dir.clone(),
                category: FileCategory::InstallRoot,
                confidence: app.confidence,
                evidence: app.evidence.clone(),
                size_logical: Some(sz.logical_bytes),
                size_allocated: Some(sz.allocated_bytes),
                managed_by_package_manager: app.package_id.is_some(),
            });
        }
        for desktop in &app.desktop_entries {
            out.push(FileAssociation {
                path: desktop.clone(),
                category: FileCategory::DesktopEntry,
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "desktop-entry".into(),
                    detail: format!("Desktop shortcut pointing to {}", app.name),
                }],
                size_logical: std::fs::metadata(desktop).ok().map(|m| m.len()),
                size_allocated: None,
                managed_by_package_manager: app.package_id.is_some(),
            });
        }
        Ok(out)
    }

    fn dependencies(&self, _app: &ApplicationRecord) -> Result<DependencyReport> {
        Ok(DependencyReport::default())
    }

    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let mut files = Vec::new();
        let mut review = Vec::new();
        let mut blocked = Vec::new();
        let mut warnings = Vec::new();
        let mut package_ops = Vec::new();

        // If this /opt bundle is actually registered to a DEB package (e.g., AudioRelay),
        // route removal cleanly through apt-get via the Polkit helper instead of leaving
        // an empty no-op removal plan.
        if let Some(pkg) = &app.package_id {
            if let Err(err) = lu_safety::validate_package_identifier(pkg) {
                blocked.push(err.to_string());
            } else if let Some(reason) = lu_safety::is_protected_package(pkg, false, false) {
                blocked.push(reason);
            } else {
                let subcmd = if matches!(mode, UninstallMode::Complete) {
                    "purge"
                } else {
                    "remove"
                };
                package_ops.push(lu_core::PackageOperation {
                    program: "apt-get".into(),
                    args: vec![subcmd.into(), "-y".into(), "--".into(), pkg.clone()],
                    description: format!(
                        "Remove owning DEB package '{pkg}' via Polkit-validated apt-get {subcmd}"
                    ),
                    requires_privilege: true,
                });
                warnings.push(format!(
                    "Owned by DEB package '{pkg}'; uninstall will execute 'apt-get {subcmd} -y -- {pkg}' through Polkit."
                ));
            }
        }

        for assoc in self.owned_files(app)? {
            if let Err(err) = lu_safety::validate_deletion_path(&assoc.path, None) {
                blocked.push(err.to_string());
                continue;
            }
            if assoc.managed_by_package_manager {
                continue;
            }
            if assoc.confidence == OwnershipConfidence::Verified {
                files.push(assoc);
            } else {
                review.push(assoc);
            }
        }

        let estimated = if !package_ops.is_empty() {
            app.storage.installed_bytes_logical.unwrap_or(0)
        } else {
            files.iter().filter_map(|f| f.size_logical).sum::<u64>()
        };

        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: package_ops,
            files_to_remove: files,
            files_requiring_review: review,
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: estimated,
            warnings,
            safety_blocked_reasons: blocked,
            requires_privilege: true,
            generated_at: Utc::now(),
        })
    }

    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        if plan.is_blocked() {
            return Err(CoreError::SafetyRejected(
                plan.safety_blocked_reasons.join("; "),
            ));
        }
        if dry_run {
            let mut msgs: Vec<String> = plan
                .files_to_remove
                .iter()
                .map(|f| format!("[DRY-RUN] Would remove verified path: {}", f.path.display()))
                .collect();
            for f in &plan.files_requiring_review {
                msgs.push(format!(
                    "[DRY-RUN] Needs review before removal: {}",
                    f.path.display()
                ));
            }
            return Ok(ExecutionResult {
                app_id: plan.app_id.clone(),
                mode: plan.mode,
                dry_run: true,
                succeeded: true,
                removed_paths: Vec::new(),
                skipped_paths: Vec::new(),
                freed_bytes: 0,
                messages: msgs,
                errors: Vec::new(),
                executed_at: Utc::now(),
            });
        }
        Err(CoreError::UninstallFailed(
            "Live privileged /opt removal is staged in Phase 2 via Polkit helper".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        let mut remaining = Vec::new();
        if let Some(dir) = &app.install_dir
            && dir.exists()
        {
            remaining.push(dir.clone());
        }
        let remaining_desktop: Vec<_> = app
            .desktop_entries
            .iter()
            .filter(|d| d.exists())
            .cloned()
            .collect();
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: !remaining.is_empty(),
            remaining_verified_paths: remaining,
            remaining_desktop_entries: remaining_desktop,
            notes: Vec::new(),
        })
    }
}

/// Discovers standalone `.AppImage` executables in user directories and external mounts.
pub struct AppImageAdapter;

impl PackageAdapter for AppImageAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::AppImage
    }

    fn name(&self) -> &'static str {
        "AppImage"
    }

    fn is_available(&self) -> AdapterAvailability {
        AdapterAvailability::Available {
            detail: "filesystem scan".into(),
        }
    }

    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        let xdg = XdgPaths::detect();
        let mut search_dirs = xdg.appimage_search_dirs();
        search_dirs.extend(ctx.custom_dirs.clone());
        if ctx.scan_external_mounts {
            search_dirs.extend(lu_scanner::discover_external_mounts());
        }

        let now = Utc::now();
        let mut seen = HashSet::new();
        let mut apps = Vec::new();

        for dir in search_dirs {
            if ctx.is_cancelled() || !dir.is_dir() {
                continue;
            }
            for entry in WalkDir::new(&dir)
                .max_depth(ctx.max_scan_depth.min(3))
                .follow_links(false)
                .same_file_system(true)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if ctx.is_cancelled() {
                    break;
                }
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let is_appimage = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("appimage"))
                    .unwrap_or(false);
                if !is_appimage || !seen.insert(p.to_path_buf()) {
                    continue;
                }
                let meta = entry.metadata().ok();
                let size = meta.as_ref().map(|m| m.len());
                let stem = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "AppImage".into());
                let scope = if p.starts_with(&xdg.home) {
                    InstallScope::User
                } else {
                    InstallScope::External
                };

                apps.push(ApplicationRecord {
                    id: AppId::new(InstallationMethod::AppImage, scope, &p.to_string_lossy()),
                    name: stem,
                    icon: None,
                    version: None,
                    publisher: None,
                    description: Some(format!("Portable AppImage at {}", p.display())),
                    method: InstallationMethod::AppImage,
                    scope,
                    executable_path: Some(p.to_path_buf()),
                    install_dir: p.parent().map(Path::to_path_buf),
                    package_id: None,
                    storage: StorageBreakdown {
                        installed_bytes_logical: size,
                        installed_bytes_allocated: None,
                        config_bytes: None,
                        cache_bytes: None,
                        data_bytes: None,
                    },
                    install_date: None,
                    services: Vec::new(),
                    processes: Vec::new(),
                    desktop_entries: Vec::new(),
                    dependencies: Vec::new(),
                    installation_source: Some(p.display().to_string()),
                    confidence: OwnershipConfidence::Verified,
                    evidence: vec![EvidenceItem {
                        source: "filesystem".into(),
                        detail: format!("AppImage binary at {}", p.display()),
                    }],
                    is_protected: false,
                    protection_reason: None,
                    last_scanned_at: now,
                });
            }
        }
        Ok(apps)
    }

    fn owned_files(&self, app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
        let mut out = Vec::new();
        if let Some(exe) = &app.executable_path {
            out.push(FileAssociation {
                path: exe.clone(),
                category: FileCategory::Binary,
                confidence: OwnershipConfidence::Verified,
                evidence: app.evidence.clone(),
                size_logical: std::fs::metadata(exe).ok().map(|m| m.len()),
                size_allocated: None,
                managed_by_package_manager: false,
            });
        }
        Ok(out)
    }

    fn dependencies(&self, _app: &ApplicationRecord) -> Result<DependencyReport> {
        Ok(DependencyReport::default())
    }

    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let xdg = XdgPaths::detect();
        let files = self.owned_files(app)?;
        let mut blocked = Vec::new();
        for f in &files {
            if let Err(err) = lu_safety::validate_deletion_path(&f.path, Some(&xdg.home)) {
                blocked.push(err.to_string());
            }
        }
        let estimated = files.iter().filter_map(|f| f.size_logical).sum();
        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: Vec::new(),
            files_to_remove: files,
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: estimated,
            warnings: Vec::new(),
            safety_blocked_reasons: blocked,
            requires_privilege: false,
            generated_at: Utc::now(),
        })
    }

    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        if plan.is_blocked() {
            return Err(CoreError::SafetyRejected(
                plan.safety_blocked_reasons.join("; "),
            ));
        }
        if dry_run {
            return Ok(ExecutionResult {
                app_id: plan.app_id.clone(),
                mode: plan.mode,
                dry_run: true,
                succeeded: true,
                removed_paths: Vec::new(),
                skipped_paths: Vec::new(),
                freed_bytes: 0,
                messages: plan
                    .files_to_remove
                    .iter()
                    .map(|f| format!("[DRY-RUN] Would delete AppImage: {}", f.path.display()))
                    .collect(),
                errors: Vec::new(),
                executed_at: Utc::now(),
            });
        }
        Err(CoreError::UninstallFailed(
            "Live AppImage deletion is staged in Phase 2 (use --dry-run in Phase 1)".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        let mut remaining = Vec::new();
        if let Some(exe) = &app.executable_path
            && exe.exists()
        {
            remaining.push(exe.clone());
        }
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: !remaining.is_empty(),
            remaining_verified_paths: remaining,
            remaining_desktop_entries: Vec::new(),
            notes: Vec::new(),
        })
    }
}

/// Discovers broken / orphaned `.desktop` entries whose referenced executable no longer exists.
pub struct OrphanDesktopAdapter;

impl PackageAdapter for OrphanDesktopAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::BrokenDesktopEntry
    }

    fn name(&self) -> &'static str {
        "Broken Desktop Entries"
    }

    fn is_available(&self) -> AdapterAvailability {
        AdapterAvailability::Available {
            detail: "XDG desktop entry scan".into(),
        }
    }

    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        let xdg = XdgPaths::detect();
        let now = Utc::now();
        let mut apps = Vec::new();
        for entry in collect_desktop_entries(&xdg) {
            if ctx.is_cancelled() {
                break;
            }
            if !entry.is_broken {
                continue;
            }
            let scope = if entry.path.starts_with(&xdg.home) {
                InstallScope::User
            } else {
                InstallScope::System
            };
            apps.push(ApplicationRecord {
                id: AppId::new(
                    InstallationMethod::BrokenDesktopEntry,
                    scope,
                    &entry.desktop_id,
                ),
                name: entry.name.clone(),
                icon: entry.icon.clone(),
                version: None,
                publisher: None,
                description: entry.broken_reason.clone(),
                method: InstallationMethod::BrokenDesktopEntry,
                scope,
                executable_path: entry.primary_executable().map(PathBuf::from),
                install_dir: None,
                package_id: None,
                storage: StorageBreakdown {
                    installed_bytes_logical: std::fs::metadata(&entry.path).ok().map(|m| m.len()),
                    installed_bytes_allocated: None,
                    config_bytes: None,
                    cache_bytes: None,
                    data_bytes: None,
                },
                install_date: None,
                services: Vec::new(),
                processes: Vec::new(),
                desktop_entries: vec![entry.path.clone()],
                dependencies: Vec::new(),
                installation_source: Some(entry.path.display().to_string()),
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "desktop-entry-validator".into(),
                    detail: entry
                        .broken_reason
                        .unwrap_or_else(|| "Executable missing".into()),
                }],
                is_protected: false,
                protection_reason: None,
                last_scanned_at: now,
            });
        }
        Ok(apps)
    }

    fn owned_files(&self, app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
        Ok(app
            .desktop_entries
            .iter()
            .map(|p| FileAssociation {
                path: p.clone(),
                category: FileCategory::DesktopEntry,
                confidence: OwnershipConfidence::Verified,
                evidence: app.evidence.clone(),
                size_logical: std::fs::metadata(p).ok().map(|m| m.len()),
                size_allocated: None,
                managed_by_package_manager: false,
            })
            .collect())
    }

    fn dependencies(&self, _app: &ApplicationRecord) -> Result<DependencyReport> {
        Ok(DependencyReport::default())
    }

    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let xdg = XdgPaths::detect();
        let files = self.owned_files(app)?;
        let mut blocked = Vec::new();
        for f in &files {
            if let Err(err) = lu_safety::validate_deletion_path(&f.path, Some(&xdg.home)) {
                blocked.push(err.to_string());
            }
        }
        let estimated = files.iter().filter_map(|f| f.size_logical).sum();
        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: Vec::new(),
            files_to_remove: files,
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: estimated,
            warnings: Vec::new(),
            safety_blocked_reasons: blocked,
            requires_privilege: matches!(app.scope, InstallScope::System),
            generated_at: Utc::now(),
        })
    }

    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        if dry_run {
            return Ok(ExecutionResult {
                app_id: plan.app_id.clone(),
                mode: plan.mode,
                dry_run: true,
                succeeded: true,
                removed_paths: Vec::new(),
                skipped_paths: Vec::new(),
                freed_bytes: 0,
                messages: plan
                    .files_to_remove
                    .iter()
                    .map(|f| {
                        format!(
                            "[DRY-RUN] Would remove broken desktop entry: {}",
                            f.path.display()
                        )
                    })
                    .collect(),
                errors: Vec::new(),
                executed_at: Utc::now(),
            });
        }
        Err(CoreError::UninstallFailed(
            "Live broken desktop entry removal is staged in Phase 2".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        let remaining: Vec<_> = app
            .desktop_entries
            .iter()
            .filter(|d| d.exists())
            .cloned()
            .collect();
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: !remaining.is_empty(),
            remaining_verified_paths: Vec::new(),
            remaining_desktop_entries: remaining,
            notes: Vec::new(),
        })
    }
}

pub fn collect_desktop_entries(xdg: &XdgPaths) -> Vec<lu_core::DesktopEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for dir in xdg.desktop_entry_dirs() {
        if !dir.is_dir() {
            continue;
        }
        for file in WalkDir::new(&dir)
            .max_depth(2)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let p = file.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if !seen.insert(p.to_path_buf()) {
                continue;
            }
            if let Ok(parsed) = parse_desktop_file(p) {
                entries.push(parsed);
            }
        }
    }
    entries
}

fn is_dpkg_owned(path: &Path) -> Option<String> {
    let out =
        crate::util::run_capture("dpkg-query", &["-S", "--", &path.to_string_lossy()]).ok()?;
    if !out.status.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .to_string();
    let pkg = first.split(':').next()?.trim().to_string();
    if pkg.is_empty() { None } else { Some(pkg) }
}
