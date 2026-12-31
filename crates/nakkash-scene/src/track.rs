//! Keyframe tracks: one property's typed value over a layer's own time, in
//! frames. Each span between two keys eases each component in value space
//! ([`Ease`]), the numbers of a path's vertices too, paired by index once
//! every key has as many as the one with the most ([`Path::with_vertices`]);
//! a spatial span instead moves along a bézier path at a speed its one ease
//! gives along the path's length.

use kurbo::{CubicBez, ParamCurve, ParamCurveArclen, Point, Vec2};
use std::sync::Arc;

use nakkash_format::anim::Easing;
use nakkash_format::repeat::{Lap, Repeat};
use nakkash_format::{Curve, Path, Value, ValueType};

use crate::curve::Ease;

/// How close an arc length must come, in pixels.
pub(crate) const ARC_ACCURACY: f64 = 1e-6;

/// How many equal parts a span that eases other than in a straight line is
/// cut into for its [`Integral`]: over each part the value is taken to
/// move in a straight line between its ends, a trapezoid rule on fixed
/// moments, so the total is the same whichever frame reads it.
pub const INTEGRAL_PARTS: u32 = 32;

/// One key as the compiler hands it over: a value at a frame, how the span
/// after it eases, and on a spatial track how the path bends.
#[derive(Debug, Clone, PartialEq)]
pub struct KeySpec {
    /// The frame the key sits on.
    pub frame: f64,
    /// The value there.
    pub value: Value,
    /// How the span to the next key eases.
    pub easing: Easing,
    /// The bend of the path to the next key: the leaving handle as an offset
    /// from this value, the arriving one from the next key's value.
    pub path: Option<[[f64; 2]; 2]>,
}

impl KeySpec {
    /// A key with a linear span after it and a straight path.
    pub fn linear(frame: f64, value: Value) -> KeySpec {
        KeySpec {
            frame,
            value,
            easing: Easing::All(nakkash_format::Curve::Linear),
            path: None,
        }
    }
}

/// One key of a compiled track.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    /// The frame the key sits on.
    pub frame: f64,
    /// The value there.
    pub value: Value,
}

/// The span from one key to the next.
#[derive(Debug, Clone, PartialEq)]
enum Segment {
    /// Each component eases on its own.
    Components(Vec<Ease>),
    /// The value moves along a path.
    Path(PathSpan),
    /// An orientation turns the shortest way from one key to the next, by
    /// one curve over the angle between them, in degrees, so a speed is in
    /// degrees per second.
    Turn {
        /// How the angle eases.
        ease: Ease,
        /// The angle between the keys, in degrees.
        angle: f64,
    },
}

/// A move along a bézier path from one point to another, eased along the
/// path's length: a spatial span of a track.
#[derive(Debug, Clone, PartialEq)]
pub struct PathSpan {
    path: CubicBez,
    length: f64,
    ease: Ease,
}

impl PathSpan {
    /// The move from `from` to `to`, leaving along the handle `out` and
    /// arriving along `into` (each an offset from its own end), timed along
    /// the path's length by `curve` over `seconds`. Between two keys at the
    /// same point the handles do not bend a loop: the span holds there (D233).
    pub fn new(
        from: Point,
        to: Point,
        [out, into]: [Vec2; 2],
        curve: Curve,
        seconds: f64,
    ) -> PathSpan {
        let path = match from == to {
            true => CubicBez::new(from, from, to, to),
            false => CubicBez::new(from, from + out, to + into, to),
        };
        let length = path.arclen(ARC_ACCURACY);
        PathSpan {
            path,
            length,
            ease: Ease::from_curve(curve, length, seconds),
        }
    }

    /// The point at progress `p`, and the share of the path's length it has
    /// covered (`p` itself on a path of no length).
    pub fn sample(&self, p: f64) -> (Point, f64) {
        let along = self.ease.sample(0.0, self.length, p);
        let point = match self.length {
            0.0 => self.path.p0,
            // Beyond either end (an overshooting ease) the path carries on straight.
            l if along <= 0.0 || along >= l => extend(&self.path, along, l),
            _ => self.path.eval(self.path.inv_arclen(along, ARC_ACCURACY)),
        };
        let covered = match self.length {
            0.0 => p,
            l => along / l,
        };
        (point, covered)
    }
}

