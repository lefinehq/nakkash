//! How well a trace draws its picture, measured on nakkash's own render of
//! the traced scene at the picture's size.
//!
//! - **Ink IoU:** the ink the trace took from the picture against the ink
//!   layer drawn alone (opaque where at least half covered): the pixels in
//!   both over the pixels in either.
//! - **Fill ΔE:** the CIEDE2000 difference between the picture and the
//!   whole render, pixel by pixel, over the pixels that are not ink, each
//!   laid over white by its alpha: the mean, and the share above 10.
//! - **Junction artefacts:** at each junction of the ink's skeleton, where
//!   three or more lines meet, the pixels within the ink's radius there
//!   and [`JUNCTION_MARGIN`] px more where the drawn ink and the traced
//!   ink disagree. A junction is an artefact (a blob, a notch, a gap) when
//!   more than [`JUNCTION_SHARE`] of its ink pixels, and more than
//!   [`JUNCTION_LEAST`], disagree.
//! - **Counts:** regions, paths and colours, from the trace.
//! - **The other form:** the same measures of the ink drawn the other way
//!   ([`Report::compare`]), strokes against fills.

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_raster::Image;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::colour::{Lab, delta_e_2000};
use crate::grid::Grid;
use crate::{InkForm, Stats, Trace};

/// A fill pixel this far off (CIEDE2000) is clearly wrong.
pub const FAR: f64 = 10.0;

/// How far past the ink's radius a junction is looked at, in px.
pub const JUNCTION_MARGIN: f64 = 2.0;
/// The share of a junction's ink pixels that may disagree before it is an
/// artefact.
pub const JUNCTION_SHARE: f64 = 0.25;
/// The fewest disagreeing pixels that make an artefact.
pub const JUNCTION_LEAST: usize = 3;

/// A render this close around a pixel (in levels, each channel, over its
/// eight neighbours) is flat there: no edge of the scene passes.
pub const FLAT: u8 = 2;
/// The fewest wrong pixels, 8-connected, that are a wrong piece.
pub const WRONG_LEAST: usize = 3;

/// The limits a trace is held to by `nakkash trace --gate`, one a measure
/// of [`Report`]. Each has a default, and a gate file (JSON, its keys
/// these names) sets the ones it names.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Gate {
    /// The least ink IoU.
    pub ink_iou: f64,
    /// The most mean ΔE of the fills.
    pub fill_delta_e: f64,
    /// The most share of fill pixels over [`FAR`].
    pub fill_far: f64,
    /// The most share of the picture that is [wrong](Report::wrong).
    pub wrong: f64,
    /// The largest wrong piece allowed, in px.
    pub wrong_largest: usize,
    /// The most share of the ink's junctions that are artefacts, held to
    /// once the ink has [`GATE_JUNCTIONS`] or more: over fewer, one
    /// artefact is a share of no meaning.
    pub junction_artefacts: f64,
}

/// The fewest junctions whose artefacts are held to a share.
pub const GATE_JUNCTIONS: usize = 20;

/// The default [`Gate::ink_iou`].
pub const GATE_INK_IOU: f64 = 0.9;
/// The default [`Gate::fill_delta_e`].
pub const GATE_FILL_DELTA_E: f64 = 2.5;
/// The default [`Gate::fill_far`].
pub const GATE_FILL_FAR: f64 = 0.05;
/// The default [`Gate::wrong`].
pub const GATE_WRONG: f64 = 0.002;
/// The default [`Gate::wrong_largest`].
pub const GATE_WRONG_LARGEST: usize = 64;
/// The default [`Gate::junction_artefacts`].
pub const GATE_JUNCTION_ARTEFACTS: f64 = 0.15;

impl Default for Gate {
    fn default() -> Gate {
        Gate {
            ink_iou: GATE_INK_IOU,
            fill_delta_e: GATE_FILL_DELTA_E,
            fill_far: GATE_FILL_FAR,
            wrong: GATE_WRONG,
            wrong_largest: GATE_WRONG_LARGEST,
            junction_artefacts: GATE_JUNCTION_ARTEFACTS,
        }
    }
}

/// A measure past its gate's limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Breach {
    /// The measure's name, as the gate file names it.
    pub measure: &'static str,
    /// What the trace measured.
    pub value: f64,
    /// The limit.
    pub limit: f64,
    /// Whether the limit is the least (else the most).
    pub least: bool,
}

impl Breach {
    /// The breach as a line of text.
    pub fn line(&self) -> String {
        let side = if self.least {
            "under its least"
        } else {
            "over its most"
        };
        format!(
            "{} {:.4} is {side} {:.4}",
            self.measure, self.value, self.limit
        )
    }

