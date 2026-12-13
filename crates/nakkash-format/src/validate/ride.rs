//! The rules of a layer that rides an outline (`along`, [D158]): the
//! outline is a shape item that draws one, or a mask, of another layer of
//! the same list; nothing reaches back to the rider through what it rides
//! and its parents; `along` alone places the layer, and `along-progress`
//! means nothing without it.
//!
//! [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md

use crate::doc::LayerDoc;
use crate::item::{Item, Role};
use crate::parse::key::{ALONG, ANIM, AT};
use crate::property::Prop;
use crate::shorthand::Along;
use crate::{Content, Diagnostic, Kind, Layer, Place, Result};

/// The kinds of shape item that draw an outline a layer may ride, as the
/// scene's outlines table names them.
const OUTLINES: [&str; 4] = ["rect", "ellipse", "star", "path"];

/// On one layer: `along` places it alone, without `at`, and
/// `along-progress` is written only where it rides.
pub(super) fn ride_alone(layer: &Layer, doc: &LayerDoc) -> Result<()> {
    let progress = Prop::ALONG_PROGRESS;
    let written = layer.value(progress).is_some();
    let animated = layer
        .anim
        .iter()
        .find(|track| track.target.prop == progress);
    match &layer.along {
        Some(_) if doc.at.is_some() => Err(Diagnostic::new(
            Kind::Conflict,
            "`along` and `at` both place the layer",
        )
        .at(AT)
        .expected(
            "one of them: `along` rides an outline, and `position` and `z` then add to \
                     the point it rides",
        )),
        Some(_) => Ok(()),
        None if written || animated.is_some() => {
            let e = Diagnostic::new(
                Kind::Invalid,
                format!(
                    "`{}` places a layer on the outline it rides, and `{}` rides none",
                    progress.name(),
                    layer.id
                ),
            )
            .expected(r#""along":"<layer id>/<item id>" on the layer"#);
            Err(match animated {
                Some(track) if !written => e.at(track.target.name()).under(ANIM),
                _ => e.at(progress.name()),
            })
        }
        None => Ok(()),
    }
}

/// Across a list: each outline ridden is an item of another layer of the
/// list that draws one, and no layer reaches itself through what it rides
/// and its parents, which place that outline.
pub(super) fn rides(layers: &[Layer]) -> Result<()> {
    let index = |id: &str| layers.iter().position(|layer| layer.id == id);
    for (i, layer) in layers.iter().enumerate() {
        let Some(along) = &layer.along else {
            continue;
        };
        let place = |d: Diagnostic| d.at(ALONG).under(Place::of_layer(&layer.id));
        let at = index(&along.layer).ok_or_else(|| {
            place(Diagnostic::unknown(
                "layer id",
                &along.layer,
                layers.iter().map(|l| l.id.as_str()),
            ))
        })?;
        outline(&layers[at], along).map_err(place)?;
        if reaches(layers, i) {
            return Err(place(
                Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "`{}` would move with itself through what it rides and its parents",
                        layer.id
                    ),
                )
                .expected("an outline whose layer and parents never lead back to the layer"),
            ));
        }
    }
    Ok(())
}

/// `along`'s item is one of `layer`'s that draws an outline: a shape item
/// of an outline kind, at any depth, or else a mask.
fn outline(layer: &Layer, along: &Along) -> Result<()> {
    let shapes: &[Item] = match &layer.content {
        Content::Shapes(items) => items,
        _ => &[],
    };
    let mut found = None;
    let mut ids = Vec::new();
    walk(shapes, &mut |item| {
        let draws = item.kind.role == Role::Geometry && OUTLINES.contains(&item.kind.name);
        if let Some(id) = item.id.as_deref() {
            if draws {
                ids.push(id.to_owned());
            }
            if id == along.item && found.is_none() {
                found = Some(item);
            }
        }
    });
    ids.extend(layer.mask.iter().filter_map(|m| m.id.clone()));
    match found {
        Some(item) if item.kind.role != Role::Geometry => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "`{}` is a `{}` item, which draws no outline to ride",
                along.item, item.kind.name
            ),
        )
        .expected(outline_form(&along.layer))),
        Some(_) => Ok(()),
        None if layer
            .mask
            .iter()
            .any(|m| m.id.as_deref() == Some(&along.item)) =>
        {
            Ok(())
        }
        None => {
            let unknown = Diagnostic::unknown("outline id", &along.item, &ids);
            Err(match ids.is_empty() {
                true => unknown.expected(outline_form(&along.layer)),
                false => unknown,
            })
        }
    }
}

/// What an outline to ride is, on the layer `layer`.
fn outline_form(layer: &str) -> String {
    format!(
        "the id of a {} item or of a mask of `{layer}`",
        OUTLINES.map(|k| format!("`{k}`")).join(", ")
    )
}

/// Calls `each` on every item of `items`, groups' items after their group.
fn walk<'a>(items: &'a [Item], each: &mut impl FnMut(&'a Item)) {
    for item in items {
        each(item);
        if item.kind.items().is_some() {
            walk(&item.items, each);
        }
    }
}

/// Whether layer `start` reaches itself by following parents and the
/// layers whose outlines are ridden: each of those is placed to place it.
fn reaches(layers: &[Layer], start: usize) -> bool {
    let index = |id: &str| layers.iter().position(|layer| layer.id == id);
    let next = |k: usize| {
        let layer = &layers[k];
        let parent = layer.parent.as_deref().and_then(index);
        let ridden = layer.along.as_ref().and_then(|a| index(&a.layer));
        parent.into_iter().chain(ridden)
    };
    let mut seen = vec![false; layers.len()];
    let mut stack: Vec<usize> = next(start).collect();
    while let Some(k) = stack.pop() {
        if k == start {
            return true;
        }
        if !std::mem::replace(&mut seen[k], true) {
            stack.extend(next(k));
        }
    }
    false
}

#[cfg(test)]
#[path = "../../tests/unit/validate/ride.rs"]
mod tests;