/// The keys of one value: never empty, sorted by frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    ty: ValueType,
    keys: Vec<Key>,
    /// One per pair of neighbouring keys.
    segments: Vec<Segment>,
    /// How it goes on past its keys, when it does not hold
    /// ([`nakkash_format::repeat`]); only when its keys span some time.
    repeat: Option<Repeat>,
}

impl Track {
    /// Builds a track of `ty` values from `keys`, sorted stably by frame, at
    /// `fps` frames per second (speeds are per second). With `spatial`, every
    /// span of a point moves along a path: straight, or bent by the key's `path`.
    ///
    /// Keys of a path may differ in vertex count and closure: each gains
    /// vertices that leave its outline as it is until it has as many as the
    /// key with the most ([`Path::with_vertices`]), and a span draws with
    /// its first key's closure.
    ///
    /// # Panics
    /// If `keys` is empty, a key's value is not of type `ty`, or a path key
    /// has no vertex where another has some (validation rules all three out).
    pub fn new(ty: ValueType, mut keys: Vec<KeySpec>, fps: f64, spatial: bool) -> Track {
        assert!(!keys.is_empty(), "a track needs at least one key");
        assert!(
            keys.iter().all(|k| k.value.value_type() == ty),
            "keys of one type"
        );
        line_up(&mut keys);
        keys.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        let spatial = spatial && ty == ValueType::Point;
        let segments = keys
            .windows(2)
            .map(|pair| segment(&pair[0], &pair[1], fps, spatial))
            .collect();
        Track {
            ty,
            keys: keys
                .into_iter()
                .map(|k| Key {
                    frame: k.frame,
                    value: k.value,
                })
                .collect(),
            segments,
            repeat: None,
        }
    }

    /// The track going on past its keys as `repeat` says, lap after lap of
    /// as long as its keys span. Keys that span no time have no lap, and
    /// hold.
    #[must_use]
    pub fn repeating(mut self, repeat: Option<Repeat>) -> Track {
        self.repeat = repeat.filter(|_| self.span().is_some());
        self
    }

    /// The frames of its first and last keys, when they differ.
    fn span(&self) -> Option<(f64, f64)> {
        let (first, last) = (self.keys.first()?.frame, self.keys.last()?.frame);
        (last > first).then_some((first, last))
    }

    /// Where `frame` reads the keys, when it lies past them on a track that
    /// repeats.
    fn lap(&self, frame: f64) -> Option<Lap> {
        let (first, last) = self.span()?;
        self.repeat?.lap(frame, first, last)
    }

    /// `value` read from the keys with their change, last value less
    /// first, added `laps` times.
    fn lapped(&self, value: Value, laps: f64) -> Value {
        if laps == 0.0 {
            return value;
        }
        let (first, last) = (&self.keys[0].value, &self.keys[self.keys.len() - 1].value);
        let components: Vec<f64> = value
            .components()
            .iter()
            .zip(first.components().iter().zip(last.components()))
            .map(|(v, (a, b))| v + laps * (b - a))
            .collect();
        value.with_components(&components)
    }

    /// A track that holds `value` at every frame.
    pub fn constant(value: Value) -> Track {
        Track::new(
            value.value_type(),
            vec![KeySpec::linear(0.0, value)],
            1.0,
            false,
        )
    }

    /// The type of its values.
    pub fn value_type(&self) -> ValueType {
        self.ty
    }

    /// The keys, sorted by frame.
    pub fn keys(&self) -> &[Key] {
        &self.keys
    }

    /// Whether the value is the same at every frame.
    pub fn is_constant(&self) -> bool {
        // A span between equal keys can still move (a speed or a bent path).
        self.keys.iter().all(|k| k.value == self.keys[0].value)
            && self.segments.iter().all(Segment::is_still)
    }