    /// The breach as JSON.
    pub fn json(&self) -> Value {
        json!({ "measure": self.measure, "value": self.value, "limit": self.limit, "least": self.least })
    }
}

impl Gate {
    /// The measures of `report` past their limits, in the gate's order. A
    /// trace with no ink passes the ink's limits, and one with fewer than
    /// [`GATE_JUNCTIONS`] junctions the artefacts'.
    pub fn check(&self, report: &Report) -> Vec<Breach> {
        let junctions = report.junctions.len();
        let artefacts = report
            .ink
            .filter(|_| junctions >= GATE_JUNCTIONS)
            .map(|m| m.artefacts as f64 / junctions as f64);
        let measures: [(&'static str, Option<f64>, f64, bool); 6] = [
            ("ink-iou", report.ink_iou, self.ink_iou, true),
            (
                "fill-delta-e",
                Some(report.fill_delta_e),
                self.fill_delta_e,
                false,
            ),
            ("fill-far", Some(report.fill_far), self.fill_far, false),
            ("wrong", Some(report.wrong), self.wrong, false),
            (
                "wrong-largest",
                Some(report.wrong_largest as f64),
                self.wrong_largest as f64,
                false,
            ),
            (
                "junction-artefacts",
                artefacts,
                self.junction_artefacts,
                false,
            ),
        ];
        measures
            .into_iter()
            .filter_map(|(measure, value, limit, least)| {
                let value = value?;
                let past = if least { value < limit } else { value > limit };
                past.then_some(Breach {
                    measure,
                    value,
                    limit,
                    least,
                })
            })
            .collect()
    }

    /// A gate from the text of a gate file: the defaults, with the limits
    /// it names.
    ///
    /// # Errors
    /// A syntax diagnostic when it is not JSON, or names a limit there is
    /// not, or gives one a value of the wrong kind.
    pub fn from_text(text: &str) -> Result<Gate> {
        serde_json::from_str(text).map_err(|e| {
            Diagnostic::new(Kind::Syntax, e.to_string()).expected(
                "a JSON object of limits: ink-iou, fill-delta-e, fill-far, wrong, wrong-largest, junction-artefacts",
            )
        })
    }
}

/// The ink of one form, measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkMeasure {
    /// How the ink was drawn.
    pub form: InkForm,
    /// Ink IoU.
    pub iou: f64,
    /// Junctions that are artefacts.
    pub artefacts: usize,
    /// Closed outline paths of the ink.
    pub paths: usize,
    /// Strokes of the ink.
    pub strokes: usize,
    /// Béziers and lines in the ink's paths and strokes.
    pub segments: usize,
}

/// A trace's measures.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Ink IoU, or `None` when the trace has no ink.
    pub ink_iou: Option<f64>,
    /// The junctions of the ink's skeleton: centre and radius, in px.
    pub junctions: Vec<[f64; 3]>,
    /// The ink as drawn, measured, when it has ink.
    pub ink: Option<InkMeasure>,
    /// The ink drawn the other way, measured, when compared.
    pub other: Option<InkMeasure>,
    /// Mean CIEDE2000 over the fill pixels.
    pub fill_delta_e: f64,
    /// The share of fill pixels more than [`FAR`] off.
    pub fill_far: f64,
    /// The share of the picture's pixels that are wrong: drawn more than
    /// [`FAR`] off where the render is [`FLAT`] all round, in pieces of
    /// [`WRONG_LEAST`] or more. An edge drawn a little off is not flat
    /// there; a region lost, recoloured or taken for ink is.
    pub wrong: f64,
    /// The wrong pieces.
    pub wrong_pieces: usize,
    /// The largest wrong piece, in px.
    pub wrong_largest: usize,
    /// The trace's counts.
    pub stats: Stats,
}

/// A pixel laid over white by its alpha, in Lab.
fn over_white(pixel: &[u8]) -> Lab {
    let a = u32::from(pixel[3]);
    let mix = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
    Lab::from_srgb([mix(pixel[0]), mix(pixel[1]), mix(pixel[2])])
}

