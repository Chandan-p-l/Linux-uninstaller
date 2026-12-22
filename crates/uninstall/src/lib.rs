use lu_core::{
    ApplicationRecord, CoreError, ExecutionResult, OwnershipConfidence, RemovalPlan, Result,
    UninstallMode, XdgPaths,
};
use lu_discovery::DiscoveryEngine;

pub struct UninstallEngine {
    discovery: DiscoveryEngine,
}

impl Default for UninstallEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl UninstallEngine {
    pub fn new() -> Self {
        Self {
            discovery: DiscoveryEngine::new(),
        }
    }

    /// Generates an evidence-based removal plan using the matching adapter plus the
    /// ownership engine for XDG residual discovery.
    pub fn plan(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan> {
        let adapter = self
            .discovery
            .adapter_for(app.method)
            .ok_or_else(|| CoreError::NotImplemented(app.method.display_name().into()))?;

        let mut plan = adapter.plan_removal(app, mode)?;

        // Enrich Complete/Force plans with XDG config/cache/data associations.
        let xdg = XdgPaths::detect();
        let xdg_assocs = lu_ownership::find_xdg_associations(app, &xdg);
        for assoc in xdg_assocs {
            match mode {
                UninstallMode::Normal => {
                    plan.preserved_data.push(assoc.path);
                }
                UninstallMode::Complete | UninstallMode::Force => {
                    if assoc.confidence == OwnershipConfidence::Verified {
                        if let Some(sz) = assoc.size_logical {
                            plan.estimated_recoverable_bytes =
                                plan.estimated_recoverable_bytes.saturating_add(sz);
                        }
                        plan.files_to_remove.push(assoc);
                    } else if assoc.confidence == OwnershipConfidence::Probable {
                        plan.files_requiring_review.push(assoc);
                    } else {
                        plan.uncertain_files.push(assoc);
                    }
                }
            }
        }

        if lu_safety::is_dpkg_locked() && matches!(app.method, lu_core::InstallationMethod::AptDeb)
        {
            plan.warnings
                .push("dpkg/apt lock currently appears held by another process".into());
        }

        Ok(plan)
    }

    pub fn execute(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult> {
        let adapter = self
            .discovery
            .adapter_for(plan.method)
            .ok_or_else(|| CoreError::NotImplemented(plan.method.display_name().into()))?;
        adapter.uninstall(plan, dry_run)
    }
}
