use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// Deterministic, namespaced identifier for a discovered application.
/// Format: `<method>:<scope>:<key>` so apps installed via different methods remain distinct.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AppId(pub String);

impl AppId {
    pub fn new(method: InstallationMethod, scope: InstallScope, key: &str) -> Self {
        let sanitized = key
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | '@' | '/') {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();
        Self(format!(
            "{}:{}:{}",
            method.slug(),
            scope.slug(),
            sanitized.trim_matches('/')
        ))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallationMethod {
    AptDeb,
    FlatpakSystem,
    FlatpakUser,
    Snap,
    AppImage,
    RpmDnf,
    PacmanAur,
    ManualArchive,
    TarZip,
    ShellScript,
    SourceCompiled,
    Wine,
    Pip,
    Pipx,
    NpmGlobal,
    Cargo,
    ExternalStorage,
    Portable,
    BrokenDesktopEntry,
}

impl InstallationMethod {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::AptDeb => "apt",
            Self::FlatpakSystem => "flatpak-sys",
            Self::FlatpakUser => "flatpak-user",
            Self::Snap => "snap",
            Self::AppImage => "appimage",
            Self::RpmDnf => "rpm",
            Self::PacmanAur => "pacman",
            Self::ManualArchive => "manual",
            Self::TarZip => "archive",
            Self::ShellScript => "script",
            Self::SourceCompiled => "source",
            Self::Wine => "wine",
            Self::Pip => "pip",
            Self::Pipx => "pipx",
            Self::NpmGlobal => "npm",
            Self::Cargo => "cargo",
            Self::ExternalStorage => "external",
            Self::Portable => "portable",
            Self::BrokenDesktopEntry => "orphan-desktop",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::AptDeb => "APT / DEB",
            Self::FlatpakSystem => "Flatpak (System)",
            Self::FlatpakUser => "Flatpak (User)",
            Self::Snap => "Snap",
            Self::AppImage => "AppImage",
            Self::RpmDnf => "RPM / DNF",
            Self::PacmanAur => "Pacman / AUR",
            Self::ManualArchive => "Manual / /opt",
            Self::TarZip => "Archive (tar/zip)",
            Self::ShellScript => "Shell Script",
            Self::SourceCompiled => "Source Compiled",
            Self::Wine => "Wine",
            Self::Pip => "Python pip",
            Self::Pipx => "Python pipx",
            Self::NpmGlobal => "NPM Global",
            Self::Cargo => "Cargo",
            Self::ExternalStorage => "External Storage",
            Self::Portable => "Portable",
            Self::BrokenDesktopEntry => "Broken Desktop Entry",
        }
    }
}

impl fmt::Display for InstallationMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallScope {
    User,
    System,
    External,
    Unknown,
}

impl InstallScope {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::System => "system",
            Self::External => "external",
            Self::Unknown => "unknown",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::User => "User",
            Self::System => "System",
            Self::External => "External",
            Self::Unknown => "Unknown",
        }
    }
}

impl fmt::Display for InstallScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnershipConfidence {
    Uncertain,
    Probable,
    Verified,
}

impl OwnershipConfidence {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Verified => "Verified",
            Self::Probable => "Probable",
            Self::Uncertain => "Uncertain",
        }
    }

    pub fn auto_selectable(&self) -> bool {
        matches!(self, Self::Verified)
    }
}