    /// The running total of a number track over its own time in seconds at
    /// `fps` frames a second, from time 0, with each value first clamped to
    /// `range`: see [`Integral`]. Held, linear and still spans are exact;
    /// other eases are cut into [`INTEGRAL_PARTS`] straight parts. A track
    /// that repeats has a total that goes on lap after lap, worked out as
    /// far as it is read ([`Integral::until`]).
    ///
    /// # Panics
    /// If the track does not hold numbers.
    pub fn integral(&self, fps: f64, range: Option<(f64, f64)>) -> Integral {
        assert_eq!(self.ty, ValueType::Number, "the integral of a number track");
        let reading = Reading { range };
        if self.is_constant() {
            return Integral::constant(reading.number(&self.keys[0].value));
        }
        if self.repeat.is_some() {
            return Integral {
                pieces: Vec::new(),
                laps: Some(Arc::new(Laps {
                    track: self.clone(),
                    fps,
                    reading,
                })),
            };
        }
        let mut integral = Integral::empty();
        let start = self.keys[0].frame / fps;
        integral.add(
            f64::NEG_INFINITY,
            start,
            reading.number(&self.keys[0].value),
            0.0,
        );
        self.add_keys(&mut integral, fps, reading);
        let last = self.keys.last().expect("a track has keys");
        integral.add(
            last.frame / fps,
            f64::INFINITY,
            reading.number(&last.value),
            0.0,
        );
        integral
    }

    /// Adds the spans between the keys to `integral`.
    fn add_keys(&self, integral: &mut Integral, fps: f64, reading: Reading) {
        for (pair, segment) in self.keys.windows(2).zip(&self.segments) {
            let [(a, from), (b, to)] = [&pair[0], &pair[1]].map(|k| (k.frame / fps, &k.value));
            if b <= a {
                continue;
            }
            let [v0, v1] = [reading.number(from), reading.number(to)];
            match segment {
                Segment::Components(eases) if eases[0] == Ease::Hold => {
                    integral.add(a, b, v0, 0.0);
                }
                // A straight span stays within the range when both its ends do.
                Segment::Components(eases)
                    if eases[0] == Ease::Linear && reading.within(from) && reading.within(to) =>
                {
                    integral.add(a, b, v0, (v1 - v0) / (b - a));
                }
                _ => {
                    let parts = f64::from(INTEGRAL_PARTS);
                    let at = |j: u32| {
                        let p = f64::from(j) / parts;
                        (
                            a + (b - a) * p,
                            reading.number(&segment.sample(from, to, p)),
                        )
                    };
                    for j in 0..INTEGRAL_PARTS {
                        let ((t0, r0), (t1, r1)) = (at(j), at(j + 1));
                        integral.add(t0, t1, r0, (r1 - r0) / (t1 - t0));
                    }
                }
            }
        }
    }

