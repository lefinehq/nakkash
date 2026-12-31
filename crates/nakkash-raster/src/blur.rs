//! Blurs and the effects built on them: one family of box passes, which
//! three times over approach a Gaussian, run along rows and columns of a
//! layer's pixels.
//!
//! A box pass of radius `r` averages the `2⌊r⌋ + 1` pixels around each,
//! and the two beyond them by what `r` has over `⌊r⌋`, so its width moves
//! smoothly with `r` as an animated blur needs. Three passes whose radius
//! is chosen for a variance give a Gaussian of that variance (Gwosdek et
//! al., "Theoretical foundations of Gaussian convolution by extended box
//! filtering", 2011), in time that does not grow with the blur.

use vello_cpu::kurbo::{Affine, Rect, Vec2};

use crate::channel::{Level, Reading};
use crate::colour::{self, choice, number, rgb};

use crate::composite::Operation;
use crate::effect::{ParamValue, Space};
use crate::memory;
use crate::par;
use crate::pixels::{Pixel, Pixels};
use crate::plan::{
    Blur, Glow, GlowBase, GlowColors, GlowComposite, GlowLooping, GlowRamp, InnerShadow, Passes,
    Shadow,
};

/// A Gaussian's standard deviation per unit of a project's blurriness.
/// Measured on the corpus against reference renders (see the effects plan).
pub const SIGMA_PER_BLURRINESS: f32 = 0.3;

/// A glow's Gaussian standard deviation per unit of its radius: 4/3 of
/// [`SIGMA_PER_BLURRINESS`], as the legacy Gaussian Blur spreads ([D193]).
/// Measured on the corpus's glow samples against reference renders.
///
/// [D193]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D193-a-glow-spreads-four-thirds-as-far-as-a-blur.md
pub const SIGMA_PER_GLOW_RADIUS: f32 = SIGMA_PER_BLURRINESS * 4.0 / 3.0;

/// A Gaussian's standard deviation per unit of `drop-shadow`'s softness:
/// 0.21, about 0.3 / √2 of [`SIGMA_PER_BLURRINESS`]. Swept over the 27
/// corpus samples whose drop shadows have a softness (0.15 to 0.30): with
/// shape layers' effects run after their transform, 16 of the 17 that move
/// are closest to the reference renders at 0.18 to 0.24, most at 0.21
/// (draft; see D121's measurement).
pub const SIGMA_PER_SOFTNESS: f32 = 0.21;

/// What lies beyond the edges of the pixels while blurring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    /// Nothing: colour fades out at the edges.
    Transparent,
    /// The edge pixels, repeated: colour stays solid up to the edges.
    Repeat,
    /// The pixels before the edge, the nearest first, as in a mirror on it.
    Mirror,
}

impl Edges {
    fn from_choice(choice: usize) -> Edges {
        match choice {
            0 => Edges::Transparent,
            1 => Edges::Repeat,
            _ => Edges::Mirror,
        }
    }
}

/// Which way a blur runs, from a `dimensions` choice: both ways (0),
/// along rows (1) or along columns (2).
fn ways(choice: usize) -> [bool; 2] {
    match choice {
        1 => [true, false],
        2 => [false, true],
        _ => [true, true],
    }
}

/// How many pixels one unit of the layer's x and y spans.
pub(crate) fn scales(space: &Space) -> [f32; 2] {
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    [a.hypot(b) as f32, c.hypot(d) as f32]
}

/// The layer's box on the grid of `space`, whose sides run along its rows
/// and columns; `None` for a layer that is turned or has no box.
fn upright_box(space: &Space) -> Option<Rect> {
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    let upright = (b == 0.0 && c == 0.0) || (a == 0.0 && d == 0.0);
    let bounds = space.layer_box().filter(|_| upright)?;
    Some(space.transform.transform_rect_bbox(bounds))
}

/// Runs `blurs` on `pixels`, past whose edges lies what `edges` says.
///
/// The edges are those of the layer's box ([D455]). The grid may go past it,
/// by the px a drawing has round it at the least, and those are clear: so
/// the px the box covers whole are blurred by themselves, and one that it
/// covers in part is as much of the px beside it. A layer that is turned, or
/// that an effect before this one drew past its box, has the edges of the
/// grid.
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
fn blurred_in_box(
    pixels: &mut Pixels,
    space: &Space,
    edges: Edges,
    blurs: impl FnOnce(&mut Pixels),
) {
    /// How near a side is to a px's own edge to be on it.
    const NEAR: f64 = 1e-3;
    let held = upright_box(space).filter(|_| edges != Edges::Transparent);
    let Some(held) = held else {
        return blurs(pixels);
    };
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    // How much of each px the box covers one way.
    let ways = [(held.x0, held.x1, width), (held.y0, held.y1, height)].map(|(from, to, count)| {
        let covers = (0..count).map(|at| {
            let at = at as f64;
            let covered = (to.min(at + 1.0) - from.max(at)).clamp(0.0, 1.0);
            if covered > 1.0 - NEAR {
                1.0
            } else {
                covered as f32
            }
        });
        covers.collect::<Vec<f32>>()
    });
    let [across, down] = &ways;
    let whole = |covers: &[f32]| {
        let first = covers.iter().position(|covered| *covered >= 1.0)?;
        let last = covers.iter().rposition(|covered| *covered >= 1.0)?;
        Some(first..last + 1)
    };
    let (Some(columns), Some(rows)) = (whole(across), whole(down)) else {
        return blurs(pixels);
    };
    if columns.len() == width && rows.len() == height {
        return blurs(pixels);
    }
    let drawn_past = pixels.data().chunks(width).zip(down).any(|(row, down)| {
        let mut px = row.iter().zip(across);
        px.any(|(px, across)| down * across <= 0.0 && px[3] != 0.0)
    });
    if drawn_past {
        return blurs(pixels);
    }
    let taken = pixels
        .data()
        .chunks(width)
        .skip(rows.start)
        .take(rows.len());
    let taken: Vec<Pixel> = taken
        .flat_map(|row| &row[columns.clone()])
        .copied()
        .collect();
    let mut own = Pixels::from_data(columns.len() as u16, rows.len() as u16, taken);
    blurs(&mut own);
    let lines = pixels.data_mut().chunks_mut(width).zip(down).enumerate();
    for (y, (row, down)) in lines {
        if *down <= 0.0 {
            continue;
        }
        let y = y.clamp(rows.start, rows.end - 1) - rows.start;
        let from = &own.data()[y * columns.len()..][..columns.len()];
        for (x, (px, across)) in row.iter_mut().zip(across).enumerate() {
            let covered = down * across;
            if covered > 0.0 {
                let beside = from[x.clamp(columns.start, columns.end - 1) - columns.start];
                *px = beside.map(|channel| channel * covered);
            }
        }
    }
}

/// One extended box pass along `line`, in place: radius `whole` plus the
/// share `part` of one pixel more on each side.
///
/// Where the window and both its partial pixels lie on a run of one pixel,
/// the same bits again and again ([D93]), the pass writes the pixel it
/// worked out at the run's start over the rest of it instead of working
/// each out: every slide inside the run takes a value from the sum and
/// adds the same value back, `v − v = +0.0`, and a sum plus `+0.0` is the
/// sum (it is never `−0.0`: it starts at `+0.0`, and an exact zero comes
/// out `+0.0`), so every pixel there has the sum, the partial pixels and
/// the bits of the first. Runs of a value that is not finite, and windows
/// whose sum is not, are worked out pixel by pixel as before.
///
/// [D93]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D093-glow-and-blurs-do-less-of-the-same-work.md
fn box_pass(line: &mut [Pixel], whole: usize, part: f32, edges: Edges, padded: &mut Vec<Pixel>) {
    let n = line.len();
    if n == 0 || (whole == 0 && part <= 0.0) {
        return;
    }
    let pad = whole + 1;
    padded.clear();
    // The px `far` past the edge, 0 the next to it.
    let beyond = |far: usize| match edges {
        Edges::Transparent => None,
        Edges::Repeat => Some(0),
        // Back again where it is further than the line is long.
        Edges::Mirror => Some(match far / n % 2 {
            0 => far % n,
            _ => n - 1 - far % n,
        }),
    };
    let before = |at: Option<usize>| at.map_or([0.0; 4], |at| line[at]);
    let after = |at: Option<usize>| at.map_or([0.0; 4], |at| line[n - 1 - at]);
    padded.extend((0..pad).rev().map(|far| before(beyond(far))));
    padded.extend_from_slice(line);
    padded.extend((0..pad).map(|far| after(beyond(far))));
    let width = (2 * whole + 1) as f32 + 2.0 * part;
    // The window's sum, slid one pixel at a time, in f64 against drift.
    let mut sum = [0.0f64; 4];
    for p in &padded[1..2 * whole + 2] {
        for c in 0..4 {
            sum[c] += f64::from(p[c]);
        }
    }
    // Pixel i of `line` sits at i + pad in `padded`; the window runs from
    // i + 1 to i + 2·whole + 1, its two partial pixels at i and i + span.
    let span = 2 * whole + 2;
    let same = |a: &Pixel, b: &Pixel| a.map(f32::to_bits) == b.map(f32::to_bits);
    // How many pixels up to the head of the window, padded[i + span] and
    // those before it, are the same bits.
    let mut run = 1 + padded[..span]
        .iter()
        .rev()
        .take_while(|p| same(p, &padded[span]))
        .count();
    let mut i = 0;
    while i < n {
        let (low, high) = (padded[i], padded[i + span]);
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            out[c] = ((sum[c] + f64::from(part) * f64::from(low[c] + high[c])) as f32) / width;
        }
        line[i] = out;
        if run > span && high.iter().all(|c| c.is_finite()) && sum.iter().all(|s| s.is_finite()) {
            // padded[i..=i + span] is one run: it lasts to `end`, and every
            // pixel whose window and partial pixels it holds is this one.
            let mut end = i + span;
            while end + 1 < padded.len() && same(&padded[end + 1], &high) {
                end += 1;
            }
            let last = (end - span).min(n - 1);
            line[i + 1..=last].fill(out);
            run += last - i;
            i = last;
        }
        if i + 1 < n {
            let (leaving, entering) = (padded[i + 1], padded[i + span]);
            for c in 0..4 {
                sum[c] += f64::from(entering[c]) - f64::from(leaving[c]);
            }
            run = match same(&padded[i + 1 + span], &padded[i + span]) {
                true => run + 1,
                false => 1,
            };
        }
        i += 1;
    }
}

