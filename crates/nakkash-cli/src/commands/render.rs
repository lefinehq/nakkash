//! `nakkash render`: draw frames of a scene into a video file, PNG files, a
//! single PNG, SHA-256 digests, or a native labeled contact sheet ([D367]).
//!
//! [D367]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D367-native-contact-sheets-scaled-previews-and-structured-check.md

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;

use nakkash_encode::{
    Bitrate, Codec, CodecLibraries, Container, FileSize, Soundtrack, VideoQuality, VideoSettings,
    VideoSpec, VideoWriter, check_fit, encode_sound,
};
use nakkash_engine::sheet::{
    ContactSheet, DEFAULT_SAMPLE_COUNT, DEFAULT_TILE_WIDTH, Tile, beat_range, contact_sheet,
    sample_tiles,
};
use nakkash_engine::telemetry::timing::timed;
use nakkash_engine::{Diagnostic, FrameCache, Kind, Quality, RenderOptions, Result, Session};
use nakkash_format::units::Time;

/// One inclusive frame span, `first..=last`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSpan {
    /// The first frame.
    pub first: u32,
    /// The last frame, included.
    pub last: u32,
}

impl FrameSpan {
    /// The span as a half-open range.
    pub fn range(self) -> Range<u32> {
        self.first..self.last.saturating_add(1)
    }
}

/// The frames to draw, as typed: `N`, `A-B`, or comma-separated lists of
/// either (such as `0,24,48` or `0-10,30,60-65`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frames {
    /// Parsed inclusive spans in the order written.
    pub spans: Vec<FrameSpan>,
}

impl Frames {
    /// One frame.
    pub fn one(frame: u32) -> Frames {
        Frames {
            spans: vec![FrameSpan {
                first: frame,
                last: frame,
            }],
        }
    }

    /// The contiguous range if `self` is one span, else `None`.
    pub fn contiguous(&self) -> Option<Range<u32>> {
        match self.spans.as_slice() {
            [only] => Some(only.range()),
            _ => None,
        }
    }

    /// Expands `self` into a deduplicated list of frame numbers in written
    /// order, refusing frames at or past `scene_end` (or when a range is huge
    /// past `scene_end`).
    pub fn resolve(&self, scene_end: u32) -> Result<Vec<u32>> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for span in &self.spans {
            if span.first >= scene_end || span.last >= scene_end {
                return Err(Diagnostic::new(
                    Kind::OutOfRange,
                    format!("frames {}..{}", span.first, span.last.saturating_add(1)),
                )
                .expected(format!(
                    "frames within the scene's 0..{scene_end} (an end past the last frame)"
                )));
            }
            for frame in span.first..=span.last {
                if seen.insert(frame) {
                    out.push(frame);
                }
            }
        }
        Ok(out)
    }
}

impl FromStr for Frames {
    type Err = String;

    /// Parses `N`, `A-B`, or comma-separated lists of them (`0,24,48`,
    /// `0-10,30,60-65`).
    fn from_str(text: &str) -> std::result::Result<Frames, String> {
        let parse_num = |s: &str| {
            s.trim()
                .parse::<u32>()
                .map_err(|_| format!("`{s}` is not a frame number; expected `N` or `A-B`"))
        };
        let mut spans = Vec::new();
        for part in text.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                return Err(format!(
                    "`{text}` has an empty entry; expected `N`, `A-B`, or a comma-separated list"
                ));
            }
            let span = match trimmed.split_once('-') {
                None => {
                    let n = parse_num(trimmed)?;
                    FrameSpan { first: n, last: n }
                }
                Some((first, last)) => FrameSpan {
                    first: parse_num(first)?,
                    last: parse_num(last)?,
                },
            };
            if span.first > span.last {
                return Err(format!("`{trimmed}` ends before it starts"));
            }
            spans.push(span);
        }
        Ok(Frames { spans })
    }
}

/// The name of frame `frame`'s file: `frame-00042.png`.
pub fn file_name(frame: u32) -> String {
    format!("frame-{frame:05}.png")
}

/// The codec libraries the cache keeps for this platform ([D184]).
///
/// # Errors
/// A diagnostic when the cache cannot be found, or a kept library's bytes
/// are not its pin's.
///
/// [D184]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D184-h-264-on-linux-from-a-fetched-library.md
pub fn codec_libraries() -> Result<CodecLibraries> {
    let cache = nakkash_fonts::Cache::user()?;
    CodecLibraries::in_store(&nakkash_encode::h264::codec_store(cache.root()))
}

