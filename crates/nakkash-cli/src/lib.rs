//! The `nakkash` command-line tool, and the only place that prints: output to
//! stdout; failures, logs and timings to stderr. It exits 0, 1 when a check
//! has an error line, or a failure's [`Kind::exit_code`](nakkash_engine::Kind::exit_code).

mod build_identity;
mod commands;
mod stats;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::{Parser, Subcommand, ValueEnum};
use nakkash_encode::{Codec, VideoQuality};
use nakkash_engine::telemetry::timing::{REPORT_TARGET, Timings, millis};
use nakkash_engine::telemetry::{Format, LevelFilter, Options};
use nakkash_engine::{Code, Quality};
use strum::VariantNames;

use tracing::{info, warn};

/// Set by `src/bin/motion.rs`, the command under its old name, so this one
/// can say so ([D73]).
///
/// [D73]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D073-the-project-is-named-nakkash.md
const CALLED_AS: &str = "NAKKASH_CALLED_AS";

/// Check, query, edit and render nakkash scenes, and inspect `.aep` projects.
#[derive(Parser)]
#[command(name = "nakkash", version)]
struct Cli {
    /// Log level on stderr: off, error, warn, info, debug or trace.
    /// `NAKKASH_LOG` (e.g. `nakkash_query=debug`) overrides it.
    #[arg(
        long = "log",
        value_name = "LEVEL",
        default_value = "off",
        global = true
    )]
    log: LevelFilter,
    /// How log lines are written.
    #[arg(long, value_enum, default_value = "text", global = true)]
    log_format: LogFormat,
    /// Print each step's time to stderr at the end.
    #[arg(long, global = true)]
    timings: bool,
    /// Draw on at most N threads: when not given, the performance cores on
    /// macOS and the processors the process may use elsewhere, capped by
    /// `NAKKASH_THREADS`, else `RAYON_NUM_THREADS`, when set. Frames and
    /// the rows of each frame share them, so one frame is drawn on all of
    /// them. Each thread holds the frame it draws, so fewer take less
    /// memory.
    #[arg(long, value_name = "N", global = true)]
    threads: Option<std::num::NonZero<usize>>,
    /// Hold what a render keeps and works to N MiB: over it, kept
    /// drawings and the freed blocks kept for reuse are let go and frames
    /// are drawn one at a time, with the same pixels (D90). When not
    /// given, a quarter of the machine's memory at most, and below that
    /// 4096 or 2048 for each thread, whichever is more (D97).
    #[arg(long, value_name = "N", global = true)]
    mem_mib: Option<u64>,
    /// Print what the command cost to stderr at the end: time, peak
    /// memory, the budget and how it was held, the blocks the allocator
    /// mapped and kept for reuse, swap, bytes written, and
    /// the compared frames a diff, a fidelity run or `frames` drew and
    /// reused from a record or from frames drawn since.
    #[arg(long, global = true)]
    stats: bool,
    #[command(subcommand)]
    command: Command,
}

/// The `--log-format` values.
#[derive(Clone, Copy, ValueEnum)]
enum LogFormat {
    /// One human-readable line per event.
    Text,
    /// One JSON object per line, for machines and agents.
    Json,
}

impl From<LogFormat> for Format {
    fn from(format: LogFormat) -> Self {
        match format {
            LogFormat::Text => Format::Text,
            LogFormat::Json => Format::Json,
        }
    }
}

/// The `--quality` values.
#[derive(Clone, Copy, ValueEnum)]
enum QualityArg {
    /// 32-bit float compositing: no banding.
    Precise,
    /// 8- and 16-bit integer compositing: faster, for previews.
    Fast,
}

impl From<QualityArg> for Quality {
    fn from(quality: QualityArg) -> Self {
        match quality {
            QualityArg::Precise => Quality::Precise,
            QualityArg::Fast => Quality::Fast,
        }
    }
}

