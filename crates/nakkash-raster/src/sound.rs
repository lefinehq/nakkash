//! Effects that draw sound: `audio-spectrum`, a band for each frequency as
//! tall as that frequency is loud, and `audio-waveform`, the wave itself.
//!
//! Either lays its bands or points along the line between its two
//! points, round the circle they give, or along the outline of a mask it
//! follows, evenly by length.
//!
//! The engine hands each the window of sound it asked for ([`Heard`]),
//! centred `offset` after the layer's time and `duration` long, so a frame
//! draws alone. Spectra come from our own radix-2 FFT of the Hann-windowed
//! window, as amplitudes: a full-scale sine reaches 1, and `height` px.
//! Bands, dashes, dots and lines are drawn by their distance to each
//! pixel, faded over `softness` of their half thickness, `inside-color`
//! up to where their edge starts to fade and turning to `outside-color`
//! over the fade (D235), and kept to the layer's box.

use std::f64::consts::TAU;

use vello_cpu::kurbo::{
    BezPath, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathEl, PathSeg, Point, Vec2,
};

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::pen::Pen;
use crate::pixels::Pixels;

/// The sound an effect reads: the window it asked for, per channel, at
/// `rate` samples a second.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// The left channel.
    pub left: Vec<f32>,
    /// The right channel.
    pub right: Vec<f32>,
    /// Samples a second.
    pub rate: f32,
}

impl Heard {
    /// Both channels averaged.
    fn mono(&self) -> Vec<f32> {
        self.left
            .iter()
            .zip(&self.right)
            .map(|(l, r)| (l + r) / 2.0)
            .collect()
    }
}

/// Indices of the parameters both effects share, in their rows' order.
mod at {
    pub(super) const START: usize = 0;
    pub(super) const END: usize = 1;
    pub(super) const HEIGHT: usize = 2;
    pub(super) const THICKNESS: usize = 5;
    pub(super) const SOFTNESS: usize = 6;
    pub(super) const INSIDE: usize = 7;
    pub(super) const OUTSIDE: usize = 8;
}

/// A point parameter.
fn point(values: &[ParamValue], i: usize) -> Point {
    match values.get(i) {
        Some(ParamValue::Point([x, y])) => Point::new(f64::from(*x), f64::from(*y)),
        _ => Point::ORIGIN,
    }
}

/// How the bands or the wave are laid: where each stands, in the layer's
/// coordinates, and which way is out.
enum Path {
    /// Evenly from `start` to `end`, both included; out is to the left
    /// going from `start` to `end`.
    Line { start: Point, end: Point },
    /// Evenly round the circle about `centre` through `through`, from
    /// `through` on; out is away from `centre`.
    Circle { centre: Point, through: Point },
    /// Evenly along an outline by its length, from its first point: both
    /// ends of an open one included, once round a closed one. Out is to
    /// the left going along it, as for the line.
    Outline(Outline),
}

impl Path {
    /// The path `values` and `space` give: the outline the effect
    /// follows, else the line or circle of its points.
    fn of(values: &[ParamValue], space: &Space, circle: bool) -> Path {
        let (start, end) = (point(values, at::START), point(values, at::END));
        match (space.outline.as_deref().and_then(Outline::new), circle) {
            (Some(outline), _) => Path::Outline(outline),
            (None, false) => Path::Line { start, end },
            (None, true) => Path::Circle {
                centre: start,
                through: end,
            },
        }
    }

    /// Whether the last point joins the first: round a circle or a closed
    /// outline.
    fn closed(&self) -> bool {
        match self {
            Path::Line { .. } => false,
            Path::Circle { .. } => true,
            Path::Outline(outline) => outline.closed,
        }
    }

    /// Where point `k` of `count` stands, and the unit vector out from the
    /// path there.
    fn at(&self, k: usize, count: usize) -> (Point, Vec2) {
        match self {
            Path::Line { start, end } => {
                let d = *end - *start;
                let length = d.hypot().max(f64::MIN_POSITIVE);
                (*start + d * share(k, count, false), left(d / length))
            }
            Path::Circle { centre, through } => {
                let d = *through - *centre;
                let radius = d.hypot();
                let angle = d.y.atan2(d.x) + TAU * share(k, count, true);
                let out = Vec2::new(angle.cos(), angle.sin());
                (*centre + out * radius, out)
            }
            Path::Outline(outline) => {
                let (at, along) = outline.at(outline.length * share(k, count, outline.closed));
                (at, left(along))
            }
        }
    }
}

