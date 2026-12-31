//! The formats an import reads, each behind one interface, and the choice
//! between them by what a file holds, never by its name ([D350]).
//!
//! - A [`Format`] recognises its files by their first bytes and reads one
//!   into a model of its own, an [`Opened`] file. `nakkash inspect` prints
//!   that model.
//! - An [`Opened`] file gives its content as a [`Layered`] project: the
//!   compositions, layers, effects by match name, text and keys that every
//!   format maps into a scene through ([`crate::map`]), with what it could
//!   not carry over already in the report. The tables, the text, the time,
//!   the slots and the report are written once, there.
//!
//! A new format is a module with those two and a line in [`FORMATS`].
//!
//! [D350]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md

use std::borrow::Cow;
use std::fmt;

use nakkash_format::{Diagnostic, Kind, Result};
use serde::Serialize;
use serde_json::Value as Json;

use crate::bake::{Layouts, TextAt};
use crate::map::{ExpressionReport, Import, Options, import_layered};
use crate::model::Project;
use crate::report::Report;
use crate::template::Control;
use crate::{decode, drfx, drp, fcpxml, lottie, motn, nodes, prproj, template};

/// One file format the import reads.
pub trait Format: fmt::Debug + Sync {
    /// What messages call it: its extension, such as `.aep`.
    fn extension(&self) -> &'static str;

    /// The extensions of other files that hold the same, such as those of
    /// templates.
    fn siblings(&self) -> &'static [&'static str] {
        &[]
    }

    /// Whether `file` is one of its files, by what it holds. It looks at as
    /// little as tells its files from every other format's.
    fn recognises(&self, file: &[u8]) -> bool;

    /// Reads `file` into the format's own model.
    ///
    /// # Errors
    /// A diagnostic when the file is damaged, or holds nothing the format
    /// can follow. What it holds that the reader does not know is no error:
    /// it goes into the reports.
    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>>;

    /// The name of the project in a folder that stands for one file, for a
    /// format whose application saves such folders.
    fn bundled(&self) -> Option<&'static str> {
        None
    }
}

/// A file read into its format's own model. It prints as the readable tree
/// `nakkash inspect` shows.
pub trait Opened: fmt::Display + fmt::Debug {
    /// The model as JSON, as `nakkash inspect --json` prints it.
    ///
    /// # Errors
    /// An invalid diagnostic when the model cannot be written as JSON.
    fn model(&self) -> Result<Json>;

    /// What the file holds, counted, and what the reader passed over.
    fn report(&self) -> Report;

    /// The file's content as the layered project every format maps through.
    fn layered(&self) -> Layered<'_>;

    /// As [`Opened::layered`], where the format's own expressions read the
    /// sizes of texts that `layouts` has: those [`Layered::texts`] asked for
    /// before.
    fn measured(&self, layouts: &Layouts) -> Layered<'_> {
        let _ = layouts;
        self.layered()
    }
}

/// A file's content in the model every format maps into a scene through:
/// compositions of layers, with properties and effects by match name.
#[derive(Debug, Clone)]
pub struct Layered<'a> {
    /// The project.
    pub project: Cow<'a, Project>,
    /// The panel of the template the project came from, empty without one:
    /// its controls become the scene's slots ([D53]).
    ///
    /// [D53]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md
    pub panel: Cow<'a, [Control]>,
    /// The panels of compositions, by their item ids, in a file where each
    /// may have one of its own: that of the composition imported stands for
    /// [`Layered::panel`].
    pub panels: Vec<(u32, Vec<Control>)>,
    /// What the format already has to report: what its model holds that the
    /// project cannot. The report of an import opens with those of what it
    /// draws.
    pub notes: Vec<Note>,
    /// What the expressions the format evaluates itself became. Those the
    /// project keeps are evaluated, and reported, by the import.
    pub expressions: Vec<Evaluated>,
    /// Its texts store the lines they were laid out in, which an import
    /// compares its own with.
    pub stores_lines: bool,
    /// What the sizes of its texts measure.
    pub text_size: TextSize,
    /// The files inside the project's own, which its footage names or its
    /// texts are set in: they are saved beside the scene.
    pub embedded: Cow<'a, [Embedded]>,
    /// Where the effects of a layer run.
    pub effects: EffectSpace,
    /// The texts whose sizes the format's own expressions read and were not
    /// given ([`Opened::measured`]).
    pub texts: Vec<TextAt>,
}

