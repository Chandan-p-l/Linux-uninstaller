pub mod desktop;
pub mod error;
pub mod model;
pub mod traits;
pub mod xdg;

pub use desktop::{DesktopEntry, parse_desktop_file, parse_desktop_str, parse_exec_tokens};
pub use error::{CoreError, Result};
pub use model::*;
pub use traits::{AdapterAvailability, DiscoveryContext, PackageAdapter};
pub use xdg::XdgPaths;
