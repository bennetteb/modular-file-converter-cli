// pandoc plugin. document conversion. pandoc reads the source format from the
// input extension and the target from the output extension, so most of the work
// is choosing good defaults per target: standalone self contained html, plain
// text, and a pdf engine. pandoc has no built in pdf writer, so pdf output pulls
// in tectonic as a dependency and drives it with --pdf-engine.

use std::ffi::OsString;
use std::path::Path;

use super::{Converter, Deps};
use crate::registry::{Archive, Source, ToolSpec};

// formats pandoc can read
const INPUT_EXTS: &[&str] = &[
    "md", "markdown", "html", "htm", "tex", "latex", "epub", "rst", "org", "docx", "odt",
];

// formats pandoc can write. pdf and txt are write only.
const OUTPUT_EXTS: &[&str] = &[
    "md", "markdown", "html", "htm", "tex", "latex", "epub", "rst", "org", "docx", "odt", "pdf",
    "txt",
];

const PANDOC_SOURCES: &[Source] = &[
    Source {
        target: "darwin-arm64",
        url: "https://github.com/jgm/pandoc/releases/download/3.10/pandoc-3.10-arm64-macOS.zip",
        sha256: Some("d9cad01d96ae774a0dc8c8c45bb1ad3e4c5ff2cc2e24f45958f5f9b7974aee34"),
        approx_bytes: 41_511_397,
        archive: Archive::Zip,
    },
    Source {
        target: "darwin-x64",
        url: "https://github.com/jgm/pandoc/releases/download/3.10/pandoc-3.10-x86_64-macOS.zip",
        sha256: None,
        approx_bytes: 42_000_000,
        archive: Archive::Zip,
    },
    Source {
        target: "linux-x64",
        url: "https://github.com/jgm/pandoc/releases/download/3.10/pandoc-3.10-linux-amd64.tar.gz",
        sha256: None,
        approx_bytes: 30_000_000,
        archive: Archive::TarGz,
    },
    Source {
        target: "windows-x64",
        url: "https://github.com/jgm/pandoc/releases/download/3.10/pandoc-3.10-windows-x86_64.zip",
        sha256: None,
        approx_bytes: 40_000_000,
        archive: Archive::Zip,
    },
];

// tectonic is a self contained latex engine, one binary per archive
const TECTONIC_SOURCES: &[Source] = &[
    Source {
        target: "darwin-arm64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.16.9/tectonic-0.16.9-aarch64-apple-darwin.tar.gz",
        sha256: Some("edb67c61aba768289f6da441c9e6f523cfaff4f8b2a5708523ef29c543f8e88e"),
        approx_bytes: 20_590_132,
        archive: Archive::TarGz,
    },
    Source {
        target: "linux-x64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.16.9/tectonic-0.16.9-x86_64-unknown-linux-gnu.tar.gz",
        sha256: None,
        approx_bytes: 22_000_000,
        archive: Archive::TarGz,
    },
    Source {
        target: "windows-x64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.16.9/tectonic-0.16.9-x86_64-pc-windows-msvc.zip",
        sha256: None,
        approx_bytes: 22_000_000,
        archive: Archive::Zip,
    },
];

const TECTONIC: ToolSpec = ToolSpec {
    name: "tectonic",
    binary: "tectonic",
    sources: TECTONIC_SOURCES,
};

pub struct Pandoc;

impl Converter for Pandoc {
    fn tool(&self) -> ToolSpec {
        ToolSpec { name: "pandoc", binary: "pandoc", sources: PANDOC_SOURCES }
    }

    fn dependencies(&self, _from: &str, to: &str) -> Vec<ToolSpec> {
        // only pdf output needs a separate engine
        if to == "pdf" {
            vec![TECTONIC]
        } else {
            Vec::new()
        }
    }

    fn supports(&self, from: &str, to: &str) -> bool {
        INPUT_EXTS.contains(&from) && OUTPUT_EXTS.contains(&to)
    }

    fn build_args(
        &self,
        input: &Path,
        staging: &Path,
        _from: &str,
        to: &str,
        deps: &Deps,
    ) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec![input.into()];
        args.extend(target_args(to, deps));
        args.push("-o".into());
        args.push(staging.into());
        args
    }
}

// options that shape the output for a given target format
fn target_args(to: &str, deps: &Deps) -> Vec<OsString> {
    match to {
        "pdf" => deps
            .path("tectonic")
            .map(|engine| vec![OsString::from(format!("--pdf-engine={}", engine.display()))])
            .unwrap_or_default(),
        // a complete page with its styles and images inlined, not a fragment
        "html" | "htm" => vec!["--standalone".into(), "--embed-resources".into()],
        "tex" | "latex" => vec!["--standalone".into()],
        // .txt isn't a format pandoc recognises by extension, so say so
        "txt" => vec!["-t".into(), "plain".into()],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn supports_reads_input_writes_output() {
        let p = Pandoc;
        assert!(p.supports("md", "html"));
        assert!(p.supports("md", "pdf"));
        assert!(p.supports("html", "docx"));
        assert!(p.supports("md", "txt"));

        assert!(!p.supports("pdf", "md"));
        assert!(!p.supports("md", "mp3"));
        assert!(!p.supports("mp4", "html"));
    }

    #[test]
    fn only_pdf_pulls_in_tectonic() {
        let p = Pandoc;
        let pdf = p.dependencies("md", "pdf");
        assert_eq!(pdf.len(), 1);
        assert_eq!(pdf[0].name, "tectonic");
        assert!(p.dependencies("md", "html").is_empty());
    }

    #[test]
    fn pdf_uses_the_resolved_engine_path() {
        let mut deps = Deps::default();
        deps.insert("tectonic", std::path::PathBuf::from("/opt/tectonic"));
        let a = strings(target_args("pdf", &deps));
        assert_eq!(a, vec!["--pdf-engine=/opt/tectonic"]);
    }

    #[test]
    fn html_target_is_standalone_and_self_contained() {
        let a = strings(target_args("html", &Deps::default()));
        assert!(a.iter().any(|t| t == "--standalone"), "{a:?}");
        assert!(a.iter().any(|t| t == "--embed-resources"), "{a:?}");
    }

    #[test]
    fn txt_target_forces_plain() {
        assert_eq!(strings(target_args("txt", &Deps::default())), vec!["-t", "plain"]);
    }

    #[test]
    fn build_args_puts_input_first_and_output_last() {
        let a = strings(Pandoc.build_args(
            Path::new("in.md"),
            Path::new("out.docx"),
            "md",
            "docx",
            &Deps::default(),
        ));
        assert_eq!(a.first().unwrap(), "in.md");
        let o = a.iter().position(|t| t == "-o").unwrap();
        assert_eq!(a[o + 1], "out.docx");
        assert_eq!(o + 1, a.len() - 1);
    }
}
