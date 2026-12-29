//! Fonts the import finds under another name or was not given.
//!
//! - A font the project names by another name of a face the import has,
//!   such as an earlier build's PostScript name ([D61]), is renamed to the
//!   face's own name. It is the same face, so it is listed, not counted.
//! - A font the import was not given ([D40]) is set in the face chosen to
//!   stand in for it, and every use is reported with the fonts it swaps, so
//!   the gap stays counted.
//! - A character no glyph is at hand for is drawn as a box ([D417]), and
//!   reported.
//! - Where a project sizes its text by the height of a line ([D388]), the
//!   letters are sized once their font is known.
//!
//! [D40]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D040-missing-fonts-are-substituted-at-import.md
//! [D388]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md
//! [D417]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D417-a-text-may-draw-boxes-for-characters-its-font-lacks.md
//! [D61]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md

use std::collections::BTreeMap;

use nakkash_format::address::{Address, Id};
use nakkash_format::{Document, Result, key};
use serde_json::{Value as Json, json};

use super::keys::num;
use super::variable::layer_lists;
use super::{Import, Mapping, read_back};
use crate::format::TextSize;

impl Import {
    /// Names the faces the project's fonts are by their own names: each
    /// font named in `renames`, by the name the project stored, becomes the
    /// PostScript name of the face it is, the same face under the name its
    /// font gives it. Each is listed in [`Mapping::renamed_fonts`], and not
    /// as unsupported: nothing is lost.
    ///
    /// # Errors
    /// An invalid diagnostic, as a bug in the import, when the scene with
    /// the new names is not a valid scene.
    pub fn rename_fonts(&mut self, renames: &BTreeMap<String, String>) -> Result<()> {
        self.swap_fonts(renames, false, |mapping, _, from, to| {
            mapping.renamed_fonts.insert(from.to_owned(), to.to_owned());
        })
    }

    /// Sets the scene's text in other faces: each font named in
    /// `substitutes`, by PostScript name, becomes the one it maps to. Every
    /// place it was used drops the outline format the project
    /// recorded for the missing font, and is reported as unsupported, as
    /// ``missing fonts, substituted (`<font> → <face>`)``, and
    /// [`Import::fonts`] lists the places under the new face.
    ///
    /// # Errors
    /// An invalid diagnostic, as a bug in the import, when the scene with
    /// the new faces is not a valid scene.
    pub fn substitute_fonts(&mut self, substitutes: &BTreeMap<String, String>) -> Result<()> {
        self.swap_fonts(substitutes, true, |mapping, at, from, to| {
            mapping.unsupported(at, format!("missing fonts, substituted (`{from} → {to}`)"));
        })
    }

    /// Writes each font of `swaps` the scene uses as the one it maps to,
    /// moves its places in [`Import::fonts`] to that one, and tells `report`
    /// of each place, with the two names. `stand_ins` says the new faces are
    /// other fonts, not the same ones under another name.
    fn swap_fonts(
        &mut self,
        swaps: &BTreeMap<String, String>,
        stand_ins: bool,
        mut report: impl FnMut(&mut Mapping, &str, &str, &str),
    ) -> Result<()> {
        let swapped: BTreeMap<&str, &str> = swaps
            .iter()
            .filter(|(from, to)| from != to && self.fonts.contains_key(*from))
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        if swapped.is_empty() {
            return Ok(());
        }
        for (from, to) in &swapped {
            let places = self.fonts.remove(*from).unwrap_or_default();
            let uses = self.fonts.entry((*to).to_owned()).or_default();
            for at in places {
                report(&mut self.mapping, &at, from, to);
                if !uses.contains(&at) {
                    uses.push(at);
                }
            }
        }
        let scene = self.json.as_object_mut().into_iter().flatten();
        let lists = scene.flat_map(|(name, value)| match name.as_str() {
            key::LAYERS => vec![value],
            key::COMPS => value
                .as_object_mut()
                .into_iter()
                .flat_map(|comps| comps.values_mut())
                .filter_map(|comp| comp.get_mut(key::LAYERS))
                .collect(),
            _ => Vec::new(),
        });
        lists
            .filter_map(Json::as_array_mut)
            .flatten()
            .for_each(|layer| {
                if stand_ins {
                    outlines_in_layer(layer, &swapped);
                }
                rename_in_layer(layer, &swapped);
            });
        self.document = read_back(&self.json)?;
        Ok(())
    }

