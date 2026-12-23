//! `.drp` projects ([D401]): a zip archive of XML, a file for each timeline
//! and each folder of its media. A clip, a transition or a generator of
//! theirs may keep a composition of nodes. [`read`] finds these, each under
//! the name of its clip, and they import as those of `.comp` files do
//! ([`crate::nodes`]). The timelines themselves are not read, which every
//! import says.
//!
//! [D401]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D401-the-compositions-of-a-project-of-timelines-import.md

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::io::{Cursor, Read, Seek};

use nakkash_format::{Diagnostic, Kind, Result};
use roxmltree::Node;
use serde::Serialize;
use serde_json::Value as Json;
use zip::ZipArchive;

use crate::format::{Format, Layered, Note, Opened, TextSize};
use crate::model::{ItemKind, Project as Stacks};
use crate::nodes::{self, Composition};
use crate::report::Report;
use crate::unpack::{self, ZIP};
use crate::xml::{self, Reach};

mod kept;

/// The most bytes one file of the archive may inflate to.
pub const MAX_ENTRY: u64 = 256 << 20;
/// The most bytes the files that are read may inflate to together.
pub const MAX_TOTAL: u64 = 1 << 30;
/// The most bytes the compositions may unpack to together.
pub const MAX_UNPACKED: usize = 256 << 20;
/// The most clips with a composition.
pub const MAX_CLIPS: usize = 10_000;

/// The file every project has.
const PROJECT: &str = "project.xml";
/// The file of a template's archive that no project has.
const DEFINITION: &str = "definition.json";
/// The project in a folder that holds one with its media.
const BUNDLED: &str = "project.drp";
/// What starts the element that keeps a clip's compositions.
const KEPT: &str = "CompositionBA";

/// A project: the compositions of nodes its clips keep.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Project {
    /// The clips with a composition, in the order of the archive.
    pub clips: Vec<Clip>,
}

/// A clip, transition or generator with a composition of nodes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clip {
    /// Its name.
    pub name: String,
    /// What the application calls its kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The file of the archive it is in.
    pub file: String,
    /// The names of the other compositions it keeps, versions that are not
    /// shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<String>,
    /// The composition it shows.
    pub composition: Composition,
}

/// The `.drp` format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drp;

impl Format for Drp {
    fn extension(&self) -> &'static str {
        ".drp"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        file.starts_with(ZIP)
            && ZipArchive::new(Cursor::new(file)).is_ok_and(|archive| {
                archive.index_for_name(PROJECT).is_some()
                    && archive.index_for_name(DEFINITION).is_none()
            })
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }

    fn bundled(&self) -> Option<&'static str> {
        Some(BUNDLED)
    }
}

/// Reads the compositions of a `.drp`.
///
/// # Errors
/// An invalid diagnostic when the archive, a file of it or a composition is
/// damaged or passes one of the bounds; a missing one when no clip keeps a
/// composition.
pub fn read(file: &[u8]) -> Result<Project> {
    let mut archive = ZipArchive::new(Cursor::new(file)).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("the file is not a zip archive: {e}"))
            .expected("a `.drp` project")
    })?;
    let mut found = Found {
        clips: Vec::new(),
        known: HashSet::new(),
        left: kept::Left {
            bytes: MAX_UNPACKED,
            values: nodes::MAX_VALUES,
        },
    };
    let mut total = MAX_TOTAL;
    for name in unpack::names(&archive, "project")? {
        if unpack::ends_with(&name, ".xml") {
            let bytes = whole(&mut archive, &name, &mut total)?;
            found.file(&name, &bytes)?;
        }
    }
    if found.clips.is_empty() {
        return Err(Diagnostic::new(
            Kind::Missing,
            "the project holds no composition of nodes to import, and its timelines are not read yet",
        )
        .expected("a `.drp` with a composition of nodes on a clip"));
    }
    Ok(Project { clips: found.clips })
}