    /// Adds lap `lap` of a repeating track to `integral`. Each row of the
    /// repeats reads its keys forwards, backwards or held within a lap, so
    /// the lap is cut where it meets a key read either way, and each piece
    /// then reads one span of the keys: exactly when that span holds or is
    /// straight within the range, else in [`INTEGRAL_PARTS`] straight parts.
    fn add_lap(&self, integral: &mut Integral, lap: i64, fps: f64, reading: Reading) {
        let repeat = self.repeat.expect("a repeating track");
        let (first, last) = self.span().expect("a repeating track spans time");
        let period = last - first;
        #[expect(clippy::cast_precision_loss, reason = "lap counts are small")]
        let start = first + lap as f64 * period;
        let mut cuts: Vec<f64> = self
            .keys
            .iter()
            .flat_map(|k| {
                let share = (k.frame - first) / period;
                [share, 1.0 - share]
            })
            .chain([0.0, 1.0])
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        let read = |share: f64| repeat.at_lap(lap, share, first, last);
        for pair in cuts.windows(2) {
            let (r0, r1) = (pair[0], pair[1]);
            let [t0, t1] = [r0, r1].map(|r| (start + r * period) / fps);
            if t1 <= t0 {
                continue;
            }
            let middle = read((r0 + r1) / 2.0);
            let i = self
                .keys
                .partition_point(|k| k.frame <= middle.frame)
                .saturating_sub(1)
                .min(self.segments.len() - 1);
            let (key, next, segment) = (&self.keys[i], &self.keys[i + 1], &self.segments[i]);
            let value = |frame: f64| {
                let p = match next.frame > key.frame {
                    true => ((frame - key.frame) / (next.frame - key.frame)).clamp(0.0, 1.0),
                    false => 1.0,
                };
                self.lapped(segment.sample(&key.value, &next.value, p), middle.laps)
            };
            let (f0, f1) = (read(r0).frame, read(r1).frame);
            let (v0, v1) = (value(f0), value(f1));
            match segment {
                Segment::Components(eases) if eases[0] == Ease::Hold => {
                    integral.add(t0, t1, reading.number(&value(middle.frame)), 0.0);
                }
                Segment::Components(eases)
                    if eases[0] == Ease::Linear && reading.within(&v0) && reading.within(&v1) =>
                {
                    let (n0, n1) = (reading.number(&v0), reading.number(&v1));
                    integral.add(t0, t1, n0, (n1 - n0) / (t1 - t0));
                }
                _ => {
                    let parts = f64::from(INTEGRAL_PARTS);
                    let at = |j: u32| {
                        let q = f64::from(j) / parts;
                        (
                            t0 + (t1 - t0) * q,
                            reading.number(&value(f0 + (f1 - f0) * q)),
                        )
                    };
                    for j in 0..INTEGRAL_PARTS {
                        let ((a, r0), (b, r1)) = (at(j), at(j + 1));
                        integral.add(a, b, r0, (r1 - r0) / (b - a));
                    }
                }
            }
        }
    }

    /// The value at `frame`: past the keys, held or repeated as the track
    /// says. Of several keys on one frame, the last applies from that
    /// frame on.
    pub fn sample(&self, frame: f64) -> Value {
        match self.lap(frame) {
            Some(lap) => self.lapped(self.sample_keys(lap.frame), lap.laps),
            None => self.sample_keys(frame),
        }
    }

    /// The value the keys give at `frame`, held past the ends.
    fn sample_keys(&self, frame: f64) -> Value {
        // Lands after every key of a shared frame, so the last of them wins.
        let after = self.keys.partition_point(|k| k.frame <= frame);
        let Some(i) = after.checked_sub(1) else {
            return self.keys[0].value.clone();
        };
        let (left, Some(right)) = (&self.keys[i], self.keys.get(after)) else {
            return self.keys[i].value.clone();
        };
        // right.frame > frame >= left.frame, so the span is positive.
        let p = (frame - left.frame) / (right.frame - left.frame);
        self.segments[i].sample(&left.value, &right.value, p)
    }

    /// The value at `frame` as a moment of a shutter open around `anchor`
    /// sees it ([D57]): the track's value there, except that a moment
    /// never crosses a jump. Between the anchor and the moment, a value
    /// jumps at the end of a held span, at each step of a span of steps,
    /// and between two keys on one frame; a component that jumps keeps
    /// the value it has on the anchor's side of the jump nearest the
    /// anchor. So a discrete change shows at the frame it is keyed at,
    /// whole, and what moves without jumps still moves over the shutter.
    ///
    /// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
    ///
    /// On a track that repeats, a moment in the anchor's lap reads the
    /// keys there as above. One in a neighbouring lap reads the track
    /// plainly where laps join ([`RepeatSpec::joins`]), and else keeps the
    /// value at the edge of the anchor's lap nearest it, as at any jump.
    ///
    /// [`RepeatSpec::joins`]: nakkash_format::repeat::RepeatSpec::joins
    pub fn sample_near(&self, frame: f64, anchor: f64) -> Value {
        let (moment, from) = (self.lap(frame), self.lap(anchor));
        let lap_of = |lap: Option<Lap>| lap.map_or(0, |l| l.lap);
        if lap_of(moment) == lap_of(from) {
            let (at, laps) = moment.map_or((frame, 0.0), |l| (l.frame, l.laps));
            let near = from.map_or(anchor, |l| l.frame);
            return self.lapped(self.near_keys(at, near), laps);
        }
        if moment.or(from).is_some_and(|lap| lap.joins) {
            return self.sample(frame);
        }
        let (first, last) = self.span().expect("laps lie past keys that span time");
        let share = if frame > anchor { 1.0 } else { 0.0 };
        let edge = match from {
            Some(lap) => self
                .repeat
                .expect("a lap is of a repeat")
                .at_lap(lap.lap, share, first, last),
            // The keys' own edge, as a lap of nothing added.
            None => Lap {
                frame: if frame > anchor { last } else { first },
                laps: 0.0,
                lap: 0,
                joins: false,
            },
        };
        self.lapped(self.sample_keys(edge.frame), edge.laps)
    }

