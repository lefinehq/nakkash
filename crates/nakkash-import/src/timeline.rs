//! What the readers of timelines share: clips that come in and go out,
//! levels of sound, keys at every frame, and the usual transform of a layer.
//! Each such format reads into a model of its own and makes its layers with
//! these ([D350]).
//!
//! [D350]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md

use std::collections::{BTreeMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI};

use kurbo::{CubicBez, ParamCurveArclen, Point};

use crate::layered::groups;
use crate::map::SHADOW_SNAP;
use crate::model::{
    BlendMode, Child, Color, Control, Ease, EffectDefinition, Footage, Group, Interpolation,
    Keyframe, Layer, LayerKind, MaskSettings, Parameter, Path, Property, Source, Span, Stream,
    Value, Vertex,
};

/// The size of a sequence whose own does not read.
pub(crate) const FALLBACK_SIZE: [u16; 2] = [1920, 1080];

/// The most frames keyed one by one in one project, so rates and lengths no
/// film has cannot fill memory: eleven hours at 25 a second.
pub(crate) const MOST_FRAMES: usize = 1_000_000;

/// The blend modes of the applications whose files number them alike, by that
/// number and by their English names.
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

/// The blend mode whose number and name `is` says it is.
pub(crate) fn blend(is: impl Fn(u32, &str) -> bool) -> Option<BlendMode> {
    let found = BLENDS.iter().find(|(number, name, _)| is(*number, name));
    found.map(|(.., blend)| *blend)
}

/// How a clip comes in and goes out: the share of it shown at the start and
/// at the end of each.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Fades {
    pub(crate) into: Option<Fade>,
    pub(crate) out: Option<Fade>,
    /// It lies under the clip before it, not over it.
    pub(crate) under: bool,
}

/// One change of how much of a clip is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fade {
    pub(crate) start: f64,
    pub(crate) end: f64,
    /// The share of the clip shown at each.
    pub(crate) shown: [f64; 2],
    pub(crate) curve: Curve,
}

/// How a fade gets from one end to the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Curve {
    /// By the same share in the same time.
    Even,
    /// As a sine does, so of two sounds that cross the power stays the same.
    Power,
    /// As the same sine does from its other end: late, then fast.
    Late,
    /// Slowly at both ends.
    Smooth,
}

impl Curve {
    /// What shows, or sounds, at `share` of a fade.
    fn at(self, share: f64) -> f64 {
        match self {
            Curve::Even => share,
            Curve::Power => (share * FRAC_PI_2).sin(),
            Curve::Late => 1.0 - (share * FRAC_PI_2).cos(),
            Curve::Smooth => 0.5 - 0.5 * (share * PI).cos(),
        }
    }
}

/// The opacity of a clip with its fades.
pub(crate) enum Faded {
    /// One stream says it all, if any is needed.
    By(Option<Stream>),
    /// The clip's own, which is keyed, and its fades.
    Twice(Stream, Stream),
}

impl Fades {
    /// Its clip comes in from `start` to `end`, by `curve`, the share of it
    /// that shows then going from the one of `progress` to the other.
    pub(crate) fn comes_in(&mut self, [start, end]: [f64; 2], progress: [f64; 2], curve: Curve) {
        self.into = Some(Fade {
            start,
            end,
            shown: progress,
            curve,
        });
    }

    /// Its clip goes out from `start` to `end`, by `curve`, the share of it
    /// that is gone then going from the one of `progress` to the other.
    pub(crate) fn goes_out(&mut self, [start, end]: [f64; 2], progress: [f64; 2], curve: Curve) {
        self.out = Some(Fade {
            start,
            end,
            shown: progress.map(|share| 1.0 - share),
            curve,
        });
    }

