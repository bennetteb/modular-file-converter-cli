// ffmpeg plugin. handles video<->video, video->audio, audio<->audio and
// video->gif with quality defaults picked per target format.

use std::ffi::OsString;
use std::path::Path;

use super::{Converter, Deps};
use crate::registry::{Archive, Source, ToolSpec};

const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus"];

// static ffmpeg builds from descriptinc/ffmpeg-ffprobe-static, pinned to a
// release tag. only the platform we can build and verify here carries a hash;
// the rest fall back to https until their checksums are recorded.
const SOURCES: &[Source] = &[
    Source {
        target: "darwin-arm64",
        url: "https://github.com/descriptinc/ffmpeg-ffprobe-static/releases/download/b6.1.2-rc.1/ffmpeg-darwin-arm64",
        sha256: Some("9f865039102a1139c7057d7f21ddaacd106d602fa3af1f99b70f43d520439b8c"),
        approx_bytes: 47_078_120,
        archive: Archive::Raw,
    },
    Source {
        target: "darwin-x64",
        url: "https://github.com/descriptinc/ffmpeg-ffprobe-static/releases/download/b6.1.2-rc.1/ffmpeg-darwin-x64",
        sha256: None,
        approx_bytes: 78_000_000,
        archive: Archive::Raw,
    },
    Source {
        target: "linux-x64",
        url: "https://github.com/descriptinc/ffmpeg-ffprobe-static/releases/download/b6.1.2-rc.1/ffmpeg-linux-x64",
        sha256: None,
        approx_bytes: 128_513_072,
        archive: Archive::Raw,
    },
    Source {
        target: "windows-x64",
        url: "https://github.com/descriptinc/ffmpeg-ffprobe-static/releases/download/b6.1.2-rc.1/ffmpeg-win32-x64",
        sha256: None,
        approx_bytes: 126_518_784,
        archive: Archive::Raw,
    },
];

pub struct Ffmpeg;

impl Converter for Ffmpeg {
    fn tool(&self) -> ToolSpec {
        ToolSpec { name: "ffmpeg", binary: "ffmpeg", sources: SOURCES }
    }

    fn supports(&self, from: &str, to: &str) -> bool {
        if is_video(from) {
            // video can go to video, audio, or a gif
            is_video(to) || is_audio(to) || to == "gif"
        } else if is_audio(from) {
            is_audio(to)
        } else {
            false
        }
    }

    fn build_args(&self, input: &Path, staging: &Path, from: &str, to: &str, _deps: &Deps) -> Vec<OsString> {
        let mut args: Vec<OsString> = ["-loglevel", "error", "-y", "-i"]
            .iter()
            .map(OsString::from)
            .collect();
        args.push(input.into());

        for token in target_args(from, to) {
            args.push(OsString::from(token));
        }

        args.push(staging.into());
        args
    }
}

// middle arguments that describe what to produce, chosen from the target format
fn target_args(from: &str, to: &str) -> Vec<&'static str> {
    if to == "gif" {
        return gif_args();
    }
    if is_audio(to) {
        let mut args = Vec::new();
        // drop the video stream when pulling audio out of a video
        if is_video(from) {
            args.push("-vn");
        }
        args.extend_from_slice(audio_codec_args(to));
        return args;
    }
    // otherwise a video container
    video_codec_args(to).to_vec()
}

fn audio_codec_args(to: &str) -> &'static [&'static str] {
    match to {
        "mp3" => &["-c:a", "libmp3lame", "-q:a", "2"],
        "wav" => &["-c:a", "pcm_s16le"],
        "flac" => &["-c:a", "flac"],
        "m4a" | "aac" => &["-c:a", "aac", "-b:a", "192k"],
        "ogg" => &["-c:a", "libvorbis", "-q:a", "5"],
        "opus" => &["-c:a", "libopus", "-b:a", "128k"],
        // supports() already filtered the target, so this is unreachable in practice
        _ => &[],
    }
}

fn video_codec_args(to: &str) -> &'static [&'static str] {
    match to {
        // vp9 + opus, webm needs these spelled out for decent quality
        "webm" => &["-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus"],
        // h.264 + aac works well for mp4/mkv/mov/avi
        _ => &["-c:v", "libx264", "-crf", "23", "-preset", "medium", "-c:a", "aac", "-b:a", "192k"],
    }
}

fn gif_args() -> Vec<&'static str> {
    // single pass palette so the gif isn't a muddy 256 color mess. the whole
    // filtergraph is one -vf argument, no shell so no quoting needed.
    vec![
        "-vf",
        "fps=12,scale=480:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
        "-loop",
        "0",
    ]
}

fn is_video(ext: &str) -> bool {
    VIDEO_EXTS.contains(&ext)
}

fn is_audio(ext: &str) -> bool {
    AUDIO_EXTS.contains(&ext)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn args(from: &str, to: &str) -> Vec<String> {
        Ffmpeg
            .build_args(Path::new("in"), Path::new("out"), from, to, &Deps::default())
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn supports_expected_directions() {
        let f = Ffmpeg;
        assert!(f.supports("mp4", "webm"));
        assert!(f.supports("mov", "mp3"));
        assert!(f.supports("mp4", "gif"));
        assert!(f.supports("mp3", "wav"));

        assert!(!f.supports("mp3", "mp4"));
        assert!(!f.supports("mp3", "gif"));
        assert!(!f.supports("gif", "mp4"));
        assert!(!f.supports("txt", "mp4"));
    }

    #[test]
    fn webm_target_uses_vp9() {
        let a = args("mp4", "webm");
        assert!(a.iter().any(|t| t == "libvpx-vp9"), "{a:?}");
        assert!(a.iter().any(|t| t == "libopus"), "{a:?}");
    }

    #[test]
    fn video_to_mp3_drops_video_and_uses_lame() {
        let a = args("mp4", "mp3");
        assert!(a.iter().any(|t| t == "-vn"), "{a:?}");
        assert!(a.iter().any(|t| t == "libmp3lame"), "{a:?}");
    }

    #[test]
    fn audio_to_wav_has_no_vn_and_pcm() {
        let a = args("mp3", "wav");
        assert!(!a.iter().any(|t| t == "-vn"), "{a:?}");
        assert!(a.iter().any(|t| t == "pcm_s16le"), "{a:?}");
    }

    #[test]
    fn gif_target_builds_palette() {
        let a = args("mp4", "gif");
        assert!(a.iter().any(|t| t.contains("palettegen")), "{a:?}");
        assert!(a.iter().any(|t| t.contains("paletteuse")), "{a:?}");
    }

    #[test]
    fn input_and_output_are_present_and_ordered() {
        let a = args("mp4", "webm");
        let i = a.iter().position(|t| t == "-i").unwrap();
        assert_eq!(a[i + 1], "in");
        assert_eq!(a.last().unwrap(), "out");
    }
}
