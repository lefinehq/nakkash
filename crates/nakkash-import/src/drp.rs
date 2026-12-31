//! `.drp` projects: a zip archive of XML, a file for each timeline and each
//! folder of its media. [`read`] finds two things in them:
//!
//! - **The timelines** ([D405]), with their tracks, clips and transitions,
//!   and the files the clips show. Each imports as a
//!   composition of layers.
//! - **The compositions of nodes** ([D401]) that a clip, a transition or a
//!   generator may keep, each under the name of its clip. They import as
//!   those of `.comp` files do ([`crate::nodes`]), and a clip on a timeline
//!   shows its own.
//!
//! [D401]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D401-the-compositions-of-a-project-of-timelines-import.md
//! [D405]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D405-the-timelines-of-a-drp-import.md

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Seek};

use nakkash_format::{Diagnostic, Kind, Result};
use roxmltree::{Node, NodeId};
use serde::Serialize;
use serde_json::Value as Json;
use zip::ZipArchive;

use crate::bake::Layouts;
use crate::format::{Format, Layered, Opened};
use crate::nodes::{self, Composition, Part};
use crate::report::Report;
use crate::template::DEFINITION;
use crate::unpack;
use crate::xml::{self, Reach};

mod joins;
mod kept;
mod layers;
mod message;
mod model;
mod settings;
mod table;
mod timelines;
mod tree;

use timelines::Timelines;

pub use model::{
    Media, Placed, Problem, Settings, Speed, Timeline, TimelineKind, Track, TrackKind, Transition,
};
pub use timelines::MAX_PLACED;

/// The most bytes one file of the archive may inflate to.
pub const MAX_ENTRY: u64 = 256 << 20;
/// The most bytes the files that are read may inflate to together.
pub const MAX_TOTAL: u64 = 1 << 30;
/// The most bytes that what is packed in the files may unpack to together.
pub const MAX_UNPACKED: usize = 256 << 20;
/// The most clips with a composition.
pub const MAX_CLIPS: usize = 10_000;

/// The file every project has.
const PROJECT: &str = "project.xml";
/// The project in a folder that holds one with its media.
const BUNDLED: &str = "project.drp";
/// What starts the element that keeps a clip's compositions.
const KEPT: &str = "CompositionBA";

