//! Text geometry against the layout a project stored ([D35]): each imported
//! text layer's lines, as the scene lays them out, held line by line against
//! the lines the project laid the same text out in. Stored layout is exact,
//! so text is held to a stricter limit than a compressed reference allows,
//! and a gap shows in pixels on the line it is on rather than as a fringe.
//!
//! Positions are in the layer's own coordinates, where both layouts put
//! them: point text's first baseline starts at the origin, box text's box is
//! where the project put it.
//!
//! [D35]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D035-fidelity-is-measured-against-reference-renders.md

use nakkash_format::text::{Align, MissingGlyphs, TextContent};
use nakkash_format::{Address, Content, Diagnostic, Kind, Result, Scene};
use nakkash_import::map::StoredText;
use nakkash_scene::{NodeContent, SceneGraph, set_text, set_text_as_written};
use nakkash_text::{TextLayout, Typesetter};
use serde::Serialize;

use crate::Session;

/// How far, in pixels, a line may be from the stored one before it fails:
/// a quarter pixel, under what anti-aliasing shows.
pub const TEXT_TOLERANCE: f64 = 0.25;

/// Every imported text layer's lines against the stored ones.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextGeometry {
    /// How far a line may be, in pixels, before it fails.
    pub tolerance: f64,
    /// One per stored text, in import order.
    pub texts: Vec<TextCheck>,
}

/// One text layer's lines against the stored ones.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextCheck {
    /// Where the layer is written in the scene, as the stored text names it.
    pub layer: Address,
    /// Line by line, as many as the longer layout has.
    pub lines: Vec<LineCheck>,
}

/// One line of both layouts; a side is missing when that layout has fewer
/// lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineCheck {
    /// The project's line.
    pub stored: Option<LineGeometry>,
    /// The scene's line.
    pub ours: Option<LineGeometry>,
}

/// Where a line sits, as both layouts can say it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineGeometry {
    /// How many characters (UTF-16 code units) it holds, a paragraph's end
    /// counting as one, as projects count them.
    pub characters: usize,
    /// Where its first character starts.
    pub start: f64,
    /// Its baseline's y.
    pub baseline: f64,
    /// How far all its characters advance, trailing white space included,
    /// as a project stores it.
    pub width: f64,
    /// Each character's advance, cumulative from `start`; empty where the
    /// project stores none.
    pub advances: Vec<f64>,
    /// The glyph ids it is set in. The project stores one per character, its
    /// paragraph's end included; empty where it stores none.
    pub glyphs: Vec<u32>,
}

impl LineCheck {
    /// The largest distance between the two lines, in pixels: of their
    /// starts, ends, baselines and shared advances; infinite when a side is
    /// missing or the lines break at other characters.
    pub fn off(&self) -> f64 {
        let (Some(stored), Some(ours)) = (&self.stored, &self.ours) else {
            return f64::INFINITY;
        };
        if stored.characters != ours.characters {
            return f64::INFINITY;
        }
        let advances = stored
            .advances
            .iter()
            .zip(&ours.advances)
            .map(|(a, b)| (a - b).abs());
        [
            (stored.start - ours.start).abs(),
            (stored.start + stored.width - ours.start - ours.width).abs(),
            (stored.baseline - ours.baseline).abs(),
        ]
        .into_iter()
        .chain(advances)
        .fold(0.0, f64::max)
    }

    /// How many of the stored glyph ids the scene sets another glyph for, or
    /// none, and how many were compared; none when a side is missing or the
    /// project stores no glyphs. A different glyph for the same character
    /// means another version of the font.
    pub fn glyphs_differ(&self) -> Option<(usize, usize)> {
        let (stored, ours) = (&self.stored.as_ref()?.glyphs, &self.ours.as_ref()?.glyphs);
        if stored.is_empty() {
            return None;
        }
        // The project's glyph for the paragraph's end has none of ours.
        let stored = match stored.len() == ours.len() + 1 {
            true => &stored[..ours.len()],
            false => &stored[..],
        };
        let differ = stored.iter().zip(ours).filter(|(a, b)| a != b).count()
            + stored.len().abs_diff(ours.len());
        Some((differ, stored.len()))
    }

    /// The scene's width less the stored one, or none when a side is missing.
    pub fn width_gap(&self) -> Option<f64> {
        Some(self.ours.as_ref()?.width - self.stored.as_ref()?.width)
    }
}

impl TextCheck {
    /// The largest [`LineCheck::off`] of its lines; zero without lines.
    pub fn off(&self) -> f64 {
        self.lines.iter().map(LineCheck::off).fold(0.0, f64::max)
    }

    /// The line with the largest [`LineCheck::off`], counted from 0.
    pub fn worst_line(&self) -> Option<usize> {
        (0..self.lines.len()).max_by(|&a, &b| self.lines[a].off().total_cmp(&self.lines[b].off()))
    }
}

impl TextGeometry {
    /// The texts with a line past the tolerance.
    pub fn failing(&self) -> impl Iterator<Item = &TextCheck> {
        self.texts.iter().filter(|text| text.off() > self.tolerance)
    }
}