/// How a video file is encoded, as asked for; unset parts take the defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Encoding {
    /// `--codec`.
    pub codec: Option<Codec>,
    /// `--video-quality`.
    pub quality: Option<VideoQuality>,
    /// `--video-bitrate`.
    pub bitrate: Option<Bitrate>,
    /// `--video-size`.
    pub size: Option<FileSize>,
    /// `--keyframe-every`.
    pub keyframe_every: Option<Time>,
}

impl Encoding {
    /// The encoding the arguments name.
    ///
    /// # Errors
    /// An unknown-name diagnostic for a codec or quality this build lacks,
    /// a syntax diagnostic for a bitrate, size or time that is not one, or an
    /// invalid-value diagnostic for both a bitrate and a size.
    pub fn named(
        codec: Option<&str>,
        quality: Option<&str>,
        bitrate: Option<&str>,
        size: Option<&str>,
        keyframe_every: Option<&str>,
    ) -> Result<Encoding> {
        if bitrate.is_some() && size.is_some() {
            return Err(
                Diagnostic::new(Kind::Invalid, "both a video bitrate and a video size")
                    .expected("one of them: the size names the bitrate"),
            );
        }
        Ok(Encoding {
            codec: codec.map(Codec::named).transpose()?,
            quality: quality.map(VideoQuality::named).transpose()?,
            bitrate: bitrate.map(str::parse).transpose()?,
            size: size.map(str::parse).transpose()?,
            keyframe_every: keyframe_every.map(str::parse).transpose()?,
        })
    }
}

/// What draws the frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Backend {
    /// The CPU: the reference, and the default.
    #[default]
    Cpu,
    /// The GPU where it has kernels, the CPU elsewhere: frames that
    /// approximate the reference ([D74]).
    ///
    /// [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md
    Gpu,
}

impl Backend {
    /// The backend `--gpu` asks for.
    pub fn from_flag(gpu: bool) -> Backend {
        match gpu {
            true => Backend::Gpu,
            false => Backend::Cpu,
        }
    }
}

/// Contact-sheet options passed through `nakkash render --sheet`.
#[derive(Debug, Clone)]
pub struct SheetRequest {
    /// Destination PNG path.
    pub out: PathBuf,
    /// Target width of each tile in pixels.
    pub tile_width: u32,
    /// Optional explicit column count.
    pub columns: Option<u32>,
    /// Whether to stamp frame numbers, timestamps, and beat labels onto tiles.
    pub labels: bool,
}

/// Full arguments for [`run`].
pub struct Request<'a> {
    /// Explicit frames or frame ranges (`--frames` / `--frame`).
    pub frames: Option<Frames>,
    /// Named beat or root label to render (`--beat`).
    pub beat: Option<&'a str>,
    /// Output video file, single PNG (for 1 frame), or folder of PNGs (`--out`).
    pub out: Option<&'a Path>,
    /// Native contact sheet request (`--sheet`).
    pub sheet: Option<SheetRequest>,
    /// Optional preview scale factor in `(0, 1]` (`--scale`).
    pub scale: Option<f64>,
    /// Explicit compositing quality; `None` uses `Precise` for normal renders
    /// and `Fast` for `--sheet`.
    pub quality: Option<Quality>,
    /// Ordered dither flag (`--dither`).
    pub dither: bool,
    /// Video container encoding options.
    pub encoding: Encoding,
    /// CPU or opt-in GPU backend.
    pub backend: Backend,
    /// Optional content-addressed disk frame cache directory (`--cache`).
    pub cache: Option<&'a Path>,
}

/// Attaches the disk frame cache at `dir` to `session` when requested.
fn use_cache(session: &mut Session, dir: Option<&Path>) -> Result<()> {
    if let Some(dir) = dir {
        session.set_frame_cache(Some(Arc::new(FrameCache::open(dir)?)));
    }
    Ok(())
}

