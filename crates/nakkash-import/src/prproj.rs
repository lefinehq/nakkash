//! `.prproj` projects ([D351]): gzip-compressed XML, a flat list of objects
//! that refer to one another. [`read`] unpacks it, follows its sequences
//! into a [`Project`] of tracks, clips and components, and `layers` turns
//! that into the layered project every format maps into a scene through.
//!
//! The layout was worked out from projects at hand; there is no published
//! description of it. What a project holds that the reader does not know is
//! in [`Project::problems`], and in the import's report.
//!
//! [D351]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D351-a-prproj-imports-as-its-sequences.md

use std::borrow::Cow;

use nakkash_format::{Diagnostic, Kind, Result};
use serde_json::Value as Json;

use crate::format::{EffectSpace, Format, Layered, Opened, TextSize};
use crate::report::Report;
use crate::{unpack, xml};

mod decode;
mod flat;
mod graph;
mod graphic;
mod layers;
mod model;
mod tree;

pub use graphic::{Backdrop, Masking, Paint, Shadow, ShapeStyle, Stroke, Text};
pub use model::{
    Clip, Component, Key, Media, MediaKind, Mode, Param, Problem, Project, Ramp, RemapKey,
    Sequence, Source, Stream, Track, Transition, Value,
};

/// The components that draw a text and a shape.
const TEXT: &str = "ADBE Text";
const SHAPE: &str = "ADBE Shape";

/// The root element of a project's XML.
const ROOT: &str = "PremiereData";

/// The most bytes a project may unpack to. Its tree of nodes takes a few
/// times as much memory.
pub const MAX_UNPACKED: u64 = 256 << 20;

/// How many bytes tell a project by its root element.
const HEAD: usize = 1024;

/// The `.prproj` format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Prproj;

impl Format for Prproj {
    fn extension(&self) -> &'static str {
        ".prproj"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        match file.starts_with(unpack::GZIP) {
            true => xml::starts(&unpack::peek(file, HEAD), ROOT),
            false => xml::starts(file.get(..HEAD).unwrap_or(file), ROOT),
        }
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }
}

/// Reads a `.prproj` file, compressed or already unpacked.
///
/// # Errors
/// An invalid diagnostic when the file is damaged or cut short, unpacks past
/// [`MAX_UNPACKED`], is not the XML of a project, or its objects link to one
/// another without end; a missing one when it holds no sequence.
pub fn read(file: &[u8]) -> Result<Project> {
    let unpacked = match file.starts_with(unpack::GZIP) {
        true => Cow::Owned(unpack::gunzip(file, MAX_UNPACKED)?),
        false => Cow::Borrowed(file),
    };
    let document = xml::parse(xml::text(&unpacked)?)?;
    if !document.root_element().has_tag_name(ROOT) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "the file's XML is a `{}`, not a project",
                document.root_element().tag_name().name()
            ),
        )
        .expected("a `.prproj` project"));
    }
    let project = decode::decode(&document)?;
    if project.sequences.is_empty() {
        return Err(
            Diagnostic::new(Kind::Missing, "the project holds no sequence to import")
                .expected("a project with at least one sequence"),
        );
    }
    Ok(project)
}

impl Opened for Project {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        Project::report(self)
    }

    fn layered(&self) -> Layered<'_> {
        let (project, notes) = layers::layered(self);
        Layered {
            project: Cow::Owned(project),
            panel: Cow::Borrowed(&[]),
            panels: Vec::new(),
            notes,
            expressions: Vec::new(),
            stores_lines: false,
            text_size: TextSize::Em,
            embedded: Cow::Borrowed(&[]),
            effects: EffectSpace::Placed,
            texts: Vec::new(),
        }
    }
}

impl Project {
    /// What the project holds, counted, and the objects the reader passed
    /// over.
    pub fn report(&self) -> Report {
        let mut report = Report {
            skipped: self.skipped.clone(),
            ..Report::default()
        };
        let count = |counts: &mut std::collections::BTreeMap<String, usize>, name: String| {
            *counts.entry(name).or_default() += 1;
        };
        for media in self.media.values() {
            count(&mut report.items, kind(&media.kind).to_owned());
        }
        for sequence in &self.sequences {
            count(&mut report.items, "sequence".to_owned());
            for clip in sequence.audio.iter().flat_map(|track| &track.clips) {
                count(&mut report.layers, "sound".to_owned());
                self.count_opaque(clip, &mut report);
            }
            for clip in sequence.video.iter().flat_map(|track| &track.clips) {
                let shown = match &clip.source {
                    _ if clip.adjustment => "adjustment",
                    Source::Sequence(_) => "sequence",
                    Source::Media(id) => self.media.get(id).map_or("missing", |m| kind(&m.kind)),
                    Source::Missing => "missing",
                };
                count(&mut report.layers, shown.to_owned());
                self.count_opaque(clip, &mut report);
            }
        }
        report
    }

    /// Counts `clip`'s components as effects, and the values of theirs that
    /// did not decode.
    fn count_opaque(&self, clip: &Clip, report: &mut Report) {
        for component in &clip.components {
            *report
                .effects
                .entry(component.match_name.clone())
                .or_default() += 1;
            let data = component
                .params
                .iter()
                .filter(|param| matches!(param.value.first(), Some(Value::Data(_))))
                .count();
            if data > 0 {
                *report.opaque.entry("data".to_owned()).or_default() += data;
            }
        }
    }
}

/// What a media item is, for the report.
fn kind(media: &MediaKind) -> &'static str {
    match media {
        MediaKind::File { .. } => "file",
        MediaKind::Graphic => "graphic",
        MediaKind::Matte { .. } => "matte",
        MediaKind::Generated { .. } => "generated",
    }
}

#[cfg(test)]
#[path = "../tests/unit/prproj/support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "../tests/unit/prproj.rs"]
mod tests;
