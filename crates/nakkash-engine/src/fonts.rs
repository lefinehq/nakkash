//! Fonts and the engine ([D39]): the faces a scene asks for, the entry that
//! names a lock in its `fonts`, and the [`LayoutJudge`] that holds
//! candidate font files against the text a project stored.
//!
//! [D39]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D039-fonts-are-resolved-before-a-render.md

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nakkash_fonts::{Cache, FontFile, Judge, LINE_OFF_CAP, LinesScore, Lock, TextScore};
use nakkash_format::text::TextContent;
use nakkash_format::{Content, Layer, Result, Scene, key};
use nakkash_import::map::StoredText;
use nakkash_scene::font_ask;
use nakkash_text::{FontAsk, FontSet, Typesetter};
use serde_json::Value;

use crate::geometry::{TEXT_TOLERANCE, check_text, content_of};

/// The extension that makes an entry of a scene's `fonts` a lock.
pub const LOCK_EXTENSION: &str = "lock";

/// Where `nakkash fonts fetch` keeps the lock of the scene at `scene`: beside
/// it, named after it (`story.json` locks in `story.fonts.lock`), so scenes
/// that share a folder never change each other's fonts.
pub fn lock_path(scene: &Path) -> PathBuf {
    let stem = scene
        .file_stem()
        .map_or_else(|| "scene".into(), |s| s.to_string_lossy());
    scene.with_file_name(format!("{stem}.fonts.{LOCK_EXTENSION}"))
}

/// Every font name the scene's text asks for, PostScript names and families
/// alike, in order and once each.
pub fn font_names(scene: &Scene) -> Vec<String> {
    let mut names = BTreeSet::new();
    for content in text_layers(scene) {
        names.extend(asks(content));
    }
    names.into_iter().collect()
}

/// Every face the scene's text asks for, each once, in order of name,
/// weight and slant: what a render looks up ([`FontSet::lookup`]).
pub fn font_asks(scene: &Scene) -> Vec<FontAsk> {
    let mut found: Vec<FontAsk> = Vec::new();
    for content in text_layers(scene) {
        let styles =
            std::iter::once(&content.base).chain(content.runs.iter().map(|run| &run.style));
        for ask in styles.map(font_ask) {
            if !found.contains(&ask) {
                found.push(ask);
            }
        }
    }
    found.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then(a.weight.total_cmp(&b.weight))
            .then(a.slant.cmp(&b.slant))
    });
    found
}

/// The faces among [`font_asks`] that `fonts` has none for, found as a
/// render finds them: what a fetch has to find.
pub fn missing_fonts(scene: &Scene, fonts: &FontSet) -> Vec<FontAsk> {
    font_asks(scene)
        .into_iter()
        .filter(|ask| fonts.lookup(ask).is_err())
        .collect()
}

/// The faces among [`missing_fonts`] whose name no face of `fonts` answers
/// to by the names its font gives it either ([`FontSet::named`]): what the
/// fetch of an import has to find. The import names the others by their
/// faces' own names ([D61]).
///
/// [D61]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md
pub fn unnamed_fonts(scene: &Scene, fonts: &FontSet) -> Vec<FontAsk> {
    missing_fonts(scene, fonts)
        .into_iter()
        .filter(|ask| fonts.named(&ask.name).is_none())
        .collect()
}

/// Adds to `fonts` every file `lock` pins, from `cache`, each once and in
/// the lock's order: how a render loads a lock, and so where it finds the
/// faces a fetch locked.
///
/// # Errors
/// A diagnostic for a file the cache lacks or whose hash differs, naming
/// the command that fetches it, or for one that is not a font.
pub fn add_locked(fonts: &mut FontSet, lock: &Lock, cache: &Cache) -> Result<usize> {
    let mut added = 0;
    for font in lock.files() {
        let bytes = cache.load(font)?;
        let source = format!("{} ({} {})", font.postscript, font.family, font.version);
        added += fonts.add_bytes(bytes, &source)?;
    }
    Ok(added)
}