    /// [`Track::sample_near`] on the keys alone, held past their ends.
    fn near_keys(&self, frame: f64, anchor: f64) -> Value {
        let value = self.sample_keys(frame);
        let jumps = |s: &Segment| s.eases().any(|ease| ease.stretch(0.0).is_some());
        let coincide = self
            .keys
            .windows(2)
            .any(|pair| pair[0].frame == pair[1].frame);
        if frame == anchor || !(coincide || self.segments.iter().any(jumps)) {
            return value;
        }
        let near = self.sample_keys(anchor);
        let (moment, from) = (self.place(frame), self.place(anchor));
        let components: Vec<f64> = value
            .components()
            .iter()
            .enumerate()
            .map(|(c, &v)| self.kept(c, from, moment, &near).unwrap_or(v))
            .collect();
        value.with_components(&components)
    }

    /// Where `frame` lies on the track: the span it lies in, by the index
    /// of its first key (`-1` before the first key, the number of spans
    /// after the last), and how far through that span, 0 to 1.
    fn place(&self, frame: f64) -> (isize, f64) {
        let span = self.keys.partition_point(|k| k.frame <= frame) as isize - 1;
        let progress = match usize::try_from(span)
            .ok()
            .filter(|&s| s < self.segments.len())
        {
            // A span `frame` lies in is never of no length.
            Some(s) => (frame - self.keys[s].frame) / (self.keys[s + 1].frame - self.keys[s].frame),
            None => 0.0,
        };
        (span, progress)
    }

    /// Component `c` of a moment at `moment` of a shutter open around
    /// `from` (each a [`Track::place`]) when the track jumps between them:
    /// its value on the anchor's side of the jump nearest the anchor,
    /// `near` being the value at the anchor. `None` when it does not jump.
    fn kept(
        &self,
        c: usize,
        from: (isize, f64),
        moment: (isize, f64),
        near: &Value,
    ) -> Option<f64> {
        let last = self.segments.len() as isize - 1;
        let forward = moment.0 > from.0 || (moment.0 == from.0 && moment.1 > from.1);
        // The spans between the two, from the anchor's out, each with the
        // part of it passed.
        let spans: Vec<isize> = match forward {
            true => (from.0.max(0)..=moment.0.min(last)).collect(),
            false => (moment.0.max(0)..=from.0.min(last)).rev().collect(),
        };
        let passed = |s: isize| {
            // A span passed whole is entered at one end and left at the other.
            let (enter, leave) = match forward {
                true => (0.0, 1.0),
                false => (1.0, 0.0),
            };
            let a = if s == from.0 { from.1 } else { enter };
            let m = if s == moment.0 { moment.1 } else { leave };
            (a.min(m), a.max(m))
        };
        spans.into_iter().find_map(|s| {
            let i = s as usize;
            let (lo, hi) = passed(s);
            let jumps = match self.keys[i].frame == self.keys[i + 1].frame {
                true => {
                    self.keys[i].value.components()[c] != self.keys[i + 1].value.components()[c]
                }
                false => {
                    self.segments[i].jumps(c, &self.keys[i].value, &self.keys[i + 1].value, lo, hi)
                }
            };
            jumps.then(|| match (s == from.0, forward) {
                // On the anchor's own span, the anchor's stretch.
                (true, _) => near.components()[c],
                // Before a jump ahead, the span's first value; after one
                // behind, its last.
                (false, true) => self.keys[i].value.components()[c],
                (false, false) => self.keys[i + 1].value.components()[c],
            })
        })
    }
}