    /// Makes the sizes of the scene's text ems, where the project gave the
    /// height of a line ([`TextSize::Line`], [D388]): `line` is the ascent
    /// and descent of a font, by PostScript name, in ems. Letters are as
    /// much smaller as their line is higher than an em, and their tracking,
    /// which a scene states in ems, stays as wide as it was. A font `line`
    /// gives none for keeps its size. A text that hangs by the top of its
    /// lines ([`Import::hung`]) then moves down to it: an em above the foot
    /// of its first line, less the font's descent ([D455]). Done once, after
    /// the fonts are those the scene is set in; doing it again changes
    /// nothing.
    ///
    /// # Errors
    /// An invalid diagnostic, as a bug in the import, when the scene with
    /// the new sizes is not a valid scene.
    ///
    /// [D388]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub fn size_by_line(&mut self, line: impl Fn(&str) -> Option<Line>) -> Result<()> {
        if std::mem::take(&mut self.text_size) == TextSize::Em {
            return Ok(());
        }
        let hung = std::mem::take(&mut self.hung);
        self.aside = hung
            .iter()
            .filter(|(_, hang)| hang.aside != 0.0)
            .map(|(at, hang)| (at.clone(), hang.aside))
            .collect();
        for (comp, layers) in layer_lists(&mut self.json) {
            for layer in layers.as_array_mut().into_iter().flatten() {
                let id = layer.get("id").and_then(Json::as_str);
                let by = id
                    .and_then(|id| id.parse::<Id>().ok())
                    .and_then(|id| hung.get(&Address::written(comp.as_deref(), id)));
                let down = size_layer_by_line(layer, by.copied().unwrap_or_default(), &line);
                if let Some(id) = layer.get("id").and_then(Json::as_str)
                    && down != 0.0
                    && let Ok(id) = id.parse::<Id>()
                {
                    let at = Address::written(comp.as_deref(), id);
                    self.settled.entry(at).or_default()[1] -= down;
                }
            }
        }
        self.document = read_back(&self.json)?;
        Ok(())
    }

    /// Moves each text that stands between two ways to align
    /// ([`Hang::aside`]) by its share of its width, which `width` gives for
    /// the layer at an address of the scene. Done once the texts are of the
    /// size and in the fonts the scene is set in; doing it again changes
    /// nothing.
    ///
    /// # Errors
    /// An invalid diagnostic, as a bug in the import, when the scene moved so
    /// is not a valid scene.
    pub fn stand_aside(
        &mut self,
        mut width: impl FnMut(&Document, &Address) -> Option<f64>,
    ) -> Result<()> {
        let aside = std::mem::take(&mut self.aside);
        if aside.is_empty() {
            return Ok(());
        }
        for (comp, layers) in layer_lists(&mut self.json) {
            let layers = layers.as_array_mut().into_iter().flatten();
            for layer in layers.filter_map(Json::as_object_mut) {
                let id = layer.get("id").and_then(Json::as_str);
                let Some(id) = id.and_then(|id| id.parse::<Id>().ok()) else {
                    continue;
                };
                let address = Address::written(comp.as_deref(), id);
                let Some(share) = aside.get(&address) else {
                    continue;
                };
                let Some(wide) = width(&self.document, &address) else {
                    continue;
                };
                // The space after its last letter is not of its width.
                let size = layer.get(key::FONT).and_then(Json::as_str);
                let size = size.and_then(|font| font.split_once(' ')?.1.parse::<f64>().ok());
                let apart = layer.get(key::STYLE).and_then(|style| style.get(TRACKING));
                let apart = apart.and_then(Json::as_f64).unwrap_or_default();
                let wide = wide - apart / 1000.0 * size.unwrap_or_default();
                let anchor = layer.entry("anchor").or_insert_with(|| json!([0, 0]));
                if let Some(at) = anchor.get_mut(0)
                    && let Some(before) = at.as_f64()
                {
                    *at = num(before + share * wide);
                    self.settled.entry(address).or_default()[0] += share * wide;
                }
            }
        }
        self.document = read_back(&self.json)?;
        Ok(())
    }

    /// Has each text layer that shows characters its font has no glyph for
    /// draw boxes for them, and reports them: `missing` gives those of the
    /// layer at an address of the scene. Done once the fonts are those the
    /// scene is set in.
    ///
    /// # Errors
    /// An invalid diagnostic, as a bug in the import, when the scene with the
    /// boxes is not a valid scene.
    pub fn box_missing_glyphs(
        &mut self,
        mut missing: impl FnMut(&Document, &Address) -> Vec<char>,
    ) -> Result<()> {
        let mut changed = false;
        for (comp, layers) in layer_lists(&mut self.json) {
            let layers = layers.as_array_mut().into_iter().flatten();
            for layer in layers.filter_map(Json::as_object_mut) {
                let id = layer.get("id").and_then(Json::as_str);
                let Some(id) = id.and_then(|id| id.parse::<Id>().ok()) else {
                    continue;
                };
                if !layer.contains_key(key::TEXT) {
                    continue;
                }
                let address = Address::written(comp.as_deref(), id);
                let characters = missing(&self.document, &address);
                if characters.is_empty() {
                    continue;
                }
                let style = layer.entry(key::STYLE).or_insert_with(|| json!({}));
                style[MISSING_GLYPHS] = json!("box");
                changed = true;
                let shown: String = characters.iter().take(MAX_SHOWN).collect();
                let more = match characters.len().saturating_sub(MAX_SHOWN) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                self.mapping.unsupported(
                    &address.to_string(),
                    format!(
                        "characters its font has no glyph for, drawn as boxes (`{shown}`{more})"
                    ),
                );
            }
        }
        if changed {
            self.document = read_back(&self.json)?;
        }
        Ok(())
    }
}