/// Whether `fonts` has a face for `name`, by PostScript name or family.
pub(crate) fn has_face(fonts: &FontSet, name: &str) -> bool {
    fonts
        .faces()
        .iter()
        .any(|face| face.postscript_name == name || face.family == name)
}

/// The text of every text layer of the scene, its compositions' included.
fn text_layers(scene: &Scene) -> impl Iterator<Item = &TextContent> {
    scene
        .root
        .layers
        .iter()
        .chain(scene.comps.iter().flat_map(|c| &c.layers))
        .filter_map(text_of)
}

fn text_of(layer: &Layer) -> Option<&TextContent> {
    match &layer.content {
        Content::Text(content) => Some(content),
        _ => None,
    }
}

/// The font names one text asks for.
fn asks(content: &TextContent) -> BTreeSet<String> {
    std::iter::once(&content.base)
        .chain(content.runs.iter().map(|run| &run.style))
        .map(|style| style.font.family.clone())
        .collect()
}

/// Adds `entry` to the `fonts` of a scene written as JSON, unless it is
/// there; a new `fonts` goes before the compositions and layers, where the
/// writer puts it.
pub fn add_fonts_entry(scene: &mut Value, entry: &str) {
    let Some(object) = scene.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(fonts)) = object.get_mut(key::FONTS) {
        if !fonts.iter().any(|f| f.as_str() == Some(entry)) {
            fonts.push(Value::from(entry));
        }
        return;
    }
    let mut rebuilt = serde_json::Map::new();
    let mut placed = false;
    for (name, value) in std::mem::take(object) {
        if !placed && (name == key::COMPS || name == key::LAYERS) {
            rebuilt.insert(key::FONTS.to_owned(), Value::from(vec![entry]));
            placed = true;
        }
        rebuilt.insert(name, value);
    }
    if !placed {
        rebuilt.insert(key::FONTS.to_owned(), Value::from(vec![entry]));
    }
    *object = rebuilt;
}

/// Holds candidate font files against the lines a project stored for its
/// text ([`Judge`]): each stored text is set alone, in the scene's style,
/// with `base` and the candidates, and held line by line and glyph by
/// glyph against the stored lines.
pub struct LayoutJudge<'a> {
    scene: &'a Scene,
    texts: &'a [StoredText],
    base: FontSet,
}

impl<'a> LayoutJudge<'a> {
    /// A judge of `texts` as `scene` styles them, with the faces of `base`
    /// (such as the built-in ones and the scene's other fonts) besides the
    /// candidates.
    pub fn new(scene: &'a Scene, texts: &'a [StoredText], base: FontSet) -> Self {
        Self { scene, texts, base }
    }
}

impl Judge for LayoutJudge<'_> {
    fn judge(&mut self, files: &[FontFile<'_>]) -> Result<Vec<TextScore>> {
        let mut fonts = self.base.clone();
        for file in files {
            fonts.add_bytes(file.bytes.to_vec(), file.name)?;
        }
        let mut typesetter = Typesetter::new(fonts);
        Ok(self
            .texts
            .iter()
            .map(|text| {
                let fonts = content_of(self.scene, text)
                    .map(|content| asks(content).into_iter().collect())
                    .unwrap_or_default();
                // A text the candidates cannot set scores as unset.
                let set = check_text(self.scene, text, &mut typesetter)
                    .ok()
                    .map(|check| {
                        let mut score = LinesScore {
                            lines: check.lines.len(),
                            ..LinesScore::default()
                        };
                        for line in &check.lines {
                            let off = line.off();
                            score.lines_failing += usize::from(off > TEXT_TOLERANCE);
                            score.off += off.min(LINE_OFF_CAP);
                            if let Some((differ, compared)) = line.glyphs_differ() {
                                score.glyphs_differ += differ;
                                score.glyphs += compared;
                            }
                        }
                        score
                    });
                TextScore { fonts, set }
            })
            .collect())
    }
}

#[cfg(test)]
#[path = "../tests/unit/fonts.rs"]
mod tests;
