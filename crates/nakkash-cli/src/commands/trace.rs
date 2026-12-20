//! `nakkash trace`: a flat-colour picture traced into a layered scene
//! ([D125]), checked by reading it back as a scene, and with `--report`
//! drawn again at the picture's size and measured against it.
//!
//! [D125]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D125-a-raster-picture-is-traced-into-shared-boundary-colour.md

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

use nakkash_engine::{Diagnostic, Kind, Result, Session, decode_image};
use nakkash_format::units::Color;
use nakkash_trace::{Background, Ink, InkForm, Options, Trace, report};

/// The options of `nakkash trace`.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
    /// The picture to trace: a PNG (its alpha kept) or a JPEG.
    pub input: PathBuf,
    /// The scene file to write.
    #[arg(long, short, value_name = "FILE")]
    pub out: PathBuf,
    /// The most colours, the ink included; by default every colour at
    /// least `--merge` apart is kept.
    #[arg(long, value_name = "N")]
    pub colors: Option<usize>,
    /// A fixed palette, `#RRGGBB` colours separated by commas: each pixel
    /// takes the nearest, drawn as given.
    #[arg(long, value_name = "COLOURS", value_delimiter = ',', conflicts_with_all = ["colors", "merge"])]
    pub palette: Vec<String>,
    /// Regions under this many pixels join their closest neighbour.
    #[arg(long, value_name = "PX", default_value_t = nakkash_trace::MIN_AREA)]
    pub min_area: u32,
    /// A smaller region is kept when its colour is at least this far from
    /// every neighbour's, by ΔE2000 with lightness weighed half.
    #[arg(long, value_name = "ΔE", default_value_t = nakkash_trace::KEEP)]
    pub keep: f64,
    /// Colours closer than this (ΔE2000) are one.
    #[arg(long, value_name = "ΔE", default_value_t = nakkash_trace::MERGE)]
    pub merge: f64,
    /// The colour range of the grain smoothing, in ΔE; 0 smooths nothing.
    #[arg(long, value_name = "ΔE", default_value_t = nakkash_trace::DENOISE)]
    pub denoise: f32,
    /// How the ink is drawn: `strokes` along its centrelines, each with a
    /// tapered width, or `fills`, filled outlines.
    #[arg(long, value_name = "strokes|fills", default_value = "strokes")]
    pub ink: String,
    /// Which colour is the ink: `auto` (the darkest near-neutral colour),
    /// `off`, or a `#RRGGBB` colour (the palette's nearest).
    #[arg(long, value_name = "auto|off|#RRGGBB", default_value = "auto")]
    pub ink_color: String,
    /// The widest dark band that is ink, in px; wider is a dark fill. By
    /// default three times the ink's typical line width.
    #[arg(long, value_name = "PX")]
    pub ink_width: Option<f64>,
    /// The farthest an outline may stray from the pixels' edge, in px.
    #[arg(long, value_name = "PX", default_value_t = nakkash_trace::TOLERANCE)]
    pub tolerance: f64,
    /// The least turn that is a corner, in degrees.
    #[arg(long, value_name = "DEG", default_value_t = nakkash_trace::CORNER)]
    pub corner: f64,
    /// The width of the strokes spreading each colour under the colours
    /// drawn above it, so no background shows between them, in px; 0 for
    /// none.
    #[arg(long, value_name = "PX", default_value_t = nakkash_trace::TRAP)]
    pub trap: f64,
    /// Draw the background's regions too; by default the colour around the
    /// picture's edge becomes the scene's background and is not drawn.
    #[arg(long)]
    pub keep_background: bool,
    /// Draw the traced scene at the picture's size and print how well it
    /// matches: ink IoU, the fills' ΔE, regions and paths, and the ink
    /// traced and drawn the other way (strokes or fills) beside it.
    #[arg(long)]
    pub report: bool,
    /// Report, and fail (exit 1) when a measure is past its limit: the
    /// gate's defaults, or with a file, the limits it names (D136).
    #[arg(long, value_name = "FILE", num_args = 0..=1)]
    pub gate: Option<Option<PathBuf>>,
    /// Split the figure into rig parts (head, torso, arms, hands, legs,
    /// feet, accessories), each a layer bound to a bone, arms and legs IK
    /// chains (D141).
    #[arg(long, conflicts_with_all = ["report", "gate"])]
    pub rig: bool,
    /// With `--rig`: leave the parts as cut, not filled in under their
    /// children's joints.
    #[arg(long, requires = "rig")]
    pub no_caps: bool,
    /// With `--rig`: how arms drawn over the body, which the outline does
    /// not show, are looked for (D164): `auto` runs the local segmentation
    /// model when its files are in the model store (`nakkash ml models`),
    /// else the torso's ink regions; `model` requires the model; `ink`
    /// never runs it; `off` does not look.
    #[arg(long, value_enum, default_value_t = SegmentWith::Auto, requires = "rig")]
    pub segment: SegmentWith,
    /// Print the summary as JSON.
    #[arg(long)]
    pub json: bool,
}