    /// `own`, how loud a clip that plays over `span` is, with these fades,
    /// keyed at every frame of them, at `rate` a second, as long as `frames`
    /// are left.
    pub(crate) fn swell(&self, own: Stream, span: Span, rate: f64, frames: &mut usize) -> Stream {
        let mut keys: Vec<Keyframe> = Vec::new();
        for fade in [self.into, self.out].into_iter().flatten() {
            let [from, to] = fade.shown;
            // Of a clip shorter than both its fades, the second goes on from
            // where the first is.
            let after = keys.last().map_or(f64::NEG_INFINITY, |key| key.time);
            keys.extend(
                every_frame(fade.start, fade.end, rate, frames)
                    .into_iter()
                    .filter(|time| *time > after)
                    .map(|time| {
                        let share = (time - fade.start) / (fade.end - fade.start);
                        let loud = fade.curve.at(from + (to - from) * share);
                        straight(time, Value::Number(loud))
                    }),
            );
        }
        match own {
            _ if keys.is_empty() => own,
            Stream::Static(Value::Number(own)) => {
                for key in &mut keys {
                    if let Value::Number(loud) = &mut key.value {
                        *loud *= own;
                    }
                }
                Stream::Animated(keys)
            }
            own => product(&own, &Stream::Animated(keys), span, rate, frames),
        }
    }

    /// When a clip cut to `cut` shows: longer than that where a fade is.
    pub(crate) fn span(&self, cut: Span) -> Span {
        Span {
            start: self
                .into
                .map_or(cut.start, |fade| fade.start.min(cut.start)),
            end: self.out.map_or(cut.end, |fade| fade.end.max(cut.end)),
        }
    }

    /// `own`, the opacity a clip that shows over `span` has, with these
    /// fades.
    pub(crate) fn over(&self, own: Option<Stream>, span: Span) -> Faded {
        let mut points: Vec<(f64, f64)> = [self.into, self.out]
            .into_iter()
            .flatten()
            .filter(|fade| fade.shown != [1.0; 2])
            .flat_map(|fade| [(fade.start, fade.shown[0]), (fade.end, fade.shown[1])])
            .collect();
        if points.is_empty() {
            return Faded::By(own);
        }
        // Two fades that meet, of a clip shorter than both, do not cross.
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|b, a| b.0 == a.0);
        let fade = |factor: f64| {
            let key = |(time, shown): &(f64, f64)| straight(*time, Value::Number(shown * factor));
            Stream::Animated(points.iter().map(key).collect::<Vec<Keyframe>>())
        };
        debug_assert!(span.end >= span.start, "a clip ends after it starts");
        match own {
            None => Faded::By(Some(fade(1.0))),
            Some(Stream::Static(Value::Number(n))) => Faded::By(Some(fade(n))),
            Some(own) => Faded::Twice(own, fade(1.0)),
        }
    }
}

/// The furthest a transition may be from a clip's edge and still be at it,
/// in seconds: less than a frame of any rate.
const NEAR: f64 = 1e-3;

/// The clips a transition from `start` to `end` joins, by their places in
/// `clips`: the one that ends in it and the one that starts in it.
pub(crate) fn joined(clips: &[Span], [start, end]: [f64; 2]) -> (Option<usize>, Option<usize>) {
    let within = |time: f64| (start - NEAR..=end + NEAR).contains(&time);
    let out = clips
        .iter()
        .position(|clip| within(clip.end) && clip.start < start + NEAR);
    let into = clips
        .iter()
        .rposition(|clip| within(clip.start) && clip.end > end - NEAR);
    (out, into)
}

/// A grey laid over two clips for a while, all of it at their cut.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Dip {
    name: String,
    /// From 0, black, to 1, white.
    level: f64,
    /// How much of it shows, over time.
    pub(crate) points: Vec<(f64, f64)>,
}