/// Measures `trace` of `source` from `drawn`, its scene rendered, and
/// `ink_drawn`, its ink scene rendered (when it has ink).
///
/// # Errors
/// An invalid-value diagnostic when a render is not the picture's size.
pub fn measure(
    source: &Image,
    trace: &Trace,
    drawn: &Image,
    ink_drawn: Option<&Image>,
) -> Result<Report> {
    let size = (source.width(), source.height());
    for image in std::iter::once(drawn).chain(ink_drawn) {
        if (image.width(), image.height()) != size {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "a {}x{} render of a {}x{} picture",
                    image.width(),
                    image.height(),
                    size.0,
                    size.1
                ),
            )
            .expected("a render at the picture's size"));
        }
    }
    let junctions = match trace.ink_mask.contains(&true) {
        true => crate::skeleton::junctions(&crate::grid::Grid {
            width: trace.width as usize,
            height: trace.height as usize,
            cells: trace.ink_mask.clone(),
        }),
        false => Vec::new(),
    };
    let ink = ink_drawn
        .filter(|_| trace.ink_mask.contains(&true))
        .map(|ink| ink_measure(trace, ink, &junctions));
    let ink_iou = ink.map(|m| m.iou);
    let (mut total, mut far, mut count) = (0.0, 0u64, 0u64);
    let (width, height) = (size.0 as usize, size.1 as usize);
    let mut wrong = Grid::filled(width, height, false);
    let mut opaque = 0u64;
    let pairs = source
        .pixels()
        .chunks_exact(4)
        .zip(drawn.pixels().chunks_exact(4));
    for (i, ((s, d), is_ink)) in pairs.zip(&trace.ink_mask).enumerate() {
        if s[3] < 128 {
            continue;
        }
        opaque += 1;
        let e = delta_e_2000(over_white(s), over_white(d));
        wrong.cells[i] = e > FAR && flat(drawn, i % width, i / width);
        if *is_ink {
            continue;
        }
        total += e;
        far += u64::from(e > FAR);
        count += 1;
    }
    let n = count.max(1) as f64;
    let (pieces, wrong_pixels, wrong_largest) = wrong_pieces(&wrong);
    Ok(Report {
        ink_iou,
        junctions,
        ink,
        other: None,
        fill_delta_e: total / n,
        fill_far: far as f64 / n,
        wrong: wrong_pixels as f64 / opaque.max(1) as f64,
        wrong_pieces: pieces,
        wrong_largest,
        stats: trace.stats,
    })
}

/// Whether `image` is [`FLAT`] around `(x, y)`: each of its neighbours
/// within the picture within that many levels of it, alpha included.
fn flat(image: &Image, x: usize, y: usize) -> bool {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let px = image.pixels();
    let at = |x: usize, y: usize| &px[4 * (y * w + x)..4 * (y * w + x) + 4];
    let here = at(x, y);
    (y.saturating_sub(1)..(y + 2).min(h)).all(|ny| {
        (x.saturating_sub(1)..(x + 2).min(w)).all(|nx| {
            at(nx, ny)
                .iter()
                .zip(here)
                .all(|(a, b)| a.abs_diff(*b) <= FLAT)
        })
    })
}