/// A number's running total over its own time in seconds: its integral
/// from time 0, which is 0 there and never falls while the value is not
/// negative. Effects that count read it, so a value keyed down acts only
/// from then on ([`PropertySpec::integral`]).
///
/// [`PropertySpec::integral`]: nakkash_format::property::PropertySpec::integral
#[derive(Debug, Clone, PartialEq)]
pub struct Integral {
    /// From time 0, in time order: all of a total that does not repeat.
    pieces: Vec<IntegralPiece>,
    /// For a track that repeats, what its laps are worked out from, as far
    /// as they are read ([`Integral::until`]).
    laps: Option<Arc<Laps>>,
}

/// How a number is read for a running total: clamped to a range.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reading {
    range: Option<(f64, f64)>,
}

impl Reading {
    /// The number `v` holds, clamped to the range.
    fn number(self, v: &Value) -> f64 {
        let n = v.as_number().expect("a number track");
        self.range.map_or(n, |(lo, hi)| n.clamp(lo, hi))
    }

    /// Whether `v` lies within the range.
    fn within(self, v: &Value) -> bool {
        v.as_number()
            .is_some_and(|n| self.range.is_none_or(|(lo, hi)| n.clamp(lo, hi) == n))
    }
}

/// A repeating number track whose running total goes on lap after lap.
#[derive(Debug, PartialEq)]
struct Laps {
    track: Track,
    fps: f64,
    reading: Reading,
}

impl Laps {
    /// The total from before time 0 to the end of the lap that holds
    /// `seconds`, the last piece carried on past it.
    fn until(&self, seconds: f64) -> Integral {
        let Laps {
            track,
            fps,
            reading,
        } = self;
        let (fps, reading) = (*fps, *reading);
        let repeat = track.repeat.expect("a repeating track");
        let (first, last) = track.span().expect("a repeating track spans time");
        let period = last - first;
        let lap_at = |frame: f64| (frame - first) / period;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "laps of any film fit in 64 bits"
        )]
        let whole = |u: f64| u as i64;
        let count = repeat.count.map(i64::from);
        let mut integral = Integral::empty();
        // Before the keys: the laps from the one that holds time 0, after
        // what holds before the earliest counted one.
        let lowest = whole(lap_at(0.0).floor().min(0.0));
        let lowest = count.map_or(lowest, |c| lowest.max(-c));
        #[expect(clippy::cast_precision_loss, reason = "lap counts are small")]
        let held = first + lowest as f64 * period;
        integral.add(
            f64::NEG_INFINITY,
            held / fps,
            reading.number(&track.sample(held)),
            0.0,
        );
        for lap in lowest..0 {
            track.add_lap(&mut integral, lap, fps, reading);
        }
        track.add_keys(&mut integral, fps, reading);
        // After the keys: each lap up to the one that holds `seconds`,
        // then what holds past the last counted one.
        let highest = whole((lap_at(seconds * fps).ceil() - 1.0).max(1.0));
        let highest = count.map_or(highest, |c| highest.min(c));
        for lap in 1..=highest {
            track.add_lap(&mut integral, lap, fps, reading);
        }
        if count.is_some_and(|c| highest == c) || highest == 0 {
            #[expect(clippy::cast_precision_loss, reason = "lap counts are small")]
            let end = first + (highest + 1) as f64 * period;
            integral.add(
                end / fps,
                f64::INFINITY,
                reading.number(&track.sample(end)),
                0.0,
            );
        }
        integral
    }
}

/// One stretch of an [`Integral`]: from `start` seconds until the next
/// piece starts (the last for ever), the value starts at `rate` and changes
/// by `slope` each second, so `u` seconds in the total is
/// `total + rate·u + slope·u²/2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntegralPiece {
    /// When it starts, in seconds.
    pub start: f64,
    /// The total at its start.
    pub total: f64,
    /// The value at its start.
    pub rate: f64,
    /// How much the value changes each second.
    pub slope: f64,
}

