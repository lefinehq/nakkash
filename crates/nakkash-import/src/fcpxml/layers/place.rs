//! Where a clip's picture sits and how it mixes: its fit to the frame, its
//! crop, its corners, its transform, its opacity and its blend mode.

use super::stream::{self, Clock, is_guessed};
use super::{Lowering, Place, Stage};
use crate::fcpxml::model::{Crop, Fade, Fit, Level, Shape, Sides, Transform};
use crate::model::{
    BlendMode, Child, Composition, Group, ItemKind, Layer, LayerKind, MaskSettings, Path, Property,
    Span, Spatial, Stream, Value, Vertex,
};
use crate::timeline::{self, Curve, Faded, Fades, centred, grouped, property, shown_at, straight};

/// The blend modes by the number the file gives each, and by its English
/// name.
const BLENDS: [(u32, &str, BlendMode); 25] = [
    (0, "normal", BlendMode::Normal),
    (2, "subtract", BlendMode::Subtract),
    (3, "darken", BlendMode::Darken),
    (4, "multiply", BlendMode::Multiply),
    (5, "color burn", BlendMode::ColorBurn),
    (6, "linear burn", BlendMode::LinearBurn),
    (8, "add", BlendMode::Add),
    (9, "lighten", BlendMode::Lighten),
    (10, "screen", BlendMode::Screen),
    (11, "color dodge", BlendMode::ColorDodge),
    (12, "linear dodge", BlendMode::LinearDodge),
    (14, "overlay", BlendMode::Overlay),
    (15, "soft light", BlendMode::SoftLight),
    (16, "hard light", BlendMode::HardLight),
    (17, "vivid light", BlendMode::VividLight),
    (18, "linear light", BlendMode::LinearLight),
    (19, "pin light", BlendMode::PinLight),
    (20, "hard mix", BlendMode::HardMix),
    (22, "difference", BlendMode::Difference),
    (23, "exclusion", BlendMode::Exclusion),
    (25, "stencil alpha", BlendMode::StencilAlpha),
    (26, "stencil luma", BlendMode::StencilLuma),
    (27, "silhouette alpha", BlendMode::SilhouetteAlpha),
    (28, "silhouette luma", BlendMode::SilhouetteLuma),
    (31, "alpha add", BlendMode::AlphaAdd),
];

/// The effect that pulls corners, and which parameter each is.
const CORNERS: &str = "ADBE Corner Pin";

/// What of the file's keys is a choice of ours.
const GUESSED: &str = "the curve of keys that ease, which the file does not state (a smooth one)";
const PANNED: &str = "how a pan over a picture eases, which the file does not state (evenly)";
const FADED: &str = "the curve of a fade that eases, which the file does not state (a sine)";

impl<'p> Lowering<'p> {
    /// `layer`, of `size` px, cut, pulled, placed in the frame and mixed as
    /// the clip at `place` is.
    pub(super) fn placed(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        mut layer: Layer,
        size: [f64; 2],
    ) -> Layer {
        let clip = place.clip;
        let mut size = size;
        let fit = |size: [f64; 2]| {
            let [across, down] = [stage.size[0] / size[0], stage.size[1] / size[1]];
            match clip.fit {
                Fit::Fit => across.min(down),
                Fit::Fill => across.max(down),
                Fit::None => 1.0,
            }
        };
        let mut masks = Vec::new();
        match clip.crop {
            None => {}
            Some(Crop::Trim(sides)) => masks.push(trimmed(sides, size)),
            Some(Crop::Fill(sides)) => {
                layer = self.filled(stage, place, layer, size, [sides, sides]);
                size = stage.size;
            }
            Some(Crop::Pan(ends)) => {
                if ends[0] != ends[1] {
                    self.note_once(stage, PANNED);
                }
                layer = self.filled(stage, place, layer, size, ends);
                size = stage.size;
            }
        }
        let fit = fit(size);
        let effects = clip
            .corners
            .map(|corners| self.pulled(corners, stage, size, fit));
        let mut transform = match &clip.transform {
            None => {
                let mut still = centred(size);
                still[1] = position(stage, [0.0; 2]);
                if fit != 1.0 {
                    still.push(property("ADBE Scale", Value::Vector3([fit, fit, 1.0])));
                }
                still
            }
            Some(transform) => self.transformed(stage, place, transform, size, fit),
        };
        let own = clip
            .blend
            .as_ref()
            .map(|blend| self.level(stage, place, &blend.amount));
        let own = own.filter(|own| *own != Stream::Static(Value::Number(1.0)));
        transform.extend(
            self.over(stage, place.joins.picture, own, place.shows())
                .map(shown_at),
        );
        if let Some(mode) = clip.blend.as_ref().and_then(|blend| blend.mode.as_deref()) {
            layer.blend_mode = self.blend(place, mode);
        }
        let own = std::mem::take(&mut layer.properties.children);
        layer.properties.children = own
            .into_iter()
            .chain(grouped(transform, effects.into_iter().collect(), masks))
            .collect();
        layer
    }