/// A subcommand; it converts to its name, as typed.
#[derive(Subcommand, strum::IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
enum Command {
    /// Check a scene for what is broken: a layer that draws nothing where it is shown, or unsafe flashing. What was measured, such as contrast, speed or how far a layer leaves the frame, is counted, and listed with `--measure`; exits 1 only when something is broken.
    Check {
        /// Path to the scene file.
        scene: PathBuf,
        /// An earlier version of the scene, such as the template before your
        /// edits: print only what it does not already have, measurements too.
        #[arg(long, value_name = "SCENE")]
        baseline: Option<PathBuf>,
        /// List what was measured, all of it or that of these rules, such as
        /// `--measure=contrast,judder`: each number beside the reference it
        /// is past. They are facts about the scene, not faults.
        #[arg(
            long,
            value_name = "RULE",
            num_args = 0..,
            require_equals = true,
            value_delimiter = ',',
            value_parser = PossibleValuesParser::new(Code::VARIANTS)
                .map(|name| name.parse::<Code>().expect("one of the names above")),
        )]
        measure: Option<Vec<Code>>,
        /// Print findings as structured JSON (works for both standalone scenes
        /// and template instances).
        #[arg(long)]
        json: bool,
        /// Apply the edit of every finding that is listed, save the scene,
        /// and re-check before reporting what remains; with `--measure`, the
        /// edits of those measurements too.
        #[arg(long)]
        fix: bool,
    },
    /// Show where layers are at one moment.
    At {
        /// Path to the scene file.
        scene: PathBuf,
        /// The moment, such as `1.5s` or `45f`.
        time: String,
        /// Layers to show, by address, such as `title` or `card/title`;
        /// every layer at any depth when none are given.
        ids: Vec<String>,
    },
    /// Make every variant of one master: apply each variant's edits through
    /// the locks, check it, and render those that pass.
    Batch {
        /// Path to the batch file: the master, the output folder and the variants.
        manifest: PathBuf,
        /// Apply and check every variant, and render none.
        #[arg(long)]
        check: bool,
        /// Print the outcomes as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Make generated variants of a scene along palette, type, content,
    /// timing and format, and improve it by the check's repairs: each is
    /// checked against the scene and rendered with a sheet of its frames.
    Vary {
        /// Path to the master scene.
        scene: PathBuf,
        /// A spec file: the seed, the count and each axis's settings.
        #[arg(long)]
        spec: Option<PathBuf>,
        /// The seed every draw starts from; the same seed gives the same
        /// variants.
        #[arg(long)]
        seed: Option<u64>,
        /// How many variants.
        #[arg(long, short = 'n')]
        count: Option<usize>,
        // The help is written from the engine's table of axes, so it names
        // every scheme, size, pace and look the build has (D78).
        #[arg(long = "axis", value_name = "AXIS", help = nakkash_engine::vary::Axis::help())]
        axes: Vec<String>,
        /// Apply the check's repairs after the axes, keeping each only when
        /// the report is no worse; alone, it improves the scene itself.
        #[arg(long)]
        improve: bool,
        /// Each variant takes one axis alone, the axes in turn.
        #[arg(long)]
        apart: bool,
        /// Check every variant, and render none.
        #[arg(long)]
        dry_run: bool,
        /// Measure how far each variant lands from the scene as it looks:
        /// the OKLab distance of their palettes and of their pixels.
        #[arg(long)]
        distance: bool,
        /// Write each variant's scene and recipe without checking it, to
        /// draw stills of first; nothing is gated.
        #[arg(long)]
        no_check: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
        /// The folder the variants are written to.
        #[arg(long, default_value = "vary")]
        out: PathBuf,
    },
    /// Run an agent on every brief of a set and record what each run cost
    /// and what `check` finds in the scene it wrote; scores nothing.
    Bench {
        /// The folder of briefs: Markdown files, in a folder per use case.
        briefs: PathBuf,
        /// The agent: a shell command, run in each brief's own folder with
        /// the brief on stdin and its path in `NAKKASH_BRIEF`. It writes
        /// `scene.json` there; its last line of output may be a JSON object
        /// with its `tokens` and `steps`, or `usage` and `num_turns`.
        #[arg(long)]
        agent: String,
        /// The folder for the runs: one folder per brief, and `results.jsonl`.
        #[arg(short, long)]
        out: PathBuf,
        /// Seconds an agent may take on one brief before it is stopped.
        #[arg(long, default_value_t = 1800)]
        timeout: u64,
    },
    /// List what a scene's layers and slots do, with what each role holds.
    Roles {
        /// Path to the scene file.
        scene: PathBuf,
        /// Print them as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the slots of a scene and of its compositions, with how many
    /// values follow each.
    Slots {
        /// Path to the scene file.
        scene: PathBuf,
        /// Print them as JSON, with the place of each value that follows.
        #[arg(long)]
        json: bool,
        /// Count the text layers, colours and footage no slot holds, and
        /// say where each is.
        #[arg(long, conflicts_with = "verify")]
        coverage: bool,
        /// Change each slot alone and draw a frame where what follows it
        /// shows; report every slot that changes nothing, then change them
        /// all and check the scene. Exits 1 when a slot changes nothing.
        #[arg(long)]
        verify: bool,
        /// The picture `--verify` gives image slots; a test card when not
        /// given.
        #[arg(long, value_name = "FILE", requires = "verify")]
        picture: Option<PathBuf>,
        /// The clip `--verify` gives video slots; they are not tried
        /// without one.
        #[arg(long, value_name = "FILE", requires = "verify")]
        clip: Option<PathBuf>,
        /// Write what `--verify` saw into the scene: `"seen": false` on each
        /// slot that changes nothing, so variants leave it, and no mark on
        /// each that changes the render.
        #[arg(long, requires = "verify")]
        mark: bool,
        /// Print an instance pinned to the scene, by its path and hash,
        /// with no values; with `--all`, every current value.
        #[arg(long, conflicts_with_all = ["verify", "coverage", "json"])]
        as_instance: bool,
        /// With `--as-instance`: every slot's current value.
        #[arg(long, requires = "as_instance")]
        all: bool,
        /// With `--as-instance`: write the instance here, its pin relative
        /// to this file's folder.
        #[arg(long, value_name = "FILE", requires = "as_instance")]
        out: Option<PathBuf>,
    },
    /// Write a scene in its compact form: repeated effect stacks and
    /// animations as styles, repeated curves as eases, values at their
    /// defaults left out. The result is read back and written only when it
    /// is the same scene (D91).
    Compact {
        /// Path to the scene file.
        scene: PathBuf,
        /// The file to write; may be the scene itself.
        #[arg(short, long, value_name = "FILE")]
        out: PathBuf,
        /// Print what was written as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Write a scene with each composition in a file of its own,
    /// `comps/<id>.json` beside the scene, so one section can be opened
    /// alone; every command reads it as the one scene (D91).
    Split {
        /// Path to the scene file.
        scene: PathBuf,
        /// The scene file to write; its compositions go in `comps/` beside it.
        #[arg(short, long, value_name = "FILE")]
        out: PathBuf,
    },
    /// Write a scene whose compositions are in files of their own as one
    /// file again (D91).
    Flatten {
        /// Path to the scene file.
        scene: PathBuf,
        /// The file to write.
        #[arg(short, long, value_name = "FILE")]
        out: PathBuf,
    },
    /// Apply an edit line such as `card fill=#FF0000`, save the scene and
    /// print what the edit added to its check; exits 1 when it added an error.
    Edit {
        /// Path to the scene file, or an instance of a template.
        scene: PathBuf,
        /// A layer id (or `scene`) followed by `key=value` pairs; several
        /// are applied in order. For an instance: `$id=value`, `$id=none`,
        /// `$id=$hide` or `look=<name>`, written only when none is refused.
        #[arg(required = true)]
        lines: Vec<String>,
    },
    /// Lay a caption file into a scene as one text layer whose words change
    /// with it: SRT, WebVTT, or JSON that times each word. Run again with a
    /// new file, the layer keeps its look and place.
    Captions {
        /// Path to the scene file.
        scene: PathBuf,
        /// The captions: `.srt`, `.vtt`, or JSON such as
        /// `[{"text":"Hello","start":0.2,"end":0.6}]`, in seconds.
        file: PathBuf,
        /// The text layer they become: a new one, or one there already.
        #[arg(long, default_value = "captions")]
        id: String,
        /// When in the scene the file's time 0 is, such as the `offset` of
        /// the voice's layer.
        #[arg(long, value_name = "TIME", default_value = "0s")]
        at: String,
        /// Show at most this many words at once; 1 is word by word. The file
        /// must time each word.
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
        words: Option<u16>,
        /// The font family a new layer is set in, one of the scene's. When
        /// not given, Inter, or the first font of the scene that has every
        /// character of the captions when Inter does not.
        #[arg(long, value_name = "FAMILY")]
        font: Option<String>,
        /// The scene file to write; the scene itself when not given.
        #[arg(short, long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Print everything an agent may set in a template, measured in its own
    /// fonts: rules and locks, sections with their story roles and times,
    /// texts with what fits, colours by what they paint, files, choices.
    Brief {
        /// Path to the template's scene file, or an instance of it.
        scene: PathBuf,
        /// Print it as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Pin an instance to its template as it is now: relinked slots under
    /// their new ids, values of slots the template lost kept under
    /// `stale`, the hash pinned again.
    Migrate {
        /// Path to the instance.
        instance: PathBuf,
        /// Print what would change and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Draw frames of a scene into a video file, a single PNG, PNG files named
    /// `frame-00000.png`, or a native labeled contact sheet.
    Render {
        /// Path to the scene file.
        scene: PathBuf,
        /// The frames to draw: `N`, `A-B`, or comma-separated entries such as
        /// `0,24,48` or `0-10,30`; all when neither this, `--frame`, nor
        /// `--beat` is given.
        #[arg(long, value_name = "SPEC", conflicts_with_all = ["frame", "beat"])]
        frames: Option<commands::render::Frames>,
        /// One frame to draw.
        #[arg(long, value_name = "N", conflicts_with = "beat")]
        frame: Option<u32>,
        /// Named beat or root label to render (from the scene's `labels` or
        /// top-level `comp` layers).
        #[arg(long, value_name = "LABEL")]
        beat: Option<String>,
        /// A video file (`.mp4`), a single `.png` file (when drawing 1 frame),
        /// or else the folder PNG files are written to, created if missing.
        #[arg(
            short,
            long,
            value_name = "FILE|DIR",
            required_unless_present_any = ["digest", "sheet"]
        )]
        out: Option<PathBuf>,
        /// Write a single native contact-sheet PNG (tiled in one session with
        /// no external tools; defaults to `--quality fast` and auto-samples
        /// beat midpoints when no frames are named).
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = [
                "out",
                "digest",
                "scale",
                "codec",
                "video_quality",
                "video_bitrate",
                "video_size",
                "keyframe_every",
            ]
        )]
        sheet: Option<PathBuf>,
        /// Target tile width in pixels for `--sheet`.
        #[arg(
            long,
            value_name = "PX",
            default_value_t = commands::render::SHEET_TILE_WIDTH,
            requires = "sheet"
        )]
        tile_width: u32,
        /// Explicit column count for `--sheet`; chosen automatically when omitted.
        #[arg(long, value_name = "N", requires = "sheet")]
        columns: Option<u32>,
        /// Omit frame-number and beat HUD labels on `--sheet` tiles.
        #[arg(long, requires = "sheet")]
        no_labels: bool,
        /// Preview scale factor in `(0, 1]` (such as `0.5` for half-size
        /// previews).
        #[arg(long, value_name = "FACTOR")]
        scale: Option<f64>,
        /// Write nothing: print each frame's SHA-256, of its RGBA bytes as
        /// a PNG would hold them, one line a frame in frame order. For
        /// comparing renders bit for bit without wearing a disk.
        #[arg(
            long,
            conflicts_with_all = ["out", "sheet", "codec", "video_quality", "video_bitrate", "video_size", "keyframe_every"]
        )]
        digest: bool,
        /// How colours are computed: `precise` for delivered frames, `fast`
        /// for previews (defaults to `fast` for `--sheet`, `precise` otherwise).
        #[arg(long, value_enum)]
        quality: Option<QualityArg>,
        /// Round the float canvas to 8 bits through an ordered dither, so a
        /// dim gradient shows no steps; off by default, as it moves every
        /// such frame by up to a level.
        #[arg(long)]
        dither: bool,
        /// The codec of a video file; when not given, H.264 where this
        /// machine encodes it (the system's encoder, or the library `nakkash
        /// codecs fetch` keeps), else AV1.
        #[arg(long, value_parser = PossibleValuesParser::new(<Codec as VariantNames>::VARIANTS))]
        codec: Option<String>,
        /// What a video file is for: `draft` to check timing, `web` to
        /// deliver, `master` to edit or encode again.
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(<VideoQuality as VariantNames>::VARIANTS)
        )]
        video_quality: Option<String>,
        /// Aim a video file's frames at this many bits a second on average,
        /// `2.5M` or `800k`, instead of the quality's constant quality; the
        /// quality then sets how hard the encoder works and the finest it
        /// encodes. Without it, each quality holds noise such as film grain
        /// under a ceiling of its own (D208).
        #[arg(long, value_name = "RATE", conflicts_with = "video_size")]
        video_bitrate: Option<String>,
        /// Aim a video file at this size, `3MB` or `800KB`, sound and
        /// container included: the bitrate that fills it over the frames
        /// drawn, as `--video-bitrate` takes it (D208).
        #[arg(long, value_name = "SIZE")]
        video_size: Option<String>,
        /// Put a keyframe in a video file at least this often, `0.5s` or
        /// `15f`, so a player or an editor jumps to any moment at once.
        /// More keyframes make a larger file. Without it, `draft` has one
        /// at least every 1 s, `web` every 2 s and `master` every 0.5 s
        /// (D430).
        #[arg(long, value_name = "TIME")]
        keyframe_every: Option<String>,
        /// Hand compositing and the heaviest effects to the GPU, for a
        /// faster preview that approximates the CPU's frames (D74). A
        /// machine without a hardware GPU says so and draws on the CPU.
        #[arg(long)]
        gpu: bool,
        /// Content-addressed disk cache folder for rendered frames (D369):
        /// frames whose display-list identity matches a cached entry are
        /// reused bit-for-bit without re-rasterizing.
        #[arg(long, value_name = "DIR")]
        cache: Option<PathBuf>,
    },
    /// Compare a scene with a reference render's frames: the error where the
    /// scene draws, and over everything it draws in the compared frames.
    Diff {
        /// Path to the scene file.
        scene: PathBuf,
        /// The folder of reference frames: PNG files of the scene's size,
        /// in name order.
        #[arg(long, value_name = "DIR")]
        reference: PathBuf,
        /// The reference's frame rate, such as `59.94`. Each reference frame
        /// is compared with the scene frame a render at another rate shows
        /// then: the one at or before its time, or the next from 0.45 of a
        /// frame before it starts (D192).
        #[arg(long)]
        fps: f64,
        /// The scene time of the first reference frame, in seconds.
        #[arg(long, default_value_t = 0.0)]
        start: f64,
        /// How far a channel may differ, from 0 to 1, before its pixel fails.
        #[arg(long, default_value_t = nakkash_engine::DiffOptions::TOLERANCE)]
        tolerance: f64,
        /// Write every frame's numbers to this JSON file.
        #[arg(long, value_name = "FILE")]
        json: Option<PathBuf>,
        /// Write one error image per frame into this folder.
        #[arg(long, value_name = "DIR")]
        images: Option<PathBuf>,
        /// A layer to leave out of the drawing and the measure, by address,
        /// such as a placeholder the reference fills (`plate`, or
        /// `card/photo` inside a composition); repeat for more.
        #[arg(long, value_name = "ADDRESS")]
        ignore: Vec<nakkash_engine::Address>,
    },
    /// Measure every sample of a local manifest against its reference, and
    /// compare the numbers with a ledger.
    Fidelity {
        /// The manifest: a JSON file listing the samples, with paths
        /// relative to it.
        manifest: PathBuf,
        /// The ledger to compare with.
        #[arg(long, value_name = "FILE")]
        ledger: Option<PathBuf>,
        /// Write the new numbers into the ledger.
        #[arg(long, requires = "ledger")]
        write: bool,
        /// Where each sample's scene and error images go.
        #[arg(long, value_name = "DIR", default_value = "target/fidelity")]
        work: PathBuf,
        /// Write one error image per frame.
        #[arg(long)]
        images: bool,
        /// Only this sample, by id; repeat for more.
        #[arg(long, value_name = "ID")]
        only: Vec<String>,
        /// Record what each sample's frames drew into `DIR/<id>/`, so a
        /// later run can reuse them (D94); needs `--record-cap`.
        #[arg(long, value_name = "DIR", requires = "record_cap")]
        record: Option<PathBuf>,
        /// The most this run writes into the records, in GiB, such as `8`:
        /// refused before anything is written when the file system holding
        /// them has less free. The sample whose write would pass it and
        /// every sample after it are not measured, and the run exits 1;
        /// the records of the samples before it are kept. Records already
        /// in `DIR` that this run does not write again, such as those of
        /// samples left out by `--only`, are not counted.
        #[arg(long, value_name = "GIB", requires = "record")]
        record_cap: Option<commands::fidelity::RecordCap>,
        /// A runner's list of the frames it vouches for
        /// (`nakkash.FidelityReuse.2`), each taken from one source of its
        /// sample: its record, or frames drawn since by `frames --record`
        /// from the scene and replay this run draws. Each is read in place
        /// of drawing it, where it still draws what was drawn there.
        #[arg(long, value_name = "FILE")]
        reuse: Option<PathBuf>,
        /// Also write, into FILE, every frame's identities, pixel and mask
        /// hashes and unrounded errors, and whether it was drawn or reused,
        /// and each failed sample's diagnostic (`nakkash.FidelityRun.1`).
        /// The ledger and the printed lines do not change.
        #[arg(long, value_name = "FILE")]
        report: Option<PathBuf>,
        /// Draw each sample's frames on a GPU opened for it alone, its masks
        /// on the CPU (D183): the ledger notes, per sample, how many frames
        /// the GPU drew and how many were drawn again on the CPU after a
        /// device error. A content error more than one 8-bit level from the
        /// ledger's, either way, fails the run; compare with the CPU ledger
        /// of the same commit. Refused with `--record`, `--reuse` and
        /// `--report`, which hold the CPU's frames (D94); a sample with no GPU
        /// is not measured.
        #[arg(long, conflicts_with_all = ["record", "reuse", "report"])]
        gpu: bool,
        /// Prepare each sample into `DIR/<id>/` instead of measuring it:
        /// import it and build its lists, draw nothing and open no
        /// reference frame, and write `scene.json` and `sample.json` as a
        /// recording would, then `plan.json` (`nakkash.FramePlan.1`), the
        /// identities of the lists each frame will draw. A sample that
        /// fails is written as `failed.json`, and the run exits 1.
        #[arg(
            long,
            value_name = "DIR",
            conflicts_with_all = ["ledger", "work", "images", "record", "reuse", "report", "gpu"]
        )]
        prepare: Option<PathBuf>,
    },
    /// Draw frames of a sample recorded by `fidelity --record` or prepared
    /// by `fidelity --prepare` again, from its folder alone, and print one
    /// JSON line a frame, in index order: the content hashes of our pixels,
    /// the coverage and the shown mask, as its record names them, and each
    /// draw's time in milliseconds. Frames are drawn as the fidelity run
    /// drew them: on the CPU, at precise quality.
    Frames {
        /// The sample's record or plan folder, `DIR/<id>`, with its
        /// `scene.json` and `sample.json`.
        sample: PathBuf,
        /// The frames to draw, by index among the sample's compared frames,
        /// such as `0,3,7`.
        #[arg(long, value_name = "LIST", value_delimiter = ',', required = true)]
        frames: Vec<usize>,
        /// Refused unless `precise`: a recorded frame was drawn at precise
        /// quality.
        #[arg(long, value_enum, default_value = "precise")]
        quality: QualityArg,
        /// Refused: a recorded frame was drawn on the CPU.
        #[arg(long)]
        gpu: bool,
        /// Keep the frames drawn in DIR: each frame's pixels and masks as a
        /// record keeps them, then `DIR/draws.json` last
        /// (`nakkash.FrameDraws.1`), naming what each frame drew and what
        /// the process cost. DIR is never the sample's folder, nor a
        /// record's or a prepared sample's; its draws and frame files from
        /// before are removed first. Needs `--record-cap`.
        #[arg(long, value_name = "DIR", requires = "record_cap")]
        record: Option<PathBuf>,
        /// The most the kept frames take, in GiB, such as `1`: refused
        /// before anything is drawn when the file system holding them has
        /// less free; a frame whose files would pass it stops the run, and
        /// no `draws.json` is written.
        #[arg(long, value_name = "GIB", requires = "record")]
        record_cap: Option<commands::fidelity::RecordCap>,
        /// In a binary built with coverage counters, build and identify
        /// every listed frame's lists first, write the counters of that
        /// work (opening the sample and building the lists) to
        /// `DIR/prepare.profraw` and reset them, then draw the frames from
        /// those very lists, so the counters written at exit hold only the
        /// draws. Refused in a binary without counters, and for a DIR, or a
        /// counters' file given at start-up, holding `%`.
        #[arg(long, value_name = "DIR")]
        phases: Option<PathBuf>,
        /// Write what each frame drew to FILE, and nothing else: the frames
        /// are listed, identified and drawn as with `--record`, but no
        /// frame is kept, and FILE (`nakkash.FrameHashes.1`), written last,
        /// names what `draws.json` would: each frame's identities, hashes
        /// and times, the build, the platform, the scene and replay drawn
        /// from, and what the process cost. FILE's folder must exist, lie
        /// outside the sample's folder and hold no record, plan, failure
        /// (`failed.json`) or drawn frames; a FILE from before is removed
        /// first.
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = ["record", "record_cap", "phases"]
        )]
        hashes: Option<PathBuf>,
    },
    /// Import a project file as a scene, and print what the import mapped,
    /// defaulted, ignored or could not support yet: an `.aep`, `.prproj`,
    /// `.fcpxml`, `.motn` or `.drp` project, a `.moti`, `.moef` or `.motr`
    /// template, a `.comp` composition of nodes, a Lottie file (`.json` or
    /// `.lottie`), or a `.mogrt` template, a `.setting` file or one in a
    /// `.drfx` bundle, whose controls become the scene's slots. What a file
    /// holds says which it is, not its name.
    Import {
        /// Path to the `.aep`, `.prproj`, `.fcpxml`, `.motn`, `.moti`,
        /// `.moef`, `.motr`, `.mogrt`, `.comp`, `.setting`, `.drfx`, `.drp`,
        /// `.json` or `.lottie` file.
        project: PathBuf,
        /// The scene file to write.
        #[arg(long, short, value_name = "FILE")]
        out: PathBuf,
        /// The composition or sequence that becomes the scene, by name, or
        /// by item id (which the error on a repeated name lists) where names
        /// repeat; by default the one no other draws.
        #[arg(long, value_name = "NAME|ID")]
        comp: Option<String>,
        /// A font file or folder for the scene's `fonts`, relative to the
        /// scene file; repeat for more.
        #[arg(long = "font", value_name = "PATH")]
        fonts: Vec<String>,
        /// Find the fonts the project's text uses and the scene's `fonts`
        /// lack, pick each family's release by the glyphs and lines the
        /// project stored, and lock them beside the scene.
        #[arg(long)]
        fetch_fonts: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Trace a flat-colour picture (PNG, JPEG, TIFF, WebP or BMP) into a layered scene: one
    /// shape layer a colour, their boundaries shared, the ink on top.
    Trace(commands::trace::Args),
    /// Write a scene out for another editor. With `--project`, back into the
    /// `.aep` project it was imported from: each changed value the project
    /// stores is patched in, and every other byte is kept. With `--draft`,
    /// as a new draft folder (`draft_info.json` and its media): texts,
    /// pictures, videos and sounds stay what they are and motion becomes
    /// keys. What cannot go over is listed with why.
    #[command(group = clap::ArgGroup::new("to").required(true).args(["project", "draft"]))]
    Export {
        /// Path to the scene file.
        scene: PathBuf,
        /// The `.aep` project the scene was imported from.
        #[arg(long, value_name = "FILE")]
        project: Option<PathBuf>,
        /// Write a draft folder.
        #[arg(long)]
        draft: bool,
        /// Where to save the patched project, which may be the project
        /// itself; for a draft, the folder to make, which must not exist.
        #[arg(long, short, value_name = "PATH")]
        out: PathBuf,
        /// The composition the scene was imported from, when one was named.
        #[arg(long, value_name = "NAME", conflicts_with = "draft")]
        comp: Option<String>,
        /// Layers the draft holds as nakkash draws them, such as
        /// `card/title`, rather than to be edited.
        #[arg(
            long,
            value_name = "LAYER,...",
            value_delimiter = ',',
            requires = "draft"
        )]
        draw: Vec<String>,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Reduce a scene to the smallest one on which a predicate still holds
    /// with what it saw first, and write it, with its frames, as a case a
    /// test replays: `case.json` and `scene.json` in DIR (D103). Probes run
    /// in children of this binary, each bounded, unless `--in-process`.
    Reduce {
        /// Path to the scene file.
        scene: PathBuf,
        /// The case folder to write, created if missing.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// The frames the predicate looks at.
        #[arg(long, value_name = "N,...", value_delimiter = ',', default_value = "0")]
        frames: Vec<u32>,
        /// The nakkash binary probes run in; this one when not given.
        #[arg(long, value_name = "FILE")]
        bin: Option<PathBuf>,
        /// Run probes in this process: faster, but no limit holds them and a
        /// crash that does not unwind ends the reduction.
        #[arg(long, conflicts_with = "bin")]
        in_process: bool,
        /// The longest a probe may run, in seconds.
        #[arg(long, value_name = "S", default_value = "60")]
        probe_seconds: u64,
        /// The most resident memory a probe may hold, in MiB.
        #[arg(long, value_name = "MIB", default_value = "4096")]
        probe_mib: u64,
        /// The threads each probe draws on (`threads` sets its own).
        #[arg(long, value_name = "N", default_value = "4")]
        probe_threads: usize,
        /// A line on what the case shows, kept in it.
        #[arg(long)]
        note: Option<String>,
        /// What the reduced scene must keep true.
        #[command(subcommand)]
        predicate: commands::reduce::PredicateArg,
    },
    /// Answer one probe's request, read on stdin, on stdout: what `reduce`
    /// runs in its children (D103).
    #[command(hide = true)]
    Probe,
    /// Fonts: find the ones a scene uses and lock them.
    Fonts {
        #[command(subcommand)]
        command: FontsCommand,
    },
    /// Codec libraries: fetch the H.264 library where the system has no
    /// encoder of its own, and list what is kept (D184).
    Codecs {
        #[command(subcommand)]
        command: commands::codecs::CodecsCommand,
    },
    /// Learned models: fetch and check them, then preview and bake what a
    /// scene asks of them (D80).
    #[cfg(feature = "ml")]
    Ml {
        #[command(subcommand)]
        command: commands::ml::MlCommand,
    },
    /// Scenes generated from the format's tables, judged by metamorphic
    /// relations (D103): `calibrate` measures each relation's rule on them.
    Fuzz {
        #[command(subcommand)]
        command: commands::fuzz::FuzzCommand,
    },
    /// Agent skills: install the ones this nakkash carries into an agent's
    /// skills folder.
    Skill {
        #[command(subcommand)]
        command: commands::skill::SkillCommand,
    },
    /// Print a project file, or the project inside a `.mogrt` template: its
    /// items, layers and properties, then what the reader could not decode
    /// yet.
    Inspect {
        /// Path to the `.aep`, `.prproj`, `.fcpxml`, `.motn`, `.moti`,
        /// `.moef`, `.motr`, `.mogrt`, `.comp`, `.setting`, `.drfx`, `.drp`,
        /// `.json` or `.lottie` file.
        project: PathBuf,
        /// Print the model and the report as JSON.
        #[arg(long)]
        json: bool,
    },
}

