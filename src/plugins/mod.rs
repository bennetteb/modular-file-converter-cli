// converter plugins. each plugin wraps one or more external tools, declares
// which conversions it can do, and builds the arguments for a job. the executor
// owns the shared run/stage logic and just routes to the right plugin.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::registry::ToolSpec;

pub mod ffmpeg;
pub mod pandoc;

// resolved paths of a job's extra tools, keyed by tool name
#[derive(Debug, Default)]
pub struct Deps {
    paths: HashMap<&'static str, PathBuf>,
}

impl Deps {
    pub fn insert(&mut self, name: &'static str, path: PathBuf) {
        self.paths.insert(name, path);
    }

    pub fn path(&self, name: &str) -> Option<&Path> {
        self.paths.get(name).map(PathBuf::as_path)
    }
}

pub trait Converter {
    // the tool this plugin runs, and where to fetch it
    fn tool(&self) -> ToolSpec;

    // extra tools this specific job needs on top of the primary one
    fn dependencies(&self, _from: &str, _to: &str) -> Vec<ToolSpec> {
        Vec::new()
    }

    // whether this plugin can convert from -> to (lowercased extensions)
    fn supports(&self, from: &str, to: &str) -> bool;

    // argument vector that reads input and writes staging. `deps` holds the
    // resolved paths of anything dependencies() asked for.
    fn build_args(
        &self,
        input: &Path,
        staging: &Path,
        from: &str,
        to: &str,
        deps: &Deps,
    ) -> Vec<OsString>;
}

// every registered plugin, checked in order
pub fn all() -> &'static [&'static dyn Converter] {
    &[&ffmpeg::Ffmpeg, &pandoc::Pandoc]
}

// first plugin that can handle the pair, if any
pub fn find(from: &str, to: &str) -> Option<&'static dyn Converter> {
    all().iter().copied().find(|p| p.supports(from, to))
}

// plugin whose tool matches the given name, for `plugin install`
pub fn by_name(name: &str) -> Option<&'static dyn Converter> {
    all().iter().copied().find(|p| p.tool().name == name)
}