/// [`box_pass`] as it was before it stepped over runs: its reference
/// ([D90], rule 7), which tests hold it to bit for bit.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
#[cfg(test)]
fn box_pass_reference(
    line: &mut [Pixel],
    whole: usize,
    part: f32,
    edges: Edges,
    padded: &mut Vec<Pixel>,
) {
    let n = line.len();
    if n == 0 || (whole == 0 && part <= 0.0) {
        return;
    }
    let pad = whole + 1;
    padded.clear();
    // The px `far` past the edge, 0 the next to it.
    let beyond = |far: usize| match edges {
        Edges::Transparent => None,
        Edges::Repeat => Some(0),
        // Back again where it is further than the line is long.
        Edges::Mirror => Some(match far / n % 2 {
            0 => far % n,
            _ => n - 1 - far % n,
        }),
    };
    let before = |at: Option<usize>| at.map_or([0.0; 4], |at| line[at]);
    let after = |at: Option<usize>| at.map_or([0.0; 4], |at| line[n - 1 - at]);
    padded.extend((0..pad).rev().map(|far| before(beyond(far))));
    padded.extend_from_slice(line);
    padded.extend((0..pad).map(|far| after(beyond(far))));
    let width = (2 * whole + 1) as f32 + 2.0 * part;
    // The window's sum, slid one pixel at a time, in f64 against drift.
    let mut sum = [0.0f64; 4];
    for p in &padded[1..2 * whole + 2] {
        for c in 0..4 {
            sum[c] += f64::from(p[c]);
        }
    }
    for (i, out) in line.iter_mut().enumerate() {
        // Pixel i of `line` sits at i + pad in `padded`; the window runs
        // from i + 1 to i + 2·whole + 1, its two partial pixels either side.
        let (low, high) = (padded[i], padded[i + 2 * whole + 2]);
        for c in 0..4 {
            out[c] = ((sum[c] + f64::from(part) * f64::from(low[c] + high[c])) as f32) / width;
        }
        if i + 1 < n {
            let (leaving, entering) = (padded[i + 1], padded[i + 2 * whole + 2]);
            for c in 0..4 {
                sum[c] += f64::from(entering[c]) - f64::from(leaving[c]);
            }
        }
    }
}

/// Runs `passes` box passes of `radius` along rows (`way` 0) or columns (1).
fn along(pixels: &mut Pixels, way: usize, radius: f32, passes: usize, edges: Edges) {
    let radius = radius.max(0.0);
    let (whole, part) = (radius.floor() as usize, radius.fract());
    if passes == 0 || (whole == 0 && part <= 0.0) {
        return;
    }
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let data = pixels.data_mut();
    let line = |line: &mut [Pixel], padded: &mut Vec<Pixel>| {
        // A line of nothing but `+0.0` stays as it is ([D90], K3): every
        // sum stays `+0.0`, and `+0.0` over the width is `+0.0`, at any
        // radius and with either edges. (A `-0.0` comes out `+0.0`, so a
        // line holding one is passed as any other.)
        //
        // [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
        if line.iter().all(|p| p.iter().all(|c| c.to_bits() == 0)) {
            return;
        }
        for _ in 0..passes {
            box_pass(line, whole, part, edges, padded);
        }
    };
    match way {
        0 => par::rows(data, width, Vec::new, |_, row, padded| line(row, padded)),
        _ => {
            // Columns of nothing but `+0.0` are left as they are, as above,
            // so their bands are not even copied out ([D93]); the room the
            // others are copied to is a grid of the budget's. Its values
            // are copied in before they are read, but a block must be
            // written before it is a grid, so it is asked for zeroed: a
            // fresh mapping is never written, a kept block is set to zero.
            //
            // [D93]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D093-glow-and-blurs-do-less-of-the-same-work.md
            let held = par::columns_holding(data, width, |p| p.iter().any(|c| c.to_bits() != 0));
            let mut bands = memory::cleared(width * height);
            par::columns_in(data, width, height, &mut bands, |x| held[x], Vec::new, line);
            memory::release(bands);
        }
    }
}

/// The radius of each of three box passes whose sum has variance
/// `sigma`², by the extended box's own variance.
pub(crate) fn gaussian_radius(sigma: f32) -> f32 {
    const PASSES: f32 = 3.0;
    let variance = sigma * sigma / PASSES;
    // A box of whole radius l and edge share a has variance
    // (l(l+1)(2l+1)/3 + 2a(l+1)²) / (2l + 1 + 2a); solve for a.
    let l = (((12.0 * variance + 1.0).sqrt() - 1.0) / 2.0).floor();
    let a = ((2.0 * l + 1.0) * (variance - l * (l + 1.0) / 3.0))
        / (2.0 * ((l + 1.0) * (l + 1.0) - variance));
    l + a.clamp(0.0, 1.0)
}

/// Blurs `pixels` with a Gaussian of standard deviation `sigma` px each way.
pub(crate) fn gaussian(pixels: &mut Pixels, sigma: [f32; 2], edges: Edges) {
    blur(pixels, &Blur::gaussian(sigma, edges));
}

/// Runs `blur`'s passes on `pixels`: along rows, then along columns.
pub(crate) fn blur(pixels: &mut Pixels, blur: &Blur) {
    for (way, Passes { radius, count }) in [blur.rows, blur.columns].into_iter().enumerate() {
        along(pixels, way, radius, count, blur.edges);
    }
}

/// `gaussian-blur`'s passes: a Gaussian whose standard deviation is
/// [`SIGMA_PER_BLURRINESS`] of `blurriness`, in the layer's px.
pub(crate) fn gaussian_blur_plan(values: &[ParamValue], space: &Space) -> Blur {
    let blurriness = number(values, 0) * SIGMA_PER_BLURRINESS;
    let [x, y] = ways(choice(values, 1));
    let [sx, sy] = scales(space);
    let sigma = [
        if x { blurriness * sx } else { 0.0 },
        if y { blurriness * sy } else { 0.0 },
    ];
    Blur::gaussian(sigma, Edges::from_choice(choice(values, 2)))
}

/// `gaussian-blur`, see [`gaussian_blur_plan`].
pub(crate) fn gaussian_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = gaussian_blur_plan(values, space);
    blurred_in_box(pixels, space, plan.edges, |pixels| {
        gaussian_passes(pixels, values, &plan);
    });
}

/// `plan`'s passes on `pixels`, of their light where `values` say so.
fn gaussian_passes(pixels: &mut Pixels, values: &[ParamValue], plan: &Blur) {
    match averages_light(values) {
        true => {
            colour::each(pixels, |[r, g, b, a]| {
                [colour::decode(r), colour::decode(g), colour::decode(b), a]
            });
            blur(pixels, plan);
            colour::each(pixels, |[r, g, b, a]| {
                [colour::encode(r), colour::encode(g), colour::encode(b), a]
            });
        }
        false => blur(pixels, plan),
    }
}

/// Whether `gaussian-blur`'s `space` has it average light rather than the
/// values as they are.
pub(crate) fn averages_light(values: &[ParamValue]) -> bool {
    choice(values, 3) == 1
}

/// `cross-blur`: blurs independently horizontally (`radius-x`) and vertically
/// (`radius-y`) and combines the two passes by `transfer`.
pub(crate) fn cross_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let rx = number(values, 0).max(0.0) * SIGMA_PER_BLURRINESS;
    let ry = number(values, 1).max(0.0) * SIGMA_PER_BLURRINESS;
    if rx <= 0.0 && ry <= 0.0 {
        return;
    }
    let transfer = choice(values, 2);
    let edges = Edges::from_choice(choice(values, 3));
    let [sx, sy] = scales(space);
    let mut horiz = pixels.clone();
    let mut vert = pixels.clone();
    for (drawn, sigma) in [(&mut horiz, [rx * sx, 0.0]), (&mut vert, [0.0, ry * sy])] {
        blurred_in_box(drawn, space, edges, |pixels| gaussian(pixels, sigma, edges));
    }
    for (out, (h, v)) in pixels
        .data_mut()
        .iter_mut()
        .zip(horiz.data().iter().zip(vert.data().iter()))
    {
        for c in 0..4 {
            out[c] = match transfer {
                // Blend (average)
                0 => 0.5 * (h[c] + v[c]),
                // Add
                1 => (h[c] + v[c]).min(1.0),
                // Screen
                2 => (h[c] + v[c] - h[c] * v[c]).clamp(0.0, 1.0),
                // Multiply
                3 => h[c] * v[c],
                // Lighten
                4 => h[c].max(v[c]),
                // Darken
                _ => h[c].min(v[c]),
            };
        }
    }
}

/// `channel-blur`: blurs each RGBA channel independently with a Gaussian
/// whose standard deviation is [`SIGMA_PER_BLURRINESS`] of that channel's
/// blurriness in the layer's px.
pub(crate) fn channel_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let blurriness = [
        number(values, 0),
        number(values, 1),
        number(values, 2),
        number(values, 3),
    ];
    if blurriness.iter().all(|&b| b <= 0.0) {
        return;
    }
    let edges = Edges::from_choice(choice(values, 4));
    blurred_in_box(pixels, space, edges, |pixels| {
        channel_passes(pixels, blurriness, values, space);
    });
}

/// `channel-blur`'s passes, each channel's by its `blurriness`.
fn channel_passes(pixels: &mut Pixels, blurriness: [f32; 4], values: &[ParamValue], space: &Space) {
    let edges = Edges::from_choice(choice(values, 4));
    let [x, y] = ways(choice(values, 5));
    let [sx, sy] = scales(space);
    let make_blur = |b: f32| {
        let s = b * SIGMA_PER_BLURRINESS;
        Blur::gaussian(
            [if x { s * sx } else { 0.0 }, if y { s * sy } else { 0.0 }],
            edges,
        )
    };
    if blurriness[0] == blurriness[1]
        && blurriness[1] == blurriness[2]
        && blurriness[2] == blurriness[3]
    {
        blur(pixels, &make_blur(blurriness[0]));
        return;
    }
    let original = pixels.clone();
    let mut done = [false; 4];
    for c in 0..4 {
        if done[c] || blurriness[c] <= 0.0 {
            continue;
        }
        let target = blurriness[c];
        let mut work = original.clone();
        blur(&mut work, &make_blur(target));
        for ch in c..4 {
            if !done[ch] && blurriness[ch] == target {
                for (dst, src) in pixels.data_mut().iter_mut().zip(work.data()) {
                    dst[ch] = src[ch];
                }
                done[ch] = true;
            }
        }
    }
}

