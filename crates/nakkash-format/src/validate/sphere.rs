//! The rules of spheres ([D160]): `sphere` gives the radius, the resting
//! value of the `radius` row, which only animates it from there; a sphere
//! is always 3D; it has no outline of its own in the layer's plane, so no
//! mask cuts it and no finish lands on it.
//!
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md

use crate::doc::LayerDoc;
use crate::doc::Number;
use crate::parse::key::{ANIM, FINISH, MASK, SPHERE, THREE_D};
use crate::property::Prop;
use crate::value::Value;
use crate::{Content, Diagnostic, Kind, Layer, Result};

/// The radius a `sphere` key gives: a finite number of at least 1 px, as
/// the `radius` row takes.
pub(super) fn radius(doc: &LayerDoc) -> Result<f64> {
    let Number(radius) = doc.sphere.expect("written");
    match radius.is_finite() && radius >= 1.0 {
        true => Ok(radius),
        false => Err(Diagnostic::new(
            Kind::Invalid,
            format!("a sphere's radius is at least 1 px, not {radius}"),
        )
        .at(SPHERE)
        .expected(r#""sphere":300, its radius in px"#)),
    }
}

/// A layer that sets or animates which part of a sphere is drawn: only a
/// sphere may.
pub(super) fn swept(layer: &Layer) -> Result<()> {
    if matches!(layer.content, Content::Sphere) {
        return Ok(());
    }
    let set = |prop: Prop| layer.value(prop).is_some();
    let animated = |prop: Prop| layer.anim.iter().any(|track| track.target.prop == prop);
    let Some(prop) = Prop::SWEEP.into_iter().find(|&p| set(p) || animated(p)) else {
        return Ok(());
    };
    let e = Diagnostic::new(
        Kind::Invalid,
        format!(
            "`{}` says which part of a sphere is drawn, and `{}` is no sphere",
            prop.name(),
            layer.id
        ),
    )
    .at(prop.name())
    .expected(format!("`{}` on a layer with `{SPHERE}`", prop.name()));
    Err(if set(prop) { e } else { e.under(ANIM) })
}

/// `layer` with the radius its `sphere` key gives as the resting value of
/// its `radius` row, when it is a sphere; checked against the rules above.
pub(super) fn rounded(layer: Layer, doc: &LayerDoc) -> Result<Layer> {
    if !matches!(layer.content, Content::Sphere) {
        return Ok(layer);
    }
    if layer.value(Prop::RADIUS).is_some() {
        return Err(Diagnostic::new(
            Kind::Conflict,
            format!(
                "`{}` gives its radius by `sphere`, so `radius` cannot rest at another",
                layer.id
            ),
        )
        .at(Prop::RADIUS.name())
        .expected("the radius in `sphere`, animated under `anim` by `radius`"));
    }
    if *doc.three_d == Some(false) {
        return Err(Diagnostic::new(Kind::Conflict, "a sphere is always 3D")
            .at(THREE_D)
            .expected("`3d` left out on a sphere"));
    }
    let nothing_in_plane = |key: &str, what: &str| {
        Diagnostic::new(
            Kind::Invalid,
            format!(
                "`{}` is a sphere, which has no outline in a plane for {what}",
                layer.id
            ),
        )
        .at(key)
        .expected(format!("`{key}` on a layer drawn on a plane"))
    };
    if !layer.mask.is_empty() {
        return Err(nothing_in_plane(MASK, "a mask to cut"));
    }
    if !layer.finish.is_empty() {
        return Err(nothing_in_plane(FINISH, "a finish to land on"));
    }
    let radius = radius(doc)?;
    let mut layer = layer;
    layer.values.push((Prop::RADIUS, Value::Number(radius)));
    Ok(layer)
}

#[cfg(test)]
#[path = "../../tests/unit/validate/sphere.rs"]
mod tests;
