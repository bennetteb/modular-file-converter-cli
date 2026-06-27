// plugin tool provisioning. resolves the binary a plugin needs, downloading and
// installing it into an os native data directory when it isn't already present.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use sha2::{Digest, Sha256};

use crate::error::MFCCError;

pub mod archive;
pub mod crypto;
pub mod network;

pub use archive::Archive;

// where to get a tool's binary on one platform
pub struct Source {
    pub target: &'static str,
    pub url: &'static str,
    pub sha256: Option<&'static str>,
    pub approx_bytes: u64,
    // how the download is packaged
    pub archive: Archive,
}

// the binary a plugin depends on and where to fetch it
pub struct ToolSpec {
    // name used for `plugin install` and messages
    pub name: &'static str,
    // executable filename, looked up on PATH or installed under the data dir
    pub binary: &'static str,
    pub sources: &'static [Source],
}

// platform key matching the release asset naming
pub fn current_target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("darwin-arm64"),
        ("macos", "x86_64") => Some("darwin-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("windows", "x86_64") => Some("windows-x64"),
        _ => None,
    }
}

// ~/Library/Application Support/OmniConverter/plugins on macOS, the platform
// equivalent elsewhere
pub fn plugins_dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "OmniConverter").map(|d| d.data_dir().join("plugins"))
}

// the download source for the platform we're running on
pub fn source_for_current(spec: &ToolSpec) -> Option<&Source> {
    source_for_target(spec, current_target()?)
}

fn source_for_target<'a>(spec: &'a ToolSpec, target: &str) -> Option<&'a Source> {
    spec.sources.iter().find(|s| s.target == target)
}

// installed filename, with the windows extension where it applies
fn managed_filename(spec: &ToolSpec) -> String {
    if cfg!(windows) {
        format!("{}.exe", spec.binary)
    } else {
        spec.binary.to_string()
    }
}

fn managed_path(spec: &ToolSpec) -> Option<PathBuf> {
    Some(plugins_dir()?.join(managed_filename(spec)))
}

// is a program present on PATH
pub fn on_path(program: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| dir.join(program).is_file())
}

// a usable binary if one already exists, preferring a system install over our
// own managed copy. no download.
pub fn find_existing(spec: &ToolSpec) -> Option<PathBuf> {
    if on_path(spec.binary) {
        return Some(PathBuf::from(spec.binary));
    }
    let managed = managed_path(spec)?;
    managed.is_file().then_some(managed)
}

// download the tool for this platform, verify it, and install it into the data
// dir. returns the path to the installed binary.
pub fn download_install(spec: &ToolSpec) -> Result<PathBuf, MFCCError> {
    let src = source_for_current(spec).ok_or_else(|| {
        MFCCError::Download(format!(
            "no download available for {} on {}/{}",
            spec.name,
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    })?;

    let dir = plugins_dir()
        .ok_or_else(|| MFCCError::Download("could not locate a data directory".to_string()))?;
    std::fs::create_dir_all(&dir)?;

    let binary_name = managed_filename(spec);
    let final_path = dir.join(&binary_name);
    let download_tmp = dir.join(format!(".{}.part", spec.binary));

    // stream the download to a temp file, hashing as we go
    let mut response = network::get(src.url)?;
    let mut file = std::fs::File::create(&download_tmp)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = response
            .read(&mut buf)
            .map_err(|e| MFCCError::Download(e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
    }
    file.flush()?;
    drop(file);

    // the pinned hash covers the downloaded asset (archive or raw binary)
    if let Some(expected) = src.sha256 {
        let actual = crypto::hex(hasher);
        if !crypto::matches(&actual, expected) {
            let _ = std::fs::remove_file(&download_tmp);
            return Err(MFCCError::Checksum {
                tool: spec.name.to_string(),
                expected: expected.to_string(),
                actual,
            });
        }
    }

    match src.archive {
        Archive::Raw => {
            set_executable(&download_tmp)?;
            std::fs::rename(&download_tmp, &final_path)?;
        }
        kind => {
            let extracted = dir.join(format!(".{}.bin", spec.binary));
            if let Err(err) = archive::extract_binary(&download_tmp, kind, &binary_name, &extracted) {
                let _ = std::fs::remove_file(&download_tmp);
                let _ = std::fs::remove_file(&extracted);
                return Err(err);
            }
            let _ = std::fs::remove_file(&download_tmp);
            set_executable(&extracted)?;
            std::fs::rename(&extracted, &final_path)?;
        }
    }

    Ok(final_path)
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), MFCCError> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), MFCCError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: ToolSpec = ToolSpec {
        name: "demo",
        binary: "demo",
        sources: &[
            Source { target: "darwin-arm64", url: "u1", sha256: Some("aa"), approx_bytes: 1, archive: Archive::Raw },
            Source { target: "linux-x64", url: "u2", sha256: None, approx_bytes: 2, archive: Archive::Raw },
        ],
    };

    #[test]
    fn current_target_is_known_on_this_host() {
        assert!(current_target().is_some());
    }

    #[test]
    fn source_lookup_matches_target() {
        assert_eq!(source_for_target(&SPEC, "linux-x64").unwrap().url, "u2");
        assert!(source_for_target(&SPEC, "solaris-sparc").is_none());
    }

    #[test]
    fn on_path_finds_a_real_binary() {
        // the shell is on PATH in any test environment we care about
        assert!(on_path("sh"));
        assert!(!on_path("omni-definitely-not-a-real-binary"));
    }
}
