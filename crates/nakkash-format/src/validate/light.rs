//! The rules of lights and lit layers ([D159]): a light's kind and falloff
//! are rows of their tables; a light takes only the rows its kind lists;
//! light rows are for lights alone, and material rows for the 3D layers
//! lights shade.
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use crate::doc::LayerDoc;
use crate::light::{self, FALLOFFS, LIGHT_KINDS};
use crate::parse::key::{ANIM, FALLOFF, LIGHT};
use crate::property::{Prop, Target};
use crate::{Content, Diagnostic, Kind, Layer, LightContent, Result};

/// What a light layer is, from its `light` and `falloff` keys.
pub(super) fn content(doc: &LayerDoc) -> Result<LightContent> {
    let name = doc.light.as_deref().expect("written");
    let kind = light::light_kind(name).ok_or_else(|| {
        Diagnostic::unknown("kind of light", name, light::light_kind_names()).at(LIGHT)
    })?;
    let falloff = match doc.falloff.as_deref() {
        None => &FALLOFFS[0],
        Some(name) => light::falloff(name).ok_or_else(|| {
            Diagnostic::unknown("falloff", name, light::falloff_names()).at(FALLOFF)
        })?,
    };
    let aim = doc.values.contains_key(Prop::TARGET.name())
        || doc.values.contains_key(Prop::TARGET_Z.name())
        || doc
            .anim
            .0
            .keys()
            .any(|name| Target::named(name).is_some_and(|t| Prop::AIM.contains(&t.prop)));
    Ok(LightContent { kind, falloff, aim })
}

/// A light takes only what its kind lists; any other layer no light row;
/// and only a 3D layer that draws, which lights shade, a material row.
pub(super) fn lit(layer: &Layer, doc: &LayerDoc) -> Result<()> {
    let used = |prop: Prop| {
        layer.value(prop).is_some() || layer.anim.iter().any(|track| track.target.prop == prop)
    };
    // Where the row is written: as a resting value, or under `anim`.
    let at = |d: Diagnostic, prop: Prop| match layer.value(prop) {
        Some(_) => d.at(prop.name()),
        None => match layer.anim.iter().find(|track| track.target.prop == prop) {
            Some(track) => d.at(track.target.name()).under(ANIM),
            None => d.at(prop.name()),
        },
    };
    match &layer.content {
        Content::Light(light) => {
            let kind = light.kind;
            let refused = |name: &str| {
                let takers: Vec<String> = LIGHT_KINDS
                    .iter()
                    .filter(|k| k.takes(name))
                    .map(|k| format!("`{}`", k.name))
                    .collect();
                Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "`{name}` does not apply to `{}`, a `{}` light",
                        layer.id, kind.name
                    ),
                )
                .expected(format!("`{name}` on a {} light", takers.join(" or ")))
            };
            if doc.falloff.is_some() && !kind.takes(FALLOFF) {
                return Err(refused(FALLOFF).at(FALLOFF));
            }
            if let Some(prop) = Prop::LIGHT
                .into_iter()
                .chain(Prop::AIM)
                .find(|&p| used(p) && !kind.takes(p.name()))
            {
                return Err(at(refused(prop.name()), prop));
            }
            if let Some(prop) = Prop::MATERIAL.into_iter().find(|&p| used(p)) {
                let e = Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "`{}` is how lights shade a layer, and `{}` is a light",
                        prop.name(),
                        layer.id
                    ),
                )
                .expected("material rows on the 3D layers the light shades");
                return Err(at(e, prop));
            }
            Ok(())
        }
        _ => {
            // A sphere's surface has a colour and a radius (D160).
            let sphere = matches!(layer.content, Content::Sphere);
            let not_sphere = |p: &Prop| !(sphere && Prop::SPHERE.contains(p));
            if let Some(prop) = Prop::LIGHT
                .into_iter()
                .filter(not_sphere)
                .find(|&p| used(p))
            {
                let e = Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "`{}` is a light's, and `{}` is not a light",
                        prop.name(),
                        layer.id
                    ),
                )
                .expected(r#""light":"point" (or another kind of light) on the layer"#);
                return Err(at(e, prop));
            }
            let Some(prop) = Prop::MATERIAL.into_iter().find(|&p| used(p)) else {
                return Ok(());
            };
            let (why, expected) = match (&layer.content, layer.three_d) {
                (Content::Camera(_), _) => ("is a camera, which draws nothing", None),
                (_, false) => ("is flat", Some(r#""3d":true"#)),
                _ => return Ok(()),
            };
            let e = Diagnostic::new(
                Kind::Invalid,
                format!(
                    "`{}` is how lights shade a 3D layer, and `{}` {why}",
                    prop.name(),
                    layer.id
                ),
            )
            .expected(expected.map_or_else(
                || "material rows on the 3D layers lights shade".to_owned(),
                |e| format!("{e} on the layer"),
            ));
            Err(at(e, prop))
        }
    }
}