/// How `--rig` looks for arms drawn over the body (D164).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum SegmentWith {
    /// The model when it is in the store, else the ink regions.
    Auto,
    /// The local segmentation model (`segment.video`), or an error.
    Model,
    /// The torso's ink regions, no model.
    Ink,
    /// Not at all.
    Off,
}

impl Args {
    /// The tracer's options these arguments ask for.
    ///
    /// # Errors
    /// A syntax diagnostic for a colour that does not read.
    pub fn options(&self) -> Result<Options> {
        let colour = |text: &str, at: &str| -> Result<[u8; 3]> {
            let c = Color::from_str(text.trim()).map_err(|e| e.under(at))?;
            Ok([c.r, c.g, c.b])
        };
        let ink = match self.ink_color.as_str() {
            "auto" => Ink::Auto,
            "off" => Ink::Off,
            other if other.starts_with('#') => Ink::Colour(colour(other, "ink-color")?),
            other => {
                return Err(
                    Diagnostic::syntax(format!("`{other}` is not an ink colour"))
                        .at("ink-color")
                        .expected("`auto`, `off` or a colour, e.g. `#101010`"),
                );
            }
        };
        let ink_form = match self.ink.as_str() {
            "strokes" => InkForm::Strokes,
            "fills" => InkForm::Fills,
            other => {
                return Err(
                    Diagnostic::syntax(format!("`{other}` is not a way to draw ink"))
                        .at("ink")
                        .expected("`strokes` or `fills`"),
                );
            }
        };
        let palette = match self.palette.is_empty() {
            true => None,
            false => Some(
                self.palette
                    .iter()
                    .map(|text| colour(text, "palette"))
                    .collect::<Result<Vec<_>>>()?,
            ),
        };
        Ok(Options {
            colors: self.colors,
            palette,
            min_area: self.min_area,
            keep: self.keep,
            merge: self.merge,
            denoise: self.denoise,
            ink,
            ink_form,
            ink_width: self.ink_width,
            tolerance: self.tolerance,
            corner: self.corner,
            trap: self.trap,
            background: match self.keep_background {
                true => Background::Keep,
                false => Background::Auto,
            },
        })
    }
}

/// Traces the picture, writes the scene, reads it back, and reports.
///
/// # Errors
/// A diagnostic when the picture does not read or decode, the trace is
/// refused, the scene cannot be written, or it does not read back.
pub fn run(args: &Args) -> Result<ExitCode> {
    let options = args.options()?;
    let bytes = fs::read(&args.input).map_err(|e| Diagnostic::io("read", &args.input, &e))?;
    let image = decode_image(&bytes).map_err(|e| e.under(args.input.display().to_string()))?;
    drop(bytes);
    if args.rig {
        return rig(args, &image, options);
    }
    let trace = nakkash_trace::trace(&image, &options)?;
    let text = scene_text(&trace)?;
    fs::write(&args.out, &text).map_err(|e| Diagnostic::io("write", &args.out, &e))?;
    // Read back as any command reads it: a scene that does not is a bug here.
    let session = Session::open(&args.out)?;
    let gate = match &args.gate {
        None => None,
        Some(None) => Some(report::Gate::default()),
        Some(Some(path)) => {
            let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
            Some(report::Gate::from_text(&text).map_err(|e| e.under(path.display().to_string()))?)
        }
    };
    let report = match args.report || gate.is_some() {
        true => {
            let mut report = measure(&image, &trace, &session, &args.out)?;
            // The ink the other way, for the comparison.
            let other = Options {
                ink_form: match options.ink_form {
                    InkForm::Strokes => InkForm::Fills,
                    InkForm::Fills => InkForm::Strokes,
                },
                ..options.clone()
            };
            let other = nakkash_trace::trace(&image, &other)?;
            if let Some(drawn) = ink_render(&other, &args.out)? {
                report.compare(&other, &drawn)?;
            }
            Some(report)
        }
        false => None,
    };
    let breaches = gate.zip(report.as_ref()).map(|(g, r)| g.check(r));
    print(args, &trace, report.as_ref(), breaches.as_deref());
    Ok(match breaches.is_some_and(|b| !b.is_empty()) {
        true => ExitCode::from(1),
        false => ExitCode::SUCCESS,
    })
}