/// The style key that says what becomes of a character without a glyph.
const MISSING_GLYPHS: &str = "missing-glyphs";
/// The most characters a finding shows of those a text has no glyph for.
const MAX_SHOWN: usize = 16;

/// The ascent and descent of a font, in ems, both from the foot of a line and
/// away from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// How high above it the line goes.
    pub ascent: f64,
    /// How far below it.
    pub descent: f64,
}

/// How high the top a text hangs by is above the foot of its line, in
/// heights of the line, where its font is not at hand: that of a line of
/// 1.2 ems, a quarter of them below.
const TOP: f64 = 0.75 / 1.2;
/// How much of such a line is below its foot.
const FOOT: f64 = 0.25 / 1.2;

/// How a text hangs by the height of its lines ([D455], [D456]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
/// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hang {
    /// How much of the height is above what it hangs by: 1 for a text that
    /// hangs from its top, a half for one about its middle.
    pub by: f64,
    /// Whether that height is the font's ascent and descent, not an em above
    /// the descent.
    pub whole: bool,
    /// Whether its last animator moves what it hangs by, in px as if that
    /// height were all of its line's ([D457]).
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    pub moves: bool,
    /// Whether it is set around a circle about its layer's origin, which is
    /// as much larger or smaller as the text hangs off it.
    pub round: bool,
    /// How much of the width of its lines is left of where they would start.
    pub aside: f64,
}

/// Makes the circle about its origin that the text `layer` is set around as
/// much smaller as its letters stand `down` px inside it, so that they are
/// as far apart there as on it. Says whether it did: not where the circle
/// changes with time.
fn drawn_in(layer: &mut serde_json::Map<String, Json>, down: f64) -> bool {
    let Some(name) = layer
        .get(key::STYLE)
        .and_then(|style| style.get("path"))
        .cloned()
    else {
        return false;
    };
    let outline = layer
        .get_mut("mask")
        .and_then(Json::as_array_mut)
        .and_then(|masks| masks.iter_mut().find(|mask| mask.get("id") == Some(&name)))
        .and_then(|mask| mask.get_mut("mask"));
    let Some(outline) = outline else { return false };
    let Some(path) = outline
        .as_str()
        .and_then(|path| kurbo::BezPath::from_svg(path).ok())
    else {
        return false;
    };
    let Some(kurbo::PathEl::MoveTo(start)) = path.elements().first().copied() else {
        return false;
    };
    let far = start.to_vec2().hypot();
    let share = (far - down) / far;
    if !share.is_finite() || share <= 0.0 {
        return false;
    }
    // As short as the numbers of any scene.
    let short = |point: kurbo::Point| {
        let side = |v: f64| (v * share * 1e6).round() / 1e6;
        kurbo::Point::new(side(point.x), side(point.y))
    };
    let smaller: kurbo::BezPath = path
        .elements()
        .iter()
        .map(|element| match *element {
            kurbo::PathEl::MoveTo(to) => kurbo::PathEl::MoveTo(short(to)),
            kurbo::PathEl::LineTo(to) => kurbo::PathEl::LineTo(short(to)),
            kurbo::PathEl::QuadTo(by, to) => kurbo::PathEl::QuadTo(short(by), short(to)),
            kurbo::PathEl::CurveTo(a, b, to) => {
                kurbo::PathEl::CurveTo(short(a), short(b), short(to))
            }
            kurbo::PathEl::ClosePath => kurbo::PathEl::ClosePath,
        })
        .collect();
    *outline = Json::String(smaller.to_svg());
    let margins = layer
        .get_mut(key::STYLE)
        .and_then(|style| style.get_mut("path-margins"))
        .and_then(Json::as_array_mut);
    for margin in margins.into_iter().flatten() {
        if let Some(before) = margin.as_f64() {
            *margin = num(before * share);
        }
    }
    true
}