/// Prints cache hit/miss stats to stderr when a disk frame cache was attached.
fn report_cache(session: &Session) {
    let Some(stats) = session.cache_stats() else {
        return;
    };
    let total = stats.total();
    let pct = if total > 0 {
        (stats.hits as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    eprintln!(
        "cache: {} hits, {} misses ({:.0}% reused)",
        stats.hits, stats.misses, pct
    );
}

/// Hands `session`'s renders to the GPU, saying on stderr that its frames
/// approximate the reference, or why there is none and the CPU draws.
fn use_gpu(session: &mut Session) {
    match nakkash_engine::gpu::open() {
        Ok(opened) => {
            eprintln!(
                "note: --gpu draws on {}: frames approximate the CPU reference within D74's tolerances; render without --gpu to deliver",
                opened.adapter
            );
            session.set_accelerator(Some(opened.accelerator));
        }
        Err(refusal) => eprintln!("warning: --gpu: {refusal}; drawing on the CPU"),
    }
}

/// Says on stderr what the GPU did, and which effects it left to the CPU.
fn report_gpu(session: &Session) {
    let Some(tally) = session.tally() else {
        return;
    };
    let list = |effects: &[(String, u64)]| {
        let runs: u64 = effects.iter().map(|(_, n)| n).sum();
        let names: Vec<String> = effects.iter().map(|(e, n)| format!("{e} {n}")).collect();
        match names.is_empty() {
            true => "0".to_owned(),
            false => format!("{runs} ({})", names.join(", ")),
        }
    };
    let gib = |bytes: u64| bytes as f64 / f64::from(1u32 << 30);
    eprintln!(
        "gpu: effects on the GPU {}; on the CPU, without a kernel {}; {} other operations; {} uploads ({:.2} GiB), {} downloads ({:.2} GiB); {} submissions; device memory at most {:.2} GiB",
        list(&tally.accelerated),
        list(&tally.fell_back),
        tally.operations,
        tally.uploads.0,
        gib(tally.uploads.1),
        tally.downloads.0,
        gib(tally.downloads.1),
        tally.submissions,
        gib(tally.peak_bytes),
    );
    if let Some(first) = &tally.first_fault {
        eprintln!(
            "gpu: {} errors on the device, the first: {first}; {} frames drawn again on the CPU",
            tally.faults, tally.redrawn,
        );
    }
}

/// Resolves `--frames`, `--beat`, or whole-scene frames into both an optional
/// contiguous range and an explicit ordered frame list.
fn resolve_frames(
    session: &Session,
    frames: Option<&Frames>,
    beat: Option<&str>,
) -> Result<(Option<Range<u32>>, Vec<u32>)> {
    let all = session.frames()?;
    if let Some(name) = beat {
        let range = beat_range(session, name)?;
        let list: Vec<u32> = range.clone().collect();
        return Ok((Some(range), list));
    }
    match frames {
        Some(spec) => {
            let list = spec.resolve(all.end)?;
            let contiguous = spec.contiguous().filter(|r| r.end <= all.end);
            Ok((contiguous, list))
        }
        None => {
            let list: Vec<u32> = all.clone().collect();
            Ok((Some(all), list))
        }
    }
}

/// Draws frames of the scene at `path` according to `req`: a contact sheet
/// PNG (`--sheet`), a video file, a single PNG (when 1 frame is drawn to a
/// `*.png` path), a folder of PNGs, or frame SHA-256 digests (`--digest`).
///
/// # Errors
/// As drawing and writing, or an invalid-value diagnostic when options
/// conflict with the chosen output.
pub fn run(path: &Path, req: Request<'_>) -> Result<ExitCode> {
    if let Some(sheet_req) = req.sheet {
        let mut session = Session::open(path)?;
        if req.backend == Backend::Gpu {
            use_gpu(&mut session);
        }
        use_cache(&mut session, req.cache)?;
        let tiles = match (&req.frames, req.beat) {
            (Some(spec), _) => {
                let all = session.frames()?;
                spec.resolve(all.end)?
                    .into_iter()
                    .map(|frame| Tile { frame, label: None })
                    .collect()
            }
            (None, Some(name)) => {
                let range = beat_range(&session, name)?;
                let len = range.end.saturating_sub(range.start);
                let count = DEFAULT_SAMPLE_COUNT.min(len as usize).max(1) as u32;
                let mut tiles = Vec::with_capacity(count as usize);
                if count == len {
                    for frame in range {
                        tiles.push(Tile {
                            frame,
                            label: Some(name.to_owned()),
                        });
                    }
                } else {
                    for k in 0..count {
                        let frame = range.start + (len * (2 * k + 1)) / (2 * count);
                        tiles.push(Tile {
                            frame: frame.min(range.end - 1),
                            label: Some(name.to_owned()),
                        });
                    }
                }
                tiles
            }
            (None, None) => sample_tiles(&session, DEFAULT_SAMPLE_COUNT)?,
        };
        let sheet_opts = ContactSheet {
            columns: sheet_req.columns,
            tile_width: sheet_req.tile_width.max(16),
            quality: req.quality.unwrap_or(Quality::Fast),
            labels: sheet_req.labels,
        };
        let image = contact_sheet(&session, &tiles, sheet_opts)?;
        if let Some(parent) = sheet_req.out.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| Diagnostic::io("create", parent, &e))?;
        }
        fs::write(&sheet_req.out, image.to_png()?)
            .map_err(|e| Diagnostic::io("write", &sheet_req.out, &e))?;
        let frame_list: Vec<String> = tiles.iter().map(|t| t.frame.to_string()).collect();
        println!(
            "sheet written to {} ({} tiles, {}x{}, frames: {})",
            sheet_req.out.display(),
            tiles.len(),
            image.width(),
            image.height(),
            frame_list.join(", ")
        );
        report_gpu(&session);
        report_cache(&session);
        return Ok(ExitCode::SUCCESS);
    }

    let quality = req.quality.unwrap_or(Quality::Precise);
    let options = RenderOptions {
        quality,
        dither: req.dither,
        ..RenderOptions::default()
    };

    let Some(out) = req.out else {
        let mut session = Session::open(path)?;
        if req.backend == Backend::Gpu {
            use_gpu(&mut session);
        }
        use_cache(&mut session, req.cache)?;
        let (_, list) = resolve_frames(&session, req.frames.as_ref(), req.beat)?;
        for line in digests_list(&session, &list, req.scale, options)? {
            println!("{line}");
        }
        report_gpu(&session);
        report_cache(&session);
        return Ok(ExitCode::SUCCESS);
    };

    if is_sound(out) {
        if req.encoding != Encoding::default() {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "`--codec`, `--video-quality`, `--video-bitrate`, `--video-size` or `--keyframe-every` for the sound file `{}`",
                    out.display()
                ),
            )
            .expected("a video file for `--out`, such as `launch.mp4`"));
        }
        let session = Session::open(path)?;
        let (contiguous, _) = resolve_frames(&session, req.frames.as_ref(), req.beat)?;
        let Some(frames) = contiguous else {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "sparse frame list cannot be mixed to a `.wav` sound file",
            )
            .expected("a contiguous `--frames A-B` range or `--beat <name>`"));
        };
        println!("{}", sound(&session, frames, out)?);
        return Ok(ExitCode::SUCCESS);
    }

    let is_video = Container::of(out).is_some();
    if !is_video && req.encoding != Encoding::default() {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "`--codec`, `--video-quality`, `--video-bitrate`, `--video-size` or `--keyframe-every` for the output `{}`",
                out.display()
            ),
        )
        .expected("a video file for `--out`, such as `launch.mp4`"));
    }

    let mut session = Session::open(path)?;
    if req.backend == Backend::Gpu {
        use_gpu(&mut session);
    }
    use_cache(&mut session, req.cache)?;
    let (contiguous, list) = resolve_frames(&session, req.frames.as_ref(), req.beat)?;

    let done = match is_video {
        true => {
            let written = video_list(
                &session,
                contiguous,
                &list,
                req.scale,
                options,
                out,
                req.encoding,
            )?;
            println!("{written}");
            if written.flattened {
                eprintln!("{}", flattened(written.codec));
            }
            Ok(ExitCode::SUCCESS)
        }
        false => pictures_list(&session, &list, req.scale, options, out),
    };
    report_gpu(&session);
    report_cache(&session);
    done
}

