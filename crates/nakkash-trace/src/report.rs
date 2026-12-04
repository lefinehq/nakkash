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
use serde_json::{Value, json};

use crate::colour::{Lab, delta_e_2000};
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
    let pairs = source
        .pixels()
        .chunks_exact(4)
        .zip(drawn.pixels().chunks_exact(4));
    for ((s, d), is_ink) in pairs.zip(&trace.ink_mask) {
        if *is_ink || s[3] < 128 {
            continue;
        }
        let e = delta_e_2000(over_white(s), over_white(d));
        total += e;
        far += u64::from(e > FAR);
        count += 1;
    }
    let n = count.max(1) as f64;
    Ok(Report {
        ink_iou,
        junctions,
        ink,
        other: None,
        fill_delta_e: total / n,
        fill_far: far as f64 / n,
        stats: trace.stats,
    })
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
