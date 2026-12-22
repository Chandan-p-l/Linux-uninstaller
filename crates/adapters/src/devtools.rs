use crate::util::{run_capture, which};
use chrono::Utc;
use lu_core::{
    AdapterAvailability, AppId, ApplicationRecord, CoreError, DependencyReport, DiscoveryContext,
    EvidenceItem, ExecutionResult, FileAssociation, InstallScope, InstallationMethod,
    OwnershipConfidence, PackageAdapter, PackageOperation, RemovalPlan, Result, StorageBreakdown,
    UninstallMode, VerificationReport, XdgPaths,
};
use serde_json::Value;

/// Discovers user-installed Cargo binaries via `~/.cargo/.crates2.json`.
pub struct CargoAdapter;

impl PackageAdapter for CargoAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::Cargo
    }

    fn name(&self) -> &'static str {
        "Cargo"
    }

    fn is_available(&self) -> AdapterAvailability {
        match which("cargo") {
            Some(p) => AdapterAvailability::Available {
                detail: p.display().to_string(),
            },
            None => AdapterAvailability::Unavailable {
                reason: "cargo not found".into(),
            },
        }
    }

    fn discover(&self, _ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        let xdg = XdgPaths::detect();
        let crates_json = xdg.home.join(".cargo/.crates2.json");
        let Ok(content) = std::fs::read_to_string(&crates_json) else {
            return Ok(Vec::new());
        };
        let Ok(val) = serde_json::from_str::<Value>(&content) else {
            return Ok(Vec::new());
        };
        let Some(installs) = val.get("installs").and_then(|v| v.as_object()) else {
            return Ok(Vec::new());
        };

        let now = Utc::now();
        let mut apps = Vec::new();
        for (crate_key, meta) in installs {
            // Key format: "name version (source)"
            let mut parts = crate_key.split_whitespace();
            let Some(crate_name) = parts.next() else {
                continue;
            };
            let version = parts.next().map(ToOwned::to_owned);
            let bins: Vec<String> = meta
                .get("bins")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let exe = bins.first().map(|b| xdg.home.join(".cargo/bin").join(b));

            apps.push(ApplicationRecord {
                id: AppId::new(InstallationMethod::Cargo, InstallScope::User, crate_name),
                name: crate_name.to_string(),
                icon: None,
                version,
                publisher: None,
                description: Some(format!("Cargo binary crate (bins: {})", bins.join(", "))),
                method: InstallationMethod::Cargo,
                scope: InstallScope::User,
                executable_path: exe,
                install_dir: Some(xdg.home.join(".cargo/bin")),
                package_id: Some(crate_name.to_string()),
                storage: StorageBreakdown::default(),
                install_date: None,
                services: Vec::new(),
                processes: Vec::new(),
                desktop_entries: Vec::new(),
                dependencies: Vec::new(),
                installation_source: Some("crates.io / cargo install".into()),
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "cargo .crates2.json".into(),
                    detail: format!("Recorded in {}", crates_json.display()),
                }],
                is_protected: false,
                protection_reason: None,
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
            .ok_or_else(|| CoreError::NotFound("Missing crate name".into()))?;
        lu_safety::validate_package_identifier(&pkg)?;
        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: vec![PackageOperation {
                description: format!("cargo uninstall {pkg}"),
                program: "cargo".into(),
                args: vec!["uninstall".into(), "--".into(), pkg],
                requires_privilege: false,
            }],
            files_to_remove: Vec::new(),
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: 0,
            warnings: Vec::new(),
            safety_blocked_reasons: Vec::new(),
            requires_privilege: false,
            generated_at: Utc::now(),
        })
    }

    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        if dry_run {
            return Ok(dry_run_result(plan));
        }
        Err(CoreError::UninstallFailed(
            "Live Cargo uninstall is staged in Phase 2".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: false,
            remaining_verified_paths: Vec::new(),
            remaining_desktop_entries: Vec::new(),
            notes: vec!["Verification re-check scheduled in Phase 2".into()],
        })
    }
}