impl Session {
    /// Holds each of `stored`'s text layers, laid out by this scene, against
    /// the lines the project stored for it.
    ///
    /// # Errors
    /// As [`Session::graph`], or a missing-value diagnostic when a stored
    /// text names a layer the scene has not, or one that is not text.
    pub fn text_geometry(&self, stored: &[StoredText]) -> Result<TextGeometry> {
        let graph = self.graph()?;
        let texts = stored
            .iter()
            .map(|text| Ok(check(text, layout_of(graph, text)?)))
            .collect::<Result<_>>()?;
        Ok(TextGeometry {
            tolerance: TEXT_TOLERANCE,
            texts,
        })
    }
}

/// Holds one stored text against `scene`'s layer, set by `typesetter`
/// alone, without compiling the rest of the scene: how candidate fonts are
/// held against a project's text before the scene has all its fonts.
///
/// # Errors
/// A missing-value diagnostic when the scene has no such text layer, or the
/// typesetter's when its fonts lack one the text asks for.
pub fn check_text(
    scene: &Scene,
    text: &StoredText,
    typesetter: &mut Typesetter,
) -> Result<TextCheck> {
    let node = set_text(content_of(scene, text)?, typesetter)?;
    Ok(check(text, &node.layout))
}

/// The size the text layer at `layer` covers as written, its `fit` left
/// out: the [`TextLayout::size`] an import writes as the size the fit keeps
/// a replacement in ([D77]), so the original text fits at scale 1. Set by
/// `typesetter` alone, without compiling the rest of the scene.
///
/// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
///
/// # Errors
/// A missing-value diagnostic when the scene has no such text layer, or the
/// typesetter's when its fonts lack one the text asks for.
pub fn written_text_size(
    scene: &Scene,
    layer: &Address,
    typesetter: &mut Typesetter,
) -> Result<nakkash_raster::kurbo::Size> {
    let node = set_text_as_written(text_at(scene, layer)?, typesetter)?;
    Ok(node.layout.size())
}

/// The characters the text layer at `layer` shows, its own and those of its
/// keys, that their font in `typesetter` has no glyph for, each once in the
/// order shown; none for a text that cannot be set for another reason.
///
/// # Errors
/// A missing-value diagnostic when the scene has no such text layer.
pub(crate) fn missing_glyphs(
    scene: &Scene,
    layer: &Address,
    typesetter: &mut Typesetter,
) -> Result<Vec<char>> {
    let content = text_at(scene, layer)?;
    let keyed = content.keys.iter().map(|key| content.with_words(&key.text));
    let mut missing = Vec::new();
    for mut content in std::iter::once(content.clone()).chain(keyed) {
        if set_text_as_written(&content, typesetter).is_ok() {
            continue;
        }
        for run in &mut content.runs {
            run.style.missing_glyphs = MissingGlyphs::Box;
        }
        let Ok(node) = set_text_as_written(&content, typesetter) else {
            continue;
        };
        let glyphs = node.layout.runs.iter().flat_map(|run| &run.glyphs);
        for glyph in glyphs.filter(|glyph| glyph.id == 0) {
            let shown = content.text.get(glyph.cluster.clone()).unwrap_or_default();
            for character in shown.chars() {
                if !missing.contains(&character) {
                    missing.push(character);
                }
            }
        }
    }
    Ok(missing)
}

/// How much wider than its own [`box_for_breaks`] may make a box.
const MOST_WIDENED: f64 = 1.5;

/// The box in which the box text at `layer`, set by `typesetter` as
/// written, breaks its lines after `breaks` characters each (counted as
/// [`LineGeometry::characters`] counts them), when its own box breaks them
/// sooner: the narrowest such box, to a hundredth of a pixel and at most
/// half as wide again, grown about where its lines align. A
/// substitute wider than the project's font breaks lines the project laid
/// out whole; this box keeps them whole, the type at its size, as a point
/// text's fit is measured in the scene's own fonts ([D77]).
///
/// `None` for point text, for lines that already break as `breaks` says or
/// break later, and when no such box is found.
///
/// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
///
/// # Errors
/// A missing-value diagnostic when the scene has no such text layer, or the
/// typesetter's when its fonts lack one the text asks for.
pub fn box_for_breaks(
    scene: &Scene,
    layer: &Address,
    breaks: &[usize],
    typesetter: &mut Typesetter,
) -> Result<Option<nakkash_raster::kurbo::Rect>> {
    let content = text_at(scene, layer)?;
    let Some(frame) = content.frame else {
        return Ok(None);
    };
    let mut lines_at = |width: f64| -> Result<Vec<usize>> {
        let widened = TextContent {
            frame: Some(frame.with_size((width, frame.height()))),
            ..content.clone()
        };
        Ok(line_characters(
            &set_text_as_written(&widened, typesetter)?.layout,
        ))
    };
    if lines_at(frame.width())?.len() <= breaks.len() {
        return Ok(None);
    }
    let (mut narrow, mut wide) = (frame.width(), frame.width() * MOST_WIDENED);
    if lines_at(wide)?.len() > breaks.len() {
        return Ok(None);
    }
    // Lines only lengthen as the box widens: halve the span between a box
    // that breaks them sooner and one that does not, to under a hundredth.
    while wide - narrow > 0.005 {
        let middle = f64::midpoint(narrow, wide);
        match lines_at(middle)?.len() > breaks.len() {
            true => narrow = middle,
            false => wide = middle,
        }
    }
    let width = (wide * 100.0).ceil() / 100.0;
    if lines_at(width)? != breaks {
        return Ok(None);
    }
    let grown = width - frame.width();
    let shift = match content.paragraphs.first().map(|p| p.align) {
        Some(Align::Center | Align::JustifyCenter) => grown / 2.0,
        Some(Align::Right | Align::JustifyRight) => grown,
        _ => 0.0,
    };
    Ok(Some(
        frame
            .with_origin((frame.x0 - shift, frame.y0))
            .with_size((width, frame.height())),
    ))
}

