//! `.motn` projects and the templates of titles (`.moti`), effects (`.moef`)
//! and transitions (`.motr`) made with the same application ([D380]): one
//! XML of objects inside one another, with behaviours, filters and masks on
//! them. [`read`] reads it into a [`Project`] of those objects.
//!
//! The layout was read from openly licensed files; nothing about it is
//! published. What a file holds that the reader does not know is in
//! [`Project::problems`], and in the import's report.
//!
//! [D380]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D380-a-motn-is-read-as-objects-inside-one-another.md

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use nakkash_format::{Diagnostic, Kind as Failure, Result};
use serde_json::Value as Json;

use crate::format::{EffectSpace, Format, Layered, Opened, TextSize};
use crate::report::Report;
use crate::xml;

mod decode;
mod kinds;
mod layers;
mod model;
mod tree;
mod value;

pub use model::{
    Extra, File, Key, Kind, LinkPart, Marker, Node, Outline, Param, Plugin, Point, Problem,
    Project, Published, Run, Style, Target, Text, Timing, Track, Widget, WidgetKind,
};

/// The root element of a file's XML.
const ROOT: &str = "ozml";

/// The most bytes a file may have. Its tree of elements takes a few times
/// as much memory.
pub const MAX_BYTES: usize = 256 << 20;

/// How many bytes tell a file by its root element, past a comment.
const HEAD: usize = 4096;

/// The `.motn` format and those of the templates, which hold the same.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Motn;

impl Format for Motn {
    fn extension(&self) -> &'static str {
        ".motn"
    }

    fn siblings(&self) -> &'static [&'static str] {
        &[".moti", ".moef", ".motr"]
    }

    fn recognises(&self, file: &[u8]) -> bool {
        xml::starts(file.get(..HEAD).unwrap_or(file), ROOT)
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }
}

/// Reads an `.motn` file, or one of its templates.
///
/// # Errors
/// An invalid diagnostic when the file is damaged, larger than
/// [`MAX_BYTES`], declares anything in a document type, or is not the XML of
/// a project; a missing one when it holds no scene.
pub fn read(file: &[u8]) -> Result<Project> {
    if file.len() > MAX_BYTES {
        return Err(Diagnostic::new(
            Failure::Invalid,
            format!("the file is larger than {MAX_BYTES} bytes"),
        )
        .expected("a smaller project"));
    }
    let document = xml::parse(xml::text(file)?)?;
    let root = document.root_element();
    if !root.has_tag_name(ROOT) {
        return Err(Diagnostic::new(
            Failure::Invalid,
            format!(
                "the file's XML is a `{}`, not a project",
                root.tag_name().name()
            ),
        )
        .expected("an `.motn`, `.moti`, `.moef` or `.motr` file"));
    }
    if !root.children().any(|child| child.has_tag_name("scene")) {
        return Err(
            Diagnostic::new(Failure::Missing, "the file holds no scene to import")
                .expected("a file with a `scene` in it"),
        );
    }
    Ok(decode::decode(&document))
}

impl Opened for Project {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        Project::report(self)
    }

    fn layered(&self) -> Layered<'_> {
        let lowered = layers::lower(self);
        Layered {
            project: Cow::Owned(lowered.project),
            panel: Cow::Owned(lowered.panel),
            panels: Vec::new(),
            notes: lowered.notes,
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
    /// What the file holds, counted: its objects by kind, its behaviours and
    /// filters by name, the codes of keys nobody has explained, and the
    /// elements the reader passed over.
    pub fn report(&self) -> Report {
        let mut report = Report {
            skipped: self.skipped.clone(),
            ..Report::default()
        };
        let effects: HashSet<usize> = self
            .all()
            .flat_map(|node| node.behaviors.iter().chain(&node.filters))
            .map(|node| node.place)
            .collect();
        for node in self.all() {
            let kind = node.kind.to_string();
            match (&node.kind, &node.extra) {
                _ if effects.contains(&node.place) => match &node.extra {
                    Extra::Plugin(plugin) => count(&mut report.effects, &plugin.name),
                    _ => count(&mut report.effects, &kind),
                },
                (Kind::Clip, _) => count(&mut report.items, "file"),
                (Kind::Media | Kind::Project, _) => {}
                _ => count(&mut report.layers, &kind.to_lowercase()),
            }
            let mut open: Vec<&Param> = node.params.iter().collect();
            while let Some(param) = open.pop() {
                open.extend(&param.params);
                for key in param.value.iter().flat_map(|track| &track.keys) {
                    if let Some(code) = key.code.filter(|code| *code != LINEAR) {
                        count(&mut report.opaque, &format!("key code {code}"));
                    }
                }
            }
        }
        report
    }
}

/// The code of keys taken to move on in a straight line.
const LINEAR: i64 = 1;

/// Counts one more `name`.
fn count(counts: &mut BTreeMap<String, usize>, name: &str) {
    *counts.entry(name.to_owned()).or_default() += 1;
}

#[cfg(test)]
#[path = "../tests/unit/motn/support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "../tests/unit/motn.rs"]
mod tests;
