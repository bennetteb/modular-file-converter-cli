// single file conversion. picks an external tool from the file extensions,
// runs it with plain array args (no shell), and only writes the final file
// once the tool exits cleanly.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::MFCCError;

// external tools we know how to drive for now
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Converter {
    Pandoc,
    Ffmpeg,
}

impl Converter {
    fn program(self) -> &'static str {
        match self {
            Converter::Pandoc => "pandoc",
            Converter::Ffmpeg => "ffmpeg",
        }
    }

    // both tools work out the format from the staging file extension, which is
    // why staging keeps the destination extension
    fn args(self, input: &Path, staging: &Path) -> Vec<PathBuf> {
        match self {
            Converter::Pandoc => {
                vec![input.to_path_buf(), PathBuf::from("-o"), staging.to_path_buf()]
            }
            Converter::Ffmpeg => vec![
                PathBuf::from("-loglevel"),
                PathBuf::from("error"),
                PathBuf::from("-y"),
                PathBuf::from("-i"),
                input.to_path_buf(),
                staging.to_path_buf(),
            ],
        }
    }
}

const DOCUMENT_EXTS: &[&str] = &[
    "md", "markdown", "html", "htm", "tex", "latex", "epub", "rst", "org", "docx", "odt",
];

const MEDIA_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "gif", "mp3", "wav", "flac", "m4a", "aac", "ogg", "opus",
];

// convert input into output, choosing the tool from the extensions. writes the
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

    let converter = select_converter(input, output)?;
    let staging = staging_path(output)?;

    match run(converter, input, &staging) {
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

// run the tool and wait, keeping stderr around for the error message
fn run(converter: Converter, input: &Path, staging: &Path) -> Result<(), MFCCError> {
    let output = Command::new(converter.program())
        .args(converter.args(input, staging))
        .output()
        .map_err(|err| MFCCError::ExecutionError {
            plugin: converter.program().to_string(),
            message: format!("failed to launch: {err}"),
        })?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    let detail = if detail.is_empty() { "no error output" } else { detail };
    Err(MFCCError::ExecutionError {
        plugin: converter.program().to_string(),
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

// document to document goes through pandoc, media to media through ffmpeg,
// anything else we don't handle yet
fn select_converter(input: &Path, output: &Path) -> Result<Converter, MFCCError> {
    let from = extension(input).unwrap_or_default();
    let to = extension(output).unwrap_or_default();

    if is_document(&from) && is_document(&to) {
        Ok(Converter::Pandoc)
    } else if is_media(&from) && is_media(&to) {
        Ok(Converter::Ffmpeg)
    } else {
        Err(MFCCError::PluginNotFound(format!(
            "no converter for '.{from}' -> '.{to}'"
        )))
    }
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(OsStr::to_str)
        .map(|ext| ext.to_ascii_lowercase())
}

fn is_document(ext: &str) -> bool {
    DOCUMENT_EXTS.contains(&ext)
}

fn is_media(ext: &str) -> bool {
    MEDIA_EXTS.contains(&ext)
}

// unique staging path next to the destination. keeping it on the same
// filesystem means the final rename is atomic instead of a copy.
fn staging_path(output: &Path) -> Result<PathBuf, MFCCError> {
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
    Ok(dir.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_pandoc_for_document_pairs() {
        let c = select_converter(Path::new("a.md"), Path::new("b.html")).unwrap();
        assert_eq!(c, Converter::Pandoc);
    }

    #[test]
    fn selects_ffmpeg_for_media_pairs() {
        let c = select_converter(Path::new("clip.mp4"), Path::new("clip.mp3")).unwrap();
        assert_eq!(c, Converter::Ffmpeg);
    }

    #[test]
    fn rejects_mixed_and_unknown_pairs() {
        assert!(select_converter(Path::new("a.md"), Path::new("b.mp3")).is_err());
        assert!(select_converter(Path::new("a.xyz"), Path::new("b.abc")).is_err());
    }

    #[test]
    fn staging_path_is_in_destination_directory() {
        let staging = staging_path(Path::new("/some/dir/out.html")).unwrap();
        assert_eq!(staging.parent().unwrap(), Path::new("/some/dir"));
        assert_eq!(staging.extension().unwrap(), "html");
    }

    #[test]
    fn staging_path_handles_bare_filename() {
        let staging = staging_path(Path::new("out.html")).unwrap();
        assert_eq!(staging.parent().unwrap(), Path::new("."));
    }
}
