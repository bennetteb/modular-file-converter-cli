// converter plugins. each plugin wraps one external tool, declares which
// conversions it can do, and builds the arguments for a job. the executor owns
// the shared run/stage logic and just routes to the right plugin.

use std::ffi::OsString;
use std::path::Path;

use crate::registry::ToolSpec;

pub mod ffmpeg;

pub trait Converter {
    // the external tool this plugin drives, and where to fetch it
    fn tool(&self) -> ToolSpec;

    // whether this plugin can convert from -> to (lowercased extensions)
    fn supports(&self, from: &str, to: &str) -> bool;

    // argument vector that reads input and writes staging
    fn build_args(&self, input: &Path, staging: &Path, from: &str, to: &str) -> Vec<OsString>;
}

// every registered plugin, checked in order
pub fn all() -> &'static [&'static dyn Converter] {
    &[&ffmpeg::Ffmpeg]
}

// first plugin that can handle the pair, if any
pub fn find(from: &str, to: &str) -> Option<&'static dyn Converter> {
    all().iter().copied().find(|p| p.supports(from, to))
}

// plugin whose tool matches the given name, for `plugin install`
pub fn by_name(name: &str) -> Option<&'static dyn Converter> {
    all().iter().copied().find(|p| p.tool().name == name)
}
