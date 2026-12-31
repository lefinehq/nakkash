//! A layer's masks as one coverage: each mask's outline filled on a canvas
//! of the frame, moved out or in by its expansion, faded by its feather,
//! turned inside out when it keeps the outside, scaled by its opacity, and
//! combined with the masks before it by its mode ([D55]).
//!
//! [D55]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md

use std::collections::VecDeque;

use vello_cpu::kurbo::{Affine, BezPath, PathEl, Point, Shape};

use crate::blur::{Edges, gaussian};
use crate::list::{LayerMask, MaskMode};
use crate::par;
use crate::pixels::Pixels;

/// The Gaussian's standard deviation per px of feather: a straight edge
/// feathered by `f` fades from 90 % to 10 % over about `f` (0.95 `f`), half
/// inside the outline and half outside ([D317]).
///
/// [D317]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D317-a-mask-feather-fades-over-its-whole-width.md
pub const SIGMA_PER_FEATHER: f32 = 0.37;

/// How much of a layer each pixel of the frame keeps, 0 to 1, row by row:
/// the masks combined in order. `None` when no mask cuts, because every
/// one's mode is `none`. `fill` draws one outline, in coordinates
/// `transform` maps to the frame, and gives its coverage. The painter
/// draws and combines them one at a time instead (`Painter::cut`).
#[cfg(test)]
pub(crate) fn coverage(
    masks: &[LayerMask],
    transform: Affine,
    width: u16,
    height: u16,
    fill: impl Fn(&LayerMask) -> Vec<f32>,
) -> Option<Vec<f32>> {
    let (start, steps) = steps(masks, transform)?;
    let mut kept = vec![start; usize::from(width) * usize::from(height)];
    for (mask, step) in steps {
        let own = fill(mask);
        apply(&mut kept, own, &step, width, height);
    }
    Some(kept)
}

/// One mask's step in combining a layer's masks, its outline's coverage
/// aside: how far it grows, how it is feathered, and how it combines with
/// the masks before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskStep {
    /// How many px its coverage grows by, or shrinks by when negative: a
    /// whole number, 0 for neither.
    pub grow: f32,
    /// The standard deviation, in px along x and y, of the Gaussian it is
    /// feathered by; 0 for none.
    pub sigma: [f32; 2],
    /// Whether it keeps what is outside its outline.
    pub inverted: bool,
    /// What its coverage is multiplied by.
    pub opacity: f32,
    /// How it combines with the masks before it.
    pub mode: MaskMode,
}

/// A mask whose outline the rasteriser drew, for an accelerator to
/// combine ([`Accelerator::mask`](crate::Accelerator::mask)).
#[derive(Debug, Clone, Copy)]
pub struct MaskCoverage<'a> {
    /// The outline filled in white, as the rasteriser drew it on a canvas
    /// of the frame: premultiplied RGBA, 8 bits a channel, row by row.
    pub drawn: &'a [u8],
    /// What is done with it.
    pub step: MaskStep,
}

/// The coverage the masks start from, and each cutting mask with its step;
/// `None` when no mask cuts.
pub(crate) fn steps(
    masks: &[LayerMask],
    transform: Affine,
) -> Option<(f32, Vec<(&LayerMask, MaskStep)>)> {
    let first = masks.iter().find(|m| m.mode != MaskMode::None)?;
    let start = match first.mode {
        MaskMode::Add | MaskMode::Lighten | MaskMode::Difference => 0.0,
        MaskMode::Subtract | MaskMode::Intersect | MaskMode::Darken | MaskMode::None => 1.0,
    };
    let [sx, sy] = scales(transform);
    let steps = masks
        .iter()
        .filter(|m| m.mode != MaskMode::None)
        .map(|mask| {
            let grow = mask.expand * (sx * sy).sqrt();
            let step = MaskStep {
                grow: match grow.abs() >= 0.5 {
                    true => grow.round(),
                    false => 0.0,
                },
                sigma: [mask.feather[0] * sx, mask.feather[1] * sy].map(|f| f * SIGMA_PER_FEATHER),
                inverted: mask.inverted,
                opacity: mask.opacity,
                mode: mask.mode,
            };
            (mask, step)
        })
        .collect();
    Some((start, steps))
}