/// Whether `matte-choker` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn matte_choker_steep(values: &[ParamValue]) -> bool {
    let iters = number(values, 6).round().clamp(0.0, 5.0) as usize;
    if iters == 0 {
        return false;
    }
    let active = |s: usize, c: usize, g: usize| {
        !(number(values, s).max(0.0) <= 0.0
            && number(values, c).clamp(-127.0, 127.0) == 0.0
            && number(values, g).clamp(0.0, 1.0) >= 1.0)
    };
    active(0, 1, 2) || active(3, 4, 5)
}

/// Whether `image-wipe` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn image_wipe_steep(values: &[ParamValue]) -> bool {
    let completion = number(values, 0).clamp(0.0, 1.0);
    if completion <= 0.0 || completion >= 1.0 {
        return false;
    }
    let softness = number(values, 1).clamp(0.0, 1.0);
    let auto_soft = choice(values, 3) == 1;
    let eff_soft = if auto_soft {
        softness.max(0.08) * (completion * (1.0 - completion) * 4.0).min(1.0)
    } else {
        softness
    };
    eff_soft < 1.0 || choice(values, 4) != 4
}

/// `matte-choker`: iteratively softens and thresholds/chokes the alpha matte
/// in two passes (`softness-1`/`choke-1`/`gray-softness-1` then
/// `softness-2`/`choke-2`/`gray-softness-2`), repeated `iterations` times.
pub(crate) fn matte_choker(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let iters = number(values, 6).round().clamp(0.0, 5.0) as usize;
    if iters == 0 {
        return;
    }
    let passes = [
        (
            number(values, 0).max(0.0),
            number(values, 1).clamp(-127.0, 127.0),
            number(values, 2).clamp(0.0, 1.0),
        ),
        (
            number(values, 3).max(0.0),
            number(values, 4).clamp(-127.0, 127.0),
            number(values, 5).clamp(0.0, 1.0),
        ),
    ];
    let [sx, sy] = scales(space);
    for _ in 0..iters {
        for &(softness, choke, gray_softness) in &passes {
            if softness <= 0.0 && choke == 0.0 && gray_softness >= 1.0 {
                continue;
            }
            let mut blurred = pixels.clone();
            if softness > 0.0 {
                let sigma = softness * SIGMA_PER_BLURRINESS;
                blur(
                    &mut blurred,
                    &Blur::gaussian([sigma * sx, sigma * sy], Edges::Transparent),
                );
            }
            let threshold = 0.5 + choke / 254.0;
            let half = 0.5 * gray_softness;
            let lo = (threshold - half).clamp(0.0, 1.0);
            let hi = (threshold + half).clamp(0.0, 1.0);
            let span = hi - lo;
            for (dst, blr) in pixels.data_mut().iter_mut().zip(blurred.data()) {
                let a_in = blr[3].clamp(0.0, 1.0);
                let new_a = if span <= 1e-6 {
                    if a_in >= threshold { 1.0 } else { 0.0 }
                } else {
                    ((a_in - lo) / span).clamp(0.0, 1.0)
                };
                if new_a <= 0.0 {
                    *dst = [0.0; 4];
                } else if dst[3] > 1e-5 {
                    let scale = new_a / dst[3];
                    dst[0] = (dst[0] * scale).clamp(0.0, new_a);
                    dst[1] = (dst[1] * scale).clamp(0.0, new_a);
                    dst[2] = (dst[2] * scale).clamp(0.0, new_a);
                    dst[3] = new_a;
                } else if blr[3] > 1e-5 {
                    let scale = new_a / blr[3];
                    dst[0] = (blr[0] * scale).clamp(0.0, new_a);
                    dst[1] = (blr[1] * scale).clamp(0.0, new_a);
                    dst[2] = (blr[2] * scale).clamp(0.0, new_a);
                    dst[3] = new_a;
                } else {
                    *dst = [0.0; 4];
                }
            }
        }
    }
}