    /// The transform properties of a layer of `size` px that `fit` scales
    /// into the frame.
    fn transformed(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        transform: &Transform,
        size: [f64; 2],
        fit: f64,
    ) -> Vec<Child> {
        let Transform {
            position,
            anchor,
            scale,
            rotation,
        } = transform;
        if [position, anchor, scale].into_iter().any(is_guessed) || is_guessed(rotation) {
            self.note_once(stage, GUESSED);
        }
        let clock = Clock {
            at: place.span.start,
            shows: place.start,
        };
        // Points are per cent of the frame's height, up from its middle.
        let percent = stage.size[1] / 100.0;
        let middle = stage.size.map(|side| side / 2.0);
        let position = stream::points(position, clock, [1.0; 2], 1.0, |[x, y]| {
            [middle[0] + x * percent, middle[1] - y * percent]
        });
        // An anchor is kept in fractions of the picture, and its speed in
        // those of the mean of its sides.
        let mean = f64::midpoint(size[0], size[1]);
        let anchor = stream::points(anchor, clock, size, mean, |[x, y]| {
            [
                0.5 + x * percent / fit / size[0],
                0.5 - y * percent / fit / size[1],
            ]
        });
        vec![
            Property::new("ADBE Anchor Point", anchor).into(),
            Property::new("ADBE Position", position).into(),
            Property::new("ADBE Scale", stream::scales(scale, clock, fit)).into(),
            // The file turns against the clock, the model with it.
            Property::new(
                "ADBE Rotate Z",
                stream::numbers(rotation, clock, |turn| -turn),
            )
            .into(),
        ]
    }

    /// `layer`, of `size` px, in a composition the size of the frame, which
    /// what `ends` leaves of the picture fills: the first at the clip's
    /// start, the second at its end.
    fn filled(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        mut layer: Layer,
        size: [f64; 2],
        ends: [Sides; 2],
    ) -> Layer {
        // The middle of what is left, as fractions, and what scales it to
        // fill the frame.
        let kept = ends.map(|sides| {
            let [left, top, right, bottom] =
                [sides.left, sides.top, sides.right, sides.bottom].map(|cut| cut * size[1] / 100.0);
            let left_over = [size[0] - left - right, size[1] - top - bottom].map(|n| n.max(1.0));
            let middle = [
                (left + left_over[0] / 2.0) / size[0],
                (top + left_over[1] / 2.0) / size[1],
            ];
            let scale = (stage.size[0] / left_over[0]).max(stage.size[1] / left_over[1]);
            (middle, scale)
        });
        let point = |[x, y]: [f64; 2]| Value::Vector3([x, y, 0.0]);
        let scale = |scale: f64| Value::Vector3([scale, scale, 1.0]);
        let over = |values: [Value; 2]| match ends[0] == ends[1] {
            true => Stream::Static(values[0].clone()),
            false => {
                let [from, to] = values;
                Stream::Animated(vec![
                    straight(place.span.start, from),
                    straight(place.span.end, to),
                ])
            }
        };
        let mut anchor = over(kept.map(|(middle, _)| point(middle)));
        if let Stream::Animated(keys) = &mut anchor {
            for key in keys {
                key.spatial = Some(Spatial {
                    in_tangent: vec![0.0; 3],
                    out_tangent: vec![0.0; 3],
                    continuous: false,
                    auto_bezier: false,
                });
            }
        }
        let own = std::mem::take(&mut layer.properties.children);
        layer.properties.children = own
            .into_iter()
            .chain(grouped(
                vec![
                    Property::new("ADBE Anchor Point", anchor).into(),
                    position(stage, [0.0; 2]),
                    Property::new("ADBE Scale", over(kept.map(|(_, by)| scale(by)))).into(),
                ],
                Vec::new(),
                Vec::new(),
            ))
            .collect();
        let span = place.shows();
        let sound = layer.switches.audio;
        let enabled = std::mem::replace(&mut layer.switches.enabled, true);
        let name = layer.name.clone();
        let composition = Composition {
            layers: vec![layer],
            ..Composition::new(timeline::whole(stage.size), stage.rate, span.end)
        };
        let item = self.item(&name, ItemKind::Composition(composition));
        let mut outer = Layer::new(self.numbers.next(), name, LayerKind::Av, span);
        outer.start_time = 0.0;
        outer.source = Some(item);
        outer.switches.audio = sound;
        outer.switches.enabled = enabled;
        outer
    }

    /// The effect that pulls the corners of a layer of `size` px, which
    /// `fit` scales into the frame, by `corners`.
    fn pulled(
        &mut self,
        corners: [[f64; 2]; 4],
        stage: &Stage<'p>,
        size: [f64; 2],
        fit: f64,
    ) -> Child {
        let percent = stage.size[1] / 100.0 / fit;
        let rest = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let mut children = Vec::new();
        for (i, ([x, y], [across, down])) in rest.into_iter().zip(corners).enumerate() {
            let name = format!("{CORNERS}-{:04}", i + 1);
            timeline::point(&mut self.effects, CORNERS, &name);
            let to = [x + across * percent / size[0], y - down * percent / size[1]];
            children.push(property(&name, Value::Vector2(to)));
        }
        Group::new(CORNERS, children).into()
    }