impl Integral {
    /// The integral of `value` held from time 0: one piece.
    pub fn constant(value: f64) -> Integral {
        Integral {
            pieces: vec![IntegralPiece {
                start: 0.0,
                total: 0.0,
                rate: value,
                slope: 0.0,
            }],
            laps: None,
        }
    }

    /// No pieces yet.
    fn empty() -> Integral {
        Integral {
            pieces: Vec::new(),
            laps: None,
        }
    }

    /// Its pieces, in time order; the first starts at 0. A total that
    /// repeats has them only as far as [`Integral::until`] works them out.
    pub fn pieces(&self) -> &[IntegralPiece] {
        &self.pieces
    }

    /// The total as pieces that hold at least up to `seconds`: itself for
    /// a total that does not repeat; for one that does, its laps worked
    /// out to the end of the lap that holds `seconds`, the last piece
    /// carried on past it. Every total read at or before `seconds` is
    /// exact.
    pub fn until(&self, seconds: f64) -> Integral {
        match &self.laps {
            Some(laps) => laps.until(seconds),
            None => self.clone(),
        }
    }

    /// The total at `seconds`, carried back from the first piece before 0.
    pub fn at(&self, seconds: f64) -> f64 {
        if self.laps.is_some() {
            return self.until(seconds).at(seconds);
        }
        let k = self.pieces.partition_point(|p| p.start <= seconds);
        let piece = self.pieces[k.saturating_sub(1)];
        let u = seconds - piece.start;
        piece.total + u * (piece.rate + 0.5 * piece.slope * u)
    }

    /// Adds the value that starts at `rate` at `from` seconds and changes by
    /// `slope` each second until `to`, the part of it after time 0.
    fn add(&mut self, from: f64, to: f64, rate: f64, slope: f64) {
        if to <= 0.0 {
            return;
        }
        let (start, rate) = match (from < 0.0, slope == 0.0) {
            (true, false) => (0.0, rate - slope * from),
            (true, true) => (0.0, rate),
            (false, _) => (from, rate),
        };
        let total = self.pieces.last().map_or(0.0, |p| {
            let u = start - p.start;
            p.total + u * (p.rate + 0.5 * p.slope * u)
        });
        self.pieces.push(IntegralPiece {
            start,
            total,
            rate,
            slope,
        });
    }
}

/// Gives every path key of `keys` as many vertices as the one with the
/// most, so a track moves between them vertex by vertex.
///
/// # Panics
/// If one has no vertex and another has some: it has no outline to add
/// vertices to.
fn line_up(keys: &mut [KeySpec]) {
    let count = |k: &KeySpec| k.value.as_path().map_or(0, Path::len);
    let most = keys.iter().map(count).max().unwrap_or(0);
    for key in keys.iter_mut() {
        if let Value::Path(path) = &mut key.value {
            *path = path.with_vertices(most);
            assert_eq!(path.len(), most, "path keys all with vertices or none");
        }
    }
}

impl Segment {
    /// The value at progress `p` from `from` to `to`.
    fn sample(&self, from: &Value, to: &Value, p: f64) -> Value {
        match self {
            Segment::Components(eases) => {
                let components: Vec<f64> = eases
                    .iter()
                    .zip(from.components().iter().zip(to.components()))
                    .map(|(ease, (&a, &b))| ease.sample(a, b, p))
                    .collect();
                from.with_components(&components)
            }
            Segment::Path(span) => {
                let (point, _) = span.sample(p);
                Value::Point([point.x, point.y])
            }
            Segment::Turn { ease, angle } => {
                let (from, to) = (turn(from), turn(to));
                let progress = match *angle > 0.0 {
                    true => ease.sample(0.0, *angle, p) / angle,
                    false => 0.0,
                };
                Value::Orientation(crate::space::angles(from.slerp(to, progress)))
            }
        }
    }

