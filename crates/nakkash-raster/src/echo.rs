//! Time-echo effect: combines the layer at the current moment with copies
//! sampled at offset times along the layer's timeline ([D180]).
//!
//! [D180]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D180-echo-combines-time-offset-samples-of-a-layer.md

use std::sync::Arc;

use crate::effect::{ParamValue, Space};
use crate::lens::{LensMap, Level};
use crate::list::Node;
use crate::par;
use crate::pixels::{Pixel, Pixels};

/// How the current moment and its echoes combine, in order of `operator`
/// choices.
pub const ECHO_OPERATORS: &[&str] = &[
    "add", "maximum", "minimum", "screen", "in-back", "in-front", "blend",
];

/// One time-offset sample of an `echo` effect (`k = 1..=count`).
#[derive(Debug, Clone, PartialEq)]
pub enum EchoSample {
    /// Outside the layer's span or drawing nothing at that moment.
    Empty,
    /// Identical to the layer's current drawing (`time == 0`).
    Current,
    /// A pre-echo display-list node evaluated at the offset moment.
    Node(Arc<Node>),
}

/// How each echo sample combines with the accumulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EchoOperator {
    /// Premultiplied linear sum, clamped to `[0, 1]` at the end.
    Add,
    /// Channelwise maximum over `[0, 1]`-clamped weighted samples.
    Maximum,
    /// Channelwise minimum over `[0, 1]`-clamped weighted samples.
    Minimum,
    /// `1 - (1 - a)(1 - b)` per channel over `[0, 1]`-clamped weighted samples.
    Screen,
    /// Current moment in back: successive echoes laid over earlier ones.
    InBack,
    /// Current moment in front: successive echoes laid behind earlier ones.
    InFront,
    /// Mean of all `count + 1` weighted frames.
    Blend,
}

impl EchoOperator {
    /// The operator for a choice index in [`ECHO_OPERATORS`].
    pub(crate) fn from_choice(choice: u8) -> Self {
        match choice {
            0 => EchoOperator::Add,
            1 => EchoOperator::Maximum,
            2 => EchoOperator::Minimum,
            3 => EchoOperator::Screen,
            4 => EchoOperator::InBack,
            5 => EchoOperator::InFront,
            6 => EchoOperator::Blend,
            _ => EchoOperator::Add,
        }
    }
}

/// Geometric weight for sample `k` (`k = 0` is the current moment):
/// `intensity * decay^k`, clamped to `[0, 1e6]` in double precision to avoid
/// `inf * 0 = NaN` when `decay > 1` with large echo counts.
pub(crate) fn weight(intensity: f32, decay: f32, k: usize) -> f32 {
    let exp = i32::try_from(k).unwrap_or(i32::MAX);
    let w = f64::from(intensity.max(0.0)) * f64::from(decay.max(0.0)).powi(exp);
    if w.is_nan() {
        0.0
    } else {
        w.clamp(0.0, 1e6) as f32
    }
}

/// Scales premultiplied pixel `p` by `w` for Porter-Duff `over` compositing,
/// keeping `[0, 1]` alpha and `color <= alpha`.
#[inline]
fn scale_over(p: Pixel, w: f32) -> Pixel {
    if w <= 0.0 || !w.is_finite() {
        return [0.0; 4];
    }
    if w <= 1.0 {
        return [
            (p[0] * w).max(0.0),
            (p[1] * w).max(0.0),
            (p[2] * w).max(0.0),
            (p[3] * w).clamp(0.0, 1.0),
        ];
    }
    let a = (p[3] * w).clamp(0.0, 1.0);
    [
        (p[0] * w).clamp(0.0, a),
        (p[1] * w).clamp(0.0, a),
        (p[2] * w).clamp(0.0, a),
        a,
    ]
}