/// `image-wipe`: wipes pixels away progressively as `completion` rises from
/// 0 to 1 using a (possibly blurred) channel gradient map of the layer.
pub(crate) fn image_wipe(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let completion = number(values, 0).clamp(0.0, 1.0);
    if completion <= 0.0 {
        return;
    }
    if completion >= 1.0 {
        pixels.data_mut().fill([0.0; 4]);
        return;
    }
    let softness = number(values, 1).clamp(0.0, 1.0);
    let blur_px = number(values, 2).max(0.0);
    let auto_soft = choice(values, 3) == 1;
    let prop = choice(values, 4);
    let invert = choice(values, 5) == 1;

    let mut map = pixels.clone();
    if blur_px > 0.0 {
        let [sx, sy] = scales(space);
        let sigma = blur_px * SIGMA_PER_BLURRINESS;
        blur(
            &mut map,
            &Blur::gaussian([sigma * sx, sigma * sy], Edges::Repeat),
        );
    }
    let eff_soft = if auto_soft {
        softness.max(0.08) * (completion * (1.0 - completion) * 4.0).min(1.0)
    } else {
        softness
    };
    let edge_lo = completion * (1.0 + eff_soft) - eff_soft;
    for (dst, src) in pixels.data_mut().iter_mut().zip(map.data()) {
        let a = src[3].clamp(0.0, 1.0);
        let (r, g, b) = if a > 1e-5 {
            (
                (src[0] / a).clamp(0.0, 1.0),
                (src[1] / a).clamp(0.0, 1.0),
                (src[2] / a).clamp(0.0, 1.0),
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        let mut level = match prop {
            // red
            1 => r,
            // green
            2 => g,
            // blue
            3 => b,
            // alpha
            4 => a,
            // lightness
            5 => 0.5 * (r.max(g).max(b) + r.min(g).min(b)),
            // hue
            6 => {
                let hi = r.max(g).max(b);
                let lo = r.min(g).min(b);
                let d = hi - lo;
                if d <= 1e-6 {
                    0.0
                } else {
                    let h = if hi == r {
                        ((g - b) / d).rem_euclid(6.0)
                    } else if hi == g {
                        (b - r) / d + 2.0
                    } else {
                        (r - g) / d + 4.0
                    };
                    (h / 6.0).clamp(0.0, 1.0)
                }
            }
            // saturation
            7 => {
                let hi = r.max(g).max(b);
                let lo = r.min(g).min(b);
                if hi > 1e-6 { (hi - lo) / hi } else { 0.0 }
            }
            // luminance (default)
            _ => 0.299 * r + 0.587 * g + 0.114 * b,
        };
        if invert {
            level = 1.0 - level;
        }
        let keep = if eff_soft <= 1e-5 {
            if level >= completion { 1.0 } else { 0.0 }
        } else {
            ((level - edge_lo) / eff_soft).clamp(0.0, 1.0)
        };
        dst[0] *= keep;
        dst[1] *= keep;
        dst[2] *= keep;
        dst[3] *= keep;
    }
}

/// `glass`: blurs a bump height channel read over black by `softness`,
/// computes central-difference surface normals scaled by `height`, refracts
/// premultiplied samples by `displacement`, and applies Blinn-Phong lighting
/// in premultiplied RGBA without dividing by faint edge alpha.
pub(crate) fn glass(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let height_val = number(values, 0);
    let softness = number(values, 1).max(0.0);
    let displacement = number(values, 2);
    let light_intensity = number(values, 3).max(0.0);
    let light_color = rgb(values, 4);
    let light_elev = number(values, 5).clamp(-90.0, 90.0).to_radians();
    let light_dir = number(values, 6).to_radians();
    let ambient = number(values, 7).max(0.0);
    let diffuse = number(values, 8).max(0.0);
    let specular = number(values, 9).max(0.0);
    let roughness = number(values, 10).clamp(0.005, 1.0);
    let metal = number(values, 11).clamp(0.0, 1.0);
    let prop = choice(values, 12);

    let (w, h) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if w == 0 || h == 0 {
        return;
    }
    let source = pixels.clone();
    let mut map = pixels.clone();
    if softness > 0.0 {
        let [sx, sy] = scales(space);
        let sigma = softness * 0.35 * SIGMA_PER_BLURRINESS;
        blur(
            &mut map,
            &Blur::gaussian([sigma * sx, sigma * sy], Edges::Repeat),
        );
    }
    let level = match prop {
        1 => Level::Red,
        2 => Level::Green,
        3 => Level::Blue,
        4 => Level::Luminance,
        5 => Level::Lightness,
        _ => Level::Alpha,
    };
    let heights: Vec<f32> = map
        .data()
        .iter()
        .map(|p| level.of(*p, Reading::OverBlack))
        .collect();

    // Unit light direction vector
    let (sin_e, cos_e) = light_elev.sin_cos();
    let (sin_d, cos_d) = light_dir.sin_cos();
    let lx = cos_e * sin_d;
    let ly = -cos_e * cos_d;
    let lz = sin_e.max(0.05);
    // Halfway vector between L and view V=(0,0,1)
    let hx = lx;
    let hy = ly;
    let hz = lz + 1.0;
    let hlen = (hx * hx + hy * hy + hz * hz).sqrt().max(1e-6);
    let half_vec = [hx / hlen, hy / hlen, hz / hlen];
    let shininess = (2.0 / (roughness * roughness)).clamp(2.0, 256.0);

    let grad_scale = height_val * 0.25;
    let disp_scale = displacement * 0.25;
    let at_h = |x: usize, y: usize| heights[y * w + x];

    let drawn = Pixels::made(source.width(), source.height(), |i| {
        let x = i % w;
        let y = i / w;
        let xl = x.saturating_sub(1);
        let xr = (x + 1).min(w - 1);
        let yu = y.saturating_sub(1);
        let yd = (y + 1).min(h - 1);
        let gx = (at_h(xr, y) - at_h(xl, y)) * grad_scale;
        let gy = (at_h(x, yd) - at_h(x, yu)) * grad_scale;
        let inv_n = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
        let nx = -gx * inv_n;
        let ny = -gy * inv_n;
        let nz = inv_n;

        let sx = (x as f64 + 0.5 + f64::from(nx * disp_scale)).clamp(0.5, w as f64 - 0.5);
        let sy = (y as f64 + 0.5 + f64::from(ny * disp_scale)).clamp(0.5, h as f64 - 0.5);
        let refracted = source.sample(sx, sy);
        let ra = refracted[3].clamp(0.0, 1.0);
        if !ra.is_finite() || ra <= 0.0 {
            return [0.0; 4];
        }
        let ndotl = (nx * lx + ny * ly + nz * lz).max(0.0);
        let ndoth = (nx * half_vec[0] + ny * half_vec[1] + nz * half_vec[2]).max(0.0);
        let spec = ndoth.powf(shininess) * specular * light_intensity;
        let diff = (ambient + diffuse * ndotl * light_intensity).max(0.0);
        let mut out = [0.0f32; 4];
        for c in 0..3 {
            let rp = if refracted[c].is_finite() {
                refracted[c].clamp(0.0, ra)
            } else {
                0.0
            };
            let spec_tint = (1.0 - metal) * ra + metal * rp;
            out[c] =
                (rp * diff * light_color[c] + spec * spec_tint * light_color[c]).clamp(0.0, ra);
        }
        out[3] = ra;
        out
    });
    *pixels = drawn;
}

/// `box-blur`'s passes: `iterations` box passes of `radius`, in the
/// layer's px.
pub(crate) fn box_blur_plan(values: &[ParamValue], space: &Space) -> Blur {
    let (radius, iterations) = (
        number(values, 0),
        number(values, 1).round().max(1.0) as usize,
    );
    let [x, y] = ways(choice(values, 2));
    let edges = Edges::from_choice(choice(values, 3));
    let [sx, sy] = scales(space);
    let passes = |on: bool, scale: f32| match on {
        true => Passes {
            radius: radius * scale,
            count: iterations,
        },
        false => Passes::NONE,
    };
    Blur {
        rows: passes(x, sx),
        columns: passes(y, sy),
        edges,
    }
}

/// `box-blur`, see [`box_blur_plan`].
pub(crate) fn box_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = box_blur_plan(values, space);
    blurred_in_box(pixels, space, plan.edges, |pixels| blur(pixels, &plan));
}

/// Where a `drop-shadow` moves its copy in layer space, before the layer's
/// transform: `distance` px towards `direction_deg` (degrees clockwise from
/// up), truncated toward zero per axis when `softness <= 0.0` ([D509]).
pub(crate) fn drop_shadow_towards(direction_deg: f32, distance: f32, softness: f32) -> Vec2 {
    let direction = direction_deg.to_radians();
    let raw = Vec2::new(
        f64::from(direction.sin() * distance),
        f64::from(-direction.cos() * distance),
    );
    if softness <= 0.0 {
        Vec2::new(raw.x.trunc(), raw.y.trunc())
    } else {
        raw
    }
}

/// What both shadows read the same way from their first five parameters,
/// `color`, `opacity`, `direction`, `distance` and `softness`: the colour,
/// the opacity, the move of `distance` px towards `direction` (degrees
/// clockwise from up) through the layer's transform, as a vector of the
/// grid, and the blur of `softness` ([`SIGMA_PER_SOFTNESS`]). When
/// `truncate_sharp` is set and `softness <= 0.0`, the layer-space offset is
/// truncated toward zero per axis before applying the transform ([D509]).
fn shadow_steps(
    values: &[ParamValue],
    space: &Space,
    truncate_sharp: bool,
) -> ([f32; 3], f32, Vec2, Blur) {
    let (color, opacity) = (rgb(values, 0), number(values, 1));
    let (direction_deg, distance, raw_softness) =
        (number(values, 2), number(values, 3), number(values, 4));
    let softness = raw_softness * SIGMA_PER_SOFTNESS;
    let towards = if truncate_sharp {
        drop_shadow_towards(direction_deg, distance, raw_softness)
    } else {
        let direction = direction_deg.to_radians();
        Vec2::new(
            f64::from(direction.sin() * distance),
            f64::from(-direction.cos() * distance),
        )
    };
    let linear = Affine::new({
        let [a, b, c, d, ..] = space.transform.as_coeffs();
        [a, b, c, d, 0.0, 0.0]
    });
    let offset = linear * towards.to_point();
    let [sx, sy] = scales(space);
    let blur = Blur::gaussian([softness * sx, softness * sy], Edges::Transparent);
    (color, opacity, offset.to_vec2(), blur)
}

/// `drop-shadow`'s steps: the layer's alpha in `color` at `opacity`, moved
/// `distance` px towards `direction` (degrees clockwise from up, truncated
/// toward zero per axis in layer space when `softness <= 0.0` per [D509]),
/// blurred by `softness` ([`SIGMA_PER_SOFTNESS`]), and drawn behind the
/// layer, or alone.
pub(crate) fn drop_shadow_plan(values: &[ParamValue], space: &Space) -> Shadow {
    let (color, opacity, offset, blur) = shadow_steps(values, space, true);
    Shadow {
        color,
        opacity,
        offset,
        blur,
        alone: choice(values, 5) == 1,
    }
}

/// `drop-shadow`, see [`drop_shadow_plan`].
pub(crate) fn drop_shadow(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Shadow {
        color,
        opacity,
        offset,
        blur: softened,
        alone,
    } = drop_shadow_plan(values, space);
    let mut shadow = pixels.transformed(Affine::translate(offset));
    par::each(shadow.data_mut(), |_, p| {
        let a = p[3] * opacity;
        *p = [color[0] * a, color[1] * a, color[2] * a, a];
    });
    blur(&mut shadow, &softened);
    if alone {
        *pixels = shadow;
        return;
    }
    // The layer over its shadow.
    par::each_with(pixels.data_mut(), shadow.data(), |_, p, s| {
        let under = 1.0 - p[3];
        for c in 0..4 {
            p[c] += s[c] * under;
        }
    });
}

/// How `inner-shadow` lays its colour on the layer, by name in
/// [`crate::composite::OPERATIONS`]: the blend modes that mix two colours,
/// `multiply` first, the default.
pub(crate) const INNER_SHADOW_MODES: &[&str] = &[
    "multiply",
    "normal",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "add",
    "linear-light",
    "subtract",
];

/// `inner-shadow`'s steps: the layer's alpha moved `distance` px towards
/// `direction` (degrees clockwise from up, lengths through the layer's
/// transform without sharp truncation) and blurred by `softness`
/// ([`SIGMA_PER_SOFTNESS`]); the share of each pixel that moved outline
/// leaves uncovered, times `opacity`, is how much of `color` lays on the
/// layer by `mode`.
pub(crate) fn inner_shadow_plan(values: &[ParamValue], space: &Space) -> InnerShadow {
    let (color, opacity, offset, blur) = shadow_steps(values, space, false);
    let operation = Operation::named(INNER_SHADOW_MODES[choice(values, 5)])
        .expect("every inner shadow mode is an operation");
    InnerShadow {
        color,
        opacity,
        offset,
        blur,
        operation,
    }
}

/// `inner-shadow`, see [`inner_shadow_plan`].
///
/// Blurring is linear and its weights sum to 1, so the blurred share the
/// moved outline leaves uncovered is 1 less the blurred moved alpha: what
/// lies beyond the grid is clear, outside the outline, and counts as
/// uncovered, as it is. The shadow lays *atop*: on the layer's straight
/// colour as an opaque backdrop, by `mode`, and the result takes the
/// layer's alpha back, so the layer's outline and its clear pixels stay as
/// they were.
pub(crate) fn inner_shadow(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let InnerShadow {
        color,
        opacity,
        offset,
        blur: softened,
        operation,
    } = inner_shadow_plan(values, space);
    let mut covered = pixels.transformed(Affine::translate(offset));
    blur(&mut covered, &softened);
    let width = usize::from(pixels.width());
    par::each_with(pixels.data_mut(), covered.data(), |i, p, moved| {
        let alpha = p[3];
        if alpha <= 0.0 {
            return;
        }
        let share = opacity * (1.0 - moved[3]).clamp(0.0, 1.0);
        let backdrop = [p[0] / alpha, p[1] / alpha, p[2] / alpha, 1.0];
        let shadow = [color[0] * share, color[1] * share, color[2] * share, share];
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a grid's columns and rows fit in 16 bits"
        )]
        let at = [(i % width) as u32, (i / width) as u32];
        let laid = operation.pixel(backdrop, shadow, at);
        *p = laid.map(|c| c * alpha);
    });
}

/// How `glow` combines its light with the layer, by name in
/// [`crate::composite::OPERATIONS`]; the first is the default.
pub(crate) const GLOW_OPERATIONS: &[&str] = &[
    "add",
    "normal",
    "multiply",
    "dissolve",
    "screen",
    "overlay",
    "soft-light",
    "hard-light",
    "darken",
    "lighten",
    "difference",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "color-dodge",
    "color-burn",
    "exclusion",
    "stencil-alpha",
    "stencil-luma",
    "silhouette-alpha",
    "silhouette-luma",
    "premultiplied-over",
    "alpha-add",
];