impl fmt::Display for OwnershipConfidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileCategory {
    Binary,
    Library,
    InstallRoot,
    DesktopEntry,
    Icon,
    Configuration,
    Cache,
    AppData,
    Log,
    Autostart,
    Service,
    Temp,
    Symlink,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub source: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAssociation {
    pub path: PathBuf,
    pub category: FileCategory,
    pub confidence: OwnershipConfidence,
    pub evidence: Vec<EvidenceItem>,
    pub size_logical: Option<u64>,
    pub size_allocated: Option<u64>,
    pub managed_by_package_manager: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageBreakdown {
    pub installed_bytes_logical: Option<u64>,
    pub installed_bytes_allocated: Option<u64>,
    pub config_bytes: Option<u64>,
    pub cache_bytes: Option<u64>,
    pub data_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessRef {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceRef {
    pub unit_name: String,
    pub scope: InstallScope,
    pub active_state: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DependencyReport {
    pub direct_dependencies: Vec<String>,
    pub reverse_dependencies: Vec<String>,
    pub shared_runtimes: Vec<String>,
    pub is_essential: bool,
    pub protection_reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplicationRecord {
    pub id: AppId,
    pub name: String,
    pub icon: Option<String>,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
    pub method: InstallationMethod,
    pub scope: InstallScope,
    pub executable_path: Option<PathBuf>,
    pub install_dir: Option<PathBuf>,
    pub package_id: Option<String>,
    pub storage: StorageBreakdown,
    pub install_date: Option<DateTime<Utc>>,
    pub services: Vec<ServiceRef>,
    pub processes: Vec<ProcessRef>,
    pub desktop_entries: Vec<PathBuf>,
    pub dependencies: Vec<String>,
    pub installation_source: Option<String>,
    pub confidence: OwnershipConfidence,
    pub evidence: Vec<EvidenceItem>,
    pub is_protected: bool,
    pub protection_reason: Option<String>,
    pub last_scanned_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UninstallMode {
    Normal,
    Complete,
    Force,
}

impl fmt::Display for UninstallMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Normal => f.write_str("Normal"),
            Self::Complete => f.write_str("Complete"),
            Self::Force => f.write_str("Force"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageOperation {
    pub description: String,
    pub program: String,
    pub args: Vec<String>,
    pub requires_privilege: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemovalPlan {
    pub app_id: AppId,
    pub app_name: String,
    pub method: InstallationMethod,
    pub mode: UninstallMode,
    pub package_operations: Vec<PackageOperation>,
    pub files_to_remove: Vec<FileAssociation>,
    pub files_requiring_review: Vec<FileAssociation>,
    pub uncertain_files: Vec<FileAssociation>,
    pub preserved_data: Vec<PathBuf>,
    pub dependencies_affected: Vec<String>,
    pub estimated_recoverable_bytes: u64,
    pub warnings: Vec<String>,
    pub safety_blocked_reasons: Vec<String>,
    pub requires_privilege: bool,
    pub generated_at: DateTime<Utc>,
}

impl RemovalPlan {
    pub fn is_blocked(&self) -> bool {
        !self.safety_blocked_reasons.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionResult {
    pub app_id: AppId,
    pub mode: UninstallMode,
    pub dry_run: bool,
    pub succeeded: bool,
    pub removed_paths: Vec<PathBuf>,
    pub skipped_paths: Vec<PathBuf>,
    pub freed_bytes: u64,
    pub messages: Vec<String>,
    pub errors: Vec<String>,
    pub executed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub app_id: AppId,
    pub package_still_installed: bool,
    pub remaining_verified_paths: Vec<PathBuf>,
    pub remaining_desktop_entries: Vec<PathBuf>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResidualItem {
    pub id: String,
    pub kind: ResidualKind,
    pub path: Option<PathBuf>,
    pub identifier: String,
    pub description: String,
    pub confidence: OwnershipConfidence,
    pub size_bytes: Option<u64>,
    pub evidence: Vec<EvidenceItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidualKind {
    OrphanedDesktopEntry,
    BrokenSymlink,
    DpkgResidualConfig,
    UnusedFlatpakRuntime,
    LeftoverConfigDir,
    LeftoverCacheDir,
    BrokenAutostart,
}

impl fmt::Display for ResidualKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OrphanedDesktopEntry => f.write_str("Orphaned Desktop Entry"),
            Self::BrokenSymlink => f.write_str("Broken Symlink"),
            Self::DpkgResidualConfig => f.write_str("DEB Residual Config"),
            Self::UnusedFlatpakRuntime => f.write_str("Unused Flatpak Runtime"),
            Self::LeftoverConfigDir => f.write_str("Leftover Config"),
            Self::LeftoverCacheDir => f.write_str("Leftover Cache"),
            Self::BrokenAutostart => f.write_str("Broken Autostart"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub app_id: String,
    pub app_name: String,
    pub method: String,
    pub mode: String,
    pub status: String,
    pub freed_bytes: u64,
    pub summary: String,
    pub executed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub id: String,
    pub app_id: String,
    pub backup_path: PathBuf,
    pub manifest_path: PathBuf,
    pub size_bytes: u64,
    pub contains_data_only: bool,
    pub created_at: DateTime<Utc>,
}