/// Combines one source pixel `src` weighted by `w` into `acc` under `op`.
#[inline]
fn combine_pixel(acc: &mut Pixel, src: Pixel, w: f32, op: EchoOperator) {
    match op {
        EchoOperator::Add | EchoOperator::Blend => {
            for c in 0..4 {
                acc[c] += src[c] * w;
            }
        }
        EchoOperator::Maximum => {
            for c in 0..4 {
                acc[c] = acc[c].max((src[c] * w).clamp(0.0, 1.0));
            }
        }
        EchoOperator::Minimum => {
            for c in 0..4 {
                acc[c] = acc[c].min((src[c] * w).clamp(0.0, 1.0));
            }
        }
        EchoOperator::Screen => {
            for c in 0..4 {
                let s = (src[c] * w).clamp(0.0, 1.0);
                acc[c] = acc[c] + s - acc[c] * s;
            }
        }
        EchoOperator::InBack => {
            let s = scale_over(src, w);
            let inv = 1.0 - s[3];
            for c in 0..4 {
                acc[c] = s[c] + acc[c] * inv;
            }
        }
        EchoOperator::InFront => {
            let s = scale_over(src, w);
            let inv = 1.0 - acc[3];
            for c in 0..4 {
                acc[c] += s[c] * inv;
            }
        }
    }
}

/// Streaming O(1)-memory accumulator across echo samples.
pub(crate) struct EchoAccum {
    acc: Pixels,
    op: EchoOperator,
    total_frames: usize,
    zeroed: bool,
}

impl EchoAccum {
    /// Initializes the accumulator from the current frame (`k = 0`) weighted by
    /// `intensity` across `total_frames` (`1 + count`).
    pub(crate) fn new(
        current: &Pixels,
        intensity: f32,
        op: EchoOperator,
        total_frames: usize,
    ) -> Self {
        let w0 = intensity.clamp(0.0, 1.0);
        let data = current.data();
        let acc = Pixels::made(current.width(), current.height(), |i| {
            let p = data[i];
            match op {
                EchoOperator::Add | EchoOperator::Blend => {
                    [p[0] * w0, p[1] * w0, p[2] * w0, p[3] * w0]
                }
                EchoOperator::Maximum | EchoOperator::Minimum | EchoOperator::Screen => [
                    (p[0] * w0).clamp(0.0, 1.0),
                    (p[1] * w0).clamp(0.0, 1.0),
                    (p[2] * w0).clamp(0.0, 1.0),
                    (p[3] * w0).clamp(0.0, 1.0),
                ],
                EchoOperator::InBack | EchoOperator::InFront => scale_over(p, w0),
            }
        });
        Self {
            acc,
            op,
            total_frames: total_frames.max(1),
            zeroed: false,
        }
    }

    /// Whether every pixel is guaranteed final and remaining samples may stop.
    pub(crate) fn is_done(&self) -> bool {
        self.zeroed
    }

    /// Accumulates an empty transparent sample (`[0, 0, 0, 0]`).
    pub(crate) fn accumulate_empty(&mut self) {
        if self.op == EchoOperator::Minimum && !self.zeroed {
            par::each(self.acc.data_mut(), |_, p| *p = [0.0; 4]);
            self.zeroed = true;
        }
    }

    /// Accumulates a full-frame sample weighted by `w`.
    pub(crate) fn accumulate_full(&mut self, sample: &Pixels, w: f32) {
        if self.zeroed {
            return;
        }
        if w <= 0.0 || !w.is_finite() {
            self.accumulate_empty();
            return;
        }
        let op = self.op;
        par::each_with(self.acc.data_mut(), sample.data(), |_, dst, &src| {
            combine_pixel(dst, src, w, op);
        });
    }

    /// Accumulates a tight sub-frame `patch` placed at `(x0, y0)` on the grid,
    /// weighted by `w`.
    pub(crate) fn accumulate_patch(&mut self, patch: &Pixels, x0: u16, y0: u16, w: f32) {
        if self.zeroed {
            return;
        }
        if w <= 0.0 || !w.is_finite() {
            self.accumulate_empty();
            return;
        }
        let grid_w = usize::from(self.acc.width());
        let grid_h = usize::from(self.acc.height());
        let x0 = usize::from(x0);
        let y0 = usize::from(y0);
        let pw = usize::from(patch.width()).min(grid_w.saturating_sub(x0));
        let ph = usize::from(patch.height()).min(grid_h.saturating_sub(y0));
        if pw == 0 || ph == 0 {
            self.accumulate_empty();
            return;
        }
        let op = self.op;
        let patch_stride = usize::from(patch.width());
        let patch_data = patch.data();
        if op == EchoOperator::Minimum {
            let acc_data = self.acc.data_mut();
            par::rows(
                acc_data,
                grid_w,
                || (),
                |y, row, ()| {
                    if y < y0 || y >= y0 + ph {
                        row.fill([0.0; 4]);
                        return;
                    }
                    row[..x0].fill([0.0; 4]);
                    row[x0 + pw..].fill([0.0; 4]);
                    let prow = &patch_data[(y - y0) * patch_stride..(y - y0) * patch_stride + pw];
                    for (dst, &src) in row[x0..x0 + pw].iter_mut().zip(prow) {
                        combine_pixel(dst, src, w, EchoOperator::Minimum);
                    }
                },
            );
            return;
        }
        let span = &mut self.acc.data_mut()[y0 * grid_w..(y0 + ph) * grid_w];
        par::rows(
            span,
            grid_w,
            || (),
            |dy, row, ()| {
                let prow = &patch_data[dy * patch_stride..dy * patch_stride + pw];
                for (dst, &src) in row[x0..x0 + pw].iter_mut().zip(prow) {
                    combine_pixel(dst, src, w, op);
                }
            },
        );
    }