/// How many characters each line of `layout` holds, a paragraph's end
/// counting as one, as projects count them.
fn line_characters(layout: &TextLayout) -> Vec<usize> {
    layout
        .lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let ends_paragraph = layout
                .lines
                .get(i + 1)
                .is_none_or(|next| next.paragraph != line.paragraph);
            line.characters + usize::from(ends_paragraph)
        })
        .collect()
}

fn check(text: &StoredText, layout: &TextLayout) -> TextCheck {
    TextCheck {
        layer: text.layer.clone(),
        lines: lines(text, layout),
    }
}

/// The text of the layer `text` names, as `scene` writes it.
pub(crate) fn content_of<'s>(scene: &'s Scene, text: &StoredText) -> Result<&'s TextContent> {
    text_at(scene, &text.layer)
}

/// The text of the layer at `address`, as `scene` writes it.
fn text_at<'s>(scene: &'s Scene, address: &Address) -> Result<&'s TextContent> {
    let layer = scene.find(address).ok_or_else(|| unknown(address))?;
    match &layer.content {
        Content::Text(content) => Ok(content),
        _ => Err(Diagnostic::new(
            Kind::Missing,
            format!("layer `{address}` holds no text to check"),
        )),
    }
}

/// The scene's layout of the layer `text` names.
fn layout_of<'g>(graph: &'g SceneGraph, text: &StoredText) -> Result<&'g TextLayout> {
    let node = graph
        .find(&text.layer)
        .ok_or_else(|| unknown(&text.layer))?;
    match &node.content {
        NodeContent::Text { text, .. } => Ok(&text.layout),
        _ => Err(Diagnostic::new(
            Kind::Missing,
            format!("layer `{}` holds no text to check", text.layer),
        )),
    }
}

/// Both layouts' lines, side by side.
fn lines(text: &StoredText, layout: &TextLayout) -> Vec<LineCheck> {
    if layout.lines.is_empty()
        && let [line] = text.lines.as_slice()
        && line.segments.iter().map(|s| s.characters).sum::<usize>() <= 1
        && line.segments.iter().map(|s| s.width).sum::<f64>() == 0.0
    {
        // An empty text stores a single placeholder line for its closing break.
        return Vec::new();
    }
    let stored: Vec<LineGeometry> = text
        .lines
        .iter()
        .map(|line| {
            let start = line
                .segments
                .first()
                .map_or(0.0, |segment| segment.origin[0]);
            LineGeometry {
                characters: line.segments.iter().map(|s| s.characters).sum(),
                start: line.origin[0] + start,
                baseline: line.baseline,
                width: line.segments.iter().map(|s| s.width).sum(),
                // Cumulative from the line's start already, as ours are.
                advances: line
                    .segments
                    .iter()
                    .flat_map(|s| s.advances.iter().copied())
                    .collect(),
                glyphs: line
                    .segments
                    .iter()
                    .flat_map(|s| s.glyphs.iter().copied())
                    .collect(),
            }
        })
        .collect();
    let ours: Vec<LineGeometry> = layout
        .lines
        .iter()
        .zip(line_characters(layout))
        .enumerate()
        .map(|(i, (line, characters))| LineGeometry {
            characters,
            start: line.x,
            baseline: line.baseline,
            // A project's width is all its characters advance, trailing
            // white space included: where the last advance ends.
            width: line.advances.last().copied().unwrap_or(0.0),
            advances: line.advances.clone(),
            glyphs: layout
                .runs
                .iter()
                .filter(|run| run.line == i)
                .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.id))
                .collect(),
        })
        .collect();
    (0..stored.len().max(ours.len()))
        .map(|i| LineCheck {
            stored: stored.get(i).cloned(),
            ours: ours.get(i).cloned(),
        })
        .collect()
}

/// The diagnostic for a stored text naming a layer the scene has not.
fn unknown(layer: &Address) -> Diagnostic {
    Diagnostic::new(Kind::Missing, format!("the scene has no layer `{layer}`"))
        .expected("the layer the import wrote for this text")
}

#[cfg(test)]
#[path = "../tests/unit/geometry.rs"]
mod tests;