/// Makes the last animator of the text `layer` move its letters `share` of
/// as far as it does: its keys go straight from one to the next.
fn hang_by(layer: &mut serde_json::Map<String, Json>, share: f64) {
    let keys = layer
        .get_mut("animate")
        .and_then(Json::as_array_mut)
        .and_then(|animators| animators.last_mut())
        .and_then(|last| last.get_mut("anim"))
        .and_then(|does| does.get_mut("position"))
        .and_then(Json::as_array_mut);
    for key in keys.into_iter().flatten() {
        if let Some(down) = key.get_mut("v").and_then(|v| v.get_mut(1))
            && let Some(before) = down.as_f64()
        {
            *down = json!(num(before * share));
        }
    }
}

/// Makes the sizes of one layer's `font` and those of its `runs` ems, and
/// moves its anchor up by `hung` of the top its lines hang by, as
/// [`Import::size_by_line`] does. Gives how far up that is.
fn size_layer_by_line(layer: &mut Json, hung: Hang, line: &impl Fn(&str) -> Option<Line>) -> f64 {
    let mut up = 0.0;
    let Some(layer) = layer.as_object_mut() else {
        return up;
    };
    if hung != Hang::default()
        && let Some((name, size)) = layer
            .get(key::FONT)
            .and_then(Json::as_str)
            .and_then(|font| font.split_once(' '))
        && let Ok(size) = size.parse::<f64>()
    {
        // Shares of the height of the line: where the text hangs by all of
        // it, down to its foot, and by none.
        let [top, foot] = line(name)
            .map(|line| {
                let high = line.ascent + line.descent;
                match hung.whole {
                    true => [line.ascent / high, line.descent / high],
                    false => [(1.0 - line.descent) / high, 0.0],
                }
            })
            .filter(|[top, foot]| top.is_finite() && foot.is_finite())
            .unwrap_or(match hung.whole {
                true => [1.0 - FOOT, FOOT],
                false => [TOP, 0.0],
            });
        if hung.moves {
            hang_by(layer, top + foot);
        }
        let down = size * (top * hung.by - foot * (1.0 - hung.by));
        // One around a circle is off it already where the circle follows.
        let follows = hung.round && drawn_in(layer, down);
        let down = if follows { 0.0 } else { down };
        let style = layer.get_mut(key::STYLE).and_then(Json::as_object_mut);
        if let Some(style) = style.filter(|style| style.contains_key("path")) {
            // Off the outline it stands along, whichever way that goes.
            style.insert("baseline".into(), json!(num(-down)));
        } else {
            let anchor = layer.entry("anchor").or_insert_with(|| json!([0, 0]));
            if let Some(at) = anchor.get_mut(1)
                && let Some(before) = at.as_f64()
            {
                *at = num(before - down);
                up = down;
            }
        }
    }
    // The height of the line of `font`, once it is resized by it.
    let resize = |font: &mut Json| -> Option<f64> {
        let (name, size) = font.as_str()?.split_once(' ')?;
        let height = line(name).map(|line| line.ascent + line.descent)?;
        if !height.is_finite() || height <= 0.0 {
            return None;
        }
        let size: f64 = size.parse().ok()?;
        *font = Json::String(format!("{name} {}", num(size / height)));
        Some(height)
    };
    let track = |style: Option<&mut Json>, height: Option<f64>| {
        if let (Some(tracking), Some(height)) = (style, height)
            && let Some(value) = tracking.as_f64()
        {
            *tracking = num(value * height);
        }
    };
    // A box around more than a character goes as far past it on both sides
    // as the font goes below its lines ([D455]).
    let past = layer
        .get(key::FONT)
        .and_then(Json::as_str)
        .and_then(|font| font.split_once(' '))
        .and_then(|(name, size)| Some((line(name)?, size.parse::<f64>().ok()?)))
        .map(|(line, size)| line.descent * size / (line.ascent + line.descent))
        .filter(|past| past.is_finite());
    for name in ["box", "gradient"] {
        if let Some(boxed) = layer.get_mut(key::STYLE).and_then(|s| s.get_mut(name))
            && boxed.get("around").and_then(Json::as_str) != Some("char")
            && let Some(past) = past
            && let Some(across) = boxed.get_mut("pad").and_then(|pad| pad.get_mut(0))
            && let Some(before) = across.as_f64()
        {
            *across = num(before + past);
        }
    }
    let base = layer.get_mut(key::FONT).and_then(resize);
    track(
        layer
            .get_mut(key::STYLE)
            .and_then(|style| style.get_mut(TRACKING)),
        base,
    );
    let runs = layer.get_mut(key::RUNS).and_then(Json::as_array_mut);
    for run in runs.into_iter().flatten() {
        let height = match run.get_mut(key::FONT) {
            Some(font) => resize(font),
            None => base,
        };
        track(run.get_mut(TRACKING), height);
    }
    up
}

