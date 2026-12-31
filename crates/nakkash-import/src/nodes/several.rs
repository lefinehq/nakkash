//! Several compositions of nodes that one file holds, as one project: each
//! under a name of its own, with its own panel, within the bounds one
//! composition has.

use std::borrow::Cow;

use super::layers::{Allowance, lower};
use super::model::Composition;
use crate::bake::Layouts;
use crate::format::{EffectSpace, Layered, Note, TextSize};
use crate::layered::Numbers;
use crate::model::{ItemKind, Project};

/// One of the compositions.
pub(crate) struct Part<'a> {
    /// What it is called.
    pub(crate) name: &'a str,
    pub(crate) composition: &'a Composition,
    /// What the file has of it besides, which is not carried over.
    pub(crate) left_out: Option<String>,
}

/// The compositions of a file as one project.
pub(crate) struct Made {
    pub(crate) layered: Layered<'static>,
    /// What each part became: the item of what it shows, the first of
    /// several, or none.
    pub(crate) shown: Vec<Option<u32>>,
    /// The ids that are left, for items beside these.
    pub(crate) numbers: Numbers,
}

/// `parts` as one project, and `notes` on the whole file; `layouts` has the
/// sizes of texts that were measured before.
pub(crate) fn layered<'a>(
    parts: impl Iterator<Item = Part<'a>>,
    notes: Vec<Note>,
    layouts: &Layouts,
) -> Layered<'static> {
    made(parts, notes, layouts).layered
}

/// As [`layered`], with what each part became.
pub(crate) fn made<'a>(
    parts: impl Iterator<Item = Part<'a>>,
    mut notes: Vec<Note>,
    layouts: &Layouts,
) -> Made {
    let mut shown = Vec::new();
    let mut items = Vec::new();
    let mut panels = Vec::new();
    let mut expressions = Vec::new();
    let mut texts = Vec::new();
    let mut allowance = Allowance::measured(layouts);
    for part in parts {
        let mut lowered = lower(part.composition, &mut allowance);
        shown.push(lowered.shown.first().copied());
        let several = lowered.shown.len() > 1;
        for item in &mut lowered.project.items {
            let ItemKind::Composition(composition) = &mut item.kind else {
                continue;
            };
            if !lowered.shown.contains(&item.id) {
                continue;
            }
            item.name = match several {
                true => format!("{}, {}", part.name, item.name),
                false => part.name.to_owned(),
            };
            // Macros of two compositions are often called the same.
            let own = |id: &str| format!("{}.{id}", item.id);
            for control in &mut composition.panel {
                control.id = own(&control.id);
            }
            let mut panel = lowered.panel.clone();
            for control in &mut panel {
                control.id = own(&control.id);
            }
            panels.push((item.id, panel));
            notes.extend(part.left_out.iter().map(|what| Note {
                item: Some(item.id),
                at: part.name.to_owned(),
                what: what.clone(),
            }));
        }
        for note in lowered.notes {
            match note.item {
                Some(_) => notes.push(note),
                // It becomes no composition, which the file has to answer
                // for.
                None if lowered.shown.is_empty() => notes.push(Note {
                    at: part.name.to_owned(),
                    ..note
                }),
                // What a composition leaves open is its own.
                None => notes.extend(lowered.shown.iter().map(|item| Note {
                    item: Some(*item),
                    ..note.clone()
                })),
            }
        }
        expressions.extend(lowered.expressions);
        texts.extend(lowered.texts);
        items.append(&mut lowered.project.items);
    }
    Made {
        layered: Layered {
            project: Cow::Owned(Project::of(items)),
            panel: Cow::Borrowed(&[]),
            panels,
            notes,
            expressions,
            stores_lines: false,
            text_size: TextSize::Line,
            embedded: Cow::Borrowed(&[]),
            effects: EffectSpace::Placed,
            texts,
        },
        shown,
        numbers: allowance.numbers,
    }
}