/// The `nakkash fonts` commands.
#[derive(Subcommand)]
enum FontsCommand {
    /// Lock every font the scene's text uses and its `fonts` lack, from
    /// open-licensed sources, and download the locked files into the cache.
    /// A face already locked keeps its file.
    Fetch {
        /// Path to the scene file.
        scene: PathBuf,
        /// Resolve every face again, not only the new ones.
        #[arg(long)]
        update: bool,
        /// Only take releases whose tag or commit starts with this.
        #[arg(long, value_name = "REF")]
        release: Option<String>,
    },
}

impl Command {
    /// The file the command works on, when it works on one.
    fn file(&self) -> Option<&Path> {
        Some(match self {
            Command::Check { scene, .. }
            | Command::At { scene, .. }
            | Command::Slots { scene, .. }
            | Command::Compact { scene, .. }
            | Command::Split { scene, .. }
            | Command::Flatten { scene, .. }
            | Command::Roles { scene, .. }
            | Command::Edit { scene, .. }
            | Command::Captions { scene, .. }
            | Command::Render { scene, .. }
            | Command::Diff { scene, .. }
            | Command::Export { scene, .. }
            | Command::Vary { scene, .. }
            | Command::Reduce { scene, .. } => scene,
            Command::Migrate { instance, .. } => instance,
            Command::Frames { sample, .. } => sample,
            Command::Brief { scene, .. } => scene,
            Command::Import { project, .. } | Command::Inspect { project, .. } => project,
            Command::Trace(args) => &args.input,
            Command::Fidelity { manifest, .. } | Command::Batch { manifest, .. } => manifest,
            Command::Bench { briefs, .. } => briefs,
            Command::Fonts {
                command: FontsCommand::Fetch { scene, .. },
            } => scene,
            #[cfg(feature = "ml")]
            Command::Ml { command } => command.file(),
            Command::Skill { command } => return command.file(),
            Command::Fuzz { command } => return command.file(),
            Command::Probe | Command::Codecs { .. } => return None,
        })
    }
}

