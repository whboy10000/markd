//! Vendor compatibility configuration; `markd-ai-config` owns it.

pub(crate) use markd_ai_config::compat::INSTRUCTION_FILENAMES;
pub use markd_ai_config::compat::{
    COMPAT_CELLS, CompatCell, CompatConfig, CompatConfigToml, CompatRemoteKey, CompatSurface,
    CompatVendor, VendorCompat, VendorCompatToml,
};
