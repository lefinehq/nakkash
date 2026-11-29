//! The scene catalogue, as one JSON snapshot: every key a scene, a
//! composition and a layer may hold, every property with its type, default,
//! range and meaning, every kind of shape, effect, mask, animator, selector,
//! stop and finish with its settings, the text style keys, the blend modes,
//! the named curves and the built-in presets. The documentation site renders
//! its scene format reference from this snapshot, so the page is the code's
//! own tables and cannot drift from them; a change to any table shows here
//! in review.
//!
//! To accept a change, run `cargo insta review` (or set `INSTA_UPDATE=always`
//! for this test) and commit the snapshot.

use nakkash_format::item::{
    ANIMATORS, EFFECTS, FINISH, ItemKind, MASKS, PART_KINDS, Primary, SELECTORS, SHAPES, STOPS,
};
use nakkash_format::preset::builtin_presets;
use nakkash_format::property::{LAYER, PropertySpec, Registry, Rest};
use nakkash_format::text::STYLE_KEYS;
use nakkash_format::{
    BLEND_MODES, COMP_KEYS, FAMILIES, LAYER_KEYS, NAMED_CURVES, SCENE_KEYS, SHAPES as CURVE_SHAPES,
};
use serde_json::{Value, json};

/// The lower-case, hyphenated name of a unit variant's debug form:
/// `BoxCentre` becomes `box-centre`.
fn kebab(debug: &str) -> String {
    let mut out = String::new();
    for (i, c) in debug.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Where a property rests: its value as a scene writes it, or the name of
/// the rule that places it.
fn rest(spec: &PropertySpec) -> Value {
    match &spec.rest {
        Rest::Value(value) => json!({ "value": value.to_string() }),
        other => json!({ "rule": kebab(&format!("{other:?}")) }),
    }
}

fn property(spec: &PropertySpec) -> Value {
    json!({
        "name": spec.name,
        "type": kebab(&format!("{:?}", spec.ty)),
        "rest": rest(spec),
        "components": spec.components,
        // An infinite end is open, and JSON writes it as null.
        "range": spec.range.map(|(lo, hi)| [lo, hi]),
        "broadcast": spec.broadcast,
        "spatial": spec.spatial,
        "doc": spec.doc,
    })
}

fn registry(registry: &Registry) -> Value {
    registry.rows.iter().map(property).collect()
}

fn kind(kind: &ItemKind) -> Value {
    let primary = match kind.primary {
        Primary::Items(kinds) => json!({
            "items": kinds.iter().map(|k| k.name).collect::<Vec<_>>(),
        }),
        Primary::Property(name) => json!({ "property": name }),
        Primary::Setting(name) => json!({ "setting": name }),
    };
    json!({
        "name": kind.name,
        "role": kebab(&format!("{:?}", kind.role)),
        "doc": kind.doc,
        "primary": primary,
        "properties": registry(kind.registry),
        "settings": kind.settings.iter().map(|s| json!({
            "name": s.name,
            "choices": s.choices,
            "default": s.default,
            "doc": s.doc,
        })).collect::<Vec<_>>(),
        "input": kind.input.map(|input| json!({
            "key": input.key,
            "reads": kebab(&format!("{:?}", input.reads)),
        })),
        "outline": kind.outline,
        "pivots": kind.pivots,
        "timed": kind.timed,
    })
}

fn kinds(list: &[ItemKind]) -> Value {
    list.iter().map(kind).collect()
}

fn catalogue() -> Value {
    json!({
        "scene_keys": &SCENE_KEYS[..],
        "comp_keys": &COMP_KEYS[..],
        "layer_keys": &LAYER_KEYS[..],
        "layer_properties": registry(&LAYER),
        "shapes": kinds(&SHAPES),
        "effects": kinds(&EFFECTS),
        "masks": kinds(&MASKS),
        "finishes": kinds(&FINISH),
        "animators": kinds(&ANIMATORS),
        "selectors": kinds(&SELECTORS),
        "parts": kinds(&PART_KINDS),
        "stops": kinds(&STOPS),
        "style_keys": STYLE_KEYS.iter().map(|k| json!({
            "name": k.name,
            "form": k.form,
            "doc": k.doc,
            "on_layer": k.on_layer,
        })).collect::<Vec<_>>(),
        "blend_modes": &BLEND_MODES[..],
        "curves": NAMED_CURVES.iter().map(|(name, curve)| json!({
            "name": name,
            "curve": curve.to_string(),
        })).collect::<Vec<_>>(),
        "curve_families": FAMILIES.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "curve_shapes": CURVE_SHAPES.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "presets": builtin_presets().iter().map(|(name, _)| name).collect::<Vec<_>>(),
    })
}

#[test]
fn the_scene_catalogue() {
    let text = serde_json::to_string_pretty(&catalogue()).expect("the catalogue is JSON");
    insta::assert_snapshot!(text);
}