    /// `level`, an opacity, over the time of the clip at `place`.
    pub(super) fn level(&mut self, stage: &Stage<'p>, place: &Place<'p>, level: &Level) -> Stream {
        if is_guessed(&level.value) {
            self.note_once(stage, GUESSED);
        }
        let clock = Clock {
            at: place.span.start,
            shows: place.start,
        };
        let own = stream::numbers(&level.value, clock, |amount| amount.clamp(0.0, 1.0));
        let fades = self.fades(stage, place, level);
        let even = |fade: Option<timeline::Fade>| fade.is_none_or(|fade| fade.curve == Curve::Even);
        // Fades that are straight need two keys, not one at every frame.
        if even(fades.into) && even(fades.out) {
            self.over(stage, fades, Some(own), place.span)
                .unwrap_or(Stream::Static(Value::Number(1.0)))
        } else {
            fades.swell(own, place.span, stage.rate, &mut self.frames)
        }
    }

    /// `own`, the opacity over `span`, with straight `fades`.
    fn over(
        &mut self,
        stage: &Stage<'p>,
        fades: Fades,
        own: Option<Stream>,
        span: Span,
    ) -> Option<Stream> {
        match fades.over(own, span) {
            Faded::By(own) => own,
            Faded::Twice(own, fade) => Some(timeline::product(
                &own,
                &fade,
                span,
                stage.rate,
                &mut self.frames,
            )),
        }
    }

    /// How `level` comes in and goes out over the time of the clip at
    /// `place`.
    pub(super) fn fades(&mut self, stage: &Stage<'p>, place: &Place<'p>, level: &Level) -> Fades {
        let mut fades = Fades::default();
        let span = place.span;
        let curve = |fade: Fade| match fade.shape {
            Shape::Linear => Curve::Even,
            Shape::EaseIn => Curve::Power,
            Shape::EaseOut => Curve::Late,
            Shape::EaseInOut => Curve::Smooth,
        };
        let eases = |fade: Fade| fade.shape != Shape::Linear;
        if [level.fade_in, level.fade_out]
            .into_iter()
            .flatten()
            .any(eases)
        {
            self.note_once(stage, FADED);
        }
        if let Some(fade) = level.fade_in {
            let end = (span.start + fade.duration).min(span.end);
            fades.comes_in([span.start, end], [0.0, 1.0], curve(fade));
        }
        if let Some(fade) = level.fade_out {
            let start = (span.end - fade.duration).max(span.start);
            fades.goes_out([start, span.end], [0.0, 1.0], curve(fade));
        }
        fades
    }

    /// The blend mode the file writes as `mode`: its number, its name, or
    /// both, `4 (Multiply)`.
    pub(super) fn blend(&mut self, place: &Place<'_>, mode: &str) -> BlendMode {
        let number: Option<u32> = mode.split_whitespace().next().and_then(|n| n.parse().ok());
        let name = mode.trim().to_lowercase();
        let found = BLENDS
            .iter()
            .find(|(own, english, _)| match number {
                Some(number) => *own == number,
                None => *english == name,
            })
            .map(|(.., blend)| *blend);
        found.unwrap_or_else(|| {
            self.note(
                &place.at,
                format!("the blend mode `{mode}` (drawn as normal)"),
            );
            BlendMode::Normal
        })
    }
}

/// The position `[x, y]` per cent of the frame's height from its middle.
fn position(stage: &Stage<'_>, [x, y]: [f64; 2]) -> Child {
    let [width, height] = stage.size;
    let percent = height / 100.0;
    property(
        "ADBE Position",
        Value::Vector3([width / 2.0 + x * percent, height / 2.0 - y * percent, 0.0]),
    )
}

/// The mask that keeps of a picture of `size` px what is inside `sides`,
/// per cent of its height.
fn trimmed(sides: Sides, size: [f64; 2]) -> Child {
    let share = size[1] / size[0] / 100.0;
    let (left, right) = (sides.left * share, 1.0 - sides.right * share);
    let (top, bottom) = (sides.top / 100.0, 1.0 - sides.bottom / 100.0);
    // Sides that meet leave nothing.
    let (right, bottom) = (right.max(left), bottom.max(top));
    let vertices =
        [[left, top], [right, top], [right, bottom], [left, bottom]].map(|point| Vertex {
            point,
            in_tangent: [0.0; 2],
            out_tangent: [0.0; 2],
        });
    let outline = Value::Path(Path {
        closed: true,
        vertices: vertices.to_vec(),
    });
    Group {
        mask: Some(MaskSettings {
            inverted: false,
            motion_blur: 0,
            linear_falloff: false,
            mode: 1,
            id: 1,
        }),
        ..Group::new("ADBE Mask Atom", vec![property("ADBE Mask Shape", outline)])
    }
    .into()
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/place.rs"]
mod tests;
