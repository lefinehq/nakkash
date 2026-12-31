//! Reading a project file in whichever format it is (steps `read` and
//! `decode`, [D350]), finding its
//! footage files (step `footage`), importing it as a scene (step `map`),
//! setting the text of fonts the import was not given in the closest faces
//! it has (step `substitute`, [D40]), and measuring the content of the
//! layers its expressions read the size of (step `layout`): the entry
//! points for tools that import one.
//!
//! [D40]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D040-missing-fonts-are-substituted-at-import.md
//! [D350]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::{Content, Diagnostic, Result};
use nakkash_import::Project;
use nakkash_import::format::{self, FORMATS, Layered, Opened};
use nakkash_import::map::{Import, Line, Options, Unmeasured};
use nakkash_text::{Face, FontSet, Typesetter};

use crate::embedded;
use crate::fonts::has_face;
use crate::footage;
use crate::geometry::{missing_glyphs, written_text_size};
use crate::stage::{stage, stage_ok};

/// Reads the project file at `path` into the model of its format, which it
/// is in by what it holds, whatever its name (steps `read` and `decode`).
/// Of a folder that stands for one project, the project in it is read.
///
/// # Errors
/// A [`Kind::Io`](nakkash_format::Kind::Io) diagnostic when the file cannot be
/// read, an invalid one when no format recognises it, or its format's
/// diagnostic when it is not a file the reader can follow.
pub fn open(path: impl AsRef<Path>) -> Result<Box<dyn Opened>> {
    let path = path.as_ref();
    let bytes = stage("read", || {
        let path = bundled(path).unwrap_or_else(|| path.to_owned());
        fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))
    })?;
    stage("decode", || format::open(&bytes))
}

/// The project in the folder `path`, where a format has such folders.
fn bundled(path: &Path) -> Option<PathBuf> {
    if !path.is_dir() {
        return None;
    }
    FORMATS
        .iter()
        .filter_map(|format| format.bundled())
        .map(|name| path.join(name))
        .find(|project| project.is_file())
}

/// Reads the project file at `path` as the layered project its format maps
/// into a scene through (steps `read` and `decode`).
///
/// # Errors
/// As [`open`].
pub fn import(path: impl AsRef<Path>) -> Result<Project> {
    Ok(open(path)?.layered().project.into_owned())
}

/// Reads the project file at `path` and imports
/// it as a scene (steps `read`, `decode`, `footage` and `map`), with what
/// the import mapped, defaulted, ignored or could not support. A
/// template's panel becomes the scene's slots, unless `options` gives one.
///
/// Footage files are looked for where the project stores them, then by name
/// under the project's folder, and named relative to the folder of `scene`,
/// the file the scene will be saved to, or absolute without one. Still
/// pictures and vector footage found become image layers, and clips found
/// in a codec with a decoder video layers. Entries of `options.footage`,
/// `options.videos`, `options.sounds` and `options.vectors` win over what
/// is found.
///
/// The files a project's own file holds, its pictures, its sounds and the
/// fonts made of the outlines it keeps, are saved in a folder beside
/// `scene`, or in a temporary one without it (step `embedded`, [D438]).
///
/// [D438]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D438-files-inside-a-project-are-saved-beside-its-scene.md
///
/// # Errors
/// The diagnostics of [`import`], a diagnostic when the composition to
/// import cannot be chosen, or an I/O one when a file inside the project
/// cannot be saved.
pub fn import_scene(
    path: impl AsRef<Path>,
    options: &Options,
    scene: Option<&Path>,
) -> Result<Import> {
    let path = path.as_ref();
    let opened = open(path)?;
    let layered = opened.layered();
    let options = prepared(&layered, path, options, scene)?;
    stage("map", || layered.import(&options))
}

/// `options` with the footage found for `layered`, read from `path`, and
/// the files inside it saved, as [`import_scene`] imports it.
///
/// # Errors
/// An I/O diagnostic when a file inside it cannot be saved.
fn prepared(
    layered: &Layered<'_>,
    path: &Path,
    options: &Options,
    scene: Option<&Path>,
) -> Result<Options> {
    let saved = stage("embedded", || embedded::save(&layered.embedded, scene))?;
    let found = stage_ok("footage", || {
        footage::find(&layered.project, path, scene, &saved.footage)
    });
    let made = saved.fonts.iter();
    let made = made.filter_map(|font| footage::named(font, scene));
    Ok(Options {
        fonts: options.fonts.iter().cloned().chain(made).collect(),
        footage: found
            .files
            .into_iter()
            .chain(options.footage.clone())
            .collect(),
        videos: found
            .videos
            .into_iter()
            .chain(options.videos.clone())
            .collect(),
        sounds: found
            .sounds
            .into_iter()
            .chain(options.sounds.clone())
            .collect(),
        vectors: found
            .vectors
            .into_iter()
            .chain(options.vectors.clone())
            .collect(),
        ..options.clone()
    })
}