/// The file `name` of `archive`, counted against `total`.
fn whole<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    total: &mut u64,
) -> Result<Vec<u8>> {
    let bytes = unpack::entry(archive, name, MAX_ENTRY.min(*total), "project")?.unwrap_or_default();
    *total = total.saturating_sub(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    Ok(bytes)
}

/// The clips found so far.
struct Found {
    clips: Vec<Clip>,
    /// The name and the packed compositions of each: one that is copied
    /// along a timeline is one.
    known: HashSet<(String, Vec<u8>)>,
    left: kept::Left,
}

impl Found {
    /// Adds the clips of the file `bytes`, called `file`.
    fn file(&mut self, file: &str, bytes: &[u8]) -> Result<()> {
        // Most files of a project keep none, and are not worth a tree.
        let marked = |window: &[u8]| window == KEPT.as_bytes();
        if !bytes.windows(KEPT.len()).any(marked) {
            return Ok(());
        }
        let within = |error: Diagnostic| {
            let message = format!("`{file}` in the project: {}", error.message);
            Diagnostic { message, ..error }
        };
        let text = plain_names(xml::text(bytes).map_err(within)?);
        let document = xml::parse(&text).map_err(within)?;
        for kept in document.descendants().filter(|n| n.has_tag_name(KEPT)) {
            let packed = kept.text().map(str::trim).unwrap_or_default();
            if !packed.is_empty() {
                self.clip(file, kept, packed)?;
            }
        }
        Ok(())
    }

    /// Adds the clip around the element `kept`, whose compositions are
    /// `packed` in hexadecimal digits.
    fn clip(&mut self, file: &str, kept: Node<'_, '_>, packed: &str) -> Result<()> {
        let owner = kept
            .ancestors()
            .skip(1)
            .find(|node| node.text_of("Name").is_some());
        let name = owner
            .and_then(|owner| owner.text_of("Name"))
            .unwrap_or("composition")
            .to_owned();
        let within = |error: Diagnostic| {
            let message = format!("the clip `{name}` in `{file}`: {}", error.message);
            Diagnostic { message, ..error }
        };
        let packed = unpack::hex(packed).map_err(within)?;
        if !self.known.insert((name.clone(), packed.clone())) {
            return Ok(());
        }
        let mut versions = kept::versions(&packed, &mut self.left).map_err(within)?;
        if versions.is_empty() {
            return Ok(());
        }
        // Without a version it shows, as one that is switched off, the first
        // stands for it.
        let shown = kept
            .parent()
            .and_then(|table| table.text_of("ActiveCompositionIdx"))
            .and_then(|at| at.parse::<usize>().ok())
            .filter(|at| *at < versions.len())
            .unwrap_or_default();
        let (_, data) = versions.remove(shown);
        if self.clips.len() >= MAX_CLIPS {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("the project holds more than {MAX_CLIPS} clips with a composition"),
            )
            .expected("a smaller project"));
        }
        self.clips.push(Clip {
            composition: kept::composition(&data, &mut self.left).map_err(within)?,
            kind: owner
                .and_then(|owner| owner.text_of("PrettyType"))
                .map(str::to_owned),
            file: file.to_owned(),
            others: versions.into_iter().map(|(name, _)| name).collect(),
            name,
        });
        Ok(())
    }
}

/// `text` with each `::` in the name of an element as `..`: the files name
/// some elements by the parts of a program, which no XML name may be.
fn plain_names(text: &str) -> Cow<'_, str> {
    if !text.contains("::") {
        return Cow::Borrowed(text);
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let (before, tag) = rest.split_at(at);
        plain.push_str(before);
        let end = tag
            .find(|c: char| c == '>' || c.is_whitespace())
            .unwrap_or(tag.len());
        let (name, after) = tag.split_at(end);
        plain.push_str(&name.replace("::", ".."));
        rest = after;
    }
    plain.push_str(rest);
    Cow::Owned(plain)
}

impl fmt::Display for Project {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.clips.iter().try_for_each(|clip| {
            write!(f, "clip {:?}", clip.name)?;
            if let Some(kind) = &clip.kind {
                write!(f, ", {kind}")?;
            }
            write!(f, ", in {}", clip.file)?;
            if !clip.others.is_empty() {
                write!(f, ", {} other versions", clip.others.len())?;
            }
            writeln!(f)?;
            clip.composition.fmt(f)
        })
    }
}

impl Opened for Project {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        let mut report = Report::default();
        report
            .items
            .insert("composition".to_owned(), self.clips.len());
        for clip in &self.clips {
            report.add(clip.composition.report());
        }
        report
    }

    fn layered(&self) -> Layered<'_> {
        let mut made = Layered {
            project: Cow::Owned(Stacks::of(Vec::new())),
            panel: Cow::Borrowed(&[]),
            panels: Vec::new(),
            notes: vec![Note {
                item: None,
                at: "project".to_owned(),
                what: "its timelines: how clips follow, cover and fade into one another (each composition of nodes is imported by itself)".to_owned(),
            }],
            expressions: Vec::new(),
            stores_lines: false,
            text_size: TextSize::Line,
        };
        let mut items = Vec::new();
        let mut allowance = nodes::Allowance::default();
        for clip in &self.clips {
            let mut lowered = nodes::lower(&clip.composition, &mut allowance);
            let several = lowered.shown.len() > 1;
            for item in &mut lowered.project.items {
                let ItemKind::Composition(composition) = &mut item.kind else {
                    continue;
                };
                if !lowered.shown.contains(&item.id) {
                    continue;
                }
                item.name = match several {
                    true => format!("{}, {}", clip.name, item.name),
                    false => clip.name.clone(),
                };
                // Macros of two clips are often called the same.
                let own = |id: &str| format!("{}.{id}", item.id);
                for control in &mut composition.panel {
                    control.id = own(&control.id);
                }
                let mut panel = lowered.panel.clone();
                for control in &mut panel {
                    control.id = own(&control.id);
                }
                made.panels.push((item.id, panel));
                if !clip.others.is_empty() {
                    made.notes.push(Note {
                        item: Some(item.id),
                        at: clip.name.clone(),
                        what: format!(
                            "{} other versions of its composition (left out)",
                            clip.others.len()
                        ),
                    });
                }
            }
            for note in lowered.notes {
                // What a composition leaves open is its own, not the file's.
                let of: Vec<Option<u32>> = match note.item {
                    None => lowered.shown.iter().copied().map(Some).collect(),
                    item => vec![item],
                };
                made.notes.extend(of.into_iter().map(|item| Note {
                    item,
                    ..note.clone()
                }));
            }
            made.expressions.extend(lowered.expressions);
            items.append(&mut lowered.project.items);
        }
        made.project = Cow::Owned(Stacks::of(items));
        made
    }
}

#[cfg(test)]
#[path = "../tests/unit/drp.rs"]
mod tests;