/// Discovers globally installed NPM packages via `npm list -g --json --depth=0`.
pub struct NpmGlobalAdapter;

impl PackageAdapter for NpmGlobalAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::NpmGlobal
    }

    fn name(&self) -> &'static str {
        "NPM Global"
    }

    fn is_available(&self) -> AdapterAvailability {
        match which("npm") {
            Some(p) => AdapterAvailability::Available {
                detail: p.display().to_string(),
            },
            None => AdapterAvailability::Unavailable {
                reason: "npm not found".into(),
            },
        }
    }

    fn discover(&self, _ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        if !self.is_available().is_available() {
            return Ok(Vec::new());
        }
        let Ok(out) = run_capture("npm", &["list", "-g", "--json", "--depth=0"]) else {
            return Ok(Vec::new());
        };
        let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) else {
            return Ok(Vec::new());
        };
        let Some(deps) = val.get("dependencies").and_then(|v| v.as_object()) else {
            return Ok(Vec::new());
        };

        let now = Utc::now();
        let mut apps = Vec::new();
        for (pkg, meta) in deps {
            if pkg == "npm" || pkg == "corepack" {
                continue;
            }
            let version = meta
                .get("version")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            apps.push(ApplicationRecord {
                id: AppId::new(InstallationMethod::NpmGlobal, InstallScope::User, pkg),
                name: pkg.clone(),
                icon: None,
                version,
                publisher: None,
                description: Some("Global NPM package".into()),
                method: InstallationMethod::NpmGlobal,
                scope: InstallScope::User,
                executable_path: None,
                install_dir: None,
                package_id: Some(pkg.clone()),
                storage: StorageBreakdown::default(),
                install_date: None,
                services: Vec::new(),
                processes: Vec::new(),
                desktop_entries: Vec::new(),
                dependencies: Vec::new(),
                installation_source: Some("npm -g".into()),
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "npm list -g".into(),
                    detail: format!("Globally installed NPM package '{pkg}'"),
                }],
                is_protected: false,
                protection_reason: None,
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
            .ok_or_else(|| CoreError::NotFound("Missing NPM package name".into()))?;
        lu_safety::validate_package_identifier(&pkg)?;
        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: vec![PackageOperation {
                description: format!("npm uninstall -g {pkg}"),
                program: "npm".into(),
                args: vec!["uninstall".into(), "-g".into(), "--".into(), pkg],
                requires_privilege: false,
            }],
            files_to_remove: Vec::new(),
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: 0,
            warnings: Vec::new(),
            safety_blocked_reasons: Vec::new(),
            requires_privilege: false,
            generated_at: Utc::now(),
        })
    }

    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        if dry_run {
            return Ok(dry_run_result(plan));
        }
        Err(CoreError::UninstallFailed(
            "Live NPM uninstall is staged in Phase 2".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: false,
            remaining_verified_paths: Vec::new(),
            remaining_desktop_entries: Vec::new(),
            notes: Vec::new(),
        })
    }
}

/// Discovers user-installed Python packages via `pip3 list --user --format=json`.
pub struct PipAdapter;