/// The most times [`measure_layouts`] imports a project again.
const MAX_LAYOUT_PASSES: usize = 8;

/// Measures what the expressions of `import` read of layers' content
/// (`sourceRectAtTime`) in the scene it wrote, set in `fonts`, and imports
/// the project at `path` again with `options` and what was measured, until
/// every rectangle read is measured (step `layout`). `import` must have its
/// fonts substituted ([`substitute_fonts`]); it is replaced by the last
/// import, substituted the same way.
///
/// - **The same code that draws.** A rectangle is what the scene's own
///   layout and drawing give the layer at that time: its glyphs as its fonts
///   shape them and its animators move them, its shapes as they are drawn
///   ([`nakkash_scene::content_rects`]).
/// - **Order.** What a layer draws can depend on expressions that read
///   other rectangles: a box sized to a title is itself measured by the
///   next. A pass measures only layers whose content has baked
///   ([`Unmeasured::settled`]), so a rectangle is measured from what the
///   layer will draw. When none has, as when a layer's content reads its own
///   rectangle, each is measured as it draws now, with the expressions that
///   wait drawn as the keys under them: the value the original reads for a
///   property while its own expression runs.
/// - **Limits.** After 8 imports again, what is still not
///   measured stays not baked, and is reported.
/// - **Fits.** Before each measurement pass, `measure_fits` widens boxes
///   for stored line breaks and writes each fitted text's written size so
///   `sourceRectAtTime` measures text as the final scene draws it rather than
///   shrunk by provisional estimates ([D512]). It runs again after the final
///   re-import so the finished scene carries final fits and box widths ([D77]).
///
/// # Errors
/// As [`import_scene`] and [`substitute_fonts`]. A scene that does not
/// compile, such as one with a glyph no font has, is not an error here: the
/// rectangles it would give are reported as not measured, with why.
///
/// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
/// [D512]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D512-measure-text-fits-before-layout-passes.md
pub fn measure_layouts(
    path: impl AsRef<Path>,
    options: &Options,
    scene: Option<&Path>,
    import: &mut Import,
    fonts: &FontSet,
) -> Result<()> {
    if import.unmeasured.is_empty() {
        return measure_fits(import, fonts);
    }
    let path = path.as_ref();
    let opened = open(path)?;
    let mut layered = opened.layered();
    let mut options = prepared(&layered, path, options, scene)?;
    for _ in 0..MAX_LAYOUT_PASSES {
        if !measure_pass(import, fonts, &mut options.layouts)? {
            break;
        }
        if !layered.texts.is_empty() {
            options.layouts.know(&layered.texts);
            layered = opened.measured(&options.layouts);
        }
        *import = stage("map", || layered.import(&options))?;
        substitute_fonts(import, fonts)?;
    }
    measure_fits(import, fonts)
}

/// Measures one pass of `import.unmeasured` into `layouts`, returning `false`
/// when nothing remains to measure. Runs [`measure_fits`] first so each text
/// layer's `fit` and widened box match the final imported scene before
/// `sourceRectAtTime` reads its rectangle ([D512]).
///
/// [D512]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D512-measure-text-fits-before-layout-passes.md
fn measure_pass(
    import: &mut Import,
    fonts: &FontSet,
    layouts: &mut nakkash_import::bake::Layouts,
) -> Result<bool> {
    if import.unmeasured.is_empty() {
        return Ok(false);
    }
    measure_fits(import, fonts)?;
    let asks = to_measure(&import.unmeasured);
    if asks.is_empty() {
        return Ok(false);
    }
    stage_ok("layout", || measure(import, &asks, fonts, layouts));
    Ok(true)
}

/// Widens each box text's box that breaks the project's lines sooner in
/// `fonts` ([`crate::box_for_breaks`]), then writes the size in each
/// fitted text's `fit` as the scene's own layout sets the text as written,
/// in `fonts` ([D77]): the space a longer text
/// shrinks or wraps into is the one this text covers, so the text as
/// imported draws as it would without `fit`. A text that cannot be set
/// keeps the size the project laid out.
///
/// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
fn measure_fits(import: &mut Import, fonts: &FontSet) -> Result<()> {
    stage("layout", || {
        let mut typesetter = Typesetter::new(fonts.clone());
        import.keep_stored_breaks(|document, address, breaks| {
            let found = crate::box_for_breaks(document.scene(), address, breaks, &mut typesetter);
            let rect = found.ok().flatten()?;
            Some([rect.x0, rect.y0, rect.width(), rect.height()])
        })?;
        import.measure_fits(|document, address| {
            let size = crate::written_text_size(document.scene(), address, &mut typesetter).ok()?;
            Some([size.width, size.height])
        })
    })
}

