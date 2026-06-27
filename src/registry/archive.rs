// pulling a single binary out of a downloaded archive. some tools ship as
// zip/tar.gz rather than a bare binary.

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::Path;

use crate::error::MFCCError;

// how a source is packaged
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    // the download is the binary itself
    Raw,
    Zip,
    TarGz,
}

// extract the file named `binary` from `archive_path` and write it to `dest`.
// entries are matched by basename so we don't depend on the archive's internal
// folder layout. we only ever write to the caller controlled `dest`, never to a
// path taken from the archive, so there is no zip-slip exposure here.
pub fn extract_binary(
    archive_path: &Path,
    kind: Archive,
    binary: &str,
    dest: &Path,
) -> Result<(), MFCCError> {
    match kind {
        Archive::Raw => Err(MFCCError::Download(
            "raw source has no archive to extract".to_string(),
        )),
        Archive::Zip => extract_zip(archive_path, binary, dest),
        Archive::TarGz => extract_targz(archive_path, binary, dest),
    }
}

fn extract_zip(archive_path: &Path, binary: &str, dest: &Path) -> Result<(), MFCCError> {
    let file = File::open(archive_path)?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| MFCCError::Download(format!("zip: {e}")))?;

    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| MFCCError::Download(format!("zip: {e}")))?;
        if entry.is_file() && basename_is(entry.name(), binary) {
            let mut out = File::create(dest)?;
            io::copy(&mut entry, &mut out)?;
            return Ok(());
        }
    }
    Err(missing(binary))
}

fn extract_targz(archive_path: &Path, binary: &str, dest: &Path) -> Result<(), MFCCError> {
    let file = File::open(archive_path)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);

    let entries = tar
        .entries()
        .map_err(|e| MFCCError::Download(format!("tar: {e}")))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| MFCCError::Download(format!("tar: {e}")))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| MFCCError::Download(format!("tar: {e}")))?;
        let matched = path
            .file_name()
            .map(|n| n == OsStr::new(binary))
            .unwrap_or(false);
        if matched {
            let mut out = File::create(dest)?;
            io::copy(&mut entry, &mut out)?;
            return Ok(());
        }
    }
    Err(missing(binary))
}

fn basename_is(entry_name: &str, binary: &str) -> bool {
    Path::new(entry_name)
        .file_name()
        .map(|n| n == OsStr::new(binary))
        .unwrap_or(false)
}

fn missing(binary: &str) -> MFCCError {
    MFCCError::Download(format!("'{binary}' not found in archive"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("omni-arc-{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn extracts_named_member_from_zip() {
        let archive = tmp("a.zip");
        {
            let file = File::create(&archive).unwrap();
            let mut w = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            w.start_file("pkg/bin/mybin", opts).unwrap();
            w.write_all(b"zip-payload").unwrap();
            // a decoy that should not match
            w.start_file("pkg/bin/other", opts).unwrap();
            w.write_all(b"nope").unwrap();
            w.finish().unwrap();
        }
        let dest = tmp("out-zip");
        extract_binary(&archive, Archive::Zip, "mybin", &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"zip-payload");
    }

    #[test]
    fn extracts_named_member_from_targz() {
        let archive = tmp("a.tgz");
        {
            let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            let mut b = tar::Builder::new(enc);
            let data = b"tar-payload";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            b.append_data(&mut header, "pkg/tecbin", &data[..]).unwrap();
            let enc = b.into_inner().unwrap();
            let bytes = enc.finish().unwrap();
            File::create(&archive).unwrap().write_all(&bytes).unwrap();
        }
        let dest = tmp("out-tar");
        extract_binary(&archive, Archive::TarGz, "tecbin", &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"tar-payload");
    }

    #[test]
    fn missing_member_is_an_error() {
        let archive = tmp("b.zip");
        {
            let file = File::create(&archive).unwrap();
            let mut w = zip::ZipWriter::new(file);
            w.start_file("something-else", zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"x").unwrap();
            w.finish().unwrap();
        }
        let dest = tmp("out-missing");
        assert!(extract_binary(&archive, Archive::Zip, "mybin", &dest).is_err());
    }
}
