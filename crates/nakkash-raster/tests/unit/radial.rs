//! Unit tests for `src/radial.rs`.

use std::f64::consts::TAU;

use rstest::rstest;
use vello_cpu::kurbo::{Affine, Point};

use super::*;
use crate::pixels::Pixel;

const ONE: Space = Space {
    transform: Affine::IDENTITY,
    bounds: None,
    frame: None,
    input: None,
    time: 0.0,
    sound: None,
    outline: None,
    totals: Vec::new(),
    original: None,
};

/// A smooth, opaque test picture: colours that change over tens of px.
fn smooth(width: u16, height: u16) -> Pixels {
    let mut pixels = Pixels::transparent(width, height);
    let w = usize::from(width);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        *p = [
            0.5 + 0.4 * (x / 7.0).sin(),
            0.5 + 0.4 * (y / 5.0).cos(),
            0.5 + 0.4 * ((x + y) / 9.0).sin(),
            1.0,
        ];
    }
    pixels
}

/// The mean along the stretch from `near` to `far` of `line(u)`, by
/// `fade`, from many samples: what the running sums stand for.
fn sampled(near: f64, far: f64, fade: Fade, line: impl Fn(f64) -> Pixel) -> [f64; 4] {
    const N: usize = 4_000;
    let (mut sum, mut weight) = ([0.0; 4], 0.0);
    for k in 0..N {
        let s = (k as f64 + 0.5) / N as f64;
        let w = match fade {
            Fade::Flat => 1.0,
            Fade::Linear => 1.0 - s,
        };
        let p = line(near + (far - near) * s);
        for c in 0..4 {
            sum[c] += w * f64::from(p[c]);
        }
        weight += w;
    }
    sum.map(|s| s / weight)
}

/// The radial blur of `pixels` worked out pixel by pixel from many
/// samples along each stretch, beyond the grid nothing.
fn brute(pixels: &Pixels, centre: Point, zoom: bool, stretch: Stretch, fade: Fade) -> Pixels {
    brute_with(pixels, centre, zoom, stretch, fade, Edges::Transparent)
}