/// A file inside a project's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Embedded {
    /// The name its footage has for it, a file name without a folder.
    pub name: String,
    /// What it holds.
    pub bytes: Vec<u8>,
    /// It is a font its texts are set in, not footage.
    pub font: bool,
}

/// Where the effects of a flat layer of shapes or text run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EffectSpace {
    /// On what the layer draws once it is in its place, in px of its
    /// composition.
    #[default]
    Placed,
    /// On what the layer draws before its transform, which then moves, turns
    /// and scales the result.
    Own,
}

/// What the size a format gives a text measures ([D388]).
///
/// [D388]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextSize {
    /// The font's em, as a scene's does.
    #[default]
    Em,
    /// A line of the font: its ascent and descent together. How large the
    /// letters are then depends on the font, so the import sets them once
    /// it knows the fonts ([`Import::size_by_line`]).
    Line,
}

/// Something of a file its [`Layered`] project does not carry over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The composition it is in, by its item id: a scene that does not draw
    /// that one has nothing to report. None for the whole file.
    pub item: Option<u32>,
    /// Where it is, as the report writes places.
    pub at: String,
    /// What it is, and what is done in its place.
    pub what: String,
}

/// What an expression of a file became before the project was made.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluated {
    /// The composition it is in, by its item id, as a [`Note`]'s.
    pub item: u32,
    /// What it became.
    pub report: ExpressionReport,
}

impl<'a> Layered<'a> {
    /// `project`, with no panel and nothing to report yet.
    pub fn of(project: &'a Project) -> Layered<'a> {
        Layered {
            project: Cow::Borrowed(project),
            panel: Cow::Borrowed(&[]),
            panels: Vec::new(),
            notes: Vec::new(),
            expressions: Vec::new(),
            stores_lines: true,
            text_size: TextSize::Em,
            embedded: Cow::Borrowed(&[]),
            effects: EffectSpace::Placed,
            texts: Vec::new(),
        }
    }

    /// Imports the project as a scene ([`crate::map::import`]). The panel
    /// in `options`, when it has one, wins over the project's own.
    ///
    /// # Errors
    /// As [`crate::map::import`].
    pub fn import(&self, options: &Options) -> Result<Import> {
        import_layered(self, options)
    }
}

/// Every format, in the order they are asked. One whose files are another's
/// container with something particular inside comes before that other.
pub static FORMATS: [&dyn Format; 10] = [
    &decode::Aep,
    &drp::Drp,
    &drfx::Drfx,
    &template::Mogrt,
    &prproj::Prproj,
    &fcpxml::Fcpxml,
    &motn::Motn,
    &nodes::Comp,
    &nodes::Setting,
    &lottie::Lottie,
];

/// The format of `file`, by what it holds, or `None` when none recognises it.
pub fn recognise(file: &[u8]) -> Option<&'static dyn Format> {
    FORMATS.into_iter().find(|format| format.recognises(file))
}

/// Reads `file` in the format it is in.
///
/// # Errors
/// An invalid diagnostic when no format recognises it, or the format's own.
pub fn open(file: &[u8]) -> Result<Box<dyn Opened>> {
    let format = recognise(file).ok_or_else(|| {
        let known: Vec<String> = FORMATS
            .iter()
            .flat_map(|format| {
                std::iter::once(format.extension()).chain(format.siblings().iter().copied())
            })
            .map(|extension| format!("`{extension}`"))
            .collect();
        Diagnostic::new(Kind::Invalid, "the file is in no format nakkash imports")
            .expected(format!("one of these: {}", known.join(", ")))
    })?;
    format.open(file)
}

/// `model` as JSON, for [`Opened::model`].
///
/// # Errors
/// An invalid diagnostic when it cannot be written.
pub(crate) fn json(model: &impl Serialize) -> Result<Json> {
    serde_json::to_value(model).map_err(|e| {
        Diagnostic::new(
            Kind::Invalid,
            format!("cannot write the project as JSON: {e}"),
        )
    })
}

impl Opened for Project {
    fn model(&self) -> Result<Json> {
        json(self)
    }

    fn report(&self) -> Report {
        Project::report(self)
    }

    fn layered(&self) -> Layered<'_> {
        Layered::of(self)
    }
}

#[cfg(test)]
#[path = "../tests/unit/format.rs"]
mod tests;