/// How far along a path point `k` of `count` stands, 0 to 1: from end to
/// end of an open path, the middle for a single point, and once round a
/// closed one, whose end is its start.
fn share(k: usize, count: usize, closed: bool) -> f64 {
    match (closed, count > 1) {
        (true, _) => k as f64 / count.max(1) as f64,
        (false, true) => k as f64 / (count - 1) as f64,
        (false, false) => 0.5,
    }
}

/// The unit vector to the left of `direction`, a unit vector, in
/// coordinates whose y runs down: up for a path going right.
fn left(direction: Vec2) -> Vec2 {
    Vec2::new(direction.y, -direction.x)
}

/// How finely an outline's lengths are measured, in the layer's units.
const ACCURACY: f64 = 1e-3;

/// An outline measured by its length: its segments, each with the length
/// along the outline at which it starts.
struct Outline {
    segments: Vec<(f64, PathSeg)>,
    length: f64,
    closed: bool,
}

impl Outline {
    /// `path` measured, or `None` when it has no length. Its subpaths run
    /// on one after another; it is closed when its last is.
    fn new(path: &BezPath) -> Option<Outline> {
        let mut segments = Vec::new();
        let mut length = 0.0;
        for segment in path.segments() {
            let arclen = segment.arclen(ACCURACY);
            if arclen > 0.0 {
                segments.push((length, segment));
                length += arclen;
            }
        }
        let closed = matches!(path.elements().last(), Some(PathEl::ClosePath));
        (length > 0.0).then_some(Outline {
            segments,
            length,
            closed,
        })
    }

    /// The point `distance` along the outline, held to it, and the unit
    /// vector along the outline there.
    fn at(&self, distance: f64) -> (Point, Vec2) {
        let distance = distance.clamp(0.0, self.length);
        let index = self
            .segments
            .partition_point(|(from, _)| *from <= distance)
            .saturating_sub(1);
        let (from, segment) = self.segments[index];
        let t = segment.inv_arclen(distance - from, ACCURACY);
        (segment.eval(t), direction(segment, t))
    }
}

/// The unit vector along `segment` at `t`, from its derivative; where
/// that vanishes, as at a cubic end whose handle is retracted, from the
/// chord to a point just inside.
fn direction(segment: PathSeg, t: f64) -> Vec2 {
    let cubic = segment.to_cubic();
    let d = cubic.deriv().eval(t).to_vec2();
    if d.hypot() > 1e-9 {
        return d / d.hypot();
    }
    let (a, b) = match t < 0.5 {
        true => (cubic.eval(t), cubic.eval(t + 1e-3)),
        false => (cubic.eval(t - 1e-3), cubic.eval(t)),
    };
    let d = b - a;
    match d.hypot() > 0.0 {
        true => d / d.hypot(),
        false => Vec2::new(1.0, 0.0),
    }
}

/// The pen for `values`, over `pixels` in `space`, cleared first unless
/// the layer's drawing stays under it.
fn pen<'a>(
    pixels: &'a mut Pixels,
    values: &[ParamValue],
    space: &Space,
    composite: bool,
) -> Pen<'a> {
    if !composite {
        pixels.data_mut().fill([0.0; 4]);
    }
    let color = |i: usize| {
        let [r, g, b] = rgb(values, i);
        let a = match values.get(i) {
            Some(ParamValue::Color(c)) => c.a,
            _ => 1.0,
        };
        [r, g, b, a]
    };
    Pen::new(
        pixels,
        space,
        f64::from(number(values, at::THICKNESS)),
        f64::from(number(values, at::SOFTNESS)),
        [color(at::INSIDE), color(at::OUTSIDE)],
    )
    .fringed()
}

/// How far a band must reach, in px, to draw: below it is the rounding
/// of silence.
const SILENT: f64 = 1e-3;