/// Whether `out` names a sound file, which gets the mix alone: a `.wav`.
fn is_sound(out: &Path) -> bool {
    out.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
}

/// Whether `out` names a single PNG file (`*.png`).
fn is_png(out: &Path) -> bool {
    out.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
}

/// Mixes the sound of `frames` into the WAV file `out`, as 32-bit float
/// stereo at the mix rate, and says what was written: how long, and how
/// loud its loudest sample is.
///
/// # Errors
/// As mixing and writing.
pub fn sound(session: &Session, frames: Range<u32>, out: &Path) -> Result<String> {
    let range = f64::from(frames.start)..f64::from(frames.end);
    let mix = session.mix(range)?;
    fs::write(out, nakkash_audio::wav::encode(&mix))
        .map_err(|e| Diagnostic::io("write", out, &e))?;
    let peak = mix
        .channels()
        .iter()
        .flatten()
        .fold(0.0_f32, |peak, s| peak.max(s.abs()));
    let level = match peak > 0.0 {
        true => format!("peak {:.1} dBFS", 20.0 * f64::from(peak).log10()),
        false => "silent".into(),
    };
    let over = match peak > 1.0 {
        true => ", above full scale: lower a `volume`",
        false => "",
    };
    let seconds = (mix.seconds() * 100.0).round() / 100.0;
    Ok(format!(
        "mix written to {} ({seconds} s, {} Hz stereo, {level}{over})",
        out.display(),
        mix.rate()
    ))
}

