# omni

A small offline file converter for the command line.

Omni wraps existing tools like pandoc and ffmpeg behind one `convert` command
so you don't have to remember each tool's flags. It picks a converter based on
the file extensions and writes the result only if the conversion succeeds.

## Usage

```
omni convert notes.md notes.html
omni convert clip.mp4 clip.mp3
```

Documents (md, html, tex, docx, epub, ...) go through pandoc. Audio and video
go through ffmpeg. Both need to be installed and on your PATH.

## Building

```
cargo build --release
```

The binary ends up in `target/release/`.
