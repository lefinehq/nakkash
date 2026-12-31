//! `nakkash export`: write a scene out for another editor, back into the
//! `.aep` project it was imported from or as a new draft folder ([D495]),
//! and print what went over and what did not.
//!
//! [D495]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D495-a-scene-is-written-as-a-draft-folder.md

use std::path::Path;
use std::process::ExitCode;
use std::time::SystemTime;

use nakkash_encode::{Codec, CodecLibraries, VideoSettings, VideoSpec, VideoWriter};
use nakkash_engine::{
    ClipFile, ClipSpec, ClipWriter, Diagnostic, DraftOptions, Kind, Result, Session,
};
use serde::Serialize;

/// What to export.
pub struct Args<'a> {
    /// The scene.
    pub scene: &'a Path,
    /// What to write it into.
    pub to: To<'a>,
    /// Where to save it.
    pub out: &'a Path,
    /// Print the report as JSON.
    pub json: bool,
}

/// What a scene is written into.
pub enum To<'a> {
    /// The project it was imported from.
    Project {
        /// That project.
        project: &'a Path,
        /// The composition it was imported from, when one was named then.
        comp: Option<String>,
    },
    /// A new draft folder.
    Draft {
        /// The layers to draw rather than carry over to be edited.
        draw: Vec<String>,
    },
}

/// Exports and prints the report.
pub fn run(args: Args<'_>) -> Result<ExitCode> {
    match args.to {
        To::Project { project, comp } => {
            let plan = nakkash_engine::export_project(args.scene, project, args.out, comp)?;
            if args.json {
                return print_json(&plan);
            }
            println!("exported `{}`", args.scene.display());
            print!("{plan}");
            println!(
                "  wrote {} ({} bytes patched)",
                args.out.display(),
                plan.patched_bytes()
            );
        }
        To::Draft { draw } => {
            let session = Session::open(args.scene)?;
            let clips = AlphaClips::here();
            let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            let options = DraftOptions {
                draw,
                clips: clips.as_ref().map(|clips| clips as &dyn ClipWriter),
                now: since.map_or(0, |now| now.as_micros() as u64),
            };
            let report = nakkash_engine::write_draft(&session, args.out, &options)?;
            if args.json {
                return print_json(&report);
            }
            println!("exported `{}`", args.scene.display());
            print!("{report}");
            println!("  wrote {}", args.out.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Prints `report` as JSON.
fn print_json(report: &impl Serialize) -> Result<ExitCode> {
    let text = serde_json::to_string_pretty(report).map_err(|e| {
        Diagnostic::new(
            Kind::Invalid,
            format!("cannot write the report as JSON: {e}"),
        )
    })?;
    println!("{text}");
    Ok(ExitCode::SUCCESS)
}

/// Writes clips in the codec of this system that keeps alpha.
struct AlphaClips {
    codec: Codec,
    libraries: CodecLibraries,
}

impl AlphaClips {
    /// The writer, or `None` on a system with no such codec.
    fn here() -> Option<AlphaClips> {
        let codec = <Codec as strum::VariantNames>::VARIANTS
            .iter()
            .filter_map(|name| Codec::named(name).ok())
            .find(|codec| codec.keeps_alpha())?;
        Some(AlphaClips {
            codec,
            libraries: CodecLibraries::default(),
        })
    }
}

impl ClipWriter for AlphaClips {
    fn extension(&self) -> &str {
        "mov"
    }

    fn start(&self, path: &Path, spec: ClipSpec) -> Result<Box<dyn ClipFile + Send>> {
        let settings = VideoSettings {
            codec: self.codec,
            quality: self.codec.default_quality(),
            bitrate: None,
            frames: Some(spec.frames),
            keyframe_every: None,
        };
        let spec = VideoSpec {
            width: spec.size.0,
            height: spec.size.1,
            fps: spec.fps,
        };
        let writer = VideoWriter::create(path, spec, settings, &self.libraries)?;
        Ok(Box::new(Clip(writer)))
    }
}

/// A clip being written.
struct Clip(VideoWriter);

impl ClipFile for Clip {
    fn push(&mut self, pixels: &[u8]) -> Result<()> {
        self.0.push(pixels)
    }

    fn finish(self: Box<Self>) -> Result<()> {
        self.0.finish().map(|_| ())
    }
}