/// Offers the H.264 library the codec store keeps to the footage decoder,
/// which has no system decoder off macOS (D225). A store that cannot be read
/// leaves H.264 footage undecoded, as it was, and says why in the log.
fn offer_h264_library() {
    if cfg!(target_os = "macos") {
        return;
    }
    match commands::render::codec_libraries() {
        Ok(libraries) => {
            if let Some(path) = libraries.h264() {
                nakkash_engine::offer_h264_library(path);
            }
        }
        Err(e) => warn!("H.264 footage is not decoded: {}", e.message),
    }
}

/// The stack the command runs on, in bytes: what macOS and Linux give a
/// program. Windows gives 1 MiB, which a deep scene runs past.
const STACK: usize = 8 << 20;

/// Parses command-line arguments and runs the `nakkash` CLI.
pub fn run() -> ExitCode {
    if !cfg!(windows) {
        return run_here();
    }
    match std::thread::Builder::new()
        .name("main".to_owned())
        .stack_size(STACK)
        .spawn(run_here)
    {
        Ok(command) => command
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
        Err(_) => run_here(),
    }
}

/// Parses the arguments and runs the command on this thread.
fn run_here() -> ExitCode {
    let cli = Cli::parse();
    let stats = cli.stats.then(stats::Start::now);
    if let Some(threads) = cli.threads {
        nakkash_engine::limit_threads(threads);
    }
    if let Some(mib) = cli.mem_mib {
        nakkash_engine::limit_memory(mib.saturating_mul(1 << 20));
    }
    let format = cli.log_format.into();
    let telemetry = nakkash_engine::telemetry::init(Options {
        level: cli.log,
        format,
        timings: cli.timings,
    });
    offer_h264_library();
    if std::env::var_os(CALLED_AS).is_some_and(|name| name == "motion") {
        warn!(
            target: nakkash_engine::telemetry::DEPRECATED_TARGET,
            "`motion` is the old name of this command; run `nakkash` instead, as `motion` goes away at 1.0 (D73)"
        );
    }
    let command: &str = (&cli.command).into();
    info!(
        command,
        file = cli
            .command
            .file()
            .map(|file| tracing::field::display(file.display())),
        "running"
    );
    let result = match cli.command {
        Command::Check {
            scene,
            baseline,
            json,
            fix,
            measure,
        } => match commands::instance::is_instance(&scene) {
            true => commands::instance::check(&scene, json),
            false => commands::check::run(
                &scene,
                commands::check::Options {
                    baseline: baseline.as_deref(),
                    json,
                    fix,
                    measure: measure.map(|rules| match rules.is_empty() {
                        true => commands::Listed::All,
                        false => commands::Listed::Rules(rules),
                    }),
                },
            ),
        },
        Command::Migrate { instance, dry_run } => commands::instance::migrate(&instance, dry_run),
        Command::Brief { scene, json } => commands::brief::run(&scene, json),
        Command::Slots {
            scene,
            as_instance: true,
            all,
            out,
            ..
        } => commands::instance::as_instance(&scene, all, out.as_deref()),
        Command::Slots {
            scene,
            json,
            coverage,
            verify,
            picture,
            clip,
            mark,
            ..
        } => commands::slots::run(
            &scene,
            &commands::slots::Args {
                json,
                coverage,
                verify,
                picture,
                clip,
                mark,
            },
        ),
        Command::Roles { scene, json } => commands::roles::run(&scene, json),
        Command::Captions {
            scene,
            file,
            id,
            at,
            words,
            font,
            out,
        } => commands::captions::run(
            &scene,
            &file,
            &commands::captions::Options {
                id: &id,
                at: &at,
                words: words.map(usize::from),
                font: font.as_deref(),
                out: out.as_deref(),
            },
        ),
        Command::Compact { scene, out, json } => commands::compact::run(&scene, &out, json),
        Command::Split { scene, out } => commands::compact::split(&scene, &out),
        Command::Flatten { scene, out } => commands::compact::flatten(&scene, &out),
        Command::Batch {
            manifest,
            check,
            json,
        } => commands::batch::run(&manifest, check, json),
        Command::Vary {
            scene,
            spec,
            seed,
            count,
            axes,
            improve,
            apart,
            dry_run,
            distance,
            no_check,
            json,
            out,
        } => commands::vary::run(
            &scene,
            &commands::vary::Asked {
                spec,
                seed,
                count,
                axes,
                improve,
                apart,
                dry_run,
                distance,
                no_check,
                json,
                out,
            },
        ),
        Command::Bench {
            briefs,
            agent,
            out,
            timeout,
        } => commands::bench::run(&briefs, &agent, &out, Duration::from_secs(timeout)),
        Command::At { scene, time, ids } => commands::at::run(&scene, &time, &ids),
        Command::Edit { scene, lines } => match commands::instance::is_instance(&scene) {
            true => commands::instance::edit(&scene, &lines),
            false => commands::edit::run(&scene, &lines),
        },
        Command::Render {
            scene,
            frames,
            frame,
            beat,
            out,
            sheet,
            tile_width,
            columns,
            no_labels,
            scale,
            quality,
            dither,
            codec,
            video_quality,
            video_bitrate,
            video_size,
            keyframe_every,
            gpu,
            cache,
            digest,
        } => commands::render::Encoding::named(
            codec.as_deref(),
            video_quality.as_deref(),
            video_bitrate.as_deref(),
            video_size.as_deref(),
            keyframe_every.as_deref(),
        )
        .and_then(|encoding| {
            commands::render::run(
                &scene,
                commands::render::Request {
                    frames: frames.or(frame.map(commands::render::Frames::one)),
                    beat: beat.as_deref(),
                    out: out.as_deref().filter(|_| !digest),
                    sheet: sheet.map(|out| commands::render::SheetRequest {
                        out,
                        tile_width,
                        columns,
                        labels: !no_labels,
                    }),
                    scale,
                    quality: quality.map(Into::into),
                    dither,
                    encoding,
                    backend: commands::render::Backend::from_flag(gpu),
                    cache: cache.as_deref(),
                },
            )
        }),
        Command::Diff {
            scene,
            reference,
            fps,
            start,
            tolerance,
            json,
            images,
            ignore,
        } => commands::diff::run(
            &scene,
            &commands::diff::Args {
                reference: &reference,
                fps,
                start,
                tolerance,
                json: json.as_deref(),
                images: images.as_deref(),
                ignore: &ignore,
            },
        ),
        Command::Fidelity {
            manifest,
            only,
            prepare: Some(dir),
            ..
        } => commands::fidelity::prepare(&manifest, &dir, &only),
        Command::Fidelity {
            manifest,
            ledger,
            write,
            work,
            images,
            only,
            record,
            record_cap,
            reuse,
            report,
            gpu,
            prepare: None,
        } => commands::fidelity::run(&commands::fidelity::Args {
            manifest: &manifest,
            ledger: ledger.as_deref(),
            write,
            work: &work,
            images,
            only: &only,
            record: record.as_deref().zip(record_cap),
            reuse: reuse.as_deref(),
            report: report.as_deref(),
            gpu,
        }),
        Command::Frames {
            sample,
            frames,
            quality,
            gpu,
            record,
            record_cap,
            phases,
            hashes,
        } => commands::frames::run(
            &sample,
            &commands::frames::Args {
                frames: &frames,
                quality: quality.into(),
                gpu,
                record: record.as_deref().zip(record_cap),
                phases: phases.as_deref(),
                hashes: hashes.as_deref(),
            },
        ),
        Command::Import {
            project,
            out,
            comp,
            fonts,
            fetch_fonts,
            json,
        } => commands::import::run(
            &project,
            &nakkash_engine::ImportOptions {
                comp,
                fonts,
                ..Default::default()
            },
            &out,
            &commands::import::Args { fetch_fonts, json },
        ),
        Command::Export {
            scene,
            project,
            draft: _,
            out,
            comp,
            draw,
            json,
        } => commands::export::run(commands::export::Args {
            scene: &scene,
            to: match &project {
                Some(project) => commands::export::To::Project { project, comp },
                None => commands::export::To::Draft { draw },
            },
            out: &out,
            json,
        }),
        Command::Fonts {
            command:
                FontsCommand::Fetch {
                    scene,
                    update,
                    release,
                },
        } => commands::fonts::fetch(&scene, update, release.as_deref()),
        Command::Inspect { project, json } => commands::inspect::run(&project, json),
        Command::Reduce {
            scene,
            out,
            frames,
            bin,
            in_process,
            probe_seconds,
            probe_mib,
            probe_threads,
            note,
            predicate,
        } => commands::reduce::run(
            &scene,
            &predicate,
            &commands::reduce::Args {
                out: &out,
                frames: &frames,
                bin: bin.as_deref(),
                in_process,
                limits: nakkash_fuzz::exec::Limits {
                    wall_ms: probe_seconds.saturating_mul(1000),
                    resident_mib: probe_mib,
                },
                threads: probe_threads,
                note: note.as_deref(),
            },
        ),
        Command::Probe => commands::probe::run(),
        Command::Skill { command } => command.run(),
        Command::Codecs { command } => command.run(),
        Command::Trace(args) => commands::trace::run(&args),
        Command::Fuzz { command } => command.run(cli.stats),
        #[cfg(feature = "ml")]
        Command::Ml { command } => command.run(cli.threads),
    };
    let code = match result {
        Ok(code) => code,
        // The engine has already logged it.
        Err(d) => {
            eprintln!("error: {d}");
            ExitCode::from(d.kind.exit_code())
        }
    };
    if let Some(timings) = telemetry.timings() {
        match format {
            Format::Text => eprintln!("{}", timings.report()),
            Format::Json => log_timings(timings),
        }
    }
    if let Some(start) = stats {
        for line in start.report() {
            eprintln!("{line}");
        }
    }
    code
}

/// The timings as one `info` event per step, so the JSON log stays one
/// object per line.
fn log_timings(timings: &Timings) {
    for (step, total) in timings.steps() {
        info!(target: REPORT_TARGET, stage = %step, ms = millis(total), "timing");
    }
}

/// Returns the parsed CLI command tree, used by the binary's reference snapshot test.
#[doc(hidden)]
pub fn cli_command() -> clap::Command {
    <Cli as clap::CommandFactory>::command()
}

/// The help of an option that lists the values the code takes names those
/// values, so the reference cannot drift from what a command accepts.
#[cfg(test)]
#[path = "../tests/unit/help.rs"]
mod help;
