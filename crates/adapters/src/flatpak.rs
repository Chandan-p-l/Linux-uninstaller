use crate::util::{parse_human_size, run_capture, which};
use chrono::Utc;
use lu_core::{
    AdapterAvailability, AppId, ApplicationRecord, CoreError, DependencyReport, DiscoveryContext,
    EvidenceItem, ExecutionResult, FileAssociation, InstallScope, InstallationMethod,
    OwnershipConfidence, PackageAdapter, PackageOperation, RemovalPlan, Result, StorageBreakdown,
    UninstallMode, VerificationReport,
};

pub struct FlatpakAdapter {
    scope: InstallScope,
}

impl FlatpakAdapter {
    pub fn new(scope: InstallScope) -> Self {
        Self { scope }
    }

    fn scope_flag(&self) -> &'static str {
        match self.scope {
            InstallScope::User => "--user",
            _ => "--system",
        }
    }
}

impl PackageAdapter for FlatpakAdapter {
    fn method(&self) -> InstallationMethod {
        match self.scope {
            InstallScope::User => InstallationMethod::FlatpakUser,
            _ => InstallationMethod::FlatpakSystem,
        }
    }

    fn name(&self) -> &'static str {
        match self.scope {
            InstallScope::User => "Flatpak (User)",
            _ => "Flatpak (System)",
        }
    }

    fn is_available(&self) -> AdapterAvailability {
        match which("flatpak") {
            Some(path) => AdapterAvailability::Available {
                detail: path.display().to_string(),
            },
            None => AdapterAvailability::Unavailable {
                reason: "flatpak not found".into(),
            },
        }
    }

    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        if !self.is_available().is_available() {
            return Ok(Vec::new());
        }
        let out = run_capture(
            "flatpak",
            &[
                "list",
                self.scope_flag(),
                "--app",
                "--columns=application,name,version,origin,size,description",
            ],
        )
        .map_err(|source| CoreError::Io {
            path: "flatpak".into(),
            source,
        })?;

        if !out.status.success() {
            return Ok(Vec::new());
        }

        let now = Utc::now();
        let mut apps = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if ctx.is_cancelled() {
                break;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let app_id = cols[0].trim();
            if app_id.is_empty() {
                continue;
            }
            let name = cols[1].trim();
            let version = cols
                .get(2)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let origin = cols
                .get(3)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let size = cols.get(4).and_then(|s| parse_human_size(s));
            let desc = cols
                .get(5)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);

            apps.push(ApplicationRecord {
                id: AppId::new(self.method(), self.scope, app_id),
                name: if name.is_empty() {
                    app_id.to_string()
                } else {
                    name.to_string()
                },
                icon: Some(app_id.to_string()),
                version,
                publisher: origin.clone(),
                description: desc,
                method: self.method(),
                scope: self.scope,
                executable_path: None,
                install_dir: None,
                package_id: Some(app_id.to_string()),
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
                installation_source: origin,
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "flatpak list".into(),
                    detail: format!("Flatpak {} application '{app_id}'", self.scope.slug()),
                }],
                is_protected: false,
                protection_reason: None,
                last_scanned_at: now,
            });
        }
        Ok(apps)
    }

    fn owned_files(&self, _app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
        // Flatpak OSTree refs are managed by flatpak; per-app sandbox dirs are found by ownership engine.
        Ok(Vec::new())
    }

    fn dependencies(&self, _app: &ApplicationRecord) -> Result<DependencyReport> {
        Ok(DependencyReport::default())
    }

    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let pkg = app
            .package_id
            .clone()
            .ok_or_else(|| CoreError::NotFound("Missing Flatpak application ID".into()))?;
        lu_safety::validate_package_identifier(&pkg)?;

        let mut args = vec!["uninstall".into(), self.scope_flag().into(), "-y".into()];
        if matches!(mode, UninstallMode::Complete | UninstallMode::Force) {
            args.push("--delete-data".into());
        }
        args.push("--".into());
        args.push(pkg.clone());

        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: vec![PackageOperation {
                description: format!("flatpak {}", args.join(" ")),
                program: "flatpak".into(),
                args,
                requires_privilege: matches!(self.scope, InstallScope::System),
            }],
            files_to_remove: Vec::new(),
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: app.storage.installed_bytes_logical.unwrap_or(0),
            warnings: if matches!(mode, UninstallMode::Complete) {
                vec![
                    "--delete-data removes ~/.var/app sandbox data; back up first if needed".into(),
                ]
            } else {
                Vec::new()
            },
            safety_blocked_reasons: Vec::new(),
            requires_privilege: matches!(self.scope, InstallScope::System),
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
                    .package_operations
                    .iter()
                    .map(|op| format!("[DRY-RUN] Would run: {} {}", op.program, op.args.join(" ")))
                    .collect(),
                errors: Vec::new(),
                executed_at: Utc::now(),
            });
        }
        Err(CoreError::UninstallFailed(
            "Live Flatpak execution is staged in Phase 2 (use --dry-run in Phase 1)".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        let pkg = app.package_id.as_deref().unwrap_or("");
        let still_installed = run_capture("flatpak", &["info", self.scope_flag(), "--", pkg])
            .map(|o| o.status.success())
            .unwrap_or(false);
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: still_installed,
            remaining_verified_paths: Vec::new(),
            remaining_desktop_entries: Vec::new(),
            notes: vec![],
        })
    }
}
