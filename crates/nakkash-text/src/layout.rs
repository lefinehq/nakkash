//! What layout produces: lines and positioned glyph runs, in pixels.
//!
//! **Coordinates.** y grows downwards. For point text the origin is where the
//! first line's baseline starts, as project files store their layouts: the
//! first baseline is at y = 0, and a centred line is centred on x = 0. For
//! box text the coordinates are the box's own: its top-left corner is
//! `(left, top)` and the first baseline sits the height of its faces'
//! lowercase `d` below the top, as the original sets it, so capitals and
//! accents may rise above the box (`first.rs`).
//! Every position is a glyph's origin on its baseline, ready for a renderer.

use std::ops::Range;

use kurbo::{Rect, Size};
use parley::FontData;
use skrifa::charmap::Charmap;
use skrifa::instance::{LocationRef, NormalizedCoord, Size as FontSize};
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};

use crate::style::Outlines;

/// A laid-out text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLayout {
    /// The lines, top to bottom.
    pub lines: Vec<Line>,
    /// The glyph runs, line by line, in visual order within a line.
    pub runs: Vec<GlyphRun>,
    /// How much [`Fit`](crate::Fit) scaled every size in the text, 1 for a
    /// text set at the sizes it was written in. Lengths the layout does not
    /// hold, such as a stroke's width, scale by it too.
    pub scale: f64,
}

/// One line of a [`TextLayout`].
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The paragraph it belongs to.
    pub paragraph: usize,
    /// The bytes of the source text it holds, without a closing `\n`.
    pub range: Range<usize>,
    /// How many UTF-16 code units it holds, as project files count characters.
    pub characters: usize,
    /// Where its first character starts.
    pub x: f64,
    /// Its baseline's y.
    pub baseline: f64,
    /// How far its characters advance, trailing spaces left out.
    pub width: f64,
    /// The largest ascent of its fonts, above the baseline.
    pub ascent: f64,
    /// The largest descent of its fonts, below the baseline.
    pub descent: f64,
    /// Each source character's advance, cumulative from `x`: entry `i` is
    /// where character `i + 1` starts. A ligature's advance is shared evenly
    /// by its characters.
    pub advances: Vec<f64>,
}

/// Glyphs of one font at one size on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRun {
    /// The line it sits on.
    pub line: usize,
    /// The input run whose style it carries, for its paint.
    pub style_run: usize,
    /// The index of its face in the [`FontSet`](crate::FontSet).
    pub face: usize,
    /// The font bytes and face index, as the renderer takes them.
    pub font: FontData,
    /// The size its glyphs advance at, in pixels: its style's size times
    /// its horizontal scale.
    pub size: f64,
    /// How much taller than [`GlyphRun::size`] its glyphs are drawn: its
    /// vertical scale over its horizontal one, 1 for type set as the font
    /// draws it. Glyphs stretch up from their baseline.
    pub stretch: f64,
    /// The outline format its glyphs are drawn as, from its style.
    pub outlines: Outlines,
    /// For a variable font, the instance's normalised axis coordinates as
    /// F2Dot14 bits; empty for a static font.
    pub coords: Vec<i16>,
    /// The glyphs, in visual order.
    pub glyphs: Vec<Glyph>,
}

/// One positioned glyph.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    /// Its id in the font.
    pub id: u32,
    /// Its origin's x.
    pub x: f64,
    /// Its origin's y: the line's baseline, less any baseline shift.
    pub y: f64,
    /// How far it advances, tracking included.
    pub advance: f64,
    /// The bytes of the source text it shows.
    pub cluster: Range<usize>,
}

/// How much larger than the font's design the outlines of a font with a
/// `CFF ` table are drawn, about each glyph's origin: measured on the corpus
/// references ([D325]).
///
/// [D325]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D325-cff-outlines-are-drawn-slightly-larger-than-their-advances.md
pub const CFF_OUTLINE_SCALE: f64 = 1.007;

impl GlyphRun {
    /// How much larger than their design the run's glyphs are drawn, about
    /// their origins: [`CFF_OUTLINE_SCALE`] when they are drawn as `CFF `
    /// outlines, by the run's [`GlyphRun::outlines`] or its font's table, 1
    /// for any other. Advances, and so the layout, do not change with it.
    pub fn outline_scale(&self) -> f64 {
        let cff = match self.outlines {
            Outlines::Cff => true,
            Outlines::TrueType => false,
            Outlines::Font => FontRef::from_index(self.font.data.data(), self.font.index)
                .is_ok_and(|font| font.table_data(Tag::new(b"CFF ")).is_some()),
        };
        if cff { CFF_OUTLINE_SCALE } else { 1.0 }
    }

