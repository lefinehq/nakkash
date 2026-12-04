//! How well a trace draws its picture, measured on nakkash's own render of
//! the traced scene at the picture's size.
//!
//! - **Ink IoU:** the ink the trace took from the picture against the ink
//!   layer drawn alone (opaque where at least half covered): the pixels in
//!   both over the pixels in either.
//! - **Fill ΔE:** the CIEDE2000 difference between the picture and the
//!   whole render, pixel by pixel, over the pixels that are not ink, each
//!   laid over white by its alpha: the mean, and the share above 10.
//! - **Counts:** regions, paths and colours, from the trace.

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_raster::Image;
use serde_json::{Value, json};

use crate::colour::{Lab, delta_e_2000};
use crate::{Stats, Trace};

/// A fill pixel this far off (CIEDE2000) is clearly wrong.
pub const FAR: f64 = 10.0;

/// A trace's measures.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Ink IoU, or `None` when the trace has no ink.
    pub ink_iou: Option<f64>,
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
    let ink_iou = ink_drawn
        .filter(|_| trace.ink_mask.contains(&true))
        .map(|ink| {
            let (mut both, mut either) = (0u64, 0u64);
            for (is, pixel) in trace.ink_mask.iter().zip(ink.pixels().chunks_exact(4)) {
                let drawn = pixel[3] >= 128;
                both += u64::from(*is && drawn);
                either += u64::from(*is || drawn);
            }
            both as f64 / either.max(1) as f64
        });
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
        fill_delta_e: total / n,
        fill_far: far as f64 / n,
        stats: trace.stats,
    })
}

impl Report {
    /// The report as lines of text.
    pub fn lines(&self) -> Vec<String> {
        let s = &self.stats;
        let ink = self
            .ink_iou
            .map_or_else(|| "none (no ink)".to_owned(), |iou| format!("{iou:.4}"));
        vec![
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
        ]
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
            "trap_paths": s.trap_paths,
            "edges": s.edges,
            "segments": s.segments,
            "ink_width": s.ink_width,
            "bytes": s.bytes,
        })
    }
}