    /// Finalizes the accumulated pixels into `[0, 1]` premultiplied RGBA.
    pub(crate) fn finish(mut self) -> Pixels {
        match self.op {
            EchoOperator::Add | EchoOperator::InBack | EchoOperator::InFront => {
                par::each(self.acc.data_mut(), |_, p| {
                    for ch in p.iter_mut() {
                        *ch = ch.clamp(0.0, 1.0);
                    }
                });
            }
            EchoOperator::Blend => {
                let inv = 1.0 / (self.total_frames as f32);
                par::each(self.acc.data_mut(), |_, p| {
                    for ch in p.iter_mut() {
                        *ch = (*ch * inv).clamp(0.0, 1.0);
                    }
                });
            }
            EchoOperator::Maximum | EchoOperator::Minimum | EchoOperator::Screen => {}
        }
        self.acc
    }
}

/// Returns whether `w0 + sum_{k=1..=count} min(intensity * decay^k, 1e6)` exceeds
/// `limit` in O(1) time.
fn weight_sum_exceeds(intensity: f32, decay: f32, count: usize, limit: f64) -> bool {
    let w0 = f64::from(intensity.clamp(0.0, 1.0));
    if w0 > limit {
        return true;
    }
    if count == 0 || decay <= 0.0 {
        return false;
    }
    let d = f64::from(decay);
    let i0 = f64::from(intensity);
    if (d - 1.0).abs() < 1e-9 {
        return w0 + (count as f64) * i0.min(1e6) > limit;
    }
    if d > 1.0 {
        let w_last = f64::from(weight(intensity, decay, count));
        if w_last > limit {
            return true;
        }
        if w_last <= 1.0 && limit >= (count + 1) as f64 {
            return false;
        }
        let exp = i32::try_from(count).unwrap_or(i32::MAX);
        let sum = w0 + i0 * d * (d.powi(exp) - 1.0) / (d - 1.0);
        return sum > limit;
    }
    if i0 > 1e6 && f64::from(weight(intensity, decay, 1)) > limit {
        return true;
    }
    let exp = i32::try_from(count).unwrap_or(i32::MAX);
    let sum = w0 + i0 * d * (1.0 - d.powi(exp)) / (1.0 - d);
    sum > limit
}

/// Whether `echo` combines or scales samples past unit gain so 8-bit input
/// rounding can exceed `fast` quality's two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn echo_steep(values: &[ParamValue]) -> bool {
    let [
        ParamValue::Number(count),
        _,
        ParamValue::Number(intensity),
        ParamValue::Number(decay),
        ParamValue::Choice(op_choice),
    ] = *values
    else {
        unreachable!("`Effect::new` checks the echo parameters");
    };
    let count = count.round().max(0.0) as usize;
    let intensity = intensity.max(0.0);
    let decay = decay.max(0.0);
    if count == 0 || intensity <= 0.0 {
        return false;
    }
    match EchoOperator::from_choice(op_choice) {
        EchoOperator::Maximum | EchoOperator::Minimum => {
            decay > 1.0 && weight(intensity, decay, count) > 1.0
        }
        EchoOperator::Blend => {
            decay > 1.0 && weight_sum_exceeds(intensity, decay, count, (count + 1) as f64)
        }
        EchoOperator::Add | EchoOperator::Screen | EchoOperator::InBack | EchoOperator::InFront => {
            weight_sum_exceeds(intensity, decay, count, 1.0)
        }
    }
}

