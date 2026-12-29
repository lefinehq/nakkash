//! `.fcpxml` projects ([D356]): the XML a video editor hands its timelines
//! on in. [`read`] reads it into a [`Project`] of sequences, the clips on
//! their spines with those connected to them, and the files, titles and
//! effects they name.
//!
//! The elements and what an attribute stands for when it is left out follow
//! the format's published document type. What a project holds that the
//! reader does not know is in [`Project::problems`], and in the import's
//! report.
//!
//! [D356]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D356-a-fcpxml-is-read-as-spines-of-clips.md

use std::borrow::Cow;
use std::collections::BTreeMap;

use nakkash_format::{Diagnostic, Kind, Result};
use serde_json::Value as Json;

use crate::format::{EffectSpace, Format, Layered, Opened, TextSize};
use crate::report::Report;
use crate::xml;

mod decode;
mod layers;
mod model;
mod tree;
mod value;

pub use model::{
    Angle, Asset, Blend, Clip, Content, Crop, Effect, Fade, Filter, Fit, Key, KeyEase, Level,
    Marker, Param, Problem, Project, Run, Sequence, SequenceKind, Shape, Sides, Spine, Stream,
    Style, Template, Text, TimePoint, Transform, Transition,
};

/// The root element of a project's XML.
const ROOT: &str = "fcpxml";

/// The most bytes a project may have. Its tree of nodes takes a few times
/// as much memory.
pub const MAX_BYTES: usize = 256 << 20;

/// How many bytes tell a project by its root element, past a comment.
const HEAD: usize = 4096;

/// The `.fcpxml` format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fcpxml;

impl Format for Fcpxml {
    fn extension(&self) -> &'static str {
        ".fcpxml"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        xml::starts(file.get(..HEAD).unwrap_or(file), ROOT)
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }

    fn bundled(&self) -> Option<&'static str> {
        Some("Info.fcpxml")
    }
}

/// Reads an `.fcpxml` file.
///
/// # Errors
/// An invalid diagnostic when the file is damaged, larger than
/// [`MAX_BYTES`], declares anything in a document type, or is not the XML of
/// a project; a missing one when it holds no sequence.
pub fn read(file: &[u8]) -> Result<Project> {
    if file.len() > MAX_BYTES {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("the file is larger than {MAX_BYTES} bytes"),
        )
        .expected("a smaller project"));
    }
    let document = xml::parse(xml::text(file)?)?;
    let root = document.root_element();
    if !root.has_tag_name(ROOT) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "the file's XML is a `{}`, not a project",
                root.tag_name().name()
            ),
        )
        .expected("an `.fcpxml` project"));
    }
    let project = decode::decode(&document);
    if project.sequences.is_empty() {
        return Err(
            Diagnostic::new(Kind::Missing, "the file holds no sequence to import")
                .expected("a file with a project, or a compound clip, in it"),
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
    /// What the project holds, counted, and the elements the reader passed
    /// over.
    pub fn report(&self) -> Report {
        let mut report = Report {
            skipped: self.skipped.clone(),
            ..Report::default()
        };
        for _ in &self.assets {
            count(&mut report.items, "file");
        }
        // With a stack of its own: how clips nest is the file's to say.
        let mut open: Vec<&Clip> = Vec::new();
        let mut transitions = Vec::new();
        for sequence in &self.sequences {
            count(&mut report.items, &sequence.kind.to_string());
            for angle in &sequence.angles {
                open.extend(&angle.spine.clips);
                transitions.extend(&angle.spine.transitions);
            }
        }
        while let Some(clip) = open.pop() {
            count(&mut report.layers, clip.content.kind());
            for filter in &clip.filters {
                count(&mut report.effects, &filter.name);
            }
            for setting in &clip.settings {
                count(&mut report.opaque, setting);
            }
            match &clip.content {
                Content::Joined { clips } => open.extend(clips),
                Content::Storyline { spine } => {
                    open.extend(&spine.clips);
                    transitions.extend(&spine.transitions);
                }
                _ => {}
            }
            open.extend(&clip.connected);
        }
        for transition in transitions {
            count(&mut report.effects, &transition.name);
        }
        report
    }
}

/// Counts one more `name`.
fn count(counts: &mut BTreeMap<String, usize>, name: &str) {
    *counts.entry(name.to_owned()).or_default() += 1;
}

impl Content {
    /// What it is, for the report.
    fn kind(&self) -> &'static str {
        match self {
            Content::Gap => "gap",
            Content::Asset { .. } => "file",
            Content::Missing { .. } => "missing",
            Content::Generator(_) => "generator",
            Content::Title { .. } => "title",
            Content::Compound { .. } => "compound",
            Content::Multicam { .. } => "multicam",
            Content::Joined { .. } => "joined",
            Content::Storyline { .. } => "storyline",
            Content::Caption { .. } => "caption",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/fcpxml/support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "../tests/unit/fcpxml.rs"]
mod tests;
