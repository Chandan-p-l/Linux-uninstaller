use crate::error::Result;
use crate::model::{
    AppId, ApplicationRecord, DependencyReport, ExecutionResult, FileAssociation,
    InstallationMethod, RemovalPlan, UninstallMode, VerificationReport,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone)]
pub enum AdapterAvailability {
    Available { detail: String },
    Unavailable { reason: String },
    NotImplemented { reason: String },
}

impl AdapterAvailability {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available { .. })
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveryContext {
    pub cancel: Arc<AtomicBool>,
    pub custom_dirs: Vec<PathBuf>,
    pub max_scan_depth: usize,
    pub include_hidden_desktop_entries: bool,
    pub scan_external_mounts: bool,
}

impl Default for DiscoveryContext {
    fn default() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            custom_dirs: Vec::new(),
            max_scan_depth: 4,
            include_hidden_desktop_entries: false,
            scan_external_mounts: true,
        }
    }
}

impl DiscoveryContext {
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Uniform interface implemented by every installation-method adapter.
pub trait PackageAdapter: Send + Sync {
    fn method(&self) -> InstallationMethod;
    fn name(&self) -> &'static str;
    fn is_available(&self) -> AdapterAvailability;
    fn discover(&self, ctx: &DiscoveryContext) -> Result<Vec<ApplicationRecord>>;
    fn inspect(&self, app: &ApplicationRecord) -> Result<ApplicationRecord> {
        Ok(app.clone())
    }
    fn owned_files(&self, app: &ApplicationRecord) -> Result<Vec<FileAssociation>>;
    fn dependencies(&self, app: &ApplicationRecord) -> Result<DependencyReport>;
    fn plan_removal(&self, app: &ApplicationRecord, mode: UninstallMode) -> Result<RemovalPlan>;
    fn uninstall(&self, plan: &RemovalPlan, dry_run: bool) -> Result<ExecutionResult>;
    fn verify_removal(&self, app: &ApplicationRecord) -> Result<VerificationReport>;
}

/// Convenience helper for looking up an adapter by AppId prefix.
pub fn method_for_app_id(id: &AppId) -> Option<InstallationMethod> {
    let prefix = id.as_str().split(':').next()?;
    match prefix {
        "apt" => Some(InstallationMethod::AptDeb),
        "flatpak-sys" => Some(InstallationMethod::FlatpakSystem),
        "flatpak-user" => Some(InstallationMethod::FlatpakUser),
        "snap" => Some(InstallationMethod::Snap),
        "appimage" => Some(InstallationMethod::AppImage),
        "rpm" => Some(InstallationMethod::RpmDnf),
        "pacman" => Some(InstallationMethod::PacmanAur),
        "manual" => Some(InstallationMethod::ManualArchive),
        "archive" => Some(InstallationMethod::TarZip),
        "script" => Some(InstallationMethod::ShellScript),
        "source" => Some(InstallationMethod::SourceCompiled),
        "wine" => Some(InstallationMethod::Wine),
        "pip" => Some(InstallationMethod::Pip),
        "pipx" => Some(InstallationMethod::Pipx),
        "npm" => Some(InstallationMethod::NpmGlobal),
        "cargo" => Some(InstallationMethod::Cargo),
        "external" => Some(InstallationMethod::ExternalStorage),
        "portable" => Some(InstallationMethod::Portable),
        "orphan-desktop" => Some(InstallationMethod::BrokenDesktopEntry),
        _ => None,
    }
}
