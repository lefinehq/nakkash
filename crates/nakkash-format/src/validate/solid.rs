//! The rules of solids ([D161]): the solid rows (`extrude`, `bevel`,
//! `side`) and `bevel-shape` are for a 3D `rect`, `shapes` or `text` layer, whose
//! outline is what it fills and strokes; `bevel` and `side` need `extrude`,
//! and `bevel-shape` needs `bevel`. A solid's walls follow its drawing, so
//! no mask cuts it, no finish lands on it and it does not collapse yet.
//!
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use crate::doc::LayerDoc;
use crate::parse::key::{ANIM, BEVEL_SHAPE, COLLAPSE, FINISH, MASK};
use crate::property::Prop;
use crate::solid::{self, BEVEL_SHAPES, BevelShape};
use crate::{Content, Diagnostic, Kind, Layer, Result};

/// The bevel profile a layer's `bevel-shape` names, the first row when it
/// names none.
pub(super) fn bevel_shape(doc: &LayerDoc) -> Result<&'static BevelShape> {
    match doc.bevel_shape.as_deref() {
        None => Ok(&BEVEL_SHAPES[0]),
        Some(name) => solid::bevel_shape(name).ok_or_else(|| {
            Diagnostic::unknown("bevel shape", name, solid::bevel_shape_names()).at(BEVEL_SHAPE)
        }),
    }
}

/// A layer that sets or animates a solid row, or names a bevel shape, is a
/// solid: checked against the rules above.
pub(super) fn solid(layer: &Layer, doc: &LayerDoc) -> Result<()> {
    let used = |prop: Prop| {
        layer.value(prop).is_some() || layer.anim.iter().any(|track| track.target.prop == prop)
    };
    let shaped = doc.bevel_shape.is_some();
    let Some(first) = Prop::SOLID.into_iter().find(|&p| used(p)) else {
        return match shaped {
            true => Err(needs(BEVEL_SHAPE, Prop::BEVEL.name())),
            false => Ok(()),
        };
    };
    // Where the row is written: as a resting value, or under `anim`.
    let at = |e: Diagnostic, prop: Prop| match layer.value(prop) {
        Some(_) => e.at(prop.name()),
        None => match layer.anim.iter().find(|track| track.target.prop == prop) {
            Some(track) => e.at(track.target.name()).under(ANIM),
            None => e.at(prop.name()),
        },
    };
    let what = match &layer.content {
        Content::Rect(_) | Content::Shapes(_) | Content::Text(_) => None,
        Content::Comp(_) => Some("a composition layer"),
        Content::Image(_) => Some("an image layer"),
        Content::Video(_) => Some("a video layer"),
        Content::Audio(_) => Some("a sound"),
        Content::Pivot => Some("a pivot, which draws nothing"),
        Content::Camera(_) => Some("a camera"),
        Content::Light(_) => Some("a light"),
        Content::Sphere => Some("a sphere"),
        Content::Bone(_) => Some("a bone, which draws nothing"),
        Content::Filter => Some("a filter layer"),
    };
    if let Some(what) = what {
        let e = Diagnostic::new(
            Kind::Invalid,
            format!(
                "`{}` makes a solid of a 3D `rect`, `shapes` or `text` layer's outline, and `{}` is \
                 {what}",
                first.name(),
                layer.id
            ),
        )
        .expected("`extrude` on a 3D `rect`, `shapes` or `text` layer");
        return Err(at(e, first));
    }
    if !layer.three_d {
        let e = Diagnostic::new(
            Kind::Invalid,
            format!(
                "`{}` pushes a layer back in depth, and `{}` is flat",
                first.name(),
                layer.id
            ),
        )
        .expected(r#""3d":true on the layer"#);
        return Err(at(e, first));
    }
    if !used(Prop::EXTRUDE) {
        return Err(at(needs(first.name(), Prop::EXTRUDE.name()), first));
    }
    if shaped && ![Prop::BEVEL, Prop::BEVEL_OUT].into_iter().any(used) {
        return Err(needs(BEVEL_SHAPE, Prop::BEVEL.name()));
    }
    let follows_drawing = |key: &str, what: &str| {
        Diagnostic::new(
            Kind::Invalid,
            format!(
                "`{}` is a solid, whose walls follow what it draws, so it takes no {what} yet",
                layer.id
            ),
        )
        .at(key)
        .expected(format!("`{key}` on a layer that is not extruded"))
    };
    if !layer.mask.is_empty() {
        return Err(follows_drawing(MASK, "mask"));
    }
    if !layer.finish.is_empty() {
        return Err(follows_drawing(FINISH, "finish"));
    }
    if layer.collapse {
        return Err(follows_drawing(COLLAPSE, "collapse"));
    }
    Ok(())
}

/// `key` written without `what` it shapes.
fn needs(key: &str, what: &str) -> Diagnostic {
    Diagnostic::new(Kind::Conflict, format!("`{key}` shapes a solid's `{what}`"))
        .at(key)
        .expected(format!("`{key}` next to `{what}`"))
}

#[cfg(test)]
#[path = "../../tests/unit/validate/solid.rs"]
mod tests;