/// `glow`'s steps: the light of the layer's bright parts ([`glow_light`]),
/// or of its opaque ones with `based-on` `alpha` ([`glow_alpha_light`]),
/// blurred by `radius` as a blurriness, made `intensity` times as bright
/// within its blurred coverage ([`glow_bright`], [D236]), or, with its own
/// colours, times `intensity` held to 0 to 1.
/// Each straight colour channel at or past `threshold` gives its own light
/// and one below gives none ([D123]). With `composite` `with-original` the
/// light is laid over the layer by `operation`; with `behind-original` the
/// layer is laid over the light by it; with `glow-only` the light is drawn
/// alone. With `colors` `a-and-b` the light takes the colour its ramp
/// gives at its level ([`GlowRamp`], [D137], [D140]).
///
/// [D123]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D123-a-glow-holds-each-colour-channel-against-its-threshold.md
/// [D137]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D137-a-glow-may-light-in-its-own-a-and-b-colours.md
/// [D140]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D140-a-glow-may-be-based-on-alpha.md
/// [D236]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D236-a-glow-brighter-than-1-keeps-its-blurred-coverage.md
pub(crate) fn glow_plan(values: &[ParamValue], space: &Space) -> Glow {
    let (threshold, radius, intensity) = (number(values, 0), number(values, 1), number(values, 2));
    let [x, y] = ways(choice(values, 8));
    let composite = match choice(values, 9) {
        1 => GlowComposite::GlowOnly,
        2 => GlowComposite::BehindOriginal,
        _ => GlowComposite::WithOriginal,
    };
    let operation = Operation::named(GLOW_OPERATIONS[choice(values, 10)])
        .expect("every glow operation is a row of the operations");
    let sigma = radius * SIGMA_PER_GLOW_RADIUS;
    let [sx, sy] = scales(space);
    let based_on = match choice(values, 13) {
        1 => GlowBase::Alpha,
        _ => GlowBase::ColorChannels,
    };
    Glow {
        based_on,
        threshold,
        blur: Blur::gaussian(
            [
                if x { sigma * sx } else { 0.0 },
                if y { sigma * sy } else { 0.0 },
            ],
            Edges::Transparent,
        ),
        intensity,
        composite,
        operation,
        colors: glow_colors(values),
    }
}

/// The ways a glow's ramp loops, by name as `looping` lists them.
pub(crate) const GLOW_LOOPING: &[&str] = &[
    "triangle-a-b-a",
    "triangle-b-a-b",
    "sawtooth-a-b",
    "sawtooth-b-a",
];

/// `glow`'s colours from its values: the ramp's after `intensity`, and
/// `colors` and `looping` after the other choices.
fn glow_colors(values: &[ParamValue]) -> GlowColors {
    if choice(values, 11) == 0 {
        return GlowColors::Original;
    }
    GlowColors::Ramp(GlowRamp {
        a: rgb(values, 3),
        b: rgb(values, 4),
        looping: match choice(values, 12) {
            1 => GlowLooping::TriangleFromB,
            2 => GlowLooping::SawtoothAToB,
            3 => GlowLooping::SawtoothBToA,
            _ => GlowLooping::TriangleFromA,
        },
        loops: number(values, 5),
        phase: number(values, 6) / 360.0,
        midpoint: number(values, 7),
    })
}

/// `glow`, see [`glow_plan`].
pub(crate) fn glow(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Glow {
        based_on,
        threshold,
        blur: spread,
        intensity,
        composite,
        operation,
        colors,
    } = glow_plan(values, space);
    // The parts that light, made from the layer as they are read: the
    // layer is not copied first.
    let source = pixels.data();
    let mut light = Pixels::made(pixels.width(), pixels.height(), |i| match based_on {
        GlowBase::ColorChannels => glow_light(source[i], threshold),
        GlowBase::Alpha => glow_alpha_light(source[i], threshold),
    });
    blur(&mut light, &spread);
    match colors {
        GlowColors::Original => par::each(light.data_mut(), |_, p| {
            *p = glow_bright(*p, intensity);
        }),
        GlowColors::Ramp(ramp) => par::each(light.data_mut(), |_, p| {
            let bright = p.map(|c| (c * intensity).min(1.0));
            *p = glow_ramp_light(bright, &ramp, based_on);
        }),
    }
    match composite {
        GlowComposite::GlowOnly => *pixels = light,
        GlowComposite::BehindOriginal => {
            operation.pixels(&mut light, pixels);
            *pixels = light;
        }
        GlowComposite::WithOriginal => operation.pixels(pixels, &light),
    }
}

/// The spread light `p` of a glow in its original colours, made
/// `intensity` times as bright ([D236]): each colour channel times the
/// intensity, but never past the light's coverage, and the coverage, the
/// blurred alpha, never raised. An intensity under 1 fades colour and
/// coverage alike; one over 1 brightens the colour inside the blur's
/// reach up to full, while a faint blurred edge stays as faint as the blur
/// left it rather than turning opaque.
///
/// [D236]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D236-a-glow-brighter-than-1-keeps-its-blurred-coverage.md
pub(crate) fn glow_bright(p: Pixel, intensity: f32) -> Pixel {
    let a = (p[3] * intensity.min(1.0)).min(1.0);
    [
        (p[0] * intensity).min(a),
        (p[1] * intensity).min(a),
        (p[2] * intensity).min(a),
        a,
    ]
}

/// The spread light `p` in the colour `ramp` gives at its level: the
/// Rec. 709 luma of its premultiplied colour for a glow based on colour
/// channels ([D137]), its alpha for one based on alpha ([D140]). The light
/// is that colour times the level, its alpha kept. Equal A and B colours
/// light every covered px in that colour, as bright as its level.
///
/// [D137]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D137-a-glow-may-light-in-its-own-a-and-b-colours.md
/// [D140]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D140-a-glow-may-be-based-on-alpha.md
pub(crate) fn glow_ramp_light(p: Pixel, ramp: &GlowRamp, based_on: GlowBase) -> Pixel {
    let level = match based_on {
        GlowBase::ColorChannels => LUMA[0] * p[0] + LUMA[1] * p[1] + LUMA[2] * p[2],
        GlowBase::Alpha => p[3],
    }
    .clamp(0.0, 1.0);
    if p[3] <= 0.0 || level <= 0.0 {
        return [0.0; 4];
    }
    let [r, g, b] = ramp.at(level);
    [r * level, g * level, b * level, p[3]]
}

/// The Rec. 709 luma weights of red, green and blue.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// The light premultiplied pixel `p` gives a glow based on alpha of
/// `threshold`: the whole pixel where its alpha is at or past the
/// threshold, and none where it is below or clear ([D140]). Its colours
/// play no part in the test, so a dark opaque pixel lights as much as a
/// bright one.
///
/// [D140]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D140-a-glow-may-be-based-on-alpha.md
pub(crate) fn glow_alpha_light(p: Pixel, threshold: f32) -> Pixel {
    match p[3] {
        a if a > 0.0 && a >= threshold => p,
        _ => [0.0; 4],
    }
}

/// The light premultiplied pixel `p` gives a glow of `threshold`, based on
/// colour channels: each channel whose straight value
/// is at or past the threshold keeps its value and the others are 0, at
/// the pixel's alpha where any channel gives light. So pure red glows red
/// at any threshold up to 1, though its luma is 0.21, and a blue past the
/// threshold in blue alone lights blue alone. A clear pixel, or one with
/// no channel past the threshold, gives none.
pub(crate) fn glow_light(p: Pixel, threshold: f32) -> Pixel {
    let a = p[3];
    if a <= 0.0 {
        return [0.0; 4];
    }
    // Straight `p[c] / a` against the threshold, tested as a product so
    // that the GPU, whose division may be off by an ulp, tests the same.
    let lit = |c: usize| p[c] >= threshold * a;
    let keep = |c: usize| if lit(c) { p[c] } else { 0.0 };
    match (0..3).any(lit) {
        true => [keep(0), keep(1), keep(2), a],
        false => [0.0; 4],
    }
}

/// `sharpen`'s plan: each pixel moved away from the mean of its four
/// neighbours by `amount` of the difference, each channel held to 0 to 1
/// and each colour to the alpha, a 3×3 unsharp mask in frame px; past the
/// grid's edges a pixel stands for its missing neighbours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sharpen {
    /// How far a pixel moves, as a share of its difference from the mean;
    /// nothing changes when not above 0.
    pub amount: f32,
}

/// [`Sharpen`] from `sharpen`'s values.
pub(crate) fn sharpen_plan(values: &[ParamValue], _: &Space) -> Sharpen {
    Sharpen {
        amount: number(values, 0) / 100.0,
    }
}

/// `sharpen`, see [`Sharpen`].
pub(crate) fn sharpen(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Sharpen { amount } = sharpen_plan(values, space);
    if amount <= 0.0 {
        return;
    }
    let source = pixels.clone();
    let width = i64::from(source.width());
    let row_width = usize::from(source.width());
    par::rows(
        pixels.data_mut(),
        row_width,
        || (),
        |y, row, ()| {
            let y = y as i64;
            for (x, p) in row.iter_mut().enumerate() {
                let x = x as i64;
                let at = |dx: i64, dy: i64| {
                    let (nx, ny) = (x + dx, y + dy);
                    let inside =
                        nx >= 0 && ny >= 0 && nx < width && ny < i64::from(source.height());
                    if inside {
                        source.get(nx, ny)
                    } else {
                        source.get(x, y)
                    }
                };
                let around = [at(-1, 0), at(1, 0), at(0, -1), at(0, 1)];
                let me = source.get(x, y);
                for c in 0..4 {
                    let mean = around.iter().map(|n| n[c]).sum::<f32>() / 4.0;
                    p[c] = (me[c] + (me[c] - mean) * amount).clamp(0.0, 1.0);
                }
                let a = p[3];
                for c in &mut p[..3] {
                    *c = c.min(a);
                }
            }
        },
    );
}

/// `find-edges`' plan: each colour channel's slope across the 3×3 pixels
/// around each pixel, by the Sobel operator scaled so that a step from 0 to
/// 1 gives 1, and at most 1: light where the colour changes and black where
/// it is even, or the inverse. Alpha stays, and `blend` of the layer as it
/// was shows through. The pixels are the frame's; past the edges of the
/// grid the edge pixels repeat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FindEdges {
    /// How much of the layer as it was shows through, 0 to 1.
    pub blend: f32,
    /// Whether edges are light on dark (`lines` `light-on-dark`), rather
    /// than dark on light.
    pub light: bool,
}

/// [`FindEdges`] from `find-edges`' values.
pub(crate) fn find_edges_plan(values: &[ParamValue], _: &Space) -> FindEdges {
    FindEdges {
        blend: number(values, 0),
        light: choice(values, 1) == 1,
    }
}

/// Whether `find-edges` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn find_edges_steep(values: &[ParamValue]) -> bool {
    number(values, 0).clamp(0.0, 1.0) < 1.0
}