/// The style key that names the outline format of the project's font.
const OUTLINES: &str = "outlines";
/// The style key of the space between letters, in thousandths of an em.
const TRACKING: &str = "tracking";

/// Drops the outline format recorded for each font of one layer that another
/// face stands in for: it describes the missing font, and says nothing of how
/// the stand-in is drawn. A run keeps the format of a font of its own that
/// is not swapped.
fn outlines_in_layer(layer: &mut Json, swapped: &BTreeMap<&str, &str>) {
    let missing = |font: &Json| {
        font.as_str()
            .and_then(|font| font.split_once(' '))
            .is_some_and(|(name, _)| swapped.contains_key(name))
    };
    let Some(layer) = layer.as_object_mut() else {
        return;
    };
    let base_missing = layer.get(key::FONT).is_some_and(missing);
    let style = layer.get_mut(key::STYLE).and_then(Json::as_object_mut);
    let before = style
        .as_ref()
        .and_then(|style| style.get(OUTLINES))
        .cloned();
    let after = before.clone().filter(|_| !base_missing);
    if let Some(style) = style
        && after.is_none()
    {
        style.remove(OUTLINES);
        if style.is_empty() {
            layer.remove(key::STYLE);
        }
    }
    let runs = layer.get_mut(key::RUNS).and_then(Json::as_array_mut);
    for run in runs.into_iter().flatten().filter_map(Json::as_object_mut) {
        let stood_in = run.get(key::FONT).map_or(base_missing, missing);
        let drawn = run
            .remove(OUTLINES)
            .or_else(|| before.clone())
            .filter(|_| !stood_in);
        if drawn != after {
            run.insert(OUTLINES.into(), drawn.unwrap_or_else(|| "font".into()));
        }
    }
}

/// Renames the fonts of one layer: its `font` and those of its `runs`.
fn rename_in_layer(layer: &mut Json, swapped: &BTreeMap<&str, &str>) {
    let keys = layer.as_object_mut().into_iter().flatten();
    let fonts = keys.flat_map(|(name, value)| match name.as_str() {
        key::FONT => vec![value],
        key::RUNS => value
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter_map(|run| run.get_mut(key::FONT))
            .collect(),
        _ => Vec::new(),
    });
    for font in fonts {
        let Json::String(text) = font else { continue };
        // The import writes a font as `<PostScript name> <size>`.
        if let Some((name, size)) = text.split_once(' ')
            && let Some(to) = swapped.get(name)
        {
            *text = format!("{to} {size}");
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/map/fonts.rs"]
mod tests;