    /// The box each glyph's outline covers, in the layout's coordinates (y
    /// down), at the run's size and the font's position on its axes; `None`
    /// for a glyph that draws nothing, such as a space, and for every glyph
    /// when the font cannot be read. One entry per glyph, in order.
    pub fn inks(&self) -> Vec<Option<Rect>> {
        let Ok(font) = FontRef::from_index(self.font.data.data(), self.font.index) else {
            return vec![None; self.glyphs.len()];
        };
        let coords: Vec<NormalizedCoord> = self
            .coords
            .iter()
            .map(|&c| NormalizedCoord::from_bits(c))
            .collect();
        #[expect(clippy::cast_possible_truncation, reason = "font sizes fit an f32")]
        let metrics =
            font.glyph_metrics(FontSize::new(self.size as f32), LocationRef::new(&coords));
        let scale = self.outline_scale();
        self.glyphs
            .iter()
            .map(|glyph| {
                let b = metrics.bounds(GlyphId::new(glyph.id))?;
                // An empty outline has an empty box at its origin.
                (b.x_min < b.x_max || b.y_min < b.y_max).then(|| {
                    // Outlines are y-up, about the glyph's origin.
                    Rect::new(
                        glyph.x + f64::from(b.x_min) * scale,
                        glyph.y - f64::from(b.y_max) * scale * self.stretch,
                        glyph.x + f64::from(b.x_max) * scale,
                        glyph.y - f64::from(b.y_min) * scale * self.stretch,
                    )
                })
            })
            .collect()
    }
}

impl GlyphRun {
    /// What the run's font draws for characters other than those it was
    /// laid out with, at the run's size and position on its axes, as a text
    /// animator that changes characters asks; `None` when the font cannot
    /// be read.
    pub fn glyphs(&self) -> Option<Glyphs<'_>> {
        let font = FontRef::from_index(self.font.data.data(), self.font.index).ok()?;
        Some(Glyphs {
            charmap: font.charmap(),
            font,
            coords: self
                .coords
                .iter()
                .map(|&c| NormalizedCoord::from_bits(c))
                .collect(),
            size: self.size,
        })
    }
}

/// A glyph run's font, asked for the glyph of any character and for any
/// glyph's advance ([`GlyphRun::glyphs`]).
pub struct Glyphs<'a> {
    font: FontRef<'a>,
    charmap: Charmap<'a>,
    coords: Vec<NormalizedCoord>,
    size: f64,
}

impl Glyphs<'_> {
    /// The glyph the font draws `c` with, or `None` when it has none: its
    /// character map leaves `c` out or maps it to the missing glyph.
    pub fn of(&self, c: char) -> Option<u32> {
        self.charmap
            .map(c)
            .map(|id| id.to_u32())
            .filter(|&id| id != 0)
    }

    /// How far glyph `id` advances, in px at the run's size and position
    /// on its axes, without the tracking a layout adds after it; 0 for a
    /// glyph the font does not have.
    pub fn advance(&self, id: u32) -> f64 {
        #[expect(clippy::cast_possible_truncation, reason = "font sizes fit an f32")]
        let metrics = self.font.glyph_metrics(
            FontSize::new(self.size as f32),
            LocationRef::new(&self.coords),
        );
        metrics
            .advance_width(GlyphId::new(id))
            .map_or(0.0, f64::from)
    }
}

impl std::fmt::Debug for Glyphs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Glyphs")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl TextLayout {
    /// A layout of no lines, at the sizes written.
    pub fn empty() -> TextLayout {
        TextLayout {
            lines: Vec::new(),
            runs: Vec::new(),
            scale: 1.0,
        }
    }

    /// Moves every line and glyph down by `dy`.
    pub(crate) fn shift_down(&mut self, dy: f64) {
        for line in &mut self.lines {
            line.baseline += dy;
        }
        for glyph in self.runs.iter_mut().flat_map(|run| &mut run.glyphs) {
            glyph.y += dy;
        }
    }

    /// The box the lines cover: each from its start to its width, from its
    /// ascent to its descent; an empty box at the origin when there are none.
    pub fn bounds(&self) -> Rect {
        self.lines
            .iter()
            .map(|l| {
                Rect::new(
                    l.x,
                    l.baseline - l.ascent,
                    l.x + l.width,
                    l.baseline + l.descent,
                )
            })
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::ZERO)
    }

    /// The size of [`TextLayout::bounds`].
    pub fn size(&self) -> Size {
        self.bounds().size()
    }
}

#[cfg(test)]
#[path = "../tests/unit/layout.rs"]
mod tests;