/// Splits the figure into rig parts, writes the scene, reads it back, and
/// prints the parts.
fn rig(args: &Args, image: &nakkash_engine::Image, options: Options) -> Result<ExitCode> {
    let (mut model, without) = match args.segment {
        SegmentWith::Auto => segment_model::open(false)?,
        SegmentWith::Model => segment_model::open(true)?,
        SegmentWith::Ink | SegmentWith::Off => (None, None),
    };
    let rig = nakkash_trace::rig::rig_with(
        image,
        &nakkash_trace::rig::RigOptions {
            trace: options,
            caps: !args.no_caps,
            over: args.segment != SegmentWith::Off,
        },
        model
            .as_mut()
            .map(|m| m as &mut dyn nakkash_trace::rig::Segment),
    )?;
    let segmentation = match (&rig.segmentation, &without) {
        (nakkash_trace::rig::Segmentation::InkRegions, Some(why)) => {
            format!("ink regions ({why})")
        }
        _ => rig.segmentation.label(),
    };
    let mut text = serde_json::to_string_pretty(&rig.scene()).map_err(|e| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the rigged scene does not write: {e}"),
        )
    })?;
    text.push('\n');
    fs::write(&args.out, &text).map_err(|e| Diagnostic::io("write", &args.out, &e))?;
    Session::open(&args.out)?;
    if args.json {
        println!(
            "{}",
            serde_json::json!({
                "out": args.out.display().to_string(),
                "segmentation": segmentation,
                "parts": rig.summary(),
            })
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!("wrote {}: {} parts", args.out.display(), rig.parts.len());
    println!("  arms over the body: {segmentation}");
    for p in &rig.parts {
        let parent = p.parent.map_or("-", |q| rig.parts[q].name.as_str());
        println!(
            "  {:<16} on {:<16} pivot {:>7.1} {:>7.1}  radius {:>5.1}  {} px, {} filled in",
            p.name, parent, p.pivot[0], p.pivot[1], p.radius, p.area, p.completed
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// The scene as written: pretty JSON with a closing newline.
fn scene_text(trace: &Trace) -> Result<String> {
    let mut text = serde_json::to_string_pretty(&trace.scene()).map_err(|e| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the traced scene does not write: {e}"),
        )
    })?;
    text.push('\n');
    Ok(text)
}

/// The report: the scene drawn, and its ink drawn alone.
fn measure(
    image: &nakkash_engine::Image,
    trace: &Trace,
    session: &Session,
    out: &Path,
) -> Result<report::Report> {
    let drawn = session.render(0.0)?;
    let ink = ink_render(trace, out)?;
    report::measure(image, trace, &drawn, ink.as_ref())
}

/// The ink of a trace drawn alone, when it has ink.
fn ink_render(trace: &Trace, out: &Path) -> Result<Option<nakkash_engine::Image>> {
    if !trace.ink_mask.contains(&true) {
        return Ok(None);
    }
    let text = serde_json::to_string(&trace.ink_scene()).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("the ink scene does not write: {e}"))
    })?;
    Ok(Some(Session::open_text(out, text)?.render(0.0)?))
}

/// Prints what was written, and the report when there is one.
fn print(
    args: &Args,
    trace: &Trace,
    report: Option<&report::Report>,
    breaches: Option<&[report::Breach]>,
) {
    let s = &trace.stats;
    if args.json {
        let mut value = serde_json::json!({
            "out": args.out.display().to_string(),
            "layers": trace.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>(),
        });
        value["report"] = report.map_or(serde_json::Value::Null, report::Report::json);
        value["gate"] = breaches.map_or(serde_json::Value::Null, |b| {
            serde_json::json!({
                "passed": b.is_empty(),
                "breaches": b.iter().map(report::Breach::json).collect::<Vec<_>>(),
            })
        });
        value["counts"] = serde_json::json!({
            "colours": s.colours,
            "fill_regions": s.fill_regions,
            "ink_regions": s.ink_regions,
            "fill_paths": s.fill_paths,
            "ink_paths": s.ink_paths,
            "ink_strokes": s.ink_strokes,
            "trap_paths": s.trap_paths,
        });
        println!("{value}");
        return;
    }
    println!(
        "wrote {}: {} layers, {} fill and {} ink regions, {} paths ({} fill, {} ink, {} trap), {} ink strokes",
        args.out.display(),
        trace.layers.len(),
        s.fill_regions,
        s.ink_regions,
        s.fill_paths + s.ink_paths + s.trap_paths,
        s.fill_paths,
        s.ink_paths,
        s.trap_paths,
        s.ink_strokes
    );
    if let Some(report) = report {
        for line in report.lines() {
            println!("  {line}");
        }
    }
    if let Some(breaches) = breaches {
        match breaches.is_empty() {
            true => println!("  gate           passed"),
            false => {
                for breach in breaches {
                    println!("  gate           {}", breach.line());
                }
            }
        }
    }
}

