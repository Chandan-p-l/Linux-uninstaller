use crate::util::{parse_size_kb, run_capture, which};
use chrono::Utc;
use lu_core::{
    AdapterAvailability, AppId, ApplicationRecord, CoreError, DependencyReport, DiscoveryContext,
    EvidenceItem, ExecutionResult, FileAssociation, FileCategory, InstallScope, InstallationMethod,
    OwnershipConfidence, PackageAdapter, PackageOperation, RemovalPlan, ResidualItem, ResidualKind,
    Result, StorageBreakdown, UninstallMode, VerificationReport,
};
use std::path::PathBuf;

pub struct AptDebAdapter;

impl AptDebAdapter {
    /// Lists DEB packages stuck in `rc` (removed, configuration files remaining) state.
    pub fn find_residual_configs() -> Vec<ResidualItem> {
        let mut items = Vec::new();
        let Ok(out) = run_capture(
            "dpkg-query",
            &[
                "-W",
                "-f=${Package}\t${db:Status-Abbrev}\t${binary:Summary}\n",
            ],
        ) else {
            return items;
        };
        if !out.status.success() {
            return items;
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let mut cols = line.split('\t');
            let Some(pkg) = cols.next() else { continue };
            let status = cols.next().unwrap_or("");
            let summary = cols.next().unwrap_or("").trim();
            if status.starts_with("rc") {
                items.push(ResidualItem {
                    id: format!("dpkg-rc:{pkg}"),
                    kind: ResidualKind::DpkgResidualConfig,
                    path: None,
                    identifier: pkg.to_string(),
                    description: if summary.is_empty() {
                        format!(
                            "Removed DEB package '{pkg}' still has residual configuration files"
                        )
                    } else {
                        format!("Residual config for '{pkg}': {summary}")
                    },
                    confidence: OwnershipConfidence::Verified,
                    size_bytes: None,
                    evidence: vec![EvidenceItem {
                        source: "dpkg-query".into(),
                        detail: format!(
                            "Package status is '{status}' (removed, config-files remain)"
                        ),
                    }],
                });
            }
        }
        items
    }