impl Dip {
    /// One from `start` to `end`, whole at `cut`.
    pub(crate) fn new(name: &str, level: f64, [start, cut, end]: [f64; 3]) -> Dip {
        let mut points: Vec<(f64, f64)> = vec![(start, 0.0), (cut, 1.0), (end, 0.0)];
        points.dedup_by(|b, a| {
            let same = (a.0 - b.0).abs() < NEAR;
            // At one time the full colour counts.
            if same {
                a.1 = a.1.max(b.1);
            }
            same
        });
        Dip {
            name: name.to_owned(),
            level,
            points,
        }
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The colour, filling a frame of `size` px.
    pub(crate) fn footage(&self, size: [f64; 2]) -> Footage {
        let level = self.level;
        Footage {
            width: size[0] as u32,
            height: size[1] as u32,
            pixel_aspect: 1.0,
            frame_rate: 0.0,
            duration: 0.0,
            alpha: crate::model::AlphaMode::Straight,
            source: Source::Solid {
                color: Color {
                    r: level,
                    g: level,
                    b: level,
                    a: 1.0,
                },
            },
        }
    }

    /// The layer `id` that lays the colour, the item `source`, over a frame
    /// of `size` px.
    pub(crate) fn layer(&self, id: u32, source: u32, size: [f64; 2]) -> Layer {
        let edge = |point: Option<&(f64, f64)>| point.map_or(0.0, |(time, _)| *time);
        let span = Span {
            start: edge(self.points.first()),
            end: edge(self.points.last()),
        };
        let mut layer = Layer::new(id, &self.name, LayerKind::Av, span);
        layer.source = Some(source);
        layer.switches.audio = false;
        let mut transform = centred(size);
        transform.push(shown_at(Stream::Animated(
            self.points
                .iter()
                .map(|(time, shown)| Keyframe {
                    out_interpolation: Interpolation::Linear,
                    ..straight(*time, Value::Number(*shown))
                })
                .collect(),
        )));
        layer.properties.children = grouped(transform, Vec::new(), Vec::new());
        layer
    }
}

/// The effect that casts a shadow in `color`, `opacity` per cent of it, at
/// `angle` degrees with the clock from the top, `distance` px away, over
/// `blur` px.
pub(crate) fn shadow(color: Color, opacity: f64, angle: f64, distance: f64, blur: f64) -> Group {
    let parameter = |id: u32, value: Value| property(&format!("ADBE Drop Shadow-{id:04}"), value);
    Group::new(
        "ADBE Drop Shadow",
        vec![
            parameter(1, Value::Color(Color { a: 1.0, ..color })),
            // The effect keeps its opacity as a level, 0 to 255.
            parameter(2, Value::Number(opacity * 2.55)),
            parameter(3, Value::Number(angle)),
            parameter(4, Value::Number(distance)),
            parameter(5, Value::Number(blur)),
            property(SHADOW_SNAP, Value::Number(0.0)),
        ],
    )
}

/// The links that close a loop, of things each of which shows the others
/// `shows` lists, all by their indexes: one cannot show itself, at any depth.
pub(crate) fn loops(shows: &[Vec<usize>]) -> HashSet<(usize, usize)> {
    let mut looping = HashSet::new();
    let mut done = vec![false; shows.len()];
    let mut open = vec![false; shows.len()];
    for root in 0..shows.len() {
        // A walk with its own stack, so a long chain of sequences cannot
        // exhaust the thread's.
        let mut stack = vec![(root, 0)];
        while let Some((at, next)) = stack.pop() {
            if next == 0 {
                if done[at] {
                    continue;
                }
                open[at] = true;
            }
            match shows[at].get(next) {
                Some(&shown) => {
                    stack.push((at, next + 1));
                    if open[shown] {
                        looping.insert((at, shown));
                    } else {
                        stack.push((shown, 0));
                    }
                }
                None => {
                    open[at] = false;
                    done[at] = true;
                }
            }
        }
    }
    looping
}

/// The property `name` with one value.
pub(crate) fn property(name: &str, value: Value) -> Child {
    Child::Property(Property::new(name, Stream::Static(value)))
}

/// The property that shows a layer as far as `opacity`.
pub(crate) fn shown_at(opacity: Stream) -> Child {
    Child::Property(Property::new("ADBE Opacity", opacity))
}

/// The transform of a layer of `size` px in a composition as large.
pub(crate) fn centred(size: [f64; 2]) -> Vec<Child> {
    vec![
        property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
        property(
            "ADBE Position",
            Value::Vector3([size[0] / 2.0, size[1] / 2.0, 0.0]),
        ),
    ]
}

/// The mask that keeps of a picture what is inside `sides`: how much is cut
/// off on the left, at the top, on the right and at the bottom, in its
/// widths and heights.
pub(crate) fn cut([left, top, right, bottom]: [f64; 4]) -> Child {
    // Sides that meet leave nothing.
    let (right, bottom) = ((1.0 - right).max(left), (1.0 - bottom).max(top));
    let vertices =
        [[left, top], [right, top], [right, bottom], [left, bottom]].map(|point| Vertex {
            point,
            in_tangent: [0.0; 2],
            out_tangent: [0.0; 2],
        });
    mask(Stream::Static(outline(vertices.to_vec()))).into()
}

/// The closed path through `vertices`.
pub(crate) fn outline(vertices: Vec<Vertex>) -> Value {
    Value::Path(Path {
        closed: true,
        vertices,
    })
}

/// The mask that keeps what is inside `shape`.
pub(crate) fn mask(shape: Stream) -> Group {
    Group {
        mask: Some(MaskSettings {
            inverted: false,
            motion_blur: 0,
            linear_falloff: false,
            mode: 1,
            id: 1,
        }),
        ..Group::new(
            "ADBE Mask Atom",
            vec![Property::new("ADBE Mask Shape", shape).into()],
        )
    }
}

/// The groups of a layer from its transform, its effects and its masks,
/// those that hold something. A property among the effects is the layer's
/// own.
pub(crate) fn grouped(transform: Vec<Child>, effects: Vec<Child>, masks: Vec<Child>) -> Vec<Child> {
    let (own, effects): (Vec<Child>, Vec<Child>) = effects
        .into_iter()
        .partition(|child| matches!(child, Child::Property(_)));
    let groups = [
        (groups::MASKS, masks),
        (groups::EFFECTS, effects),
        (groups::TRANSFORM, transform),
    ]
    .into_iter()
    .filter(|(_, children)| !children.is_empty())
    .map(|(name, children)| Child::Group(Group::new(name, children)));
    own.into_iter().chain(groups).collect()
}

/// `size` as a composition holds it, or none where none can have it.
pub(crate) fn sides(size: [u32; 2]) -> Option<[u16; 2]> {
    let fits = |side: u32| u16::try_from(side).ok().filter(|side| *side > 0);
    Some([fits(size[0])?, fits(size[1])?])
}

/// A frame of `size` px, whole.
pub(crate) fn whole(size: [f64; 2]) -> [u16; 2] {
    size.map(|side| side.round().clamp(1.0, f64::from(u16::MAX)) as u16)
}

/// Records in `effects` that the parameter `name` of the effect `match_name`
/// is a point, which the project keeps in fractions of a layer.
pub(crate) fn point(
    effects: &mut BTreeMap<String, EffectDefinition>,
    match_name: &str,
    name: &str,
) {
    let definition = effects
        .entry(match_name.to_owned())
        .or_insert_with(|| EffectDefinition {
            name: match_name.to_owned(),
            parameters: Vec::new(),
        });
    if definition.parameter(name).is_none() {
        definition.parameters.push(Parameter {
            match_name: name.to_owned(),
            name: name.to_owned(),
            invisible: false,
            animatable: true,
            control: Control::Point {
                default: vec![0.5; 2],
            },
        });
    }
}

/// The quietest level written, in decibels: silence.
pub(crate) const SILENCE: f64 = -192.0;

/// `stream`, of factors of a sound, as the decibels of its two channels.
pub(crate) fn decibels(stream: Stream) -> Stream {
    let level = |gain: f64| match gain > 0.0 {
        true => (20.0 * gain.log10()).max(SILENCE),
        false => SILENCE,
    };
    twice(stream, level)
}

/// `stream`, of numbers, as one of the same number twice.
pub(crate) fn doubled(stream: Stream) -> Stream {
    twice(stream, |n| n)
}

/// `stream`, of numbers, as one of what `made` makes of each, twice.
pub(crate) fn twice(stream: Stream, made: impl Fn(f64) -> f64) -> Stream {
    let twice = |value: Value| match value {
        Value::Number(n) => Value::Vector2([made(n); 2]),
        other => other,
    };
    match stream {
        Stream::Static(value) => Stream::Static(twice(value)),
        Stream::Animated(keys) => Stream::Animated(
            keys.into_iter()
                .map(|key| Keyframe {
                    value: twice(key.value),
                    in_ease: key.in_ease.repeat(2),
                    out_ease: key.out_ease.repeat(2),
                    ..key
                })
                .collect(),
        ),
    }
}

/// `a` times `b`, both of numbers, at every frame of `span` where either
/// may change, at `rate` frames a second, as long as `frames` are left.
pub(crate) fn product(a: &Stream, b: &Stream, span: Span, rate: f64, frames: &mut usize) -> Stream {
    let at = |stream: &Stream, time: f64| match stream.value_at(time) {
        Value::Number(n) => n,
        _ => 1.0,
    };
    let times = [a, b].into_iter().filter_map(|stream| match stream {
        Stream::Animated(keys) => Some([keys.first()?.time, keys.last()?.time]),
        Stream::Static(_) => None,
    });
    let changes = times.fold([f64::INFINITY, f64::NEG_INFINITY], |[from, to], [a, b]| {
        [from.min(a), to.max(b)]
    });
    let [from, to] = changes.map(|time| time.clamp(span.start, span.end));
    let keys = every_frame(from, to, rate, frames)
        .into_iter()
        .map(|time| straight(time, Value::Number(at(a, time) * at(b, time))))
        .collect();
    Stream::Animated(keys)
}

/// A key of `value` at `time`, straight on both sides.
pub(crate) fn straight(time: f64, value: Value) -> Keyframe {
    let dims = match value {
        Value::Vector2(_) => 2,
        Value::Vector3(_) => 3,
        _ => 1,
    };
    Keyframe {
        time,
        value,
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: vec![STILL; dims],
        out_ease: vec![STILL; dims],
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    }
}

/// An ease that reaches nowhere.
pub(crate) const STILL: Ease = Ease {
    speed: 0.0,
    influence: 0.0,
};

/// `first`, the frames after it up to `last` at `rate` a second, and `last`:
/// no more than `left`, which they are taken off.
pub(crate) fn every_frame(first: f64, last: f64, rate: f64, left: &mut usize) -> Vec<f64> {
    // A length of whole frames may be a hair more in floats.
    let frames = ((last - first) * rate - 1e-6).ceil().clamp(1.0, 1e9);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a whole number a `u32` holds"
    )]
    let count = (frames as usize).min(*left).max(1);
    *left = left.saturating_sub(count);
    let step = (last - first) / count as f64;
    let mut times: Vec<f64> = (0..=count).map(|i| first + step * i as f64).collect();
    times.dedup();
    times
}

/// The length of the path from `a` to `b` with the handles leaving `a` and
/// arriving at `b`, every point scaled by `scale`.
pub(crate) fn path_length(
    a: [f64; 2],
    leave: [f64; 2],
    arrive: [f64; 2],
    b: [f64; 2],
    scale: [f64; 2],
) -> f64 {
    let point =
        |p: [f64; 2], h: [f64; 2]| Point::new((p[0] + h[0]) * scale[0], (p[1] + h[1]) * scale[1]);
    let none = [0.0; 2];
    let curve = CubicBez::new(
        point(a, none),
        point(a, leave),
        point(b, arrive),
        point(b, none),
    );
    let size = (curve.p3 - curve.p0).hypot()
        + (curve.p1 - curve.p0).hypot()
        + (curve.p2 - curve.p3).hypot();
    curve.arclen((size * 1e-6).max(1e-12))
}

#[cfg(test)]
#[path = "../tests/unit/timeline.rs"]
mod tests;
