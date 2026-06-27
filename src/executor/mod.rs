// single file conversion. finds a plugin that handles the extension pair, runs
// it with plain array args (no shell), and only writes the final file once the
// tool exits cleanly.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::MFCCError;
use crate::plugins;
use crate::registry::{self, Source, ToolSpec};

// convert input into output, picking a plugin from the extensions. writes the
// destination atomically on success and cleans up the staging file on failure.
pub fn convert(input: &str, output: &str) -> Result<(), MFCCError> {
    let input = Path::new(input);
    let output = Path::new(output);

    if !input.exists() {
        return Err(MFCCError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("input file not found: {}", input.display()),
        )));
    }

    let from = extension(input).unwrap_or_default();
    let to = extension(output).unwrap_or_default();

    let plugin = plugins::find(&from, &to).ok_or_else(|| {
        MFCCError::PluginNotFound(format!("no converter for '.{from}' -> '.{to}'"))
    })?;

    let spec = plugin.tool();
    let program = resolve_tool(&spec)?;

    // resolve any extra tools this job needs (e.g. a pdf engine)
    let mut deps = plugins::Deps::default();
    for dep in plugin.dependencies(&from, &to) {
        let path = resolve_tool(&dep)?;
        deps.insert(dep.name, path);
    }

    let staging = staging_path(output);
    let args = plugin.build_args(input, &staging, &from, &to, &deps);

    match run(&program, spec.name, args) {
        Ok(()) => {
            std::fs::rename(&staging, output)?;
            Ok(())
        }
        Err(err) => {
            let _ = std::fs::remove_file(&staging);
            Err(err)
        }
    }
}

// find the tool's binary, offering to download it if it isn't installed
fn resolve_tool(spec: &ToolSpec) -> Result<PathBuf, MFCCError> {
    if let Some(path) = registry::find_existing(spec) {
        return Ok(path);
    }

    let src = registry::source_for_current(spec).ok_or_else(|| {
        MFCCError::PluginNotFound(format!(
            "{} is not installed and no download is available for this platform",
            spec.name
        ))
    })?;

    if !confirm_download(spec.name, src)? {
        return Err(MFCCError::PluginNotFound(format!(
            "{} is required. run: omni plugin install {}",
            spec.name, spec.name
        )));
    }

    eprintln!("downloading {}...", spec.name);
    let path = registry::download_install(spec)?;
    eprintln!("installed {} to {}", spec.name, path.display());
    Ok(path)
}

// ask before pulling down a large binary. never blocks a non interactive run.
fn confirm_download(name: &str, src: &Source) -> Result<bool, MFCCError> {
    use std::io::{IsTerminal, Write};

    let mb = src.approx_bytes as f64 / 1_000_000.0;

    if !std::io::stdin().is_terminal() {
        eprintln!("{name} is not installed (~{mb:.0} MB). run: omni plugin install {name}");
        return Ok(false);
    }

    eprint!("{name} is not installed (~{mb:.0} MB). download now? [y/N] ");
    std::io::stderr().flush().ok();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes"))
}

// run the tool and wait, keeping stderr around for the error message
fn run(program: &Path, label: &str, args: Vec<OsString>) -> Result<(), MFCCError> {
    let output = Command::new(program)
        .args(&args)
        .output()
        .map_err(|err| MFCCError::ExecutionError {
            plugin: label.to_string(),
            message: format!("failed to launch: {err}"),
        })?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    let detail = if detail.is_empty() { "no error output" } else { detail };
    Err(MFCCError::ExecutionError {
        plugin: label.to_string(),
        message: format!(
            "exited with {}: {detail}",
            output
                .status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".to_string())
        ),
    })
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(OsStr::to_str)
        .map(|ext| ext.to_ascii_lowercase())
}

// unique staging path next to the destination. keeping it on the same
// filesystem means the final rename is atomic instead of a copy.
fn staging_path(output: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let dir = output.parent().filter(|p| !p.as_os_str().is_empty());
    let dir = dir.map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));

    let ext = extension(output).unwrap_or_else(|| "tmp".to_string());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);

    let name = format!(".omni_staging_{}_{}_{}.{}", std::process::id(), nanos, seq, ext);
    dir.join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_media_to_ffmpeg() {
        let from = extension(Path::new("clip.mp4")).unwrap();
        let to = extension(Path::new("clip.mp3")).unwrap();
        let plugin = plugins::find(&from, &to).unwrap();
        assert_eq!(plugin.tool().name, "ffmpeg");
    }

    #[test]
    fn unknown_pair_has_no_plugin() {
        let from = extension(Path::new("a.md")).unwrap();
        let to = extension(Path::new("b.mp3")).unwrap();
        assert!(plugins::find(&from, &to).is_none());
    }

    #[test]
    fn staging_path_is_in_destination_directory() {
        let staging = staging_path(Path::new("/some/dir/out.html"));
        assert_eq!(staging.parent().unwrap(), Path::new("/some/dir"));
        assert_eq!(staging.extension().unwrap(), "html");
    }

    #[test]
    fn staging_path_handles_bare_filename() {
        let staging = staging_path(Path::new("out.html"));
        assert_eq!(staging.parent().unwrap(), Path::new("."));
    }
}