/// [`brute`] with nothing or the edge pixels beyond the grid.
fn brute_with(
    pixels: &Pixels,
    centre: Point,
    zoom: bool,
    stretch: Stretch,
    fade: Fade,
    edges: Edges,
) -> Pixels {
    let read = |x: f64, y: f64| match edges {
        Edges::Transparent => pixels.sample(x, y),
        Edges::Repeat | Edges::Mirror => pixels.sample_repeating(x, y),
    };
    let mut out = pixels.clone();
    let w = usize::from(pixels.width());
    for (i, p) in out.data_mut().iter_mut().enumerate() {
        let at = Point::new((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
        let (r, a) = (
            at.distance(centre),
            (centre.y - at.y).atan2(at.x - centre.x),
        );
        let line = |u: f64| match zoom {
            true => {
                let u = u.max(0.0);
                read(centre.x + u * a.cos(), centre.y - u * a.sin())
            }
            false => read(centre.x + r * u.cos(), centre.y - r * u.sin()),
        };
        let (near, extent) = match (zoom, stretch) {
            (true, Stretch::Behind(s) | Stretch::Across(s)) => (r, r * s),
            (false, Stretch::Behind(s) | Stretch::Across(s)) => (a, s),
        };
        // A zoom's stretch ends at the centre; the mean weighs each part
        // of the stretch by its length.
        let end = |far: f64| if zoom { far.max(0.0) } else { far };
        let fars = match stretch {
            Stretch::Behind(_) => vec![end(near - extent)],
            Stretch::Across(_) => vec![end(near - extent / 2.0), end(near + extent / 2.0)],
        };
        let (mut sum, mut weight) = ([0.0; 4], 0.0);
        for far in fars {
            let length = (far - near).abs();
            if length < 1e-9 {
                continue;
            }
            let part = sampled(near, far, fade, line);
            for c in 0..4 {
                sum[c] += part[c] * length;
            }
            weight += length;
        }
        let mean: [f64; 4] = match weight > 0.0 {
            true => sum.map(|s| s / weight),
            false => line(near).map(f64::from),
        };
        *p = mean.map(|c| c as f32);
    }
    out
}

/// The mean and largest difference of two grids over every channel.
fn difference(a: &Pixels, b: &Pixels) -> (f32, f32) {
    let (mut sum, mut most, mut n) = (0.0f32, 0.0f32, 0usize);
    for (p, q) in a.data().iter().zip(b.data()) {
        for c in 0..4 {
            let d = (p[c] - q[c]).abs();
            sum += d;
            most = most.max(d);
            n += 1;
        }
    }
    (sum / n as f32, most)
}

#[rstest]
#[case::behind(Stretch::Behind(0.4), Fade::Flat)]
#[case::behind_fading(Stretch::Behind(0.4), Fade::Linear)]
#[case::outwards(Stretch::Behind(-0.3), Fade::Flat)]
#[case::to_the_centre(Stretch::Behind(1.0), Fade::Linear)]
#[case::across(Stretch::Across(0.5), Fade::Flat)]
#[case::across_fading(Stretch::Across(0.5), Fade::Linear)]
fn a_zoom_is_the_mean_along_each_ray(#[case] stretch: Stretch, #[case] fade: Fade) {
    let source = smooth(61, 47);
    let centre = Point::new(27.3, 21.8);
    let mut pixels = source.clone();
    zoom(&mut pixels, centre, stretch, fade, Edges::Transparent);
    let want = brute(&source, centre, true, stretch, fade);
    let (mean, most) = difference(&pixels, &want);
    assert!(mean < 0.006 && most < 0.08, "mean {mean}, most {most}");
}

#[rstest]
#[case::left(Point::new(-40.0, 20.0))]
#[case::below_right(Point::new(90.0, 75.0))]
fn a_zoom_from_outside_the_grid_reads_only_what_it_reaches(#[case] centre: Point) {
    let source = smooth(61, 47);
    let mut pixels = source.clone();
    zoom(
        &mut pixels,
        centre,
        Stretch::Behind(0.3),
        Fade::Linear,
        Edges::Transparent,
    );
    let want = brute(&source, centre, true, Stretch::Behind(0.3), Fade::Linear);
    let (mean, most) = difference(&pixels, &want);
    assert!(mean < 0.006 && most < 0.08, "mean {mean}, most {most}");
}

#[rstest]
#[case::behind(Stretch::Behind(0.8), Fade::Flat)]
#[case::behind_fading(Stretch::Behind(-0.8), Fade::Linear)]
#[case::across(Stretch::Across(1.2), Fade::Flat)]
#[case::past_a_turn(Stretch::Across(8.0), Fade::Linear)]
fn a_spin_is_the_mean_along_each_ring(#[case] stretch: Stretch, #[case] fade: Fade) {
    let source = smooth(61, 47);
    let centre = Point::new(30.0, 25.5);
    let mut pixels = source.clone();
    spin(&mut pixels, centre, stretch, fade, Edges::Transparent);
    let want = brute(&source, centre, false, stretch, fade);
    let (mean, most) = difference(&pixels, &want);
    assert!(mean < 0.01 && most < 0.12, "mean {mean}, most {most}");
}

#[test]
fn a_spin_from_outside_the_grid_reads_only_what_it_reaches() {
    let source = smooth(61, 47);
    let centre = Point::new(-30.0, -10.0);
    let mut pixels = source.clone();
    spin(
        &mut pixels,
        centre,
        Stretch::Behind(0.3),
        Fade::Flat,
        Edges::Transparent,
    );
    let want = brute(&source, centre, false, Stretch::Behind(0.3), Fade::Flat);
    let (mean, most) = difference(&pixels, &want);
    assert!(mean < 0.01 && most < 0.12, "mean {mean}, most {most}");
}

/// A dot 20 px right of the centre streaks outwards, from 20 to 40 px
/// with half the distance behind each pixel, thinning as the stretch
/// grows; with a fade, it fades as well.
#[test]
fn a_dot_streaks_out_from_the_centre() {
    let mut dot = Pixels::transparent(101, 41);
    dot.data_mut()[20 * 101 + 70] = [1.0; 4];
    let centre = Point::new(50.5, 20.5);
    let alpha = |p: &Pixels, x: i64| p.get(x, 20)[3];
    let mut flat = dot.clone();
    zoom(
        &mut flat,
        centre,
        Stretch::Behind(0.5),
        Fade::Flat,
        Edges::Transparent,
    );
    assert!(alpha(&flat, 65) < 1e-6, "{}", alpha(&flat, 65));
    assert!(alpha(&flat, 92) < 1e-6, "{}", alpha(&flat, 92));
    // At 30 px the stretch is 15 px long and holds the dot's one px.
    assert!(
        (alpha(&flat, 80) - 1.0 / 15.0).abs() < 0.01,
        "{}",
        alpha(&flat, 80)
    );
    let mut fading = dot.clone();
    zoom(
        &mut fading,
        centre,
        Stretch::Behind(0.5),
        Fade::Linear,
        Edges::Transparent,
    );
    let along: Vec<f32> = (74..88).map(|x| alpha(&fading, x)).collect();
    assert!(along.windows(2).all(|w| w[1] < w[0]), "{along:?}");
    let mut inwards = dot;
    zoom(
        &mut inwards,
        centre,
        Stretch::Behind(-0.5),
        Fade::Flat,
        Edges::Transparent,
    );
    assert!(alpha(&inwards, 66) > 0.01 && alpha(&inwards, 80) < 1e-6);
}

#[test]
fn a_whole_turn_is_the_mean_of_its_ring() {
    let source = smooth(41, 41);
    let centre = Point::new(20.5, 20.5);
    let mut pixels = source.clone();
    spin(
        &mut pixels,
        centre,
        Stretch::Across(TAU),
        Fade::Flat,
        Edges::Transparent,
    );
    // Two pixels on the same ring, 12 px from the centre.
    let (a, b) = (pixels.get(32, 20), pixels.get(20, 8));
    for c in 0..3 {
        assert!((a[c] - b[c]).abs() < 0.03, "{a:?} {b:?}");
    }
}

#[test]
fn no_amount_changes_nothing() {
    let source = smooth(31, 17);
    let mut pixels = source.clone();
    let values = [
        ParamValue::Number(0.0),
        ParamValue::Point([10.0, 5.0]),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
        ParamValue::Choice(1),
    ];
    radial_blur(&mut pixels, &values, &ONE);
    assert_eq!(pixels, source);
}

/// The centre is a point of the layer, which the layer's transform takes
/// to the grid: a zoom about it streaks from where it lands.
#[test]
fn the_centre_moves_with_the_layer() {
    let mut dot = Pixels::transparent(81, 41);
    dot.data_mut()[20 * 81 + 70] = [1.0; 4];
    let values = [
        ParamValue::Number(50.0),
        ParamValue::Point([20.0, 10.0]),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
    ];
    let space = Space {
        transform: Affine::translate((30.5, 10.5)),
        ..ONE
    };
    radial_blur(&mut dot, &values, &space);
    // The centre lands on (50.5, 20.5): the dot, 20 px right, streaks on.
    assert!(dot.get(75, 20)[3] > 0.01 && dot.get(65, 20)[3] < 1e-6);
}

#[rstest]
#[case::across_inside(Point::new(27.3, 21.8), Stretch::Across(0.6), Fade::Flat)]
#[case::behind_inside(Point::new(27.3, 21.8), Stretch::Behind(0.4), Fade::Linear)]
#[case::outwards_inside(Point::new(27.3, 21.8), Stretch::Behind(-0.5), Fade::Flat)]
#[case::across_outside(Point::new(-40.0, 20.0), Stretch::Across(0.8), Fade::Flat)]
#[case::to_the_centre_outside(Point::new(90.0, 75.0), Stretch::Behind(1.0), Fade::Linear)]
#[case::past_the_centre(Point::new(20.0, 10.0), Stretch::Across(3.0), Fade::Flat)]
fn a_zoom_with_repeated_edges_reads_them_wherever_it_reaches(
    #[case] centre: Point,
    #[case] stretch: Stretch,
    #[case] fade: Fade,
) {
    let source = smooth(61, 47);
    let mut pixels = source.clone();
    zoom(&mut pixels, centre, stretch, fade, Edges::Repeat);
    let want = brute_with(&source, centre, true, stretch, fade, Edges::Repeat);
    let (mean, most) = difference(&pixels, &want);
    assert!(mean < 0.006 && most < 0.08, "mean {mean}, most {most}");
}

#[rstest]
#[case::inside(Point::new(30.0, 25.5), Stretch::Across(1.2))]
#[case::outside(Point::new(-30.0, -10.0), Stretch::Behind(0.9))]
fn a_spin_with_repeated_edges_reads_its_whole_rings(
    #[case] centre: Point,
    #[case] stretch: Stretch,
) {
    let source = smooth(61, 47);
    let mut pixels = source.clone();
    spin(&mut pixels, centre, stretch, Fade::Flat, Edges::Repeat);
    let want = brute_with(&source, centre, false, stretch, Fade::Flat, Edges::Repeat);
    let (mean, most) = difference(&pixels, &want);
    assert!(mean < 0.01 && most < 0.12, "mean {mean}, most {most}");
}

/// A flat opaque layer stays flat and opaque to its edges through a zoom
/// whose edges repeat, as the original's spin/zoom blur keeps a flat
/// solid (EffectCraft, case 713); with nothing beyond them it fades.
#[test]
fn repeated_edges_keep_a_flat_layer_flat() {
    let grey = Pixels::made(96, 54, |_| [0.5, 0.5, 0.5, 1.0]);
    let centre = Point::new(60.0, 30.0);
    let mut kept = grey.clone();
    zoom(
        &mut kept,
        centre,
        Stretch::Across(0.2),
        Fade::Flat,
        Edges::Repeat,
    );
    let (mean, most) = difference(&kept, &grey);
    assert!(mean < 1e-6 && most < 1e-5, "mean {mean}, most {most}");
    let mut faded = grey;
    zoom(
        &mut faded,
        centre,
        Stretch::Across(0.2),
        Fade::Flat,
        Edges::Transparent,
    );
    assert!(faded.get(0, 0)[3] < 0.99, "{:?}", faded.get(0, 0));
}

/// A horizontal ramp across a 1,920 px frame zoomed by Amount 20 about its
/// middle, a stretch of a fifth of each pixel's distance, half either
/// side, edges repeated: the original drew 2/255 at x = 2 and 253/255 at
/// x = 1,917 on the middle row (EffectCraft, case 829). The scene draws
/// 3.4 and 251.6, opaque. The ramp does not change down the frame, so
/// three rows draw the middle one as the full frame would.
#[test]
fn a_zoomed_ramp_keeps_its_ends_as_measured() {
    let ramp = Pixels::made(1920, 3, |i| {
        let v = ((i % 1920) as f32 + 0.5) / 1920.0;
        [v, v, v, 1.0]
    });
    let mut pixels = ramp;
    let centre = Point::new(960.0, 1.5);
    zoom(
        &mut pixels,
        centre,
        Stretch::Across(0.2),
        Fade::Flat,
        Edges::Repeat,
    );
    for (x, measured) in [(2, 2.0), (1917, 253.0)] {
        let p = pixels.get(x, 1);
        assert!((p[3] - 1.0).abs() < 1e-5, "{x}: {p:?}");
        let level = p[0] * 255.0;
        assert!(
            (level - measured).abs() < 1.5,
            "{x}: {level} for {measured}"
        );
    }
}

fn fast_values(amount: f32, centre: [f32; 2], mode: u8) -> [ParamValue; 3] {
    [
        ParamValue::Number(amount),
        ParamValue::Point(centre),
        ParamValue::Choice(mode),
    ]
}

#[test]
fn radial_fast_blur_zero_amount_is_identity() {
    let source = smooth(61, 47);
    let mut pixels = source.clone();
    radial_fast_blur(&mut pixels, &fast_values(0.0, [30.5, 23.5], 0), &ONE);
    assert_eq!(pixels.data(), source.data());
}

#[test]
fn radial_fast_blur_uniform_layer_is_fixed_point_across_modes() {
    for pixel in [[0.6f32, 0.3, 0.8, 1.0], [0.3, 0.15, 0.4, 0.5]] {
        let source = Pixels::made(41, 31, |_| pixel);
        for mode in 0..3u8 {
            let mut out = source.clone();
            radial_fast_blur(&mut out, &fast_values(72.0, [20.5, 15.5], mode), &ONE);
            let (mean, most) = difference(&out, &source);
            assert!(
                mean < 1e-5 && most < 1e-4,
                "mode {mode} pixel {pixel:?}: mean {mean}, most {most}"
            );
        }
    }
}

#[test]
fn radial_fast_blur_decays_exponentially_outward_and_scales_with_layer() {
    let make_strip = |w: u16| {
        let mut p = Pixels::transparent(w, 9);
        // Bright 1-px vertical bar at x = 20 (or 40 when scaled).
        for y in 0..9usize {
            p.data_mut()[y * usize::from(w) + 20] = [1.0; 4];
        }
        p
    };
    // Brightest mode carries the peak outward by (amount / 100)^(dr / 10) and leaves inside clear.
    let mut bright = make_strip(80);
    radial_fast_blur(&mut bright, &fast_values(50.0, [0.5, 4.5], 1), &ONE);
    assert!(bright.get(15, 4)[0] < 1e-5, "inward streak leaked");
    assert!((bright.get(20, 4)[0] - 1.0).abs() < 1e-4);
    assert!(
        (bright.get(30, 4)[0] - 0.5).abs() < 0.03,
        "{:?}",
        bright.get(30, 4)
    );
    assert!(
        (bright.get(40, 4)[0] - 0.25).abs() < 0.03,
        "{:?}",
        bright.get(40, 4)
    );

    // Standard mode blurs outward and remains strictly below Brightest at the source bar.
    let mut standard = make_strip(80);
    radial_fast_blur(&mut standard, &fast_values(50.0, [0.5, 4.5], 0), &ONE);
    assert!(standard.get(15, 4)[0] < 1e-5);
    assert!(standard.get(20, 4)[0] < bright.get(20, 4)[0]);
    let ratio = standard.get(40, 4)[0] / standard.get(30, 4)[0];
    assert!((ratio - 0.5).abs() < 0.03, "decay ratio {ratio}");

    // Scaling the layer by 2x doubles the screen-pixel decay length.
    let mut scaled = Pixels::transparent(160, 17);
    for y in 0..17usize {
        for x in 40..42 {
            scaled.data_mut()[y * 160 + x] = [1.0; 4];
        }
    }
    let two_x = Space {
        transform: Affine::scale(2.0),
        ..ONE
    };
    radial_fast_blur(&mut scaled, &fast_values(50.0, [0.25, 4.25], 1), &two_x);
    // At x = 61 (~20 screen px = 10 layer px beyond the bar end x=41), intensity halves once.
    assert!(
        (scaled.get(61, 8)[0] - 0.5).abs() < 0.04,
        "2x scale at +20px: {:?}",
        scaled.get(61, 8)
    );
}

#[test]
fn radial_fast_blur_darkest_is_dual_and_keeps_premultiplied_invariant() {
    // On opaque white background with a black spot, darkest mirrors brightest on black+white.
    let mut white_bg = Pixels::made(64, 9, |_| [1.0; 4]);
    let mut black_bg = Pixels::made(64, 9, |_| [0.0, 0.0, 0.0, 1.0]);
    for y in 0..9usize {
        white_bg.data_mut()[y * 64 + 16] = [0.0, 0.0, 0.0, 1.0];
        black_bg.data_mut()[y * 64 + 16] = [1.0, 1.0, 1.0, 1.0];
    }
    radial_fast_blur(&mut white_bg, &fast_values(70.0, [0.5, 4.5], 2), &ONE);
    radial_fast_blur(&mut black_bg, &fast_values(70.0, [0.5, 4.5], 1), &ONE);
    for x in 0..64 {
        let d = white_bg.get(x, 4);
        let b = black_bg.get(x, 4);
        assert!((d[3] - 1.0).abs() < 1e-5);
        assert!((d[0] - (1.0 - b[0])).abs() < 1e-4, "x={x}: {d:?} vs {b:?}");
    }

    // Over transparent, all three modes preserve 0 <= rgb <= a <= 1 and outside center works cleanly.
    let mut spot = Pixels::transparent(40, 25);
    spot.data_mut()[12 * 40 + 10] = [0.1, 0.2, 0.4, 0.8];
    for mode in 0..3u8 {
        for centre in [[5.5, 12.5], [-15.0, 12.5]] {
            let mut out = spot.clone();
            radial_fast_blur(&mut out, &fast_values(80.0, centre, mode), &ONE);
            for p in out.data() {
                assert!(p[3] >= -1e-6 && p[3] <= 1.0 + 1e-6, "alpha {p:?}");
                for c in 0..3 {
                    assert!(
                        p[c] >= -1e-6 && p[c] <= p[3] + 1e-5,
                        "mode {mode} premul {p:?}"
                    );
                }
            }
        }
    }
    // In darkest mode over transparent, the dark spot's alpha streaks outward as black shadow.
    let mut dark_alpha = spot;
    radial_fast_blur(&mut dark_alpha, &fast_values(70.0, [0.5, 12.5], 2), &ONE);
    assert!(
        dark_alpha.get(20, 12)[3] > 0.2,
        "{:?}",
        dark_alpha.get(20, 12)
    );
}

#[test]
fn light_burst_casts_rays_outward_from_center_and_zero_intensity_is_noop() {
    let mut base = Pixels::transparent(48, 48);
    for y in 20..28 {
        for x in 20..28 {
            base.data_mut()[y * 48 + x] = [1.0, 0.8, 0.4, 1.0];
        }
    }
    let mut noop = base.clone();
    light_burst(
        &mut noop,
        &[
            ParamValue::Number(0.0),
            ParamValue::Point([24.0, 24.0]),
            ParamValue::Number(60.0),
            ParamValue::Color(crate::Color::WHITE),
            ParamValue::Choice(1),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    assert_eq!(noop, base);

    let mut rays = base.clone();
    light_burst(
        &mut rays,
        &[
            ParamValue::Number(100.0),
            ParamValue::Point([24.0, 24.0]),
            ParamValue::Number(80.0),
            ParamValue::Color(crate::Color::WHITE),
            ParamValue::Choice(1),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    // Pixels outside the bright square along rays from (24, 24) should now glow.
    assert!(rays.get(32, 24)[0] > 0.05 && rays.get(32, 24)[3] > 0.05);
}

/// A faint grey square right of the centre of a 64 by 64 frame, burst from
/// the frame's centre at `intensity` percent.
fn faint_burst(intensity: f32, burst: u8) -> Pixels {
    let mut pixels = Pixels::transparent(64, 64);
    for y in 28..36 {
        for x in 40..48 {
            pixels.data_mut()[y * 64 + x] = [0.1, 0.1, 0.1, 0.2];
        }
    }
    light_burst(
        &mut pixels,
        &[
            ParamValue::Number(intensity),
            ParamValue::Point([32.0, 32.0]),
            ParamValue::Number(60.0),
            ParamValue::Color(crate::Color::WHITE),
            ParamValue::Choice(burst),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    pixels
}

#[test]
fn light_burst_leaves_only_the_rays() {
    // The rays of the square's inner edge have barely entered it, so it is
    // fainter there than the square was; past the square they go on.
    let rays = faint_burst(100.0, 0);
    assert!(rays.get(40, 32)[3] < 0.1, "{:?}", rays.get(40, 32));
    assert!(rays.get(52, 32)[3] > 0.01, "{:?}", rays.get(52, 32));
}

#[test]
fn a_straight_ray_adds_as_much_light_a_step_as_a_fading_one() {
    // A ray that stays within the light: `straight` counts every step in
    // full, `fade` half of them on average.
    let even = |burst| {
        let mut pixels = Pixels::transparent(32, 32);
        pixels.data_mut().fill([0.1, 0.1, 0.1, 0.2]);
        light_burst(
            &mut pixels,
            &[
                ParamValue::Number(100.0),
                ParamValue::Point([16.0, 16.0]),
                ParamValue::Number(50.0),
                ParamValue::Color(crate::Color::WHITE),
                ParamValue::Choice(burst),
                ParamValue::Choice(0),
                ParamValue::Choice(0),
            ],
            &ONE,
        );
        pixels.get(20, 16)
    };
    let (fade, straight) = (even(0), even(1));
    assert!((fade[3] - 0.2).abs() < 1e-4, "{fade:?}");
    assert!((straight[3] - 0.4).abs() < 1e-4, "{straight:?}");
}

#[test]
fn light_burst_intensity_dims_the_colour_of_the_rays_not_their_alpha() {
    let (full, half) = (
        faint_burst(100.0, 1).get(46, 32),
        faint_burst(50.0, 1).get(46, 32),
    );
    assert!(full[3] > 0.05, "{full:?}");
    assert!((half[3] - full[3]).abs() < 1e-6, "{half:?} {full:?}");
    assert!((half[0] - full[0] / 2.0).abs() < 1e-6, "{half:?} {full:?}");
}

#[test]
fn light_burst_handles_non_finite_pixels_and_centers_without_panicking() {
    let mut nan_pixels = Pixels::transparent(16, 16);
    nan_pixels.data_mut().fill([f32::NAN; 4]);
    light_burst(
        &mut nan_pixels,
        &[
            ParamValue::Number(100.0),
            ParamValue::Point([8.0, 8.0]),
            ParamValue::Number(50.0),
            ParamValue::Color(crate::Color::WHITE),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    assert!(nan_pixels.data().iter().flatten().all(|c| c.is_finite()));

    let mut bad_center = Pixels::transparent(16, 16);
    bad_center.data_mut()[8 * 16 + 8] = [0.5, 0.5, 0.5, 1.0];
    let before = bad_center.clone();
    light_burst(
        &mut bad_center,
        &[
            ParamValue::Number(100.0),
            ParamValue::Point([f32::NAN, 8.0]),
            ParamValue::Number(50.0),
            ParamValue::Color(crate::Color::WHITE),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    assert_eq!(bad_center, before);
}

/// A bright box 40 px wide and 60 high, its top left corner `at` px into a
/// grid of `size`.
fn boxed(size: [u16; 2], at: [usize; 2]) -> Pixels {
    let width = usize::from(size[0]);
    let mut pixels = Pixels::transparent(size[0], size[1]);
    for y in at[1]..at[1] + 60 {
        for x in at[0]..at[0] + 40 {
            pixels.data_mut()[y * width + x] = [0.9, 0.6, 0.3, 1.0];
        }
    }
    pixels
}

/// The same box about the same centre draws the same wherever both lie on
/// the grid (D337).
#[rstest]
#[case::centre_inside([60.0, 50.0])]
#[case::centre_off_the_pixels([60.3, 49.8])]
#[case::centre_outside([-20.0, 30.0])]
fn a_blur_along_rays_moves_with_its_layer(#[case] centre: [f32; 2]) {
    let zoom = |amount: f32| {
        move |pixels: &mut Pixels, c: [f32; 2]| {
            let centre = Point::new(f64::from(c[0]), f64::from(c[1]));
            let stretch = Stretch::Behind(f64::from(amount));
            super::zoom(pixels, centre, stretch, Fade::Flat, Edges::Transparent);
        }
    };
    let fast = |mode: u8| {
        move |pixels: &mut Pixels, c: [f32; 2]| {
            radial_fast_blur(pixels, &fast_values(1.0, c, mode), &ONE);
        }
    };
    type Blur<'a> = &'a dyn Fn(&mut Pixels, [f32; 2]);
    let blurs: [(&str, Blur<'_>); 5] = [
        ("zoom 1 %", &zoom(0.01)),
        ("zoom 20 %", &zoom(0.2)),
        ("standard", &fast(0)),
        ("brightest", &fast(1)),
        ("darkest", &fast(2)),
    ];
    for (name, blur) in blurs {
        let mut still = boxed([200, 160], [40, 20]);
        blur(&mut still, centre);
        let mut moved = boxed([200, 160], [43, 22]);
        blur(&mut moved, [centre[0] + 3.0, centre[1] + 2.0]);
        for y in 0..158 {
            for x in 0..197 {
                let (a, b) = (still.get(x, y), moved.get(x + 3, y + 2));
                let most = (0..4).fold(0.0f32, |m, c| m.max((a[c] - b[c]).abs()));
                assert!(most < 1e-4, "{name} at {x}, {y}: {a:?} and {b:?}");
            }
        }
    }
}

/// However the grid is seen from the centre, its rays lie a whole number of
/// steps from the x axis, a power of two to a turn, at most one px apart
/// at its farthest px, and hold every pixel (D337).
#[test]
fn rays_part_a_turn_the_same_way_from_every_centre() {
    for (x, y) in [
        (30.0, 20.0),
        (0.0, 0.0),
        (-5.0, 20.0),
        (90.0, -7.5),
        (30.0, 400.0),
        (-900.0, 21.0),
    ] {
        let centre = Point::new(x, y);
        let view = View::of(61.0, 47.0, centre);
        let rays = Rays::of(&view, Stretch::Behind(0.1), Edges::Transparent);
        let turn = (TAU / rays.step).round();
        assert!((turn as usize).is_power_of_two(), "{centre:?}: {turn}");
        assert!(rays.step * view.far <= 1.0, "{centre:?}: {rays:?}");
        let first = rays.from / rays.step;
        assert!((first - first.round()).abs() < 1e-6, "{centre:?}: {first}");
        assert_eq!(rays.whole, rays.count == turn as usize, "{centre:?}");
        for i in 0..61 * 47 {
            let along = rays.along(angle(centre_of(i, 61) - centre));
            assert!(along <= rays.count as f64, "{centre:?} px {i}: {along}");
        }
    }
}

/// A centre however far off the grid is read by a few rays, and blurs
/// without overflowing (D337).
#[rstest]
#[case(1e6)]
#[case(1e12)]
#[case(1e20)]
#[case(1e30)]
fn a_centre_far_off_the_grid_reads_few_rays(#[case] away: f64) {
    for centre in [
        Point::new(away, 20.0),
        Point::new(-away, -away),
        Point::new(30.0, away),
    ] {
        let view = View::of(61.0, 47.0, centre);
        let rays = Rays::of(&view, Stretch::Behind(0.0), Edges::Transparent);
        assert!((1..=400).contains(&rays.count), "{centre:?}: {rays:?}");
        let mut pixels = smooth(61, 47);
        let at = [centre.x as f32, centre.y as f32];
        radial_fast_blur(&mut pixels, &fast_values(50.0, at, 0), &ONE);
        assert!(pixels.data().iter().flatten().all(|v| v.is_finite()));
    }
}