/// A video file written: where, how, and how long.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The file.
    pub out: std::path::PathBuf,
    /// How many frames it holds.
    pub frames: u64,
    /// Its codec.
    pub codec: Codec,
    /// Its quality.
    pub quality: VideoQuality,
    /// The bitrate it aimed at, when one was asked for or a size named it.
    pub bitrate: Option<Bitrate>,
    /// The size asked for, if any.
    pub asked: Option<FileSize>,
    /// The file's size.
    pub bytes: u64,
    /// Its size in pixels.
    pub size: (u32, u32),
    /// Its frames per second.
    pub fps: f64,
    /// Whether it holds the scene's sound.
    pub sound: bool,
    /// Whether a frame had clear px, which the codec does not keep: the
    /// file has them over black.
    pub flattened: bool,
}

/// What is said of a file whose `codec` lost the clear px of its frames.
fn flattened(codec: Codec) -> String {
    let kept = match cfg!(target_os = "macos") {
        true => "; `--codec prores --out film.mov` or a folder of PNG files keeps it",
        false => "; a folder of PNG files keeps it",
    };
    format!(
        "warning: {} holds no transparency, so what is clear in the scene is black in the file{kept}",
        codec.label()
    )
}

impl std::fmt::Display for Written {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let noun = if self.frames == 1 { "frame" } else { "frames" };
        let (width, height) = self.size;
        let seconds = (self.frames as f64 / self.fps * 100.0).round() / 100.0;
        let bitrate = match self.bitrate {
            Some(bitrate) => format!(" at {bitrate}"),
            None => String::new(),
        };
        let size = match self.asked {
            Some(asked) => format!(", {} of {asked}", FileSize::new(self.bytes)),
            None => String::new(),
        };
        write!(
            f,
            "{} {noun} written to {} ({}, {}{bitrate}, {width}x{height}, {} fps, {seconds} s{}{size})",
            self.frames,
            self.out.display(),
            self.codec.label(),
            self.quality,
            self.fps,
            if self.sound { ", with sound" } else { "" },
        )
    }
}

/// Draws `frames` into a single PNG file (when `frames.len() == 1` and `out`
/// ends with `.png` and is not an existing directory) or into `frame-NNNNN.png`
/// files inside folder `out`.
fn pictures_list(
    session: &Session,
    frames: &[u32],
    scale: Option<f64>,
    options: RenderOptions,
    out: &Path,
) -> Result<ExitCode> {
    if frames.len() == 1 && is_png(out) && !out.is_dir() {
        if let Some(parent) = out.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| Diagnostic::io("create", parent, &e))?;
        }
        session.render_frame_list(frames, scale, options, |_, image| {
            fs::write(out, image.to_png()?).map_err(|e| Diagnostic::io("write", out, &e))
        })?;
        println!("1 frame written to {}", out.display());
        return Ok(ExitCode::SUCCESS);
    }

    fs::create_dir_all(out).map_err(|e| Diagnostic::io("create", out, &e))?;
    session.render_frame_list(frames, scale, options, |frame, image| {
        let file = out.join(file_name(frame));
        fs::write(&file, image.to_png()?).map_err(|e| Diagnostic::io("write", &file, &e))
    })?;
    let count = frames.len();
    let noun = if count == 1 { "frame" } else { "frames" };
    println!("{count} {noun} written to {}", out.display());
    Ok(ExitCode::SUCCESS)
}

/// One line per frame of `frames`, in slice order: its number and the
/// SHA-256 of its RGBA bytes.
///
/// # Errors
/// As drawing.
pub fn digests_list(
    session: &Session,
    frames: &[u32],
    scale: Option<f64>,
    options: RenderOptions,
) -> Result<Vec<String>> {
    use sha2::{Digest, Sha256};
    let mut lines = Vec::with_capacity(frames.len());
    session.render_in_order_list(frames, scale, options, |frame, image| {
        let hash = Sha256::digest(image.pixels());
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        lines.push(format!(
            "frame {frame} {}x{} sha256:{hex}",
            image.width(),
            image.height()
        ));
        Ok(())
    })?;
    Ok(lines)
}