impl PackageAdapter for PipAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::Pip
    }

    fn name(&self) -> &'static str {
        "Python pip (user)"
    }

    fn is_available(&self) -> AdapterAvailability {
        match which("pip3").or_else(|| which("pip")) {
            Some(p) => AdapterAvailability::Available {
                detail: p.display().to_string(),
            },
            None => AdapterAvailability::Unavailable {
                reason: "pip/pip3 not found".into(),
            },
        }
    }

    fn discover(&self, _ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        let Some(bin) = which("pip3").or_else(|| which("pip")) else {
            return Ok(Vec::new());
        };
        let Ok(out) = run_capture(&bin.to_string_lossy(), &["list", "--user", "--format=json"])
        else {
            return Ok(Vec::new());
        };
        if !out.status.success() {
            return Ok(Vec::new());
        }
        let Ok(items) = serde_json::from_slice::<Vec<Value>>(&out.stdout) else {
            return Ok(Vec::new());
        };

        let now = Utc::now();
        let mut apps = Vec::new();
        for item in items {
            let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let version = item
                .get("version")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            apps.push(ApplicationRecord {
                id: AppId::new(InstallationMethod::Pip, InstallScope::User, name),
                name: name.to_string(),
                icon: None,
                version,
                publisher: None,
                description: Some("User-installed Python package".into()),
                method: InstallationMethod::Pip,
                scope: InstallScope::User,
                executable_path: None,
                install_dir: None,
                package_id: Some(name.to_string()),
                storage: StorageBreakdown::default(),
                install_date: None,
                services: Vec::new(),
                processes: Vec::new(),
                desktop_entries: Vec::new(),
                dependencies: Vec::new(),
                installation_source: Some("pip --user".into()),
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "pip list --user".into(),
                    detail: format!("User site-packages entry '{name}'"),
                }],
                is_protected: false,
                protection_reason: None,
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
            .ok_or_else(|| CoreError::NotFound("Missing pip package name".into()))?;
        lu_safety::validate_package_identifier(&pkg)?;
        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: vec![PackageOperation {
                description: format!("pip3 uninstall -y {pkg}"),
                program: "pip3".into(),
                args: vec!["uninstall".into(), "-y".into(), "--".into(), pkg],
                requires_privilege: false,
            }],
            files_to_remove: Vec::new(),
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: Vec::new(),
            dependencies_affected: Vec::new(),
            estimated_recoverable_bytes: 0,
            warnings: Vec::new(),
            safety_blocked_reasons: Vec::new(),
            requires_privilege: false,
            generated_at: Utc::now(),
        })
    }

    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        if dry_run {
            return Ok(dry_run_result(plan));
        }
        Err(CoreError::UninstallFailed(
            "Live pip uninstall is staged in Phase 2".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: false,
            remaining_verified_paths: Vec::new(),
            remaining_desktop_entries: Vec::new(),
            notes: Vec::new(),
        })
    }
}

macro_rules! unavailable_stub {
    ($struct_name:ident, $method:expr, $display:expr, $bin:expr) => {
        pub struct $struct_name;

        impl PackageAdapter for $struct_name {
            fn method(&self) -> InstallationMethod {
                $method
            }

            fn name(&self) -> &'static str {
                $display
            }

            fn is_available(&self) -> AdapterAvailability {
                match which($bin) {
                    Some(_) => AdapterAvailability::NotImplemented {
                        reason: concat!(
                            $display,
                            " detected, adapter scheduled for a future phase"
                        )
                        .into(),
                    },
                    None => AdapterAvailability::Unavailable {
                        reason: concat!($bin, " not installed on this system").into(),
                    },
                }
            }

            fn discover(&self, _ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
                Ok(Vec::new())
            }

            fn owned_files(&self, _app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
                Ok(Vec::new())
            }

            fn dependencies(&self, _app: &ApplicationRecord) -> Result<DependencyReport> {
                Ok(DependencyReport::default())
            }

            fn plan_removal(
                &self,
                _app: &ApplicationRecord,
                _mode: UninstallMode,
            ) -> Result<RemovalPlan> {
                Err(CoreError::NotImplemented($display.into()))
            }

            fn uninstall(&self, _plan: &RemovalPlan, _dry_run: bool) -> Result<ExecutionResult> {
                Err(CoreError::NotImplemented($display.into()))
            }

            fn verify_removal(&self, _app: &ApplicationRecord) -> Result<VerificationReport> {
                Err(CoreError::NotImplemented($display.into()))
            }
        }
    };
}

unavailable_stub!(
    RpmStubAdapter,
    InstallationMethod::RpmDnf,
    "RPM / DNF",
    "rpm"
);
unavailable_stub!(
    PacmanStubAdapter,
    InstallationMethod::PacmanAur,
    "Pacman / AUR",
    "pacman"
);
unavailable_stub!(
    PipxStubAdapter,
    InstallationMethod::Pipx,
    "Python pipx",
    "pipx"
);

fn dry_run_result(plan: &RemovalPlan) -> ExecutionResult {
    ExecutionResult {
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
    }
}