/// `find-edges`, see [`FindEdges`].
pub(crate) fn find_edges(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let FindEdges { blend, light } = find_edges_plan(values, space);
    let source = pixels.clone();
    let (width, height) = (i64::from(source.width()), i64::from(source.height()));
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = (i as i64 % width, i as i64 / width);
        let at = |dx: i64, dy: i64| {
            source.get((x + dx).clamp(0, width - 1), (y + dy).clamp(0, height - 1))
        };
        let me = source.get(x, y);
        let a = me[3];
        for c in 0..3 {
            let v = |dx, dy| at(dx, dy)[c];
            let across =
                (v(1, -1) + 2.0 * v(1, 0) + v(1, 1)) - (v(-1, -1) + 2.0 * v(-1, 0) + v(-1, 1));
            let down =
                (v(-1, 1) + 2.0 * v(0, 1) + v(1, 1)) - (v(-1, -1) + 2.0 * v(0, -1) + v(1, -1));
            let edge = (across.hypot(down) / 4.0).min(1.0);
            let line = if light { edge } else { 1.0 - edge };
            // The colour channels stay premultiplied by the layer's alpha.
            p[c] = line * a * (1.0 - blend) + me[c] * blend;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/blur.rs"]
mod tests;

/// The standard deviation of the blur that chokes a matte, in shares of
/// `simple-choker`'s choke ([D427]).
///
/// [D427]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D427-a-choke-blurs-the-matte-and-keeps-its-top-third.md
pub const SIGMA_PER_CHOKE: f32 = 0.4;

/// The level of the blurred matte that a choke makes clear; from there to
/// opaque the matte is stretched over the whole range ([D427]).
///
/// [D427]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D427-a-choke-blurs-the-matte-and-keeps-its-top-third.md
pub const CHOKED_AWAY: f32 = 2.0 / 3.0;

/// `simple-choker`'s plan, in px of the grid: the choke times the mean of
/// the layer's two scales.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SimpleChoker {
    /// The matte's edge moves in: it is blurred by a Gaussian of `sigma` and
    /// keeps what lies above [`CHOKED_AWAY`].
    Choke {
        /// The blur's standard deviation: [`SIGMA_PER_CHOKE`] of the choke.
        sigma: f32,
    },
    /// The matte's edge moves out (a negative choke), dilated by a disc.
    Spread {
        /// The disc's radius: half the choke.
        radius: f32,
    },
}

/// [`SimpleChoker`] from `simple-choker`'s values.
pub(crate) fn simple_choker_plan(values: &[ParamValue], space: &Space) -> SimpleChoker {
    let [sx, sy] = scales(space);
    let choke = number(values, 0) * (sx + sy) / 2.0;
    match choke < 0.0 {
        true => SimpleChoker::Spread {
            radius: -choke / 2.0,
        },
        false => SimpleChoker::Choke {
            sigma: choke * SIGMA_PER_CHOKE,
        },
    }
}

/// `simple-choker`: the layer's alpha blurred and cut below
/// [`CHOKED_AWAY`], never above what it was, its straight colours left as
/// they are; or, spreading, dilated with its colours by a disc as wide
/// across as the choke, a fractional radius a mix of the two whole discs
/// either side of it. Past the grid's edges a pixel stands for its missing
/// neighbours, so the frame's edge chokes nothing.
pub(crate) fn simple_choker(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let radius = match simple_choker_plan(values, space) {
        SimpleChoker::Choke { sigma } if sigma > 0.0 => return choke(pixels, sigma),
        SimpleChoker::Spread { radius } if radius > 0.0 => radius,
        _ => return,
    };
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let whole = radius.floor();
    let share = radius - whole;
    let whole = whole as usize;
    let channel = |c: usize| par::map(pixels.data(), |_, p: &[f32; 4]| p[c]);
    // Each channel dilated by the discs either side of `radius`, mixed.
    let morphed = |plane: &[f32]| -> Vec<f32> {
        let lower = disc_morph(plane, width, height, whole, true);
        if share <= 0.0 {
            return lower;
        }
        let upper = disc_morph(plane, width, height, whole + 1, true);
        par::map(&lower, |i, &l| l + (upper[i] - l) * share)
    };
    let alpha = morphed(&channel(3));
    let colours: [Vec<f32>; 3] = std::array::from_fn(|c| morphed(&channel(c)));
    par::each(pixels.data_mut(), |i, p| {
        let a = alpha[i].clamp(0.0, 1.0);
        *p = [
            colours[0][i].min(a),
            colours[1][i].min(a),
            colours[2][i].min(a),
            a,
        ];
    });
}

/// [`SimpleChoker::Choke`]: the matte blurred by `sigma` and what lies
/// above [`CHOKED_AWAY`] stretched to the whole range.
fn choke(pixels: &mut Pixels, sigma: f32) {
    let mut matte = Pixels::made(pixels.width(), pixels.height(), |i| {
        [pixels.data()[i][3]; 4]
    });
    gaussian(&mut matte, [sigma; 2], Edges::Repeat);
    par::each_with(pixels.data_mut(), matte.data(), |_, p, m: &[f32; 4]| {
        let a = ((m[3] - CHOKED_AWAY) / (1.0 - CHOKED_AWAY)).clamp(0.0, p[3].clamp(0.0, 1.0));
        let keep = if p[3] > 0.0 { a / p[3] } else { 0.0 };
        *p = [p[0] * keep, p[1] * keep, p[2] * keep, a];
    });
}

/// `plane`, `width` by `height`, eroded (each value the least within the
/// disc of whole `radius` about it) or, with `dilate`, dilated (the
/// largest). Rows past the edges repeat the edge row, columns the edge
/// column. The disc is cut into rows, one window across for each, and
/// each width of window is taken along every row at once (van Herk, Gil
/// and Werman), so the cost grows with the radius, not its square.
pub(crate) fn disc_morph(
    plane: &[f32],
    width: usize,
    height: usize,
    radius: usize,
    dilate: bool,
) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return plane.to_vec();
    }
    let op = if dilate { f32::max } else { f32::min };
    // The rows of the disc by their half widths.
    let r = radius as i64;
    let mut rows: Vec<(usize, Vec<i64>)> = Vec::new();
    for dy in -r..=r {
        let half = ((r * r - dy * dy) as f64).sqrt().floor() as usize;
        match rows.iter_mut().find(|(h, _)| *h == half) {
            Some((_, dys)) => dys.push(dy),
            None => rows.push((half, vec![dy])),
        }
    }
    let mut out = plane.to_vec();
    for (half, dys) in rows {
        let across = window_rows(plane, width, half, op);
        par::rows(
            &mut out,
            width,
            || (),
            |y, row, ()| {
                for &dy in &dys {
                    let from = (y as i64 + dy).clamp(0, height as i64 - 1) as usize;
                    let read = &across[from * width..(from + 1) * width];
                    for (o, &v) in row.iter_mut().zip(read) {
                        *o = op(*o, v);
                    }
                }
            },
        );
    }
    out
}

/// Each value of `plane`'s rows, `width` long, replaced by `op` over the
/// window `half` either side of it along its row, the edge value standing
/// for what lies past the edge.
fn window_rows(plane: &[f32], width: usize, half: usize, op: fn(f32, f32) -> f32) -> Vec<f32> {
    let mut out = plane.to_vec();
    if half == 0 {
        return out;
    }
    let span = 2 * half + 1;
    par::rows(
        &mut out,
        width,
        || (Vec::new(), Vec::new(), Vec::new()),
        |y, row, (padded, ahead, behind): &mut (Vec<f32>, Vec<f32>, Vec<f32>)| {
            let source = &plane[y * width..(y + 1) * width];
            let n = width + 2 * half;
            padded.clear();
            padded.resize(half, source[0]);
            padded.extend_from_slice(source);
            padded.resize(n, source[width - 1]);
            // Within blocks of `span`: `ahead` from each block's start up
            // to the value, `behind` from the value to its block's end.
            ahead.resize(n, 0.0);
            behind.resize(n, 0.0);
            for i in 0..n {
                ahead[i] = match i % span {
                    0 => padded[i],
                    _ => op(ahead[i - 1], padded[i]),
                };
            }
            for i in (0..n).rev() {
                behind[i] = match i + 1 == n || (i + 1) % span == 0 {
                    true => padded[i],
                    false => op(behind[i + 1], padded[i]),
                };
            }
            // The window from `x` to `x + span - 1` of `padded` spans at
            // most two blocks: `behind` covers its part in the first,
            // `ahead` its part in the second.
            for (x, o) in row.iter_mut().enumerate() {
                *o = op(behind[x], ahead[x + span - 1]);
            }
        },
    );
    out
}

/// Which morphological operation `minimax` runs over each pixel's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimaxOperation {
    /// Largest value in the window (dilation).
    Maximum,
    /// Least value in the window (erosion).
    Minimum,
    /// Full minimum pass followed by full maximum pass (opening).
    MinimumThenMaximum,
    /// Full maximum pass followed by full minimum pass (closing).
    MaximumThenMinimum,
}

/// Which straight channels `minimax` morphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimaxChannel {
    /// Red, green and blue; alpha stays.
    Color,
    /// Alpha and red, green, blue.
    AlphaAndColor,
    /// Straight red only.
    Red,
    /// Straight green only.
    Green,
    /// Straight blue only.
    Blue,
    /// Alpha only; straight RGB stays.
    Alpha,
}

/// `minimax`'s plan: separable box-window extrema along the active axes,
/// in grid px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Minimax {
    /// Horizontal half-width of the window, in grid px (0 when inactive).
    pub radius_x: f32,
    /// Vertical half-height of the window, in grid px (0 when inactive).
    pub radius_y: f32,
    /// Which extremum sequence to apply.
    pub operation: MinimaxOperation,
    /// Which channel or channels to morph.
    pub channel: MinimaxChannel,
    /// How out-of-bounds neighbours behave.
    pub edges: Edges,
    /// Whether the window is the ellipse in its box, a disc where both radii
    /// are one, instead of the box.
    pub round: bool,
}