/// The 8-connected pieces of `wrong` of [`WRONG_LEAST`] pixels or more:
/// how many, their pixels, and the largest.
fn wrong_pieces(wrong: &Grid<bool>) -> (usize, u64, usize) {
    let (w, h) = (wrong.width, wrong.height);
    let mut seen = vec![false; wrong.cells.len()];
    let mut stack = Vec::new();
    let (mut pieces, mut pixels, mut largest) = (0usize, 0u64, 0usize);
    for start in 0..wrong.cells.len() {
        if !wrong.cells[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut area = 0usize;
        while let Some(at) = stack.pop() {
            area += 1;
            let (x, y) = (at % w, at / w);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = ny * w + nx;
                    if wrong.cells[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        if area >= WRONG_LEAST {
            pieces += 1;
            pixels += area as u64;
            largest = largest.max(area);
        }
    }
    (pieces, pixels, largest)
}

/// The ink of `trace`, drawn alone as `drawn`, measured against the
/// trace's ink: its IoU and its junctions.
fn ink_measure(trace: &Trace, drawn: &Image, junctions: &[[f64; 3]]) -> InkMeasure {
    let (mut both, mut either) = (0u64, 0u64);
    let is_drawn = |i: usize| drawn.pixels()[4 * i + 3] >= 128;
    for (i, is) in trace.ink_mask.iter().enumerate() {
        let d = is_drawn(i);
        both += u64::from(*is && d);
        either += u64::from(*is || d);
    }
    let width = trace.width as usize;
    let height = trace.height as usize;
    let artefacts = junctions
        .iter()
        .filter(|&&[cx, cy, r]| {
            let reach = r + JUNCTION_MARGIN;
            let (x0, x1) = (
                (cx - reach).floor().max(0.0) as usize,
                ((cx + reach).ceil() as usize).min(width),
            );
            let (y0, y1) = (
                (cy - reach).floor().max(0.0) as usize,
                ((cy + reach).ceil() as usize).min(height),
            );
            let (mut ink, mut wrong) = (0usize, 0usize);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                    if px * px + py * py > reach * reach {
                        continue;
                    }
                    let i = y * width + x;
                    ink += usize::from(trace.ink_mask[i]);
                    wrong += usize::from(trace.ink_mask[i] != is_drawn(i));
                }
            }
            wrong > JUNCTION_LEAST && wrong as f64 > JUNCTION_SHARE * ink as f64
        })
        .count();
    let s = &trace.stats;
    InkMeasure {
        form: trace.ink_form,
        iou: both as f64 / either.max(1) as f64,
        artefacts,
        paths: s.ink_paths,
        strokes: s.ink_strokes,
        segments: s.ink_segments,
    }
}

impl InkMeasure {
    fn line(&self, junctions: usize) -> String {
        let form = match self.form {
            InkForm::Strokes => "strokes",
            InkForm::Fills => "fills",
        };
        format!(
            "{form:<8} IoU {:.4}, {} strokes and {} outlines of {} segments, {} of {junctions} junctions artefacts",
            self.iou, self.strokes, self.paths, self.segments, self.artefacts
        )
    }

    fn json(&self) -> Value {
        json!({
            "form": match self.form { InkForm::Strokes => "strokes", InkForm::Fills => "fills" },
            "iou": self.iou,
            "junction_artefacts": self.artefacts,
            "paths": self.paths,
            "strokes": self.strokes,
            "segments": self.segments,
        })
    }
}

impl Report {
    /// Adds the ink of `other`, the same picture traced with its ink drawn
    /// the other way, drawn alone as `drawn`, measured at this report's
    /// junctions.
    ///
    /// # Errors
    /// An invalid-value diagnostic when `drawn` is not the picture's size.
    pub fn compare(&mut self, other: &Trace, drawn: &Image) -> Result<()> {
        if (drawn.width(), drawn.height()) != (other.width, other.height) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "a render of another size than the picture",
            )
            .expected("a render at the picture's size"));
        }
        if other.ink_mask.contains(&true) {
            self.other = Some(ink_measure(other, drawn, &self.junctions));
        }
        Ok(())
    }

    /// The report as lines of text.
    pub fn lines(&self) -> Vec<String> {
        let s = &self.stats;
        let ink = self
            .ink_iou
            .map_or_else(|| "none (no ink)".to_owned(), |iou| format!("{iou:.4}"));
        let mut out = vec![
            format!("ink IoU        {ink}"),
            format!(
                "fill ΔE2000    mean {:.2}, {:.2} % of fill pixels over {FAR}",
                self.fill_delta_e,
                100.0 * self.fill_far
            ),
            format!(
                "wrong          {:.3} % of the picture, {} pieces, the largest {} px",
                100.0 * self.wrong,
                self.wrong_pieces,
                self.wrong_largest
            ),
            format!(
                "regions        {} fill, {} ink; {} colours",
                s.fill_regions, s.ink_regions, s.colours
            ),
            format!(
                "paths          {} fill, {} ink, {} trap",
                s.fill_paths, s.ink_paths, s.trap_paths
            ),
            format!("boundaries     {} fitted, {} segments", s.edges, s.segments),
            format!("ink width      {:.1} px", s.ink_width),
        ];
        for m in self.ink.iter().chain(&self.other) {
            out.push(format!("ink as         {}", m.line(self.junctions.len())));
        }
        out
    }

    /// The report as JSON.
    pub fn json(&self) -> Value {
        let s = &self.stats;
        json!({
            "ink_iou": self.ink_iou,
            "fill_delta_e": self.fill_delta_e,
            "fill_far": self.fill_far,
            "wrong": self.wrong,
            "wrong_pieces": self.wrong_pieces,
            "wrong_largest": self.wrong_largest,
            "colours": s.colours,
            "fill_regions": s.fill_regions,
            "ink_regions": s.ink_regions,
            "fill_paths": s.fill_paths,
            "ink_paths": s.ink_paths,
            "ink_strokes": s.ink_strokes,
            "trap_paths": s.trap_paths,
            "junctions": self.junctions.len(),
            "ink": self.ink.as_ref().map(InkMeasure::json),
            "other": self.other.as_ref().map(InkMeasure::json),
            "edges": s.edges,
            "segments": s.segments,
            "ink_width": s.ink_width,
            "bytes": s.bytes,
        })
    }
}