    /// The eases of its components: one for a span that moves its value as
    /// a whole.
    fn eases(&self) -> impl Iterator<Item = Ease> + '_ {
        let (all, one) = match self {
            Segment::Components(eases) => (eases.as_slice(), None),
            Segment::Path(span) => (&[][..], Some(span.ease)),
            Segment::Turn { ease, .. } => (&[][..], Some(*ease)),
        };
        all.iter().copied().chain(one)
    }

    /// Whether component `c` jumps between progress `lo` and `hi` of the
    /// span from `from` to `to`: its ease moves by jumps and they lie on
    /// different stretches ([`Ease::stretch`]), and the span moves it at
    /// all. A span that moves its value as a whole jumps as a whole.
    fn jumps(&self, c: usize, from: &Value, to: &Value, lo: f64, hi: f64) -> bool {
        let (ease, moves) = match self {
            Segment::Components(eases) => (eases[c], from.components()[c] != to.components()[c]),
            Segment::Path(span) => (span.ease, span.length > 0.0),
            Segment::Turn { ease, angle } => (*ease, *angle > 0.0),
        };
        moves && ease.stretch(lo) != ease.stretch(hi)
    }

    /// Whether the span never leaves its first value when both keys are equal.
    fn is_still(&self) -> bool {
        match self {
            Segment::Components(eases) => eases.iter().all(|e| e.is_still()),
            Segment::Path(span) => span.length == 0.0,
            Segment::Turn { ease, .. } => ease.is_still(),
        }
    }
}

/// The turn an orientation value gives.
fn turn(value: &Value) -> glam::DQuat {
    crate::space::orientation(value.as_orientation().expect("an orientation track"))
}

/// The span from `a` to `b`.
fn segment(a: &KeySpec, b: &KeySpec, fps: f64, spatial: bool) -> Segment {
    let seconds = (b.frame - a.frame) / fps;
    if spatial {
        let [out, into] = a.path.unwrap_or([[0.0; 2]; 2]);
        let handles = [Vec2::new(out[0], out[1]), Vec2::new(into[0], into[1])];
        return Segment::Path(PathSpan::new(
            point(&a.value),
            point(&b.value),
            handles,
            a.easing.of(0),
            seconds,
        ));
    }
    if a.value.value_type() == ValueType::Orientation {
        let angle = turn(&a.value).angle_between(turn(&b.value)).to_degrees();
        return Segment::Turn {
            ease: Ease::from_curve(a.easing.of(0), angle, seconds),
            angle,
        };
    }
    let deltas = a
        .value
        .components()
        .iter()
        .zip(b.value.components())
        .map(|(x, y)| y - x);
    Segment::Components(
        deltas
            .enumerate()
            .map(|(i, delta)| Ease::from_curve(a.easing.of(i), delta, seconds))
            .collect(),
    )
}

fn point(value: &Value) -> Point {
    let [x, y] = value.as_point().expect("a spatial track holds points");
    Point::new(x, y)
}

/// A point `along` pixels from the start of `path` when that lies before its
/// start or past its end: the path's end tangent carried on in a straight line.
fn extend(path: &CubicBez, along: f64, length: f64) -> Point {
    let (end, toward, beyond) = if along <= 0.0 {
        (path.p0, path.p0 - tangent_at(path, 0.0), -along)
    } else {
        (path.p3, path.p3 + tangent_at(path, 1.0), along - length)
    };
    let direction = toward - end;
    match direction.hypot() {
        0.0 => end,
        n => end + direction * (beyond / n),
    }
}

/// The direction of travel at `t`; at an end with a zero handle, toward the other handle.
fn tangent_at(path: &CubicBez, t: f64) -> Vec2 {
    let candidates = if t == 0.0 {
        [path.p1 - path.p0, path.p2 - path.p0, path.p3 - path.p0]
    } else {
        [path.p3 - path.p2, path.p3 - path.p1, path.p3 - path.p0]
    };
    candidates
        .into_iter()
        .find(|v| v.hypot() > 0.0)
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/track.rs"]
mod tests;
