use crate::util::{run_capture, which};
use chrono::Utc;
use lu_core::{
    AdapterAvailability, AppId, ApplicationRecord, CoreError, DependencyReport, DiscoveryContext,
    EvidenceItem, ExecutionResult, FileAssociation, InstallScope, InstallationMethod,
    OwnershipConfidence, PackageAdapter, PackageOperation, RemovalPlan, Result, StorageBreakdown,
    UninstallMode, VerificationReport,
};

pub struct SnapAdapter;

impl PackageAdapter for SnapAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::Snap
    }

    fn name(&self) -> &'static str {
        "Snap"
    }

    fn is_available(&self) -> AdapterAvailability {
        match which("snap") {
            Some(path) => AdapterAvailability::Available {
                detail: path.display().to_string(),
            },
            None => AdapterAvailability::Unavailable {
                reason: "snap not found".into(),
            },
        }
    }

    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        if !self.is_available().is_available() {
            return Ok(Vec::new());
        }
        let out = run_capture("snap", &["list"]).map_err(|source| CoreError::Io {
            path: "snap".into(),
            source,
        })?;
        if !out.status.success() {
            return Ok(Vec::new());
        }

        let now = Utc::now();
        let mut apps = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
            if ctx.is_cancelled() {
                break;
            }
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 5 {
                continue;
            }
            let snap_name = cols[0];
            let version = cols[1];
            let rev = cols[2];
            let channel = cols[3];
            let publisher = cols[4];
            let notes = cols.get(5).copied().unwrap_or("");

            // Protect core snapd/base snaps from casual removal.
            let is_base = matches!(
                snap_name,
                "snapd" | "bare" | "core" | "core18" | "core20" | "core22" | "core24" | "core26"
            ) || snap_name.starts_with("gnome-")
                || snap_name.starts_with("gtk-common-themes")
                || snap_name.starts_with("mesa-");

            apps.push(ApplicationRecord {
                id: AppId::new(InstallationMethod::Snap, InstallScope::System, snap_name),
                name: snap_name.to_string(),
                icon: Some(snap_name.to_string()),
                version: Some(version.to_string()),
                publisher: Some(publisher.trim_end_matches('*').to_string()),
                description: Some(format!(
                    "Snap rev {rev} ({channel}){}",
                    if notes.is_empty() || notes == "-" {
                        String::new()
                    } else {
                        format!(" [{notes}]")
                    }
                )),
                method: InstallationMethod::Snap,
                scope: InstallScope::System,
                executable_path: None,
                install_dir: Some(format!("/snap/{snap_name}/current").into()),
                package_id: Some(snap_name.to_string()),
                storage: StorageBreakdown::default(),
                install_date: None,
                services: Vec::new(),
                processes: Vec::new(),
                desktop_entries: Vec::new(),
                dependencies: Vec::new(),
                installation_source: Some(format!("snap:{channel}")),
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "snap list".into(),
                    detail: format!("Installed snap '{snap_name}' rev {rev}"),
                }],
                is_protected: is_base,
                protection_reason: if is_base {
                    Some(format!("Snap '{snap_name}' is a core runtime/base snap"))
                } else {
                    None
                },
                last_scanned_at: now,
            });
        }
        Ok(apps)
    }

    fn owned_files(&self, _app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
        Ok(Vec::new())
    }

    fn dependencies(&self, _app: &ApplicationRecord) -> Result<DependencyReport> {
        Ok(DependencyReport::default())
    }

    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let pkg = app
            .package_id
            .clone()
            .ok_or_else(|| CoreError::NotFound("Missing snap name".into()))?;
        lu_safety::validate_package_identifier(&pkg)?;

        let mut args = vec!["remove".into()];
        if matches!(mode, UninstallMode::Complete | UninstallMode::Force) {
            args.push("--purge".into());
        }
        args.push("--".into());
        args.push(pkg.clone());

        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: vec![PackageOperation {
                description: format!("snap {}", args.join(" ")),
                program: "snap".into(),
                args,
                requires_privilege: true,
            }],
            files_to_remove: Vec::new(),
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: app.storage.installed_bytes_logical.unwrap_or(0),
            warnings: if matches!(mode, UninstallMode::Complete) {
                vec!["--purge skips creating a Snap snapshot before deleting data".into()]
            } else {
                vec!["Snap automatically creates a data snapshot unless --purge is passed".into()]
            },
            safety_blocked_reasons: app.protection_reason.clone().into_iter().collect(),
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
            "Live Snap execution is staged in Phase 2 via Polkit helper (use --dry-run in Phase 1)"
                .into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        let pkg = app.package_id.as_deref().unwrap_or("");
        let still_installed = run_capture("snap", &["list", "--", pkg])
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
