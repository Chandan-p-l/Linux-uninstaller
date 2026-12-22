pub mod apt;
pub mod devtools;
pub mod flatpak;
pub mod manual;
pub mod snap;
pub mod util;

pub use apt::AptDebAdapter;
pub use devtools::{
    CargoAdapter, NpmGlobalAdapter, PacmanStubAdapter, PipAdapter, PipxStubAdapter, RpmStubAdapter,
};
pub use flatpak::FlatpakAdapter;
pub use manual::{AppImageAdapter, ManualOptAdapter, OrphanDesktopAdapter};
pub use snap::SnapAdapter;

use lu_core::{InstallScope, PackageAdapter};

/// Constructs the full registry of Phase 1 adapters.
pub fn default_adapters() -> Vec<Box<dyn PackageAdapter>> {
    vec![
        Box::new(AptDebAdapter),
        Box::new(FlatpakAdapter::new(InstallScope::System)),
        Box::new(FlatpakAdapter::new(InstallScope::User)),
        Box::new(SnapAdapter),
        Box::new(AppImageAdapter),
        Box::new(ManualOptAdapter),
        Box::new(CargoAdapter),
        Box::new(NpmGlobalAdapter),
        Box::new(PipAdapter),
        Box::new(OrphanDesktopAdapter),
        Box::new(RpmStubAdapter),
        Box::new(PacmanStubAdapter),
        Box::new(PipxStubAdapter),
    ]
}