/// Draws `frames` into the video file `out`, encoded as `encoding` asks.
///
/// # Errors
/// As drawing and writing, or an out-of-range diagnostic for no frames.
pub fn video(
    session: &Session,
    frames: Range<u32>,
    options: RenderOptions,
    out: &Path,
    encoding: Encoding,
) -> Result<Written> {
    let list: Vec<u32> = frames.clone().collect();
    video_list(session, Some(frames), &list, None, options, out, encoding)
}

/// Draws `frames` (optionally scaled) into the video file `out`.
fn video_list(
    session: &Session,
    contiguous: Option<Range<u32>>,
    frames: &[u32],
    scale: Option<f64>,
    options: RenderOptions,
    out: &Path,
    encoding: Encoding,
) -> Result<Written> {
    let fps = session.scene().root.fps;
    let libraries = codec_libraries()?;
    let codec = encoding
        .codec
        .unwrap_or_else(|| Codec::preferred(&libraries));
    let container = Container::of(out).unwrap_or(Container::Mp4);
    let audible = contiguous.is_some() && session.plays_sound()?;
    check_fit(container, codec, audible, &libraries)?;
    if encoding.codec.is_none() && codec == Codec::Av1 {
        eprintln!(
            "note: encoding AV1 in software, which is slow; `{}` once makes H.264 the default",
            nakkash_encode::h264::FETCH_COMMAND
        );
    }
    let quality = encoding.quality.unwrap_or(codec.default_quality());
    let count = frames.len() as u64;
    let mut sound = match (contiguous, audible) {
        (Some(span), true) => {
            let range = f64::from(span.start)..f64::from(span.end);
            let mix = session.mix(range)?;
            let track = Soundtrack {
                rate: mix.rate(),
                channels: mix.channels().to_vec(),
            };
            Some(encode_sound(&track, container)?)
        }
        _ => None,
    };
    let bitrate = match encoding.size {
        Some(size) => Some(
            size.bitrate(
                count,
                fps,
                sound
                    .as_ref()
                    .map_or(0, nakkash_encode::EncodedSound::bytes),
            )?,
        ),
        None => encoding.bitrate,
    };
    let settings = VideoSettings {
        codec,
        quality,
        bitrate,
        frames: Some(count),
        keyframe_every: encoding.keyframe_every,
    };
    let has_sound = sound.is_some();
    let mut writer: Option<VideoWriter> = None;
    let mut size = (0, 0);
    // Only a scene whose background is not opaque can leave px clear.
    let may_be_clear = !codec.keeps_alpha() && session.graph()?.root.background[3] < 1.0;
    let mut lost = false;
    session.render_in_order_list(frames, scale, options, |_, image| {
        lost |= may_be_clear && image.pixels().chunks_exact(4).any(|px| px[3] < u8::MAX);
        timed("encode", || {
            let writer = match &mut writer {
                Some(writer) => writer,
                None => {
                    size = (image.width(), image.height());
                    let spec = VideoSpec {
                        width: size.0,
                        height: size.1,
                        fps,
                    };
                    let mut created = VideoWriter::create(out, spec, settings, &libraries)?;
                    if let Some(sound) = sound.take() {
                        created.set_encoded_sound(sound);
                    }
                    writer.insert(created)
                }
            };
            writer.push(image.pixels())
        })
    })?;
    let Some(writer) = writer else {
        return Err(
            Diagnostic::new(Kind::OutOfRange, "no frames to write a video of")
                .expected("a range of at least one frame"),
        );
    };
    let frames = timed("encode", || writer.finish())?;
    let bytes = fs::metadata(out)
        .map_err(|e| Diagnostic::io("read", out, &e))?
        .len();
    Ok(Written {
        out: out.to_path_buf(),
        frames,
        codec,
        quality,
        bitrate,
        asked: encoding.size,
        bytes,
        size,
        fps,
        sound: has_sound,
        flattened: lost,
    })
}

/// Default tile width re-exported for CLI argument defaults.
pub const SHEET_TILE_WIDTH: u32 = DEFAULT_TILE_WIDTH;

#[cfg(test)]
#[path = "../../tests/unit/commands/render.rs"]
mod tests;
