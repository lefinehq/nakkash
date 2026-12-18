//! Encodes a folder of drawn frames, `frame-00000.png` on, into a video
//! file, to measure the encoders' settings on the same frames ([D208]):
//!
//! ```text
//! cargo run --release -p nakkash-encode --example encode-frames -- \
//!     <frames> <out.mp4> <codec> <quality> [<bitrate> | <size>B] [fps]
//! ```
//!
//! Off macOS, H.264 takes its library from the codec store under
//! `NAKKASH_CACHE`, as `nakkash codecs fetch` keeps it.
//!
//! [D208]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D208-a-video-aims-at-its-quality-under-a-bitrate-ceiling.md

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use nakkash_encode::{
    Codec, CodecLibraries, FileSize, VideoQuality, VideoSettings, VideoSpec, VideoWriter,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<String, String> {
    let [frames, out, codec, quality, rest @ ..] = args else {
        return Err("usage: <frames> <out> <codec> <quality> [<bitrate>|<size>] [fps]".into());
    };
    let mut files: Vec<PathBuf> = fs::read_dir(frames)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    let fps: f64 = rest
        .get(1)
        .map_or(Ok(30.0), |f| f.parse())
        .map_err(|_| "fps")?;
    let first = read(files.first().ok_or("no frames")?)?;
    let spec = VideoSpec {
        width: first.0,
        height: first.1,
        fps,
    };
    let mut settings = VideoSettings::new(Codec::named(codec).map_err(|d| d.to_string())?);
    settings.quality = VideoQuality::named(quality).map_err(|d| d.to_string())?;
    settings.bitrate = match rest.first().map(String::as_str) {
        None | Some("-") => None,
        Some(size) if size.ends_with('B') => Some(
            size.parse::<FileSize>()
                .and_then(|size| size.bitrate(files.len() as u64, fps, 0))
                .map_err(|d| d.to_string())?,
        ),
        Some(rate) => Some(
            rate.parse()
                .map_err(|d: nakkash_format::Diagnostic| d.to_string())?,
        ),
    };
    settings.frames = Some(files.len() as u64);
    let libraries = match std::env::var_os("NAKKASH_CACHE") {
        Some(root) => {
            let store = nakkash_encode::h264::codec_store(Path::new(&root));
            CodecLibraries::in_store(&store).map_err(|d| d.to_string())?
        }
        None => CodecLibraries::none(),
    };
    let mut writer = VideoWriter::create(Path::new(out), spec, settings, &libraries)
        .map_err(|d| d.to_string())?;
    let started = Instant::now();
    for file in &files {
        let (_, _, pixels) = read(file)?;
        writer.push(&pixels).map_err(|d| d.to_string())?;
    }
    let count = writer.finish().map_err(|d| d.to_string())?;
    let bytes = fs::metadata(out).map_err(|e| e.to_string())?.len();
    Ok(format!(
        "{count} frames, {bytes} bytes, {:.0} kbit/s, encode {:.2} s (reading included), {:?}",
        bytes as f64 * 8.0 * fps / count as f64 / 1000.0,
        started.elapsed().as_secs_f64(),
        settings.rate_control(spec),
    ))
}

/// A PNG's size and straight RGBA8 pixels.
fn read(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    pixels.truncate(info.buffer_size());
    Ok((info.width, info.height, pixels))
}