/// What a pass measures of `unmeasured`: the rectangles of layers whose
/// content has baked, or all of them when none has.
fn to_measure(unmeasured: &[Unmeasured]) -> Vec<&Unmeasured> {
    let settled: Vec<&Unmeasured> = unmeasured.iter().filter(|u| u.settled).collect();
    match settled.is_empty() {
        true => unmeasured.iter().collect(),
        false => settled,
    }
}

/// Measures `asks` in the scene `import` wrote, set in `fonts`, into
/// `layouts`: each text as written, without its `fit`, whose size is not
/// known before the texts are set for good ([`measure_fits`]).
fn measure(
    import: &Import,
    asks: &[&Unmeasured],
    fonts: &FontSet,
    layouts: &mut nakkash_import::bake::Layouts,
) {
    let mut typesetter = Typesetter::new(fonts.clone());
    let mut scene = import.document.scene().clone();
    let comps = std::iter::once(&mut scene.root).chain(&mut scene.comps);
    for layer in comps.flat_map(|comp| &mut comp.layers) {
        if let Content::Text(text) = &mut layer.content {
            text.fit = None;
        }
    }
    let graph = match nakkash_scene::compile(&scene, &mut typesetter) {
        Ok(graph) => graph,
        Err(error) => {
            let why = format!("the scene does not compile: {}", error.message);
            asks.iter()
                .for_each(|u| layouts.insert(&u.ask, Err(why.clone())));
            return;
        }
    };
    let placed: Vec<_> = asks
        .iter()
        .filter_map(|u| Some((u.layer.clone()?, u.ask.time, u.ask.extents)))
        .collect();
    let mut rects = nakkash_scene::content_rects(&graph, &placed).into_iter();
    for u in asks {
        let rect = match u.layer {
            Some(_) => rects.next().flatten().ok_or("the scene has no such layer"),
            None => Err("the scene leaves the layer out"),
        };
        let moved = u.layer.as_ref().and_then(|at| import.settled.get(at));
        let [right, down] = moved.copied().unwrap_or_default();
        let rect = rect.map(|r| [r.x0 - right, r.y0 - down, r.width(), r.height()]);
        layouts.insert(&u.ask, rect.map_err(str::to_owned));
    }
}

/// Gives every font of `import`'s text that `fonts` has no face for by
/// that name a face (step `substitute`).
///
/// - When a face [answers to](nakkash_text::Face::answers_to) the name, by
///   the names its font gives it ([D61]), the scene names that face by its
///   own PostScript name. It is the same face, so it is listed under
///   [`Mapping::renamed_fonts`](nakkash_import::map::Mapping::renamed_fonts)
///   and not counted as unsupported.
/// - Otherwise the face [`FontSet::fallback`] chooses stands in for it: one
///   of the same family, else the built-in Inter, at the same slant and the
///   nearest weight ([D40]). Each use is in the import's report.
///
/// Text whose size the project gives by the height of its line is then
/// sized by the fonts it has ([`Import::size_by_line`]), a stand-in's too.
///
/// Last, a text that shows a character its font has no glyph for draws boxes
/// for those ([`Import::box_missing_glyphs`], [D417]), so one sign does not
/// keep the rest of the scene from being drawn. They are in the report.
///
/// `fonts` are the fonts the scene will have: the built-in ones, those the
/// import was given, and any fetched for it.
///
/// # Errors
/// An invalid diagnostic, as a bug in the import, when the scene with the
/// new faces is not a valid scene.
///
/// [D40]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D040-missing-fonts-are-substituted-at-import.md
/// [D61]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md
/// [D417]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D417-a-text-may-draw-boxes-for-characters-its-font-lacks.md
pub fn substitute_fonts(import: &mut Import, fonts: &FontSet) -> Result<()> {
    stage("substitute", || {
        let mut renames = BTreeMap::new();
        let mut substitutes = BTreeMap::new();
        for name in import.fonts.keys().filter(|name| !has_face(fonts, name)) {
            if let Some(face) = fonts.named(name) {
                renames.insert(name.clone(), face.postscript_name.clone());
            } else if let Some(face) = fonts.fallback(name) {
                substitutes.insert(name.clone(), face.postscript_name.clone());
            }
        }
        import.rename_fonts(&renames)?;
        import.substitute_fonts(&substitutes)?;
        import.size_by_line(|name| {
            let [ascent, descent] = fonts.named(name).and_then(Face::line)?;
            Some(Line { ascent, descent })
        })?;
        let mut typesetter = Typesetter::new(fonts.clone());
        import.stand_aside(|document, address| {
            let size = written_text_size(document.scene(), address, &mut typesetter);
            size.ok().map(|size| size.width)
        })?;
        import.box_missing_glyphs(|document, address| {
            missing_glyphs(document.scene(), address, &mut typesetter).unwrap_or_default()
        })
    })
}

#[cfg(test)]
#[path = "../tests/unit/import.rs"]
mod tests;
