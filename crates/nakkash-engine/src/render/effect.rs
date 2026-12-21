//! A layer's `fx` as the rasteriser's effects, joined by name: the scene
//! format's effect kinds (`nakkash_format::item::EFFECTS`) and the
//! rasteriser's rows (`nakkash_raster::EFFECTS`) share the kind's name and
//! each parameter's name and type, then each setting as a choice parameter
//! with the same choices, which a test checks row by row. A row whose
//! running total effects read (`PropertySpec::integral`) passes it on too.
//! Adding an effect is a row in each table and nothing here.

use nakkash_format::{Diagnostic, Kind, Result, Value};
use nakkash_raster::kurbo::Affine;
use nakkash_raster::{
    BevelFinish, BevelStyle, BlendMode, Curve, Effect, Finish, GradientOverlayFinish,
    GradientStyle, ParamValue, ShadowFinish, Stop, Total, TotalPiece,
};
use nakkash_scene::pin::{CORNER_PIN, Corner, Pin};
use nakkash_scene::{Integral, ItemState, NodeState};

use super::color;

/// The rasteriser's effects for `node`'s `fx`, in order (or the first `limit`
/// items when `limit` is `Some`; normal `overlay` finishes are included only
/// when `limit` is `None`), each following the outline of the mask of `node`'s
/// that `outlines` gives for it, moved by `to` from the layer's own
/// coordinates into those its effects run in (a collapsed shape or text layer's
/// effect space, D120).
///
/// # Errors
/// A diagnostic at `fx[i]` for an effect or parameter the rasteriser has no
/// row for, or a value it does not accept.
pub(super) fn effects_up_to(
    node: &NodeState,
    outlines: &[Option<usize>],
    to: Affine,
    limit: Option<usize>,
) -> Result<Vec<Effect>> {
    let slice = limit.map_or(node.fx.as_slice(), |n| &node.fx[..n]);
    let mut effects = slice
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let effect = effect(item, node.seconds).map_err(|e| e.under(format!("fx[{i}]")))?;
            let mask_path = if item
                .kind
                .setting("masks")
                .is_some_and(|_| item.setting("masks") == "all")
            {
                let mut combined = nakkash_raster::kurbo::BezPath::new();
                for m in &node.mask {
                    for el in (to * super::mask::outline(m)).elements() {
                        combined.push(*el);
                    }
                }
                Some(combined)
            } else {
                outlines
                    .get(i)
                    .copied()
                    .flatten()
                    .and_then(|m| node.mask.get(m))
                    .map(|mask| to * super::mask::outline(mask))
            };
            Ok(match mask_path {
                Some(path) => effect.with_outline(path),
                None => effect,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if limit.is_none() {
        for (i, item) in node.finish.iter().enumerate() {
            if let Some(overlay) = overlay(item).map_err(|e| e.under(format!("finish[{i}]")))? {
                effects.push(overlay);
            }
        }
    }
    Ok(effects)
}

/// A finish this build draws, as the last of its layer's effects ([D99]):
/// a colour `overlay` laid by `normal`. Such an overlay changes each pixel's
/// colour towards its own by its opacity and keeps the pixel's alpha, which
/// on premultiplied pixels is linear in colour and alpha alike. A linear
/// change of each pixel is the same before or after anything else linear
/// the layer goes through on its way to where it lands: its transform's
/// resampling, its 3D projection, its masks, matte and opacity, motion
/// blur's averaging. So the `fill` effect run last, in the layer's own
/// space, gives the pixels the overlay gives where the layer lands. `None`
/// for a shadow, and for an overlay by any other mode, which the renderer
/// leaves out ([`crate::undrawn`]).
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
fn overlay(item: &ItemState) -> Result<Option<Effect>> {
    use nakkash_format::item::props::{OVERLAY_COLOR, OVERLAY_OPACITY};
    if item.kind.name != "overlay" || item.setting("mode") != "normal" {
        return Ok(None);
    }
    let fill = Effect::new(
        "fill",
        &[
            ("color", ParamValue::Color(color(item.color(OVERLAY_COLOR)))),
            (
                "opacity",
                ParamValue::Number(item.number(OVERLAY_OPACITY).clamp(0.0, 1.0) as f32),
            ),
        ],
    )?;
    Ok(Some(fill))
}

/// The rasteriser finishes for `node`'s `finish` list (`shadow` items, in
/// list order).
///
/// # Errors
/// A diagnostic at `finish[i].mode` if the blend mode is not recognised by the
/// rasteriser.
pub(super) fn finishes(node: &NodeState) -> Result<Vec<Finish>> {
    use nakkash_format::item::props::{
        BEVEL_EMBOSS_ALTITUDE, BEVEL_EMBOSS_ANGLE, BEVEL_EMBOSS_DEPTH,
        BEVEL_EMBOSS_HIGHLIGHT_COLOR, BEVEL_EMBOSS_HIGHLIGHT_OPACITY, BEVEL_EMBOSS_SHADOW_COLOR,
        BEVEL_EMBOSS_SHADOW_OPACITY, BEVEL_EMBOSS_SIZE, BEVEL_EMBOSS_SOFTEN,
        GRADIENT_OVERLAY_ANGLE, GRADIENT_OVERLAY_OFFSET, GRADIENT_OVERLAY_OPACITY,
        GRADIENT_OVERLAY_SCALE, SHADOW_COLOR, SHADOW_DIRECTION, SHADOW_DISTANCE, SHADOW_NOISE,
        SHADOW_OPACITY, SHADOW_RANGE, SHADOW_SIZE, SHADOW_SPREAD, STOP_COLOR, STOP_OFFSET,
        STOP_OPACITY,
    };
    let mut out = Vec::new();
    for (i, item) in node.finish.iter().enumerate() {
        match item.kind.name {
            "shadow" => {
                let mode = BlendMode::named(item.setting("mode"))
                    .map_err(|e| e.at("mode").under(format!("finish[{i}]")))?;
                out.push(Finish::Shadow(ShadowFinish {
                    color: color(item.color(SHADOW_COLOR)),
                    opacity: item.number(SHADOW_OPACITY).clamp(0.0, 1.0) as f32,
                    direction: item.number(SHADOW_DIRECTION) as f32,
                    distance: item.number(SHADOW_DISTANCE).max(0.0) as f32,
                    size: item.number(SHADOW_SIZE).max(0.0) as f32,
                    spread: item.number(SHADOW_SPREAD).clamp(0.0, 1.0) as f32,
                    noise: item.number(SHADOW_NOISE).clamp(0.0, 1.0) as f32,
                    mode,
                    knockout: item.setting("knockout") != "off",
                    range: item.number(SHADOW_RANGE).clamp(0.01, 1.0) as f32,
                }));
            }
            "bevel-emboss" => {
                let highlight_mode = BlendMode::named(item.setting("highlight-mode"))
                    .map_err(|e| e.at("highlight-mode").under(format!("finish[{i}]")))?;
                let shadow_mode = BlendMode::named(item.setting("shadow-mode"))
                    .map_err(|e| e.at("shadow-mode").under(format!("finish[{i}]")))?;
                let style = match item.setting("style") {
                    "outer-bevel" => BevelStyle::OuterBevel,
                    "emboss" => BevelStyle::Emboss,
                    "pillow-emboss" => BevelStyle::PillowEmboss,
                    _ => BevelStyle::InnerBevel,
                };
                out.push(Finish::BevelEmboss(BevelFinish {
                    size: item.number(BEVEL_EMBOSS_SIZE).max(0.0) as f32,
                    depth: item.number(BEVEL_EMBOSS_DEPTH).max(0.0) as f32,
                    soften: item.number(BEVEL_EMBOSS_SOFTEN).max(0.0) as f32,
                    angle: item.number(BEVEL_EMBOSS_ANGLE) as f32,
                    altitude: item.number(BEVEL_EMBOSS_ALTITUDE).clamp(0.0, 90.0) as f32,
                    highlight_color: color(item.color(BEVEL_EMBOSS_HIGHLIGHT_COLOR)),
                    highlight_opacity: item.number(BEVEL_EMBOSS_HIGHLIGHT_OPACITY).clamp(0.0, 1.0)
                        as f32,
                    highlight_mode,
                    shadow_color: color(item.color(BEVEL_EMBOSS_SHADOW_COLOR)),
                    shadow_opacity: item.number(BEVEL_EMBOSS_SHADOW_OPACITY).clamp(0.0, 1.0) as f32,
                    shadow_mode,
                    style,
                    up: item.setting("direction") != "down",
                }));
            }
            "gradient-overlay" => {
                let mode = BlendMode::named(item.setting("mode"))
                    .map_err(|e| e.at("mode").under(format!("finish[{i}]")))?;
                let style = match item.setting("style") {
                    "radial" => GradientStyle::Radial,
                    "angle" => GradientStyle::Angle,
                    "reflected" => GradientStyle::Reflected,
                    "diamond" => GradientStyle::Diamond,
                    _ => GradientStyle::Linear,
                };
                let mut stops: Vec<Stop> = item
                    .items
                    .iter()
                    .map(|stop| Stop {
                        offset: stop.number(STOP_OFFSET).clamp(0.0, 1.0) as f32,
                        color: color(stop.color(STOP_COLOR))
                            .with_opacity(stop.number(STOP_OPACITY).clamp(0.0, 1.0) as f32),
                    })
                    .collect();
                stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
                let offset = item.point(GRADIENT_OVERLAY_OFFSET);
                out.push(Finish::GradientOverlay(GradientOverlayFinish {
                    stops,
                    opacity: item.number(GRADIENT_OVERLAY_OPACITY).clamp(0.0, 1.0) as f32,
                    angle: item.number(GRADIENT_OVERLAY_ANGLE) as f32,
                    scale: item.number(GRADIENT_OVERLAY_SCALE).max(0.01) as f32,
                    offset: [offset[0] as f32, offset[1] as f32],
                    mode,
                    style,
                    reverse: item.setting("reverse") == "on",
                }));
            }
            _ => {}
        }
    }
    Ok(out)
}

/// `effects`, the rasteriser's effects for `node`'s `fx`, with each corner
/// pin's corners as evaluation resolved them ([D89]): moved from the box
/// they rest on, which each pin is given (skipping pins at index `>= limit`
/// when `limit` is `Some`). `None` when a pin's corners make no quad at this
/// frame, so the layer draws nothing; `check` reports it.
///
/// # Errors
/// The error `effects` holds.
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
pub(super) fn pinned_up_to(
    effects: Result<Vec<Effect>>,
    node: &NodeState,
    limit: Option<usize>,
) -> Result<Option<Vec<Effect>>> {
    let mut effects = effects?;
    for pin in &node.pins {
        if limit.is_some_and(|n| pin.fx >= n) {
            continue;
        }
        if pin.fault.is_some() {
            return Ok(None);
        }
        effects[pin.fx] = pin_effect(pin)
            .and_then(|effect| effect.with_mix(node.fx[pin.fx].mix as f32))
            .map_err(|e| e.under(format!("fx[{}]", pin.fx)))?;
    }
    Ok(Some(effects))
}

/// The rasteriser's corner pin for `pin`: its offsets from its box, which
/// it rests on.
fn pin_effect(pin: &Pin) -> Result<Effect> {
    let offsets = pin.offsets();
    let params: Vec<(&str, ParamValue)> = Corner::ALL
        .iter()
        .zip(offsets)
        .map(|(corner, d)| (corner.name(), ParamValue::Point([d.x as f32, d.y as f32])))
        .collect();
    Ok(Effect::new(CORNER_PIN, &params)?.with_rest(pin.from))
}

/// `effects` with each corner pin of `node` given its corners at each of
/// `count` moments of a shutter, `at(k)` the node's state at moment `k`:
/// a moment whose corners make no quad keeps the pin's own at the frame.
///
/// # Errors
/// A corner pin the rasteriser refuses.
pub(super) fn with_moments<'a>(
    mut effects: Vec<Effect>,
    node: &NodeState,
    at: impl Fn(usize) -> &'a NodeState,
    count: usize,
) -> Result<Vec<Effect>> {
    if count == 0 {
        return Ok(effects);
    }
    for (p, pin) in node.pins.iter().enumerate() {
        let moments = (0..count)
            .map(|k| {
                let moment = at(k)
                    .pins
                    .get(p)
                    .filter(|m| m.fault.is_none() && m.fx == pin.fx);
                pin_effect(moment.unwrap_or(pin))
            })
            .collect::<Result<Vec<Effect>>>()?;
        let effect = std::mem::replace(&mut effects[pin.fx], Effect::new(CORNER_PIN, &[])?);
        effects[pin.fx] = effect
            .with_moments(moments)
            .map_err(|e| e.under(format!("fx[{}]", pin.fx)))?;
    }
    Ok(effects)
}

/// One effect, every parameter set from the row of the same name, then
/// each setting as the choice parameter of the same name, and the running
/// total of each row that has one, worked out up to `seconds` of its
/// layer's own time, the frame's: what the effect reads then.
fn effect(item: &ItemState, seconds: f64) -> Result<Effect> {
    let mut params = item
        .kind
        .registry
        .rows
        .iter()
        .zip(&item.values)
        .map(|(row, value)| Ok((row.name, param(value).map_err(|e| e.at(row.name))?)))
        .collect::<Result<Vec<_>>>()?;
    for (setting, &choice) in item.kind.settings.iter().zip(&item.settings) {
        let choice = u8::try_from(choice).map_err(|_| {
            Diagnostic::new(Kind::OutOfRange, format!("choice {choice}"))
                .at(setting.name)
                .expected("fewer than 256 choices")
        })?;
        params.push((setting.name, ParamValue::Choice(choice)));
    }
    let integral_rows = item.kind.registry.rows.iter().filter(|row| row.integral);
    integral_rows
        .zip(&item.integrals)
        .try_fold(
            Effect::new(item.kind.name, &params)?,
            |effect, (row, integral)| effect.with_total(row.name, total(&integral.until(seconds))),
        )?
        .with_mix(item.mix as f32)
}

/// A running total as the rasteriser reads it, in single precision.
fn total(integral: &Integral) -> Total {
    Total::new(
        integral
            .pieces()
            .iter()
            .map(|p| TotalPiece {
                start: p.start as f32,
                total: p.total as f32,
                rate: p.rate as f32,
                slope: p.slope as f32,
            })
            .collect(),
    )
}

/// A scene value as an effect parameter: a path as a curve of its
/// vertices' points.
///
/// # Errors
/// A path the rasteriser does not take as a curve.
fn param(value: &Value) -> Result<ParamValue> {
    match value {
        Value::Number(n) => Ok(ParamValue::Number(*n as f32)),
        Value::Color(rgba) => Ok(ParamValue::Color(color(*rgba))),
        Value::Point([x, y]) => Ok(ParamValue::Point([*x as f32, *y as f32])),
        Value::Path(path) => {
            let points: Vec<[f32; 2]> =
                path.vertices().map(|v| v.point.map(|c| c as f32)).collect();
            Ok(ParamValue::Curve(Curve::new(&points)?))
        }
        Value::Orientation(_) => Err(nakkash_format::Diagnostic::new(
            nakkash_format::Kind::WrongType,
            "an effect takes no orientation",
        )
        .expected("a number, a colour, a point or a path")),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/render/effect.rs"]
mod tests;
