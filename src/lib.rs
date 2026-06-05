// library root. exposes each subsystem as a module so main and any future gui
// only depend on the top level modules.

pub mod error;
pub mod executor;
pub mod plugins;
pub mod registry;

pub use error::MFCCError;