/// [`Minimax`] from `minimax`'s values in `space`.
pub(crate) fn minimax_plan(values: &[ParamValue], space: &Space) -> Minimax {
    let radius = number(values, 0).max(0.0);
    let operation = match choice(values, 1) {
        1 => MinimaxOperation::Minimum,
        2 => MinimaxOperation::MinimumThenMaximum,
        3 => MinimaxOperation::MaximumThenMinimum,
        _ => MinimaxOperation::Maximum,
    };
    let channel = match choice(values, 2) {
        1 => MinimaxChannel::AlphaAndColor,
        2 => MinimaxChannel::Red,
        3 => MinimaxChannel::Green,
        4 => MinimaxChannel::Blue,
        5 => MinimaxChannel::Alpha,
        _ => MinimaxChannel::Color,
    };
    let [x, y] = ways(choice(values, 3));
    let edges = Edges::from_choice(choice(values, 4));
    let [sx, sy] = scales(space);
    Minimax {
        radius_x: if x { radius * sx } else { 0.0 },
        radius_y: if y { radius * sy } else { 0.0 },
        operation,
        channel,
        edges,
        round: x
            && y
            && values
                .get(5)
                .is_some_and(|v| matches!(*v, ParamValue::Choice(1))),
    }
}

/// Scratch vectors reused by each worker task in [`morph_line`].
#[derive(Default)]
struct MorphScratch {
    padded: Vec<f32>,
    ahead: Vec<f32>,
    behind: Vec<f32>,
}

/// Replaces each element of `line` with `op` over the 1D window of radius
/// `radius` (`floor(radius)` linearly blended toward `floor(radius) + 1`),
/// using the van Herk–Gil–Werman sliding extremum in O(N) time.
fn morph_line(
    line: &mut [f32],
    radius: f32,
    op: fn(f32, f32) -> f32,
    edges: Edges,
    scratch: &mut MorphScratch,
) {
    let n = line.len();
    if n == 0 || !radius.is_finite() || radius <= 0.0 {
        return;
    }
    if line.iter().all(|v| v.to_bits() == 0) {
        return;
    }
    let whole_f = radius.floor();
    let share = radius - whole_f;
    // When `whole >= n`, every window (and `whole + 1`) covers the entire
    // line plus out-of-bounds values on both sides, so every element takes the
    // global extremum without allocating a large padded buffer.
    if whole_f >= n as f32 {
        let init = match edges {
            Edges::Transparent => 0.0,
            // What a mirror shows is in the window already.
            Edges::Repeat | Edges::Mirror => line[0],
        };
        let extremum = line.iter().copied().fold(init, op);
        line.fill(extremum);
        return;
    }
    let whole = whole_f as usize;
    let pad = whole + 1;
    let (left_edge, right_edge) = match edges {
        Edges::Transparent => (0.0, 0.0),
        Edges::Repeat | Edges::Mirror => (line[0], line[n - 1]),
    };
    let padded = &mut scratch.padded;
    padded.clear();
    padded.resize(pad, left_edge);
    padded.extend_from_slice(line);
    padded.resize(n + 2 * pad, right_edge);

    if whole == 0 {
        for (i, out) in line.iter_mut().enumerate() {
            let lo = padded[i + 1];
            let hi = op(op(lo, padded[i]), padded[i + 2]);
            *out = lo + (hi - lo) * share;
        }
        return;
    }

    let span = 2 * whole + 1;
    let core = &padded[1..n + 2 * whole + 1];
    let m = core.len();
    let ahead = &mut scratch.ahead;
    let behind = &mut scratch.behind;
    ahead.resize(m, 0.0);
    behind.resize(m, 0.0);
    for i in 0..m {
        ahead[i] = match i % span {
            0 => core[i],
            _ => op(ahead[i - 1], core[i]),
        };
    }
    for i in (0..m).rev() {
        behind[i] = match i + 1 == m || (i + 1) % span == 0 {
            true => core[i],
            false => op(behind[i + 1], core[i]),
        };
    }
    for (i, out) in line.iter_mut().enumerate() {
        let lo = op(behind[i], ahead[i + span - 1]);
        *out = if share <= 0.0 {
            lo
        } else {
            let hi = op(op(lo, padded[i]), padded[i + 2 * whole + 2]);
            lo + (hi - lo) * share
        };
    }
}

/// How `op` runs over a plane of pixels.
struct Morph<'p> {
    width: usize,
    height: usize,
    plan: &'p Minimax,
}

impl Morph<'_> {
    /// Applies `op` to `plane` over the window of the plan.
    fn run(&self, plane: &mut [f32], op: fn(f32, f32) -> f32, bands: &mut Vec<f32>) {
        match self.plan.round {
            true => self.disc(plane, op),
            false => self.rect(plane, op, bands),
        }
    }

    /// The box, along rows then columns.
    fn rect(&self, plane: &mut [f32], op: fn(f32, f32) -> f32, bands: &mut Vec<f32>) {
        let Morph {
            width,
            height,
            plan,
        } = *self;
        let (radius_x, radius_y, edges) = (plan.radius_x, plan.radius_y, plan.edges);
        if radius_x > 0.0 {
            par::rows(plane, width, MorphScratch::default, |_, row, scratch| {
                morph_line(row, radius_x, op, edges, scratch);
            });
        }
        if radius_y > 0.0 {
            let held = par::columns_holding(plane, width, |v| v.to_bits() != 0);
            bands.resize(width * height, 0.0);
            par::columns_in(
                plane,
                width,
                height,
                bands,
                |x| held[x],
                MorphScratch::default,
                |column, scratch| morph_line(column, radius_y, op, edges, scratch),
            );
        }
    }

    /// The disc, one row of the window after another. The stretch a row of
    /// it covers is that of two stretches as long as a power of two, which
    /// are worked out once for every row and power; its ends, a fraction of
    /// a pixel, are mixed in as [`morph_line`] mixes them.
    fn disc(&self, plane: &mut [f32], op: fn(f32, f32) -> f32) {
        let Morph {
            width,
            height,
            plan,
        } = *self;
        let most = plan.radius_x.min(width as f32) as usize + 1;
        // Every row with as much beyond its ends as the window reaches.
        let long = width + 2 * most;
        let mut powers: Vec<Vec<f32>> = Vec::new();
        let mut first = vec![0.0; long * height];
        par::rows(
            &mut first,
            long,
            || (),
            |y, line, ()| {
                let row = &plane[y * width..(y + 1) * width];
                let (left, right) = match plan.edges {
                    Edges::Transparent => (0.0, 0.0),
                    Edges::Repeat | Edges::Mirror => (row[0], row[width - 1]),
                };
                line[..most].fill(left);
                line[most..most + width].copy_from_slice(row);
                line[most + width..].fill(right);
            },
        );
        powers.push(first);
        while 2 << (powers.len() - 1) <= 2 * most + 1 {
            let half = 1 << (powers.len() - 1);
            let before = &powers[powers.len() - 1];
            let mut next = vec![0.0; long * height];
            par::rows(
                &mut next,
                long,
                || (),
                |y, line, ()| {
                    let from = &before[y * long..(y + 1) * long];
                    let far = &from[half.min(long)..];
                    for ((out, a), b) in line.iter_mut().zip(from).zip(far) {
                        *out = op(*a, *b);
                    }
                },
            );
            powers.push(next);
        }
        let up = plan.radius_y.min(height as f32) as isize;
        let outside = matches!(plan.edges, Edges::Transparent);
        par::rows(
            plane,
            width,
            || (),
            |y, line, ()| {
                for down in -up..=up {
                    let at = y as isize + down;
                    let inside = (0..height as isize).contains(&at);
                    if !inside && outside {
                        line.iter_mut().for_each(|out| *out = op(*out, 0.0));
                        continue;
                    }
                    let at = at.clamp(0, height as isize - 1) as usize;
                    let away = down as f32 / plan.radius_y;
                    let reach = plan.radius_x * (1.0 - away * away).max(0.0).sqrt();
                    let reach = reach.min(width as f32);
                    let whole = reach as usize;
                    let share = reach - whole as f32;
                    let across = 2 * whole + 1;
                    let power = across.ilog2() as usize;
                    let row = &powers[power][at * long..(at + 1) * long];
                    let near = &row[most - whole..];
                    let far = &row[most + whole + 1 - (1 << power)..];
                    let ends = &powers[0][at * long..(at + 1) * long];
                    let left = &ends[most - whole - 1..];
                    let right = &ends[most + whole + 1..];
                    for x in 0..line.len() {
                        let low = op(near[x], far[x]);
                        let high = op(low, op(left[x], right[x]));
                        line[x] = op(line[x], low + (high - low) * share);
                    }
                }
            },
        );
    }
}

/// The step a drawn pixel's premultiplied channels and alpha are rounded
/// to: the 8 bits the context draws in, at either quality.
const DRAWN_STEP: f32 = 1.0 / 255.0;

/// One extremum pass of `minimax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extremum {
    /// The largest value in the window.
    Max,
    /// The least value in the window.
    Min,
}

impl Extremum {
    /// The pass's operation on two values.
    fn op(self) -> fn(f32, f32) -> f32 {
        match self {
            Extremum::Max => f32::max,
            Extremum::Min => f32::min,
        }
    }

    /// What straight value `v` of a pixel of alpha `a` lends its
    /// neighbours: `v` moved toward the pass's other end by the rounding
    /// dividing by `a` adds to it. A premultiplied channel `c` and alpha
    /// `a`, each rounded by up to [`DRAWN_STEP`], give `c / a` to within
    /// `step · (1 + v) / a`; of that, `step · (1 + v)` is the rounding the
    /// neighbour has at full alpha, so the rest is what the pass must not
    /// carry onto a pixel more opaque than the one it is read from. A pixel
    /// of full alpha lends `v` as it is.
    fn known(self, v: f32, a: f32) -> f32 {
        if a <= 0.0 || a >= 1.0 {
            return v;
        }
        let doubt = DRAWN_STEP * (1.0 + v) * (1.0 / a - 1.0);
        match self {
            Extremum::Max => (v - doubt).max(0.0),
            Extremum::Min => (v + doubt).min(1.0),
        }
    }
}

/// Whether `minimax` raises faint alpha or re-premultiplies straight channels
/// from an 8-bit input past `fast` quality's two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn minimax_steep(values: &[ParamValue]) -> bool {
    let radius = number(values, 0);
    radius.is_finite()
        && radius > 0.0
        && choice(values, 1) != 1
        && matches!(choice(values, 2), 1 | 5)
}