/// The coverage `start` with every step combined that covers each px of a
/// `width × height` grid alike ([`uniform`]), up to the first that does
/// not, and the steps left. A number combined once is what each px would
/// have been combined to, bit for bit.
pub(crate) fn past_uniform(
    mut start: f32,
    mut steps: Vec<(&LayerMask, MaskStep)>,
    transform: Affine,
    width: u16,
    height: u16,
) -> (f32, Vec<(&LayerMask, MaskStep)>) {
    let mut done = 0;
    for (mask, step) in &steps {
        let Some(own) = uniform(mask, step, transform, width, height) else {
            break;
        };
        let own = match step.inverted {
            true => 1.0 - own,
            false => own,
        };
        start = combine(start, own * step.opacity, step.mode);
        done += 1;
    }
    steps.drain(..done);
    (start, steps)
}

/// The coverage of `mask`'s outline when it is the same on every px of a
/// `width × height` grid: 1 when the whole grid lies inside it, 0 when
/// all lies outside. `None` when its edge passes through the grid, or its
/// step grows or feathers it, which can bring an edge in from outside.
fn uniform(
    mask: &LayerMask,
    step: &MaskStep,
    transform: Affine,
    width: u16,
    height: u16,
) -> Option<f32> {
    if step.grow != 0.0 || step.sigma != [0.0; 2] {
        return None;
    }
    let (w, h) = (f64::from(width), f64::from(height));
    // An edge along the grid's own border covers whole px on its side.
    let misses = |(a, b): (Point, Point)| {
        (a.x <= 0.0 && b.x <= 0.0)
            || (a.y <= 0.0 && b.y <= 0.0)
            || (a.x >= w && b.x >= w)
            || (a.y >= h && b.y >= h)
    };
    // Most outlines cross the grid, or lie on it: told by their box alone.
    let bounds = transform.transform_rect_bbox(mask.path.bounding_box());
    let holds = bounds.x0 <= 0.0 && bounds.y0 <= 0.0 && bounds.x1 >= w && bounds.y1 >= h;
    if !holds && !misses((bounds.origin(), Point::new(bounds.x1, bounds.y1))) {
        return None;
    }
    // No line passes through the grid, so every px of it is wound round as
    // often as its middle is.
    let centre = Point::new(w / 2.0, h / 2.0);
    let mut winding = 0;
    for line in outline(&crate::fine::lines(&mask.path, transform), transform) {
        if !misses(line) {
            return None;
        }
        let (a, b) = line;
        let side = (b - a).cross(centre - a);
        if a.y <= centre.y && b.y > centre.y && side > 0.0 {
            winding += 1;
        } else if a.y > centre.y && b.y <= centre.y && side < 0.0 {
            winding -= 1;
        }
    }
    Some(match winding {
        0 => 0.0,
        _ => 1.0,
    })
}

/// The lines of `path`, whose curves are lines already, where `transform`
/// takes them, each part closed as a fill closes it.
fn outline(path: &BezPath, transform: Affine) -> Vec<(Point, Point)> {
    let mut lines = Vec::new();
    let (mut first, mut last) = (Point::ZERO, Point::ZERO);
    for el in path.elements() {
        let to = match *el {
            PathEl::MoveTo(p) => {
                lines.push((last, first));
                first = transform * p;
                last = first;
                continue;
            }
            PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => transform * p,
            PathEl::ClosePath => first,
        };
        lines.push((last, to));
        last = to;
    }
    lines.push((last, first));
    lines
}

/// `kept`, the masks' coverage so far, combined on the CPU with one more
/// mask the rasteriser drew: the reference an accelerator's
/// ([`Accelerator::mask`](crate::Accelerator::mask)) is held to.
pub fn combine_on_cpu(kept: &mut [f32], mask: &MaskCoverage<'_>, width: u16, height: u16) {
    let own = mask
        .drawn
        .chunks_exact(4)
        .map(|p| f32::from(p[3]) / 255.0)
        .collect();
    apply(kept, own, &mask.step, width, height);
}

/// How many px past the frame a mask's outline can still change the frame
/// through its step: its growth, then the reach of the three box passes
/// its feather is blurred by. An outline drawn that much wider each way is
/// grown and feathered as it is, not as if cut at the frame.
pub fn reach(step: &MaskStep) -> u16 {
    let feather = |sigma: f32| match sigma > 0.0 {
        true => 3.0 * (crate::blur::gaussian_radius(sigma).floor() + 1.0),
        false => 0.0,
    };
    let reach = step.grow.abs() + feather(step.sigma[0]).max(feather(step.sigma[1]));
    reach.ceil().clamp(0.0, f32::from(u16::MAX)) as u16
}