/// Applies `echo` without a painter (used if [`Effect::apply`] is called directly):
/// handles [`EchoSample::Current`] and treats [`EchoSample::Node`] or
/// [`EchoSample::Empty`] as transparent.
pub(crate) fn apply_without_painter(
    pixels: &mut Pixels,
    values: &[ParamValue],
    samples: &[EchoSample],
) {
    let [
        ParamValue::Number(count),
        ParamValue::Number(_time),
        ParamValue::Number(intensity),
        ParamValue::Number(decay),
        ParamValue::Choice(op_choice),
    ] = *values
    else {
        unreachable!("`Effect::new` checks the echo parameters");
    };
    let count = count.round().max(0.0) as usize;
    let op = EchoOperator::from_choice(op_choice);
    let mut acc = EchoAccum::new(pixels, intensity, op, count + 1);
    for k in 1..=count {
        if acc.is_done() {
            break;
        }
        let w = weight(intensity, decay, k);
        match samples.get(k - 1).unwrap_or(&EchoSample::Empty) {
            EchoSample::Current => acc.accumulate_full(pixels, w),
            EchoSample::Empty | EchoSample::Node(_) => acc.accumulate_empty(),
        }
    }
    *pixels = acc.finish();
}

/// The most steps `time-displace` moves a pixel either way, bounding how
/// many moments one frame draws.
pub const TIME_DISPLACE_MOST_STEPS: usize = 240;

/// How many steps of 1/`resolution` s `time-displace` reaches either way
/// for `max_time` s, at most [`TIME_DISPLACE_MOST_STEPS`]. Its samples are
/// the moments `k / resolution` s away for `k` in `-n..=n`, in that order,
/// the middle one the current moment.
pub fn time_displace_steps(max_time: f64, resolution: f64) -> usize {
    let n = (max_time.max(0.0) * resolution.max(1.0)).round();
    match n.is_finite() {
        true => (n as usize).min(TIME_DISPLACE_MOST_STEPS),
        false => 0,
    }
}

/// The step `k` (in `-n..=n`) by which `time-displace` moves each pixel of
/// `own`, the layer's pixels in `space`: `max-time` × (2 × the map's
/// luminance there − 1) s, the luminance taken on the 8-bit scale where
/// 128 stays, `(L − 128) / 128`, rounded to steps of 1/`resolution` s. The
/// map is `space`'s input laid stretched over the layer's box or centred
/// on it (nothing beyond it, luminance 0), else the layer's own pixels.
pub(crate) fn time_steps(values: &[ParamValue], space: &Space, own: &Pixels) -> Vec<i32> {
    let [
        ParamValue::Number(max_time),
        ParamValue::Number(resolution),
        ParamValue::Choice(placement),
    ] = *values
    else {
        unreachable!("`Effect::new` checks the time-displace parameters");
    };
    let (max_time, resolution) = (f64::from(max_time), f64::from(resolution));
    let n = time_displace_steps(max_time, resolution) as i32;
    let step = |level: f64| -> i32 {
        let seconds = max_time * (level * 255.0 - 128.0) / 128.0;
        ((seconds * resolution).round() as i32).clamp(-n, n)
    };
    let width = usize::from(own.width());
    let Some(input) = &space.input else {
        return own
            .data()
            .iter()
            .map(|&p| step(Level::Luminance.of(p)))
            .collect();
    };
    let map = LensMap {
        transform: space.transform,
        bounds: space.layer_box(),
        map_bounds: input.bounds,
        stretch: placement == 0,
        level: Level::Luminance,
        inverted: false,
        focal: 0.0,
        origin: input.origin,
    };
    let target = map.target(own.width(), own.height());
    let back = crate::ToLayer::of(map.transform);
    let source = input.pixels();
    (0..own.data().len())
        .map(|i| {
            let at = back.pixel(i % width, i / width);
            let there = map.read_at(at, target);
            step(map.level_of(source.sample(there.x, there.y)))
        })
        .collect()
}

/// `time-displace` where no sample can be drawn: a pixel moved in time
/// shows its sample when that is the current moment, else nothing.
pub(crate) fn time_displace_without_painter(
    pixels: &mut Pixels,
    values: &[ParamValue],
    samples: &[EchoSample],
    space: &Space,
) {
    let steps = time_steps(values, space, pixels);
    let n = (samples.len() / 2) as i32;
    for (p, k) in pixels.data_mut().iter_mut().zip(steps) {
        let current = k == 0
            || matches!(
                samples.get((k + n) as usize),
                Some(EchoSample::Current) | None
            );
        if !current {
            *p = [0.0; 4];
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/echo.rs"]
mod tests;