/// The local segmentation model for `--rig` (D164): SAM 2.1's graphs
/// (`segment.video` in the model lock), run on one still through the ONNX
/// runtime, when nakkash is built with `ml` and their files are in the
/// model store. Nothing is fetched here.
#[cfg(feature = "ml")]
mod segment_model {
    use nakkash_engine::{Diagnostic, Kind, Result};
    use nakkash_ml::image::Rgb8;
    use nakkash_ml::matte::Mask;
    use nakkash_ml::segment::{self, Segmenter};
    use nakkash_ml::{FETCH_COMMAND, IMPORT_COMMAND, ModelLock};
    use nakkash_onnx::Onnx;
    use nakkash_trace::rig::{Prompt, Segment};

    /// The segmenter, open.
    pub(super) struct Model {
        segmenter: Segmenter,
    }

    /// The model if its files are in the store, else why not; an error
    /// for a model `required` and missing, or one that does not open.
    pub(super) fn open(required: bool) -> Result<(Option<Model>, Option<String>)> {
        let lock = ModelLock::builtin();
        let store = super::super::ml::store()?;
        let files = lock.files();
        let missing = files
            .iter()
            .filter(|f| f.name.starts_with(segment::MODEL))
            .filter(|f| !store.files().has(f.sha256))
            .count();
        let runtime = lock
            .library_here()
            .is_ok_and(|l| store.files().has(&l.sha256));
        let why = match (missing, runtime) {
            (0, true) => None,
            (0, false) => Some("the ONNX runtime is not in the model store".to_owned()),
            (n, _) => Some(format!(
                "{n} file(s) of the segmentation model `{}` are not in the model store",
                segment::MODEL
            )),
        };
        if let Some(why) = why {
            if required {
                return Err(Diagnostic::new(Kind::Missing, why).expected(format!(
                    "the model fetched (`{FETCH_COMMAND}`) or imported (`{IMPORT_COMMAND} <folder>`)"
                )));
            }
            return Ok((None, Some(format!("no model: {why}"))));
        }
        let backend = Onnx::load(&store, &lock)?;
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let segmenter = Segmenter::open(&backend, &store, &lock, threads)?;
        Ok((Some(Model { segmenter }), None))
    }

    impl Segment for Model {
        fn name(&self) -> String {
            format!("{} (SAM 2.1)", segment::MODEL)
        }

        fn masks(
            &mut self,
            image: &nakkash_engine::Image,
            prompts: &[Prompt],
        ) -> Result<Vec<Vec<bool>>> {
            let (w, h) = (image.width() as usize, image.height() as usize);
            let rgb = Rgb8 {
                width: w,
                height: h,
                data: image
                    .pixels()
                    .chunks_exact(4)
                    .flat_map(|p| [p[0], p[1], p[2]])
                    .collect(),
            };
            let prompts: Vec<segment::Prompt> = prompts
                .iter()
                .map(|p| segment::Prompt {
                    frame: 0,
                    area: None,
                    include: vec![[p.include[0] as f32, p.include[1] as f32]],
                    exclude: p
                        .exclude
                        .iter()
                        .map(|e| [e[0] as f32, e[1] as f32])
                        .collect(),
                })
                .collect();
            Ok(self
                .segmenter
                .still(rgb, &prompts)?
                .iter()
                .map(|logits| {
                    Mask::of(logits, w, h)
                        .hard
                        .data
                        .iter()
                        .map(|&v| v > 0.5)
                        .collect()
                })
                .collect())
        }
    }
}

/// Without `ml`, there is no model to run.
#[cfg(not(feature = "ml"))]
mod segment_model {
    use nakkash_engine::{Diagnostic, Kind, Result};

    /// No model.
    pub(super) enum Model {}

    impl nakkash_trace::rig::Segment for Model {
        fn name(&self) -> String {
            match *self {}
        }

        fn masks(
            &mut self,
            _: &nakkash_engine::Image,
            _: &[nakkash_trace::rig::Prompt],
        ) -> Result<Vec<Vec<bool>>> {
            match *self {}
        }
    }

    /// No model, and why; an error for a model `required`.
    pub(super) fn open(required: bool) -> Result<(Option<Model>, Option<String>)> {
        let why = "no model: this nakkash is built without `ml`".to_owned();
        if required {
            return Err(Diagnostic::new(Kind::Missing, why)
                .expected("a nakkash built with `--features ml`"));
        }
        Ok((None, Some(why)))
    }
}