/// `audio-spectrum`.
pub(crate) fn spectrum(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let composite = choice(values, 18) == 1;
    let blend_overlapping = values
        .get(19)
        .is_some_and(|v| matches!(*v, ParamValue::Choice(1)));
    let Some(heard) = space.sound.as_deref() else {
        if !composite {
            pixels.data_mut().fill([0.0; 4]);
        }
        return;
    };
    let (from, to) = (f64::from(number(values, 9)), f64::from(number(values, 10)));
    let bands = (number(values, 11).round() as usize).max(1);
    let hue = f64::from(number(values, 12));
    let (display, side, circle) = (
        choice(values, 13),
        choice(values, 14),
        choice(values, 15) == 1,
    );
    let (average, symmetry) = (choice(values, 16) == 1, choice(values, 17) == 0);
    let height = f64::from(number(values, at::HEIGHT));
    let amplitudes = bands_of(
        &heard.mono(),
        f64::from(heard.rate),
        from,
        to,
        bands,
        average,
    );
    let path = Path::of(values, space, circle);
    let thickness = f64::from(number(values, at::THICKNESS));
    let mut pen = pen(pixels, values, space, composite).blended(blend_overlapping);
    for (k, amplitude) in amplitudes.iter().enumerate() {
        let (base, out) = path.at(k, bands);
        let turn = match bands > 1 {
            true => {
                let t = k as f64 / (bands - 1) as f64;
                match symmetry {
                    true => hue * (1.0 - (2.0 * t - 1.0).abs()),
                    false => hue * t,
                }
            }
            false => 0.0,
        };
        let reach = amplitude * height;
        // A silent band draws nothing, as in the original: no dot or
        // square stands on the line.
        if reach < SILENT {
            continue;
        }
        let sides: &[f64] = match side {
            1 => &[1.0],
            2 => &[-1.0],
            _ => &[1.0, -1.0],
        };
        for &sign in sides {
            let out = out * sign;
            let tip = base + out * reach;
            match display {
                // A column of squares a thickness apart.
                0 => {
                    let step = thickness * 2.0;
                    let mut along = 0.0;
                    while along <= reach && step > 0.0 {
                        let a = base + out * along;
                        let b = base + out * (along + thickness).min(reach.max(along));
                        pen.stroke(a, b, true, turn);
                        along += step;
                    }
                }
                1 => pen.stroke(base, tip, false, turn),
                _ => pen.stroke(tip, tip, false, turn),
            }
        }
    }
}

/// `audio-waveform`.
pub(crate) fn waveform(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let composite = choice(values, 13) == 1;
    let Some(heard) = space.sound.as_deref() else {
        if !composite {
            pixels.data_mut().fill([0.0; 4]);
        }
        return;
    };
    let count = (number(values, 9).round() as usize).max(2);
    let (display, channel, circle) = (
        choice(values, 10),
        choice(values, 11),
        choice(values, 12) == 1,
    );
    let samples = match channel {
        1 => heard.left.clone(),
        2 => heard.right.clone(),
        _ => heard.mono(),
    };
    let height = f64::from(number(values, at::HEIGHT));
    let path = Path::of(values, space, circle);
    let mut pen = pen(pixels, values, space, composite);
    let points: Vec<(Point, Point)> = (0..count)
        .map(|k| {
            let (base, out) = path.at(k, count);
            let value = sample_at(&samples, k as f64 / (count - 1) as f64);
            (base, base + out * (value * height))
        })
        .collect();
    for (k, &(base, tip)) in points.iter().enumerate() {
        match display {
            0 => pen.stroke(base, tip, false, 0.0),
            // A line through the points, closed round a closed path.
            1 => {
                let next = match (points.get(k + 1), path.closed()) {
                    (Some(&(_, next)), _) => Some(next),
                    (None, true) => points.first().map(|&(_, first)| first),
                    (None, false) => None,
                };
                if let Some(next) = next {
                    pen.stroke(tip, next, false, 0.0);
                }
            }
            _ => pen.stroke(tip, tip, false, 0.0),
        }
    }
}

/// The sample `t` of the way through `samples`, between samples linearly.
fn sample_at(samples: &[f32], t: f64) -> f64 {
    let Some(last) = samples.len().checked_sub(1) else {
        return 0.0;
    };
    let place = t.clamp(0.0, 1.0) * last as f64;
    let i = place.floor() as usize;
    let f = place - i as f64;
    let a = f64::from(samples[i]);
    let b = f64::from(samples[(i + 1).min(last)]);
    a + (b - a) * f
}