/// Where one mask's outline is drawn on a frame of `width × height` px,
/// as `[left, top, width, height]` in frame px ([D227]): its box as
/// `transform` lands it, widened by `reach` (what its growth and feather
/// read) and 2 px of antialiased rim, cut to the frame widened by `reach`
/// each way, past which no outline changes the frame. `None` when that
/// leaves nothing: the mask then covers none of the frame.
///
/// A mask drawn on this window and combined by [`combine_window_on_cpu`]
/// gives what one drawn on the whole padded frame gives: its coverage is
/// zero everywhere outside the window.
///
/// [D227]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D227-masks-are-drawn-on-the-window-round-their-box.md
pub(crate) fn outline_window(
    mask: &LayerMask,
    transform: Affine,
    reach: u16,
    width: u16,
    height: u16,
) -> Option<[i32; 4]> {
    let r = f64::from(reach);
    let bounds = transform.transform_rect_bbox(mask.path.bounding_box());
    if !(bounds.x0.is_finite()
        && bounds.y0.is_finite()
        && bounds.x1.is_finite()
        && bounds.y1.is_finite())
    {
        let r = i32::from(reach);
        return Some([-r, -r, i32::from(width) + 2 * r, i32::from(height) + 2 * r]);
    }
    let around = bounds.inflate(r + 2.0, r + 2.0);
    let left = around.x0.floor().max(-r);
    let top = around.y0.floor().max(-r);
    let right = around.x1.ceil().min(f64::from(width) + r);
    let bottom = around.y1.ceil().min(f64::from(height) + r);
    (right > left && bottom > top).then_some([
        left as i32,
        top as i32,
        (right - left) as i32,
        (bottom - top) as i32,
    ])
}