/// A project: its timelines, and the compositions of nodes its clips keep.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Project {
    /// The timelines, and the compound and multicam clips.
    pub timelines: Vec<Timeline>,
    /// The files its clips show, by their ids.
    pub media: BTreeMap<String, Media>,
    /// What of the timelines the reader could not follow.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problem>,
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
        unpack::archive(file).is_some_and(|archive| {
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

/// Reads the timelines and the compositions of a `.drp`.
///
/// # Errors
/// An invalid diagnostic when the archive, a file of it, the place of a clip
/// or a composition is damaged or passes one of the bounds; a missing one
/// when no timeline has a clip and no clip keeps a composition.
pub fn read(file: &[u8]) -> Result<Project> {
    let mut archive = ZipArchive::new(Cursor::new(file)).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("the file is not a zip archive: {e}"))
            .expected("a `.drp` project")
    })?;
    let mut found = Found {
        clips: Vec::new(),
        known: HashMap::new(),
        timelines: timelines::Reader::default(),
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
    let Timelines {
        timelines,
        media,
        problems,
    } = found.timelines.done();
    if found.clips.is_empty() && timelines.iter().all(Timeline::is_empty) {
        let holds = match timelines.is_empty() {
            true => "the project holds no timeline and no composition of nodes",
            false => "the timelines of the project are empty",
        };
        return Err(Diagnostic::new(Kind::Missing, holds).expected(
            "a `.drp` with a clip on a timeline, or a clip with a composition of nodes",
        ));
    }
    Ok(Project {
        timelines,
        media,
        problems,
        clips: found.clips,
    })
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

/// What is found so far.
struct Found {
    clips: Vec<Clip>,
    /// The place among them of each, by its name and its packed
    /// compositions: one that is copied along a timeline is one.
    known: HashMap<(String, Vec<u8>), usize>,
    timelines: timelines::Reader,
    left: kept::Left,
}

impl Found {
    /// Adds what the file `bytes`, called `file`, holds.
    fn file(&mut self, file: &str, bytes: &[u8]) -> Result<()> {
        let within = |error: Diagnostic| {
            let message = format!("`{file}` in the project: {}", error.message);
            Diagnostic { message, ..error }
        };
        // Some of a project's files say nothing of either, and are not worth
        // a tree, whatever they are written in.
        let Ok(plain) = std::str::from_utf8(bytes) else {
            let marked = |window: &[u8]| window == KEPT.as_bytes();
            return match bytes.windows(KEPT.len()).any(marked) {
                true => xml::text(bytes).map(|_| ()).map_err(within),
                false => Ok(()),
            };
        };
        if !plain.contains(KEPT) && !timelines::Reader::wants(plain) {
            return Ok(());
        }
        let text = plain_names(plain);
        let document = xml::parse(&text).map_err(within)?;
        let mut composed: HashMap<NodeId, usize> = HashMap::new();
        for kept in document.descendants().filter(|n| n.has_tag_name(KEPT)) {
            let packed = kept.text().map(str::trim).unwrap_or_default();
            if !packed.is_empty()
                && let Some(at) = self.clip(file, kept, packed)?
            {
                composed.insert(kept.id(), at);
            }
        }
        self.timelines
            .file(document.root(), &composed, &mut self.left)
            .map_err(within)
    }

    /// Adds the clip around the element `kept`, whose compositions are
    /// `packed` in hexadecimal digits, and gives its place among them.
    fn clip(&mut self, file: &str, kept: Node<'_, '_>, packed: &str) -> Result<Option<usize>> {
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
        let known = (name.clone(), packed);
        if let Some(at) = self.known.get(&known) {
            return Ok(Some(*at));
        }
        let mut versions = kept::versions(&known.1, &mut self.left).map_err(within)?;
        if versions.is_empty() {
            return Ok(None);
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
        let at = self.clips.len() - 1;
        self.known.insert(known, at);
        Ok(Some(at))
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

impl Opened for Project {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        let mut report = Report::of_compositions(self.clips.iter().map(|clip| &clip.composition));
        let placed = |count: fn(&Track) -> usize| -> usize {
            let tracks = self.timelines.iter().flat_map(|timeline| &timeline.tracks);
            tracks.map(count).sum()
        };
        for (name, count) in [
            ("timeline", self.timelines.len()),
            ("clip", placed(|track| track.clips.len())),
            ("transition", placed(|track| track.transitions.len())),
            ("file", self.media.len()),
        ] {
            if count > 0 {
                report.items.insert(name.to_owned(), count);
            }
        }
        report
    }

    fn layered(&self) -> Layered<'_> {
        self.measured(&Layouts::default())
    }

    fn measured(&self, layouts: &Layouts) -> Layered<'_> {
        let compositions = self.framed();
        let parts = self
            .clips
            .iter()
            .zip(&compositions)
            .map(|(clip, composition)| Part {
                name: &clip.name,
                composition: composition.as_ref(),
                left_out: (!clip.others.is_empty()).then(|| {
                    format!(
                        "{} other versions of its composition (left out)",
                        clip.others.len()
                    )
                }),
            });
        let mut made = nodes::made(parts, Vec::new(), layouts);
        layers::add(self, &compositions, &mut made);
        made.layered
    }
}

impl Project {
    /// The compositions of nodes, in order. One that states no frame of its
    /// own has that of the file it works on, else that of the timeline its
    /// clip is on, and the rate of that.
    fn framed<'p>(&'p self) -> Vec<Cow<'p, Composition>> {
        let mut around: Vec<Option<(&Timeline, [u32; 2])>> = vec![None; self.clips.len()];
        for timeline in &self.timelines {
            for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
                if let Some(around) = clip.composition.and_then(|at| around.get_mut(at)) {
                    let media = clip.media.as_ref().and_then(|id| self.media.get(id));
                    let file = media.map(|media| media.size);
                    let size = file.filter(|size| !size.contains(&0));
                    around.get_or_insert((timeline, size.unwrap_or(timeline.size)));
                }
            }
        }
        let framed = |(clip, around): (&'p Clip, Option<(&Timeline, [u32; 2])>)| {
            let own = &clip.composition.frame;
            let known = |(around, size): &(&Timeline, [u32; 2])| {
                around.frame_rate > 0.0 && !size.contains(&0)
            };
            let Some((around, size)) = around.filter(known) else {
                return Cow::Borrowed(&clip.composition);
            };
            let mut composition = clip.composition.clone();
            // Half a size says nothing.
            if own.width.is_none() || own.height.is_none() {
                composition.frame.width = Some(f64::from(size[0]));
                composition.frame.height = Some(f64::from(size[1]));
            }
            composition.frame.rate = own.rate.or(Some(around.frame_rate));
            Cow::Owned(composition)
        };
        self.clips.iter().zip(around).map(framed).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/drp/support.rs"]
mod test_support;
#[cfg(test)]
#[path = "../tests/unit/drp.rs"]
pub(crate) mod tests;