/// The amplitude of `bands` frequencies from `from` to `to` Hz in
/// `samples` at `rate`: each band the loudest bin within half a band's
/// spacing of its frequency, or the spectrum read between bins when none
/// falls there. With `average`, the window's quarters, overlapping by
/// half, are averaged (Welch's method).
pub(crate) fn bands_of(
    samples: &[f32],
    rate: f64,
    from: f64,
    to: f64,
    bands: usize,
    average: bool,
) -> Vec<f64> {
    if samples.is_empty() || bands == 0 {
        return vec![0.0; bands];
    }
    let (spectrum, size) = match average && samples.len() >= 8 {
        false => amplitudes(samples),
        true => {
            let length = samples.len() / 4;
            let hop = (length / 2).max(1);
            let mut sum: Vec<f64> = Vec::new();
            let mut count = 0.0;
            let mut size = 0;
            let mut at = 0;
            while at + length <= samples.len() {
                let (part, n) = amplitudes(&samples[at..at + length]);
                if sum.is_empty() {
                    sum = vec![0.0; part.len()];
                    size = n;
                }
                sum.iter_mut().zip(&part).for_each(|(s, p)| *s += p);
                count += 1.0;
                at += hop;
            }
            (sum.into_iter().map(|s| s / count).collect(), size)
        }
    };
    let hertz_per_bin = rate / size as f64;
    let spacing = match bands > 1 {
        true => (to - from) / (bands - 1) as f64,
        false => 0.0,
    };
    (0..bands)
        .map(|k| {
            let centre = from + spacing * k as f64;
            let (low, high) = (centre - spacing.abs() / 2.0, centre + spacing.abs() / 2.0);
            let first = (low / hertz_per_bin).ceil().max(0.0) as usize;
            let last = ((high / hertz_per_bin).floor() as usize).min(spectrum.len() - 1);
            match first <= last && spacing != 0.0 {
                true => spectrum[first..=last].iter().copied().fold(0.0, f64::max),
                false => {
                    let place = (centre / hertz_per_bin).clamp(0.0, (spectrum.len() - 1) as f64);
                    let i = place.floor() as usize;
                    let f = place - i as f64;
                    let next = spectrum[(i + 1).min(spectrum.len() - 1)];
                    spectrum[i] + (next - spectrum[i]) * f
                }
            }
        })
        .collect()
}

/// How loud `samples` at `rate` are, from 0 at silence to 1 for a
/// full-scale sine, as a track that follows a sound hears them: the RMS
/// level times the square root of 2 for the whole sound, or within `band`
/// (from and to, in Hz) the loudest bin of the spectrum, as a spectrum's
/// bands are measured. Not clamped.
pub fn level(samples: &[f32], rate: f64, band: Option<(f64, f64)>) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let Some((low, high)) = band else {
        let power = samples
            .iter()
            .map(|s| f64::from(*s) * f64::from(*s))
            .sum::<f64>()
            / samples.len() as f64;
        return (2.0 * power).sqrt();
    };
    let (spectrum, size) = amplitudes(samples);
    let hertz_per_bin = rate / size as f64;
    let first = (low / hertz_per_bin).ceil().max(0.0) as usize;
    let last = ((high / hertz_per_bin).floor() as usize).min(spectrum.len() - 1);
    match first <= last {
        true => spectrum[first..=last].iter().copied().fold(0.0, f64::max),
        // A band narrower than a bin reads the bin nearest its middle.
        false => {
            let middle = ((low + high) / 2.0 / hertz_per_bin).round() as usize;
            spectrum[middle.min(spectrum.len() - 1)]
        }
    }
}

/// The amplitude spectrum of `samples` under a Hann window, zero-padded
/// to a power of two: one amplitude a bin from 0 Hz to half the rate, a
/// full-scale sine reaching 1. Also the padded size.
fn amplitudes(samples: &[f32]) -> (Vec<f64>, usize) {
    let n = samples.len();
    let size = n.next_power_of_two().max(2);
    let mut re = vec![0.0; size];
    let mut im = vec![0.0; size];
    let mut gain = 0.0;
    for (i, s) in samples.iter().enumerate() {
        let w = match n > 1 {
            true => 0.5 - 0.5 * (TAU * i as f64 / (n - 1) as f64).cos(),
            false => 1.0,
        };
        re[i] = f64::from(*s) * w;
        gain += w;
    }
    fft(&mut re, &mut im);
    let scale = match gain > 0.0 {
        true => 2.0 / gain,
        false => 0.0,
    };
    let spectrum = (0..=size / 2)
        .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt() * scale)
        .collect();
    (spectrum, size)
}

/// The discrete Fourier transform of `re + i·im`, in place: iterative
/// radix-2, for a power-of-two length.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two());
    // Bit-reversed order.
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    // Every stage's twiddles are a stride through the largest's, so the
    // sines and cosines are taken once a transform, not once a butterfly.
    let twiddles: Vec<(f64, f64)> = (0..n / 2)
        .map(|k| (-TAU * k as f64 / n as f64).sin_cos())
        .collect();
    let mut length = 2;
    while length <= n {
        let stride = n / length;
        for start in (0..n).step_by(length) {
            for k in 0..length / 2 {
                let (sin, cos) = twiddles[k * stride];
                let (a, b) = (start + k, start + k + length / 2);
                let (tr, ti) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        length <<= 1;
    }
}

#[cfg(test)]
#[path = "../tests/unit/sound.rs"]
mod tests;
