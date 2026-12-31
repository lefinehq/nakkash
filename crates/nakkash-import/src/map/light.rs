//! Light layer mapping ([D276]): maps project `LayerKind::Light` layers and
//! their `ADBE Light Options Group` properties onto D159 scene light layers
//! (`ambient`, `directional`, `point`, `spot`).

use serde_json::json;

use super::Walk;
use super::items::{Out, Place, Sink};
use super::keys::Convert;
use super::report::Fate;
use super::rows::{Missing, Row, To, row};
use crate::layered::{own_ball, own_light, own_solid};
use crate::model::{Child, Group, Layer, LightType, Property, Stream, Value};

/// The match name of a light layer's options group.
pub(super) const LIGHT_OPTIONS_GROUP: &str = "ADBE Light Options Group";

const SHADOW_MAP: &str = "light shadow maps are not yet rendered";
const FALLOFF_START: &str = "falloff start radius; falloff scales against distance";
const UNUSED_LIGHT_OPTION: &str = "a light option that does not apply to this kind of light";

/// Common rows for ambient and directional lights (color and intensity only).
static BASIC_LIGHT_OPTIONS: [Row; 9] = [
    row(
        "ADBE Light Intensity",
        To::Prop("intensity"),
        Convert::Percent,
        Missing::Absent,
    ),
    row(
        "ADBE Light Color",
        To::Prop("color"),
        Convert::Color,
        Missing::Absent,
    ),
    row(
        "ADBE Light Cone Angle",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Cone Feather 2",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Type",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Start",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Distance",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Casts Shadows",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Shadow Darkness",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
];

/// Rows for point lights (color, intensity, falloff distance -> radius).
static POINT_LIGHT_OPTIONS: [Row; 10] = [
    row(
        "ADBE Light Intensity",
        To::Prop("intensity"),
        Convert::Percent,
        Missing::Absent,
    ),
    row(
        "ADBE Light Color",
        To::Prop("color"),
        Convert::Color,
        Missing::Absent,
    ),
    row(
        "ADBE Light Cone Angle",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Cone Feather 2",
        To::Ignore(UNUSED_LIGHT_OPTION),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Type",
        To::Ignore("handled as light falloff setting"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Start",
        To::Ignore(FALLOFF_START),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Distance",
        To::Prop("radius"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Casts Shadows",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Shadow Darkness",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Shadow Diffusion",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
];

/// Rows for spot lights (color, intensity, cone, falloff distance -> radius).
static SPOT_LIGHT_OPTIONS: [Row; 14] = [
    row(
        own_light::SHADOW,
        To::Prop("shadow"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        own_light::SOFTNESS,
        To::Prop("shadow-softness"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        own_light::BIAS,
        To::Prop("shadow-bias"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        own_light::SPILL,
        To::Prop("cone-spill"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Intensity",
        To::Prop("intensity"),
        Convert::Percent,
        Missing::Absent,
    ),
    row(
        "ADBE Light Color",
        To::Prop("color"),
        Convert::Color,
        Missing::Absent,
    ),
    row(
        "ADBE Light Cone Angle",
        To::Prop("cone"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Cone Feather 2",
        To::Ignore("converted from percent of half-cone"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Type",
        To::Ignore("handled as light falloff setting"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Start",
        To::Ignore(FALLOFF_START),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Falloff Distance",
        To::Prop("radius"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Casts Shadows",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Shadow Darkness",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Light Shadow Diffusion",
        To::Ignore(SHADOW_MAP),
        Convert::Number,
        Missing::Absent,
    ),
];

/// Scene `light` kind name for a decoded [`LightType`].
pub(super) fn kind_name(light_type: Option<LightType>) -> &'static str {
    match light_type {
        Some(LightType::Parallel) => "directional",
        Some(LightType::Spot) => "spot",
        Some(LightType::Ambient) => "ambient",
        Some(LightType::Point | LightType::Other(_)) | None => "point",
    }
}

/// Static numeric value of `match_name` in `props`, if statically stored.
fn static_number(props: &[&Property], match_name: &str) -> Option<f64> {
    props.iter().find_map(|p| {
        if p.match_name != match_name {
            return None;
        }
        match &p.value {
            Stream::Static(Value::Number(n)) => Some(*n),
            _ => None,
        }
    })
}

impl<'p> Walk<'p> {
    /// Maps a light layer's `ADBE Light Options Group` onto its D159 light
    /// properties and falloff setting.
    pub(super) fn light_options(
        &mut self,
        layer: &'p Layer,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let options: Vec<&Property> = layer
            .properties
            .children
            .iter()
            .filter_map(|child| match child {
                Child::Group(group) if group.match_name == LIGHT_OPTIONS_GROUP => Some(group),
                _ => None,
            })
            .flat_map(Group::properties)
            .collect();
        self.mapping.count(LIGHT_OPTIONS_GROUP, Fate::Mapped);
        let here = place.inside(LIGHT_OPTIONS_GROUP);
        let kind = layer.light_type.unwrap_or(LightType::Point);
        let rows: &[Row] = match kind {
            LightType::Ambient | LightType::Parallel => &BASIC_LIGHT_OPTIONS,
            LightType::Point | LightType::Other(_) => &POINT_LIGHT_OPTIONS,
            LightType::Spot => &SPOT_LIGHT_OPTIONS,
        };
        // Handle `ADBE Light Shadow Diffusion` on basic lights without warning.
        let filtered: Vec<&Property> = options
            .iter()
            .copied()
            .filter(|p| {
                !(matches!(kind, LightType::Ambient | LightType::Parallel)
                    && p.match_name == "ADBE Light Shadow Diffusion")
            })
            .collect();
        self.rows(&filtered, rows, sink, out, &here);

        // Clamp intensity >= 0 (static and animated), cone in 0..=180, radius >= 1 (D159 bounds).
        if let Some(v) = out.keys.get("intensity").and_then(|v| v.as_f64())
            && v < 0.0
        {
            out.keys.insert("intensity".into(), json!(0.0));
        }
        if let Some(serde_json::Value::Array(keys)) = out.anim.get_mut("intensity") {
            for key in keys.iter_mut() {
                if let Some(arr) = key.as_array_mut()
                    && let Some(v) = arr.get(1).and_then(|x| x.as_f64())
                    && v < 0.0
                {
                    arr[1] = json!(0.0);
                } else if let Some(obj) = key.as_object_mut()
                    && let Some(v) = obj.get("v").and_then(|x| x.as_f64())
                    && v < 0.0
                {
                    obj.insert("v".into(), json!(0.0));
                }
            }
        }
        if let Some(v) = out.keys.get("cone").and_then(|v| v.as_f64()) {
            let clamped = v.clamp(0.0, 180.0);
            if (clamped - v).abs() > 0.0 {
                out.keys.insert("cone".into(), json!(clamped));
            }
        }
        if let Some(v) = out.keys.get("radius").and_then(|v| v.as_f64())
            && v < 1.0
        {
            out.keys.insert("radius".into(), json!(1.0));
        }

        // Falloff type for point and spot lights (`1` none, `2` smooth, `3` inverse-square).
        if matches!(
            kind,
            LightType::Point | LightType::Spot | LightType::Other(_)
        ) && let Some(code) = static_number(&options, "ADBE Light Falloff Type")
        {
            match code.round() as i64 {
                2 => {
                    out.keys.insert("falloff".into(), json!("smooth"));
                }
                3 => {
                    out.keys.insert("falloff".into(), json!("inverse-square"));
                }
                _ => {}
            }
            let own = own_light::FALLOFFS.iter().find(|(own, _)| *own == code);
            if let Some((_, name)) = own {
                out.keys.insert("falloff".into(), json!(name));
            }
        }

        // Spot cone feather: stored as 0..=100 percent of the half-cone angle;
        // scene `cone-feather` is in degrees inside the cone edge (D159).
        if kind == LightType::Spot
            && let Some(pct) = static_number(&options, "ADBE Light Cone Feather 2")
        {
            let cone_deg = static_number(&options, "ADBE Light Cone Angle")
                .unwrap_or(90.0)
                .clamp(0.0, 180.0);
            let feather_deg = ((pct / 100.0).clamp(0.0, 1.0) * cone_deg * 0.5).clamp(0.0, 180.0);
            if feather_deg > 0.0 {
                out.keys
                    .insert("cone-feather".into(), super::keys::num(feather_deg));
            }
        }
    }

    /// Makes the layer in space a solid, where its `nakkash Solid` group
    /// says ([D458]).
    ///
    /// [D458]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D458-scenes-of-letters-and-lights-in-space.md
    pub(super) fn solid_options(
        &mut self,
        layer: &'p Layer,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        use own_solid::{
            BEVEL_BACK, BEVEL_DEPTH, EXTRUDE, OUT, ROLL, SIDE, SIDE_SHARP, SIDE_SHINE, SOLID,
        };
        static ROWS: [Row; 8] = [
            row(ROLL, To::Prop("roll"), Convert::Number, Missing::Absent),
            row(
                EXTRUDE,
                To::Prop("extrude"),
                Convert::Number,
                Missing::Absent,
            ),
            row(OUT, To::Prop("bevel-out"), Convert::Number, Missing::Absent),
            row(
                BEVEL_DEPTH,
                To::Prop("bevel-depth"),
                Convert::Number,
                Missing::Absent,
            ),
            row(
                BEVEL_BACK,
                To::Prop("bevel-back"),
                Convert::Number,
                Missing::Absent,
            ),
            row(SIDE, To::Prop("side"), Convert::Color, Missing::Absent),
            row(
                SIDE_SHINE,
                To::Prop("side-specular-color"),
                Convert::Color,
                Missing::Absent,
            ),
            row(
                SIDE_SHARP,
                To::Prop("side-shininess"),
                Convert::Number,
                Missing::Absent,
            ),
        ];
        let group = layer
            .properties
            .children
            .iter()
            .find_map(|child| match child {
                Child::Group(group) if group.match_name == SOLID => Some(group),
                _ => None,
            });
        let Some(group) = group else { return };
        self.mapping.count(SOLID, Fate::Mapped);
        let props: Vec<&Property> = group.properties().collect();
        self.rows(&props, &ROWS, sink, out, &place.inside(SOLID));
        if out.keys.contains_key("bevel-out") {
            out.keys.insert("bevel-shape".into(), json!("flat"));
        }
    }

    /// The `nakkash Ball` group of the layer, where it is a ball ([D489]).
    ///
    /// [D489]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md
    pub(super) fn ball(layer: &Layer) -> Option<&Group> {
        layer
            .properties
            .children
            .iter()
            .find_map(|child| match child {
                Child::Group(group) if group.match_name == own_ball::BALL => Some(group),
                _ => None,
            })
    }

    /// How far the surface of the ball the layer is lies from its middle, in
    /// px; a scene's is never nearer than one.
    pub(super) fn ball_radius(layer: &Layer) -> f64 {
        let ball = Self::ball(layer).into_iter();
        let props: Vec<&Property> = ball.flat_map(Group::properties).collect();
        static_number(&props, own_ball::RADIUS).map_or(1.0, |radius| radius.max(1.0))
    }

    /// Writes what the ball the layer is states beside its radius.
    pub(super) fn ball_options(
        &mut self,
        layer: &'p Layer,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        use own_ball::{BALL, COLOR, END, RADIUS, START};
        static ROWS: [Row; 4] = [
            row(
                RADIUS,
                To::Ignore("its `sphere`"),
                Convert::Number,
                Missing::Absent,
            ),
            row(COLOR, To::Prop("color"), Convert::Color, Missing::Absent),
            row(
                START,
                To::Prop("sweep-start"),
                Convert::Number,
                Missing::Absent,
            ),
            row(END, To::Prop("sweep-end"), Convert::Number, Missing::Absent),
        ];
        let Some(group) = Self::ball(layer) else {
            return;
        };
        self.mapping.count(BALL, Fate::Mapped);
        let props: Vec<&Property> = group.properties().collect();
        self.rows(&props, &ROWS, sink, out, &place.inside(BALL));
    }

    /// Maps a lit 3D layer's `ADBE Material Options Group` onto D159 material
    /// properties, setting the project's default 3D material (`diffuse` 50 %,
    /// `specular` 50 %, `shininess` 10 from 5 %, `metal` 100 %) when omitted.
    pub(super) fn material_options(
        &mut self,
        layer: &'p Layer,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        const MATERIAL_GROUP: &str = "ADBE Material Options Group";
        static MATERIAL_ROWS: [Row; 7] = [
            row(
                own_light::TWO_SIDED,
                To::Prop("two-sided"),
                Convert::Number,
                Missing::Absent,
            ),
            row(
                own_light::SHINE,
                To::Prop("specular-color"),
                Convert::Color,
                Missing::Absent,
            ),
            row(
                "ADBE Ambient Coefficient",
                To::Prop("ambient"),
                Convert::Percent,
                Missing::Absent,
            ),
            row(
                "ADBE Diffuse Coefficient",
                To::Prop("diffuse"),
                Convert::Percent,
                Missing::Number(50.0),
            ),
            row(
                "ADBE Specular Coefficient",
                To::Prop("specular"),
                Convert::Percent,
                Missing::Number(50.0),
            ),
            row(
                "ADBE Shininess Coefficient",
                To::Prop("shininess"),
                Convert::Times(2.0),
                Missing::Number(5.0),
            ),
            row(
                "ADBE Metal Coefficient",
                To::Prop("metal"),
                Convert::Percent,
                Missing::Number(100.0),
            ),
        ];
        let props: Vec<&Property> = layer
            .properties
            .children
            .iter()
            .filter_map(|child| match child {
                Child::Group(group) if group.match_name == MATERIAL_GROUP => Some(group),
                _ => None,
            })
            .flat_map(Group::properties)
            .filter(|p| {
                matches!(
                    p.match_name.as_str(),
                    "ADBE Ambient Coefficient"
                        | "ADBE Diffuse Coefficient"
                        | "ADBE Specular Coefficient"
                        | "ADBE Shininess Coefficient"
                        | "ADBE Metal Coefficient"
                        | own_light::SHINE
                        | own_light::TWO_SIDED
                )
            })
            .collect();
        let here = place.inside(MATERIAL_GROUP);
        self.rows(&props, &MATERIAL_ROWS, sink, out, &here);
        if let Some(v) = out.keys.get("shininess").and_then(|v| v.as_f64())
            && v < 1.0
        {
            out.keys.insert("shininess".into(), json!(1.0));
        }
    }
}