/// `kept`, the masks' coverage over a frame of `width × height` px,
/// combined on the CPU with one more mask the rasteriser drew on the
/// window `[left, top, w, h]` of frame px that [`outline_window`] gives (or on no
/// window, for a mask that covers none of the frame) ([D227]). Inside the
/// window the mask is grown, feathered and combined as on the whole frame;
/// outside it the mask covers nothing, which each mode combines with what
/// is kept without drawing a pixel.
///
/// [D227]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D227-masks-are-drawn-on-the-window-round-their-box.md
pub(crate) fn combine_window_on_cpu(
    kept: &mut [f32],
    drawn: Option<(&MaskCoverage<'_>, [i32; 4])>,
    step: &MaskStep,
    width: u16,
    height: u16,
) {
    let (w, h) = (i32::from(width), i32::from(height));
    // Outside the window the mask covers nothing.
    let empty = match step.inverted {
        true => step.opacity,
        false => 0.0,
    };
    let Some((mask, [left, top, ww, wh])) = drawn else {
        par::each_with(kept, &vec![(); kept.len()], |_, a, ()| {
            *a = combine(*a, empty, step.mode);
        });
        return;
    };
    let own: Vec<f32> = par::map(
        mask.drawn.chunks_exact(4).collect::<Vec<_>>().as_slice(),
        |_, p| f32::from(p[3]) / 255.0,
    );
    let own = shaped(own, step, ww as u16, wh as u16);
    // The part of the window inside the frame.
    let (x0, y0) = (left.max(0), top.max(0));
    let (x1, y1) = ((left + ww).min(w), (top + wh).min(h));
    let leaves = !matches!(
        step.mode,
        MaskMode::Add
            | MaskMode::Subtract
            | MaskMode::Lighten
            | MaskMode::Difference
            | MaskMode::None
    ) || empty != 0.0;
    let wu = usize::from(width);
    par::rows(
        kept,
        wu,
        || (),
        |y, row, ()| {
            let y = y as i32;
            let inside_rows = y >= y0 && y < y1;
            for (x, a) in row.iter_mut().enumerate() {
                let x = x as i32;
                let m = match inside_rows && x >= x0 && x < x1 {
                    true => {
                        let m = own[((y - top) * ww + (x - left)) as usize];
                        let m = match step.inverted {
                            true => 1.0 - m,
                            false => m,
                        };
                        m * step.opacity
                    }
                    false if leaves => empty,
                    false => continue,
                };
                *a = combine(*a, m, step.mode);
            }
        },
    );
}

/// One mask's own coverage grown and feathered by its step.
fn shaped(mut own: Vec<f32>, step: &MaskStep, width: u16, height: u16) -> Vec<f32> {
    if step.grow != 0.0 {
        spread(&mut own, width, height, step.grow);
    }
    if step.sigma.iter().any(|s| *s > 0.0) {
        own = feathered(own, width, height, step.sigma);
    }
    own
}

/// `kept`, the coverage so far, combined with one mask's own coverage
/// `own` by its step.
fn apply(kept: &mut [f32], own: Vec<f32>, step: &MaskStep, width: u16, height: u16) {
    let own = shaped(own, step, width, height);
    mix(kept, &own, step);
}

/// `kept` combined with a mask's grown and feathered coverage `own`.
fn mix(kept: &mut [f32], own: &[f32], step: &MaskStep) {
    par::each_with(kept, own, |_, a, &m| {
        let m = match step.inverted {
            true => 1.0 - m,
            false => m,
        } * step.opacity;
        *a = combine(*a, m, step.mode);
    });
}

/// What the coverage so far, `a`, becomes with a mask covering `m`.
fn combine(a: f32, m: f32, mode: MaskMode) -> f32 {
    match mode {
        MaskMode::Add => a + m - a * m,
        MaskMode::Subtract => a * (1.0 - m),
        MaskMode::Intersect => a * m,
        MaskMode::Lighten => a.max(m),
        MaskMode::Darken => a.min(m),
        MaskMode::Difference => (a - m).abs(),
        MaskMode::None => a,
    }
}

/// How many pixels one unit of x and of y spans under `transform`.
fn scales(transform: Affine) -> [f32; 2] {
    let [a, b, c, d, ..] = transform.as_coeffs();
    [a.hypot(b) as f32, c.hypot(d) as f32]
}

/// `coverage` blurred by a Gaussian of standard deviation `sigma` each way.
fn feathered(coverage: Vec<f32>, width: u16, height: u16, sigma: [f32; 2]) -> Vec<f32> {
    let mut pixels = Pixels::transparent(width, height);
    par::each_with(pixels.data_mut(), &coverage, |_, pixel, &c| *pixel = [c; 4]);
    gaussian(&mut pixels, sigma, Edges::Transparent);
    par::map(pixels.data(), |_, p| p[3].clamp(0.0, 1.0))
}

/// Grows `coverage` by `by` px, or shrinks it when `by` is negative: each
/// pixel takes the largest (or smallest) coverage within a square of that
/// radius, one way at a time.
fn spread(coverage: &mut [f32], width: u16, height: u16, by: f32) {
    let (w, h) = (usize::from(width), usize::from(height));
    let radius = by.abs() as usize;
    let grow = by > 0.0;
    let line = |out: &mut [f32], line: &mut Vec<f32>| {
        line.clear();
        line.extend_from_slice(out);
        window(line, radius, grow, out);
    };
    par::rows(coverage, w, Vec::new, |_, row, room| line(row, room));
    par::columns(coverage, w, h, Vec::new, line);
}

/// Each of `out` the largest (`max`) or smallest of `line` within `radius`
/// of it, by a running window. Beyond the line the edge pixel repeats, so a
/// mask that runs past the frame is not shrunk at the frame's edge.
fn window(line: &[f32], radius: usize, max: bool, out: &mut [f32]) {
    let n = line.len();
    let beats = |a: f32, b: f32| if max { a >= b } else { a <= b };
    // Indices of the window whose values come in order, best first.
    let mut best: VecDeque<usize> = VecDeque::new();
    let mut next = 0;
    for (i, slot) in out.iter_mut().enumerate().take(n) {
        let last = (i + radius).min(n - 1);
        while next <= last {
            while best.back().is_some_and(|&j| beats(line[next], line[j])) {
                best.pop_back();
            }
            best.push_back(next);
            next += 1;
        }
        while best.front().is_some_and(|&j| j + radius < i) {
            best.pop_front();
        }
        *slot = line[*best.front().expect("the window holds pixel i")];
    }
}

#[cfg(test)]
#[path = "../tests/unit/mask.rs"]
mod tests;