    fn dpkg_list_files(pkg: &str) -> Result<Vec<PathBuf>> {
        lu_safety::validate_package_identifier(pkg)?;
        let out =
            run_capture("dpkg-query", &["-L", "--", pkg]).map_err(|source| CoreError::Io {
                path: "dpkg-query".into(),
                source,
            })?;
        if !out.status.success() {
            return Err(CoreError::CommandFailed {
                program: "dpkg-query".into(),
                message: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }
        let files = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(PathBuf::from)
            .collect();
        Ok(files)
    }

    fn dpkg_reverse_deps(pkg: &str) -> Vec<String> {
        if lu_safety::validate_package_identifier(pkg).is_err() {
            return Vec::new();
        }
        let Ok(out) = run_capture(
            "apt-cache",
            &[
                "rdepends",
                "--installed",
                "--no-recommends",
                "--no-suggests",
                "--",
                pkg,
            ],
        ) else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(2)
            .map(|l| l.trim().trim_start_matches('|').trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with('<'))
            .collect()
    }
}

impl PackageAdapter for AptDebAdapter {
    fn method(&self) -> InstallationMethod {
        InstallationMethod::AptDeb
    }

    fn name(&self) -> &'static str {
        "APT / DEB"
    }

    fn is_available(&self) -> AdapterAvailability {
        match which("dpkg-query") {
            Some(path) => AdapterAvailability::Available {
                detail: path.display().to_string(),
            },
            None => AdapterAvailability::Unavailable {
                reason: "dpkg-query not found".into(),
            },
        }
    }

    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>> {
        if !self.is_available().is_available() {
            return Ok(Vec::new());
        }
        let fmt = "${Package}\t${Architecture}\t${db:Status-Abbrev}\t${Version}\t${Installed-Size}\t${Essential}\t${Protected}\t${Maintainer}\t${binary:Summary}\n";
        let out = run_capture("dpkg-query", &["-W", &format!("-f={fmt}")]).map_err(|source| {
            CoreError::Io {
                path: "dpkg-query".into(),
                source,
            }
        })?;
        if !out.status.success() {
            return Err(CoreError::CommandFailed {
                program: "dpkg-query".into(),
                message: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }

        let now = Utc::now();
        let mut apps = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if ctx.is_cancelled() {
                break;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 9 {
                continue;
            }
            let pkg_base = cols[0].trim();
            let arch = cols[1].trim();
            let status = cols[2].trim();
            if !status.starts_with("ii") {
                continue;
            }
            let pkg = pkg_base;
            let id_key = if arch.is_empty() || arch == "all" {
                pkg_base.to_string()
            } else {
                format!("{pkg_base}-{arch}")
            };
            let version = non_empty(cols[3]);
            let installed_bytes = parse_size_kb(cols[4]);
            let essential = cols[5].trim().eq_ignore_ascii_case("yes");
            let protected_flag = cols[6].trim().eq_ignore_ascii_case("yes");
            let maintainer = non_empty(cols[7]);
            let summary = non_empty(cols[8]);

            let prot_reason = lu_safety::is_protected_package(pkg, essential, protected_flag);

            apps.push(ApplicationRecord {
                id: AppId::new(InstallationMethod::AptDeb, InstallScope::System, &id_key),
                name: pkg.to_string(),
                icon: None,
                version,
                publisher: maintainer,
                description: summary,
                method: InstallationMethod::AptDeb,
                scope: InstallScope::System,
                executable_path: None,
                install_dir: None,
                package_id: Some(if arch.is_empty() || arch == "all" {
                    pkg.to_string()
                } else {
                    format!("{pkg}:{arch}")
                }),
                storage: StorageBreakdown {
                    installed_bytes_logical: installed_bytes,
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
                installation_source: Some("dpkg/apt".into()),
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "dpkg-query".into(),
                    detail: format!("Registered DEB package '{pkg}' (status: {status})"),
                }],
                is_protected: prot_reason.is_some(),
                protection_reason: prot_reason,
                last_scanned_at: now,
            });
        }
        Ok(apps)
    }

    fn owned_files(&self, app: &ApplicationRecord) -> Result<Vec<FileAssociation>> {
        let Some(pkg) = app.package_id.as_deref() else {
            return Ok(Vec::new());
        };
        let paths = Self::dpkg_list_files(pkg)?;
        let mut out = Vec::with_capacity(paths.len());
        for p in paths {
            let category = if p.extension().and_then(|e| e.to_str()) == Some("desktop") {
                FileCategory::DesktopEntry
            } else if p.starts_with("/usr/bin")
                || p.starts_with("/usr/sbin")
                || p.starts_with("/bin")
            {
                FileCategory::Binary
            } else if p.starts_with("/etc") {
                FileCategory::Configuration
            } else if p.starts_with("/usr/lib") || p.starts_with("/lib") {
                FileCategory::Library
            } else if p.starts_with("/usr/share/icons") || p.starts_with("/usr/share/pixmaps") {
                FileCategory::Icon
            } else {
                FileCategory::Other
            };
            out.push(FileAssociation {
                path: p,
                category,
                confidence: OwnershipConfidence::Verified,
                evidence: vec![EvidenceItem {
                    source: "dpkg-query -L".into(),
                    detail: format!("Package-manager registered file for '{pkg}'"),
                }],
                size_logical: None,
                size_allocated: None,
                managed_by_package_manager: true,
            });
        }
        Ok(out)
    }

    fn dependencies(&self, app: &ApplicationRecord) -> Result<DependencyReport> {
        let Some(pkg) = app.package_id.as_deref() else {
            return Ok(DependencyReport::default());
        };
        let rdeps = Self::dpkg_reverse_deps(pkg);
        let protection_reasons = app.protection_reason.clone().into_iter().collect();
        Ok(DependencyReport {
            direct_dependencies: Vec::new(),
            reverse_dependencies: rdeps,
            shared_runtimes: Vec::new(),
            is_essential: app.is_protected,
            protection_reasons,
        })
    }

    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let pkg = app
            .package_id
            .clone()
            .ok_or_else(|| CoreError::NotFound("Missing DEB package identifier".into()))?;
        lu_safety::validate_package_identifier(&pkg)?;

        let mut blocked = Vec::new();
        if let Some(reason) = &app.protection_reason {
            blocked.push(reason.clone());
        }

        let mut warnings = Vec::new();
        let deps = self.dependencies(app)?;
        if !deps.reverse_dependencies.is_empty() {
            warnings.push(format!(
                "{} installed package(s) depend on '{pkg}'",
                deps.reverse_dependencies.len()
            ));
        }

        let verb = match mode {
            UninstallMode::Normal => "remove",
            UninstallMode::Complete | UninstallMode::Force => "purge",
        };
        let mut ops = vec![PackageOperation {
            description: format!("apt-get {verb} {pkg}"),
            program: "apt-get".into(),
            args: vec![verb.into(), "-y".into(), "--".into(), pkg.clone()],
            requires_privilege: true,
        }];
        if matches!(mode, UninstallMode::Force) {
            ops.push(PackageOperation {
                description: format!(
                    "dpkg --remove --force-remove-reinstreq {pkg} (only if metadata broken)"
                ),
                program: "dpkg".into(),
                args: vec!["--configure".into(), "-a".into()],
                requires_privilege: true,
            });
        }

        // Simulation output (read-only) to catch dependency cascades.
        if let Ok(sim) = run_capture("apt-get", &["-s", verb, "--", &pkg]) {
            let text = String::from_utf8_lossy(&sim.stdout);
            for line in text.lines() {
                if line.starts_with("Remv ") {
                    let removed_pkg = line.split_whitespace().nth(1).unwrap_or("");
                    if let Some(reason) = lu_safety::is_protected_package(removed_pkg, false, false)
                    {
                        blocked.push(format!(
                            "Simulation would remove protected package: {reason}"
                        ));
                    }
                }
            }
        }

        Ok(RemovalPlan {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            method: self.method(),
            mode,
            package_operations: ops,
            files_to_remove: Vec::new(), // Managed by apt-get/dpkg, never raw unlink.
            files_requiring_review: Vec::new(),
            uncertain_files: Vec::new(),
            preserved_data: if matches!(mode, UninstallMode::Normal) {
                vec![PathBuf::from(format!(
                    "/etc/{pkg} (configuration preserved on normal remove)"
                ))]
            } else {
                Vec::new()
            },
            dependencies_affected: deps.reverse_dependencies,
            estimated_recoverable_bytes: app.storage.installed_bytes_logical.unwrap_or(0),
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
            "Live privileged APT execution is staged in Phase 2 via Polkit helper (use --dry-run in Phase 1)".into(),
        ))
    }

    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport> {
        let pkg = app.package_id.as_deref().unwrap_or("");
        let still_installed =
            run_capture("dpkg-query", &["-W", "-f=${db:Status-Abbrev}", "--", pkg])
                .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).starts_with("ii"))
                .unwrap_or(false);
        Ok(VerificationReport {
            app_id: app.id.clone(),
            package_still_installed: still_installed,
            remaining_verified_paths: Vec::new(),
            remaining_desktop_entries: Vec::new(),
            notes: vec![if still_installed {
                format!("DEB package '{pkg}' is still installed")
            } else {
                format!("DEB package '{pkg}' is no longer installed")
            }],
        })
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}
