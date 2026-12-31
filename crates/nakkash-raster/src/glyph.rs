//! Glyph outlines as paths, so their curves are broken as finely as those of
//! every other path ([`crate::fine`]).
//!
//! The rasteriser strokes a glyph before its [`GlyphDraw::glyph_transform`],
//! so a stretched or slanted glyph gets a stroke stretched and slanted with
//! it. A [`GlyphDraw`]'s stroke is measured in its layer's units: as wide
//! across a stem as along a bar, whatever shaped the glyph ([D326]).
//!
//! [D326]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D326-text-strokes-follow-the-shaped-outline.md

use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider as _;
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};
use vello_cpu::kurbo::{Affine, BezPath};

use crate::list::GlyphDraw;

/// The outline of each glyph of `draw` where it is drawn, shaped by its
/// glyph transform, in the layer's coordinates. A glyph with no outline,
/// such as a space, gives none; `None` when the font cannot be read, a
/// glyph is not an outline of it, or the font draws some in colours.
pub(crate) fn outlines(draw: &GlyphDraw) -> Option<Vec<BezPath>> {
    let font = FontRef::from_index(draw.font.data.data(), draw.font.index).ok()?;
    let coords: Vec<NormalizedCoord> = draw
        .coords
        .iter()
        .map(|&c| NormalizedCoord::from_bits(c))
        .collect();
    // A coloured glyph may have an outline too, which is not what it shows.
    let coloured = [b"COLR", b"CBDT", b"sbix"];
    if coloured
        .iter()
        .any(|tag| font.data_for_tag(Tag::new(tag)).is_some())
    {
        return None;
    }
    let location = LocationRef::new(&coords);
    let glyphs = font.outline_glyphs();
    // Outlines are y-up; the glyph's own transform shapes them about its origin.
    let own = draw.glyph_transform.unwrap_or(Affine::IDENTITY) * Affine::FLIP_Y;
    let mut paths = Vec::with_capacity(draw.glyphs.len());
    for glyph in &draw.glyphs {
        let mut pen = Pen(BezPath::new());
        glyphs
            .get(GlyphId::new(glyph.id))?
            .draw(
                DrawSettings::unhinted(Size::new(draw.size), location),
                &mut pen,
            )
            .ok()?;
        if !pen.0.is_empty() {
            let at = Affine::translate((f64::from(glyph.x), f64::from(glyph.y)));
            pen.0.apply_affine(at * own);
            paths.push(pen.0);
        }
    }
    Some(paths)
}

/// Collects one outline as a path.
struct Pen(BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to((cx, cy), (x, y));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.curve_to((ax, ay), (bx, by), (x, y));
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

#[cfg(test)]
#[path = "../tests/unit/glyph.rs"]
mod tests;