/// `minimax`, see [`Minimax`]. Operates on straight channel values over a
/// `(2r_x + 1) × (2r_y + 1)` box window, or the ellipse in it, and
/// re-premultiplies by the
/// resulting alpha. A pixel keeps its own straight value as it is; what a
/// partly covered neighbour lends is held to what its 8-bit rounding lets
/// be known ([`Extremum::known`]), so the rounding dividing by a small alpha
/// magnifies is not spread onto the opaque pixels beside it.
pub(crate) fn minimax(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = minimax_plan(values, space);
    if !plan.radius_x.is_finite()
        || !plan.radius_y.is_finite()
        || (plan.radius_x <= 0.0 && plan.radius_y <= 0.0)
    {
        return;
    }
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if width == 0 || height == 0 {
        return;
    }
    let ops: &[Extremum] = match plan.operation {
        MinimaxOperation::Maximum => &[Extremum::Max],
        MinimaxOperation::Minimum => &[Extremum::Min],
        MinimaxOperation::MinimumThenMaximum => &[Extremum::Min, Extremum::Max],
        MinimaxOperation::MaximumThenMinimum => &[Extremum::Max, Extremum::Min],
    };
    let mut bands = Vec::new();
    let morph = Morph {
        width,
        height,
        plan: &plan,
    };
    // Each pass of a straight colour plane: the extremum of the neighbours'
    // values as far as their rounding lets them be known, and the pixel's
    // own value as it is. `alphas` holds the alpha the plane's values belong
    // to before each pass.
    let run = |mut plane: Vec<f32>, alphas: &[&[f32]], bands: &mut Vec<f32>| -> Vec<f32> {
        for (&extremum, alpha) in ops.iter().zip(alphas) {
            let mut known = par::map(&plane[..], |i, &v| extremum.known(v, alpha[i]));
            morph.run(&mut known, extremum.op(), bands);
            par::each_with(&mut plane[..], &known, |_, v, &k| *v = extremum.op()(*v, k));
        }
        plane
    };
    let straight_channel = |c: usize| -> Vec<f32> {
        par::map(pixels.data(), |_, p: &[f32; 4]| {
            let a = p[3];
            if a > 0.0 {
                (p[c] / a).clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
    };
    let own_alpha: Vec<f32> = par::map(pixels.data(), |_, p: &[f32; 4]| p[3].clamp(0.0, 1.0));
    let unchanged: Vec<&[f32]> = ops.iter().map(|_| own_alpha.as_slice()).collect();
    match plan.channel {
        MinimaxChannel::Color => {
            let channels: [Vec<f32>; 3] =
                std::array::from_fn(|c| run(straight_channel(c), &unchanged, &mut bands));
            par::each(pixels.data_mut(), |i, p| {
                let a = p[3].clamp(0.0, 1.0);
                *p = [
                    channels[0][i] * a,
                    channels[1][i] * a,
                    channels[2][i] * a,
                    p[3],
                ];
            });
        }
        MinimaxChannel::AlphaAndColor => {
            // Alpha is exact wherever it lies, so it is morphed as it is;
            // each colour pass reads the alpha the pass before it left.
            let mut alphas = vec![own_alpha.clone()];
            for &extremum in ops {
                let mut next = alphas[alphas.len() - 1].clone();
                morph.run(&mut next, extremum.op(), &mut bands);
                alphas.push(next);
            }
            let before: Vec<&[f32]> = alphas[..ops.len()].iter().map(Vec::as_slice).collect();
            let channels: [Vec<f32>; 3] =
                std::array::from_fn(|c| run(straight_channel(c), &before, &mut bands));
            let alpha = alphas.pop().unwrap_or_default();
            par::each(pixels.data_mut(), |i, p| {
                let a = alpha[i].clamp(0.0, 1.0);
                *p = [
                    channels[0][i] * a,
                    channels[1][i] * a,
                    channels[2][i] * a,
                    a,
                ];
            });
        }
        MinimaxChannel::Red | MinimaxChannel::Green | MinimaxChannel::Blue => {
            let c = match plan.channel {
                MinimaxChannel::Red => 0,
                MinimaxChannel::Green => 1,
                MinimaxChannel::Blue => 2,
                _ => unreachable!("handled above"),
            };
            let morphed = run(straight_channel(c), &unchanged, &mut bands);
            par::each_with(pixels.data_mut(), &morphed, |_, p, &v| {
                p[c] = v * p[3].clamp(0.0, 1.0);
            });
        }
        MinimaxChannel::Alpha => {
            let mut alpha = own_alpha;
            for &extremum in ops {
                morph.run(&mut alpha, extremum.op(), &mut bands);
            }
            par::each_with(pixels.data_mut(), &alpha, |_, p, &a| {
                let new_a = a.clamp(0.0, 1.0);
                let old_a = p[3];
                if old_a > 0.0 {
                    let scale = new_a / old_a;
                    *p = [
                        (p[0] * scale).clamp(0.0, new_a),
                        (p[1] * scale).clamp(0.0, new_a),
                        (p[2] * scale).clamp(0.0, new_a),
                        new_a,
                    ];
                } else {
                    *p = [0.0, 0.0, 0.0, new_a];
                }
            });
        }
    }
}

/// Constant-time (per-pixel) 2D square median filter over an 8-bit quantized
/// plane using sliding column histograms (Perreault & Hebert).
fn median_plane(plane: &[u8], width: usize, height: usize, rx: usize, ry: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * height];
    let mut col_hists = vec![[0u32; 256]; width];
    let window_area = ((2 * rx + 1) * (2 * ry + 1)) as u32;
    let half = window_area / 2;

    // Seed column histograms for y = 0 with clamped rows [-ry..=ry].
    for dy in -(ry as isize)..=(ry as isize) {
        let sy = dy.clamp(0, height as isize - 1) as usize;
        let row = &plane[sy * width..(sy + 1) * width];
        for x in 0..width {
            col_hists[x][row[x] as usize] += 1;
        }
    }

    let mut win_hist = [0u32; 256];
    for y in 0..height {
        // Seed horizontal window for x = 0 with clamped columns [-rx..=rx].
        win_hist.fill(0);
        for dx in -(rx as isize)..=(rx as isize) {
            let sx = dx.clamp(0, width as isize - 1) as usize;
            let ch = &col_hists[sx];
            for b in 0..256 {
                win_hist[b] += ch[b];
            }
        }
        let dst = &mut out[y * width..(y + 1) * width];
        for (x, slot) in dst.iter_mut().enumerate() {
            let mut acc = 0u32;
            let mut med = 0u8;
            for (b, &cnt) in win_hist.iter().enumerate() {
                acc += cnt;
                if acc > half {
                    med = b as u8;
                    break;
                }
            }
            *slot = med;
            if x + 1 < width {
                let rem = (x as isize - rx as isize).clamp(0, width as isize - 1) as usize;
                let add = (x as isize + rx as isize + 1).clamp(0, width as isize - 1) as usize;
                if rem != add {
                    let h_rem = &col_hists[rem];
                    let h_add = &col_hists[add];
                    for b in 0..256 {
                        win_hist[b] = win_hist[b] + h_add[b] - h_rem[b];
                    }
                }
            }
        }
        // Slide column histograms down one row for y + 1.
        if y + 1 < height {
            let rem_y = (y as isize - ry as isize).clamp(0, height as isize - 1) as usize;
            let add_y = (y as isize + ry as isize + 1).clamp(0, height as isize - 1) as usize;
            if rem_y != add_y {
                let row_rem = &plane[rem_y * width..(rem_y + 1) * width];
                let row_add = &plane[add_y * width..(add_y + 1) * width];
                for x in 0..width {
                    col_hists[x][row_rem[x] as usize] -= 1;
                    col_hists[x][row_add[x] as usize] += 1;
                }
            }
        }
    }
    out
}

/// Whether `median` divides straight channels from an 8-bit input past `fast`
/// quality's two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn median_steep(values: &[ParamValue]) -> bool {
    let radius = number(values, 0);
    radius.is_finite() && radius > 0.0
}

/// `median`: replaces each pixel's straight channels with the median over a
/// square `radius` neighbourhood in layer px ([D250]).
///
/// [D250]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D250-median-replaces-each-pixel-with-its-neighbourhood-median.md
pub(crate) fn median(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let radius = number(values, 0);
    if radius <= 0.0 || pixels.width() == 0 || pixels.height() == 0 {
        return;
    }
    let [sx, sy] = scales(space);
    let rx = (radius * sx).round().max(0.0) as usize;
    let ry = (radius * sy).round().max(0.0) as usize;
    if rx == 0 && ry == 0 {
        return;
    }
    let on_alpha = choice(values, 1) == 1;
    let (width, height) = (pixels.width() as usize, pixels.height() as usize);
    let n = width * height;
    let src = pixels.data();
    let quant = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut planes = [
        vec![0u8; n],
        vec![0u8; n],
        vec![0u8; n],
        vec![0u8; if on_alpha { n } else { 0 }],
    ];
    for (i, p) in src.iter().enumerate() {
        let a = p[3].clamp(0.0, 1.0);
        let inv = if a > 0.0 { 1.0 / a } else { 0.0 };
        planes[0][i] = quant(p[0] * inv);
        planes[1][i] = quant(p[1] * inv);
        planes[2][i] = quant(p[2] * inv);
        if on_alpha {
            planes[3][i] = quant(a);
        }
    }
    let med_r = median_plane(&planes[0], width, height, rx, ry);
    let med_g = median_plane(&planes[1], width, height, rx, ry);
    let med_b = median_plane(&planes[2], width, height, rx, ry);
    let med_a = on_alpha.then(|| median_plane(&planes[3], width, height, rx, ry));
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let a = match &med_a {
            Some(ma) => ma[i] as f32 / 255.0,
            None => p[3].clamp(0.0, 1.0),
        };
        *p = [
            (med_r[i] as f32 / 255.0) * a,
            (med_g[i] as f32 / 255.0) * a,
            (med_b[i] as f32 / 255.0) * a,
            a,
        ];
    }
}
