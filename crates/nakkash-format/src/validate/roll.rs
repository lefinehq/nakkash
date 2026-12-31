//! The rules of rolled layers ([D462]): `roll` winds the width of a 3D
//! layer's box round a cylinder, so the layer has a box, stands in space and
//! is drawn whole before it is wound: it is no solid and does not collapse.
//!
//! [D462]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md

use crate::parse::key::{ANIM, COLLAPSE};
use crate::property::Prop;
use crate::{Content, Diagnostic, Kind, Layer, Result};

/// A layer that sets or animates `roll`, checked against the rules above.
pub(super) fn rolled(layer: &Layer) -> Result<()> {
    const NAME: &str = "roll";
    let set = layer.value(Prop::ROLL).is_some();
    let animated = layer
        .anim
        .iter()
        .any(|track| track.target.prop == Prop::ROLL);
    if !set && !animated {
        return Ok(());
    }
    let refused = |why: String, expected: &'static str| {
        let e = Diagnostic::new(Kind::Invalid, why)
            .at(NAME)
            .expected(expected);
        match set {
            true => e,
            false => e.under(ANIM),
        }
    };
    let boxed = matches!(
        layer.content,
        Content::Rect(_) | Content::Image(_) | Content::Video(_) | Content::Comp(_)
    );
    if !boxed || !layer.three_d {
        return Err(refused(
            format!(
                "`{NAME}` winds the box of a 3D layer round a cylinder, and `{}` is no 3D rect, \
                 image, video or composition layer",
                layer.id
            ),
            r#"`roll` on a rect, image, video or composition layer with "3d":true"#,
        ));
    }
    let solid = Prop::SOLID.into_iter().any(|prop| {
        layer.value(prop).is_some() || layer.anim.iter().any(|track| track.target.prop == prop)
    });
    if solid {
        return Err(refused(
            format!("`{}` is a solid, which `{NAME}` does not bend", layer.id),
            "`roll` or `extrude`, not both",
        ));
    }
    if layer.collapse {
        return Err(refused(
            format!(
                "`{}` draws its layers one by one with `{COLLAPSE}`, and `{NAME}` winds one \
                 picture",
                layer.id
            ),
            "`roll` without `collapse`",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/validate/roll.rs"]
mod tests;
