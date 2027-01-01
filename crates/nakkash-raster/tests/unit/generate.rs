//! Unit tests for `src/generate.rs`.

use vello_cpu::kurbo::Affine;

use super::*;
use crate::style::Color;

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

/// A `width` by 1 opaque grey layer.
fn solid(width: u16, height: u16) -> Pixels {
    let mut pixels = Pixels::transparent(width, height);
    pixels.data_mut().fill([0.5, 0.5, 0.5, 1.0]);
    pixels
}

fn color(r: f32, g: f32, b: f32) -> ParamValue {
    ParamValue::Color(Color::rgba(r, g, b, 1.0))
}

fn close(got: [f32; 4], want: [f32; 4]) {
    assert!(
        got.iter().zip(&want).all(|(g, w)| (g - w).abs() < 1e-3),
        "{got:?} is not {want:?}"
    );
}

use ParamValue::{Choice, Number, Point as At};

#[test]
fn a_linear_ramp_runs_from_start_to_end_and_holds_beyond() {
    let values = [
        At([0.0, 0.0]),
        color(0.0, 0.0, 0.0),
        At([10.0, 0.0]),
        color(1.0, 1.0, 1.0),
        Number(0.0),
        Number(0.0),
        Choice(0),
    ];
    let mut pixels = solid(20, 1);
    ramp(&mut pixels, &values, &ONE);
    close(pixels.get(0, 0), [0.05, 0.05, 0.05, 1.0]);
    close(pixels.get(4, 0), [0.45, 0.45, 0.45, 1.0]);
    close(pixels.get(15, 0), [1.0; 4]);
}

#[test]
fn a_ramp_draws_only_where_the_layer_is_and_moves_with_it() {
    let values = [
        At([0.0, 0.0]),
        color(1.0, 0.0, 0.0),
        At([0.0, 10.0]),
        color(0.0, 0.0, 1.0),
        Number(0.0),
        Number(0.0),
        Choice(1),
    ];
    let mut pixels = solid(10, 1);
    pixels.data_mut()[9] = [0.0; 4];
    // The layer sits 5 px right of the frame's origin.
    let space = Space {
        transform: Affine::translate((5.0, 0.0)),
        bounds: None,
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    ramp(&mut pixels, &values, &space);
    // Pixel 5's centre is (0.5, 0.5) in the layer, √0.5 px from `start`.
    let t = 0.5f32.sqrt() / 10.0;
    close(pixels.get(5, 0), [1.0 - t, 0.0, t, 1.0]);
    close(pixels.get(9, 0), [0.0; 4]);
}

#[test]
fn ramp_scatter_dithers_along_gradient_deterministically_and_moves_with_layer() {
    let make = |scatter: f32, start_c: [f32; 3], end_c: [f32; 3], end: [f32; 2]| {
        [
            At([0.0, 0.0]),
            color(start_c[0], start_c[1], start_c[2]),
            At(end),
            color(end_c[0], end_c[1], end_c[2]),
            Number(0.0),
            Number(scatter),
            Choice(0),
        ]
    };
    let clean_v = make(0.0, [0.0, 0.0, 0.0], [1.0, 0.5, 0.25], [100.0, 0.0]);
    let noisy_v = make(256.0, [0.0, 0.0, 0.0], [1.0, 0.5, 0.25], [100.0, 0.0]);
    let mut clean = solid(64, 16);
    let mut noisy = solid(64, 16);
    let mut again = solid(64, 16);
    ramp(&mut clean, &clean_v, &ONE);
    ramp(&mut noisy, &noisy_v, &ONE);
    ramp(&mut again, &noisy_v, &ONE);
    assert_eq!(noisy.data(), again.data());

    let spread = 256.0 / RAMP_SCATTER_DIVISOR;
    let mut moved = false;
    for (c, n) in clean.data().iter().zip(noisy.data()) {
        let dr = n[0] - c[0];
        if dr.abs() > 1e-6 {
            moved = true;
            assert!((n[1] - c[1] - 0.5 * dr).abs() < 1e-5, "{c:?} -> {n:?}");
            assert!((n[2] - c[2] - 0.25 * dr).abs() < 1e-5, "{c:?} -> {n:?}");
        }
        assert!(dr.abs() <= spread + 1e-6, "dr={dr} spread={spread}");
    }
    assert!(moved);

    // Past the ramp's clamped end or with identical colours, scatter changes nothing.
    let mut far = solid(16, 4);
    let far_v = make(512.0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.1, 0.0]);
    let mut far_clean = solid(16, 4);
    ramp(&mut far, &far_v, &ONE);
    ramp(
        &mut far_clean,
        &make(0.0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.1, 0.0]),
        &ONE,
    );
    assert_eq!(far.get(15, 0), far_clean.get(15, 0));

    let mut flat = solid(16, 4);
    let flat_v = make(512.0, [0.3, 0.4, 0.5], [0.3, 0.4, 0.5], [16.0, 0.0]);
    ramp(&mut flat, &flat_v, &ONE);
    for p in flat.data() {
        close(*p, [0.3, 0.4, 0.5, 1.0]);
    }

    // Translating the layer moves the dither pattern with layer coordinates.
    let mut shifted = solid(64, 16);
    let space = Space {
        transform: Affine::translate((3.0, 2.0)),
        ..ONE
    };
    ramp(&mut shifted, &noisy_v, &space);
    assert_eq!(shifted.get(5, 3), noisy.get(2, 1));
}

#[test]
fn four_colors_mix_between_their_points() {
    let values = [
        At([0.5, 0.5]),
        color(1.0, 0.0, 0.0),
        At([20.5, 0.5]),
        color(0.0, 1.0, 0.0),
        At([0.5, 20.5]),
        color(0.0, 0.0, 1.0),
        At([20.5, 20.5]),
        color(1.0, 1.0, 1.0),
        Number(100.0),
        Number(1.0),
        Choice(0),
    ];
    let mut pixels = solid(21, 21);
    four_color(&mut pixels, &values, &ONE);
    let corner = pixels.get(0, 0);
    // The nearest point weighs most; the two at the same distance alike.
    assert!(
        corner[0] > corner[1] + 0.005 && (corner[1] - corner[2]).abs() < 1e-5,
        "{corner:?}"
    );
    // At the middle, pixel centre (10.5, 10.5), every colour weighs the same.
    close(pixels.get(10, 10), [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn a_point_holds_its_colour_only_as_far_as_the_softened_distances_say() {
    let far = 400.0;
    let values = |blend: f32| {
        [
            At([0.5, 0.5]),
            color(1.0, 0.0, 0.0),
            At([far + 0.5, 0.5]),
            color(0.0, 1.0, 0.0),
            At([0.5, far + 0.5]),
            color(0.0, 0.0, 1.0),
            At([far + 0.5, far + 0.5]),
            color(0.0, 0.0, 0.0),
            Number(blend),
            Number(1.0),
            Choice(0),
        ]
    };
    for blend in [100.0f32, 50.0] {
        let mut pixels = solid(1, 1);
        // The pixel's centre sits on the first point.
        four_color(&mut pixels, &values(blend), &ONE);
        let soft2 = FOUR_COLOR_SOFT * FOUR_COLOR_SOFT;
        let w = |d2: f32| (d2 + soft2).powf(-100.0 / blend);
        let total = w(0.0) + 2.0 * w(far * far) + w(2.0 * far * far);
        let side = w(far * far) / total;
        close(pixels.get(0, 0), [w(0.0) / total, side, side, 1.0]);
    }
}

#[test]
fn a_grid_draws_its_lines_or_its_cells() {
    let values = |draw: u8| {
        [
            At([0.0, 0.0]),
            At([0.0, 0.0]),
            Number(10.0),
            Number(10.0),
            Number(2.0),
            color(1.0, 0.0, 0.0),
            Number(1.0),
            Choice(1),
            Choice(draw),
            Choice(0),
        ]
    };
    let mut lines = solid(20, 20);
    grid(&mut lines, &values(0), &ONE);
    close(lines.get(10, 5), [1.0, 0.0, 0.0, 1.0]);
    close(lines.get(5, 5), [0.0; 4]);
    let mut cells = solid(20, 20);
    grid(&mut cells, &values(1), &ONE);
    close(cells.get(5, 5), [1.0, 0.0, 0.0, 1.0]);
    close(cells.get(10, 5), [0.0; 4]);
}

#[test]
fn a_grid_draws_its_lines_as_wide_as_its_border_about_its_anchor() {
    let run = |w: u16,
               h: u16,
               anchor: [f32; 2],
               corner: [f32; 2],
               width: f32,
               height: f32,
               border: f32,
               size: u8| {
        let values = [
            At(anchor),
            At(corner),
            Number(width),
            Number(height),
            Number(border),
            color(1.0, 0.0, 0.0),
            Number(1.0),
            Choice(size),
            Choice(0),
            Choice(0),
        ];
        let mut pixels = solid(w, h);
        grid(&mut pixels, &values, &ONE);
        pixels
    };

    // Border 0 draws nothing.
    let zero = run(20, 20, [0.0, 0.0], [0.0, 0.0], 10.0, 10.0, 0.0, 1);
    for y in 0..20 {
        for x in 0..20 {
            close(zero.get(x, y), [0.0; 4]);
        }
    }

    // Half a px, about the middle of the column x = 10: half seen.
    let thin = run(20, 20, [0.5, 0.5], [0.0, 0.0], 10.0, 10.0, 0.5, 1);
    close(thin.get(10, 5), [0.5, 0.0, 0.0, 0.5]);
    close(thin.get(9, 5), [0.0; 4]);
    close(thin.get(11, 5), [0.0; 4]);

    // 1 px about the edge between two columns: half of each.
    let edge = run(20, 20, [0.0, 0.0], [0.0, 0.0], 10.0, 10.0, 1.0, 1);
    close(edge.get(9, 5), [0.5, 0.0, 0.0, 0.5]);
    close(edge.get(10, 5), [0.5, 0.0, 0.0, 0.5]);

    // 1 px every 2 (stripes-map-04): odd rows lit, even rows empty.
    let two = run(10, 10, [-4.125, 1.5], [1960.5, 3.5], 1.0, 1.0, 1.0, 0);
    for y in 0..10 {
        let want = if y % 2 == 1 {
            [1.0, 0.0, 0.0, 1.0]
        } else {
            [0.0; 4]
        };
        close(two.get(5, y), want);
    }

    // 3 px every 6 (stripes-map-05): 3 px lit around y ≡ 1 mod 6, 3 px empty.
    let four = run(10, 10, [-4.125, 1.5], [1960.5, 7.5], 1.0, 1.0, 3.0, 0);
    for y in 0..10 {
        let want = if [0, 1, 2, 6, 7, 8].contains(&y) {
            [1.0, 0.0, 0.0, 1.0]
        } else {
            [0.0; 4]
        };
        close(four.get(5, y), want);
    }

    // 11 px every 192: 11 rows (15..=25) about the middle of the row y = 20.
    let twelve = run(10, 40, [-99.5, 20.5], [1000.5, 212.5], 1.0, 1.0, 11.0, 0);
    for y in 15..=25 {
        close(twelve.get(5, y), [1.0, 0.0, 0.0, 1.0]);
    }
    close(twelve.get(5, 14), [0.0; 4]);
    close(twelve.get(5, 26), [0.0; 4]);
}

#[test]
fn a_grid_matches_its_2x_supersampled_average() {
    let double = Space {
        transform: Affine::scale(2.0),
        ..ONE
    };
    for border in [0.0f32, 0.4, 1.0, 2.8, 5.0] {
        let values = [
            At([1.3, 2.7]),
            At([0.0, 0.0]),
            Number(7.3),
            Number(5.5),
            Number(border),
            color(1.0, 0.0, 0.0),
            Number(1.0),
            Choice(2),
            Choice(0),
            Choice(0),
        ];
        let mut base = solid(32, 32);
        grid(&mut base, &values, &ONE);
        let mut hi = solid(64, 64);
        grid(&mut hi, &values, &double);
        for y in 0..32i64 {
            for x in 0..32i64 {
                let got = base.get(x, y);
                let mut avg = [0.0f32; 4];
                for dy in 0..2i64 {
                    for dx in 0..2i64 {
                        let p = hi.get(2 * x + dx, 2 * y + dy);
                        for c in 0..4 {
                            avg[c] += 0.25 * p[c];
                        }
                    }
                }
                assert!(
                    got.iter().zip(&avg).all(|(g, a)| (g - a).abs() < 1e-4),
                    "border {border} at ({x}, {y}): {got:?} != {avg:?}"
                );
            }
        }
    }
}

/// The alphas of a `width` by `height` grey layer cut by blinds 10 px wide,
/// half hidden, turned `direction` degrees, its box `bounds` (the frame's
/// when `None`).
fn blinds(direction: f32, width: u16, height: u16, bounds: Option<Rect>) -> Pixels {
    let values = [Number(0.5), Number(direction), Number(10.0), Number(0.0)];
    let mut pixels = solid(width, height);
    let space = Space { bounds, ..ONE };
    venetian_blinds(&mut pixels, &values, &space);
    pixels
}

#[test]
fn venetian_blinds_hide_each_stripe_from_one_side() {
    // Counted from the frame's centre, x = 10: each stripe hidden over its
    // first 5 px.
    let pixels = blinds(0.0, 20, 1, None);
    assert_eq!(pixels.get(2, 0)[3], 0.0);
    assert_eq!(pixels.get(7, 0)[3], 1.0);
    assert_eq!(pixels.get(12, 0)[3], 0.0);
    assert_eq!(pixels.get(17, 0)[3], 1.0);
}

/// D197: at 0° the blinds stand upright, cutting the layer into columns
/// (a row of pixels crosses them, a column does not); at 90° they lie
/// flat, and the direction turns them clockwise, so at 45° the stripes
/// run from the top right to the bottom left.
#[test]
fn venetian_blinds_stand_upright_at_zero_and_turn_clockwise() {
    let upright = blinds(0.0, 20, 20, None);
    for y in 0..20 {
        assert_eq!(upright.get(2, y)[3], 0.0);
        assert_eq!(upright.get(7, y)[3], 1.0);
    }
    let flat = blinds(90.0, 20, 20, None);
    for x in 0..20 {
        assert_eq!(flat.get(x, 2)[3], 0.0);
        assert_eq!(flat.get(x, 7)[3], 1.0);
    }
    // At 45° a stripe is where x + y is constant: (3, 0) and (0, 3) lie
    // 8.7 px into one and show; (6, 3) is 2.9 px into the next, hidden.
    // Turned the other way, (3, 0) would be 2.1 px into a stripe, hidden.
    let turned = blinds(45.0, 20, 20, None);
    assert_eq!(turned.get(3, 0)[3], 1.0);
    assert_eq!(turned.get(0, 3)[3], 1.0);
    assert_eq!(turned.get(6, 3)[3], 0.0);
}

/// D197: the stripes are counted from the centre of the layer's box, so
/// moving the box half a stripe swaps what shows.
#[test]
fn venetian_blinds_are_counted_from_the_centre_of_the_box() {
    let framed = blinds(0.0, 20, 1, Some(Rect::new(0.0, 0.0, 20.0, 1.0)));
    let moved = blinds(0.0, 20, 1, Some(Rect::new(5.0, 0.0, 25.0, 1.0)));
    for x in [2, 7, 12, 17] {
        assert_eq!(framed.get(x, 0)[3], 1.0 - moved.get(x, 0)[3]);
    }
    assert_eq!(framed.get(2, 0)[3], 0.0);
}

#[test]
fn venetian_blinds_feather_averages_periodically_without_wrap_jumps() {
    let run = |completion: f32, width: f32, feather: f32| {
        let mut pixels = solid(40, 1);
        let values = [
            Number(completion),
            Number(0.0),
            Number(width),
            Number(feather),
        ];
        venetian_blinds(&mut pixels, &values, &ONE);
        pixels
    };
    // At completion 0 and 1, large feather still leaves all shown or all hidden.
    let all_shown = run(0.0, 5.0, 200.0);
    assert!(all_shown.data().iter().all(|p| (p[3] - 1.0).abs() < 1e-5));
    let all_hidden = run(1.0, 5.0, 200.0);
    assert!(all_hidden.data().iter().all(|p| p[3].abs() < 1e-5));
    // With feather >> width, alpha settles near 1 - completion everywhere.
    let wide = run(0.15, 5.0, 232.0);
    for x in 0..40 {
        let a = wide.get(x, 0)[3];
        assert!((a - 0.85).abs() < 0.02, "expected ~0.85 at x={x}, got {a}");
    }
}

/// D518: stripes anchor on integer pixel centres, so a 1 px visible stripe
/// straddling an integer boundary splits evenly across the two adjacent pixels.
#[test]
fn venetian_blinds_centres_on_integer_pixels_and_splits_narrow_stripes() {
    let mut pixels = solid(40, 1);
    let values = [Number(0.9), Number(360.0), Number(10.0), Number(0.0)];
    venetian_blinds(&mut pixels, &values, &ONE);
    let close_to = |x: i64, want: f32| {
        let got = pixels.get(x, 0)[3];
        assert!(
            (got - want).abs() < 1e-5,
            "at x={x}: got {got}, want {want}"
        );
    };
    close_to(18, 0.0);
    close_to(19, 0.5);
    close_to(20, 0.5);
    close_to(21, 0.0);
    close_to(29, 0.5);
    close_to(30, 0.5);
}

/// D518: 2D box filtering over the pixel's projected edges matches the 2×2
/// average of a doubled render across angles and feather widths.
#[test]
fn venetian_blinds_matches_2x_supersampled_average_across_angles_and_feathers() {
    let double = Space {
        transform: Affine::scale(2.0),
        ..ONE
    };
    for direction in [0.0f32, -36.0, 45.0, 90.0] {
        for feather in [0.0f32, 0.25, 1.0, 4.5, 17.0] {
            let values = [
                Number(0.53),
                Number(direction),
                Number(7.0),
                Number(feather),
            ];
            let mut base = solid(32, 32);
            venetian_blinds(&mut base, &values, &ONE);
            let mut hi = solid(64, 64);
            venetian_blinds(&mut hi, &values, &double);
            let exact = feather == 0.0 || direction % 90.0 == 0.0;
            let tol = if exact { 1e-4 } else { 1.0 / 255.0 };
            for y in 0..32i64 {
                for x in 0..32i64 {
                    let got = base.get(x, y)[3];
                    let mut avg = 0.0f32;
                    for dy in 0..2i64 {
                        for dx in 0..2i64 {
                            avg += 0.25 * hi.get(2 * x + dx, 2 * y + dy)[3];
                        }
                    }
                    assert!(
                        (got - avg).abs() < tol,
                        "dir={direction} feather={feather} at ({x}, {y}): {got} != {avg} (tol {tol})"
                    );
                }
            }
        }
    }
}

/// The alphas of a 40 by 30 layer, dissolved in 10 by 6 px blocks by
/// `completion`.
fn dissolved(completion: f32) -> Pixels {
    let mut pixels = solid(40, 30);
    let values = [Number(completion), Number(10.0), Number(6.0)];
    block_dissolve(&mut pixels, &values, &ONE);
    pixels
}

#[test]
fn block_dissolve_shows_all_at_the_start_and_nothing_at_the_end() {
    let all = |pixels: &Pixels, alpha: f32| pixels.data().iter().all(|p| p[3] == alpha);
    assert!(all(&dissolved(0.0), 1.0));
    assert!(all(&dissolved(1.0), 0.0));
}

#[test]
fn block_dissolve_hides_whole_blocks_and_never_shows_one_again() {
    let plan = BlockDissolve {
        back: crate::ToLayer::IDENTITY,
        completion: 0.0,
        block: [10.0, 6.0],
    };
    let mut hidden_before = [false; 20];
    for step in 0..=20 {
        let pixels = dissolved(step as f32 / 20.0);
        for (b, was_hidden) in hidden_before.iter_mut().enumerate() {
            let [column, row] = [(b % 4) as i64, (b / 4) as i64];
            // Every pixel of a block agrees with the block's share.
            let alphas: Vec<f32> = (0..10)
                .flat_map(|x| (0..6).map(move |y| (x, y)))
                .map(|(x, y)| pixels.get(column * 10 + x, row * 6 + y)[3])
                .collect();
            assert!(alphas.windows(2).all(|w| w[0] == w[1]), "{step} {b}");
            let shown = alphas[0] == 1.0;
            let expected =
                BlockDissolve::hidden_at([column as i32, row as i32]) >= step as f32 / 20.0;
            assert_eq!(shown, expected, "{step} {b}");
            assert!(!(*was_hidden && shown), "block {b} came back at {step}");
            *was_hidden = !shown;
        }
    }
    // The blocks are cut from the layer's origin, below it too.
    assert_eq!(plan.block_of([9.9, 5.9]), [0, 0]);
    assert_eq!(plan.block_of([10.0, 6.0]), [1, 1]);
    assert_eq!(plan.block_of([-0.1, -6.0]), [-1, -1]);
}

#[test]
fn block_dissolve_spreads_its_blocks_evenly_through_the_completion() {
    // Of 10,000 blocks, a share near the completion is hidden.
    let shares: Vec<f32> = (0..100)
        .flat_map(|c| (0..100).map(move |r| BlockDissolve::hidden_at([c, r])))
        .collect();
    for completion in [0.1f32, 0.25, 0.5, 0.9] {
        let hidden = shares.iter().filter(|&&s| s < completion).count() as f32 / 10_000.0;
        assert!((hidden - completion).abs() < 0.02, "{completion}: {hidden}");
    }
}

#[test]
fn block_dissolve_plan_reads_its_values_and_keeps_blocks_a_pixel_wide() {
    let plan = block_dissolve_plan(&[Number(0.4), Number(40.0), Number(0.2)], &ONE);
    assert_eq!(plan.completion, 0.4);
    assert_eq!(plan.block, [40.0, 1.0]);
}

/// A 100 by 1 grey layer box, wiped `completion` of the way at `angle`
/// with `feather`: the alpha of every tenth pixel.
fn wiped(completion: f32, angle: f32, feather: f32) -> Vec<f32> {
    let mut pixels = solid(100, 1);
    let space = Space {
        bounds: Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 100.0, 1.0)),
        ..ONE
    };
    let values = [Number(completion), Number(angle), Number(feather)];
    linear_wipe(&mut pixels, &values, &space);
    (0..10).map(|i| pixels.get(i * 10 + 5, 0)[3]).collect()
}

#[test]
fn a_linear_wipe_at_90_degrees_hides_the_box_from_its_left() {
    assert_eq!(wiped(0.0, 90.0, 0.0), [1.0; 10]);
    assert_eq!(wiped(1.0, 90.0, 0.0), [0.0; 10]);
    // Halfway, the left half is hidden.
    assert_eq!(
        wiped(0.5, 90.0, 0.0),
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0]
    );
    // At 270 the right half.
    assert_eq!(
        wiped(0.5, 270.0, 0.0),
        [1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]
    );
}

#[test]
fn a_feathered_wipe_takes_its_feather_into_its_travel() {
    // With a 40 px fade the edge travels 140 px: at 0 all shows, at 1
    // nothing does, and halfway the fade spans 30 to 70, so pixel 45,
    // centred at 45.5, shows 15.5 / 40 of the layer.
    assert_eq!(wiped(0.0, 90.0, 40.0), [1.0; 10]);
    assert_eq!(wiped(1.0, 90.0, 40.0), [0.0; 10]);
    let half = wiped(0.5, 90.0, 40.0);
    assert_eq!(half[..3], [0.0; 3]);
    assert_eq!(half[7..], [1.0; 3]);
    assert!((half[4] - 0.3875).abs() < 1e-5, "{half:?}");
}

/// A 20 by 20 grey layer wiped about its middle, (10, 10), `completion` of
/// the way from `start` degrees, `direction` (0 clockwise, 1
/// anticlockwise, 2 both): the alpha at the middle of each quarter, top
/// right, bottom right, bottom left, top left.
fn radially_wiped(completion: f32, start: f32, feather: f32, direction: u8) -> [f32; 4] {
    let mut pixels = solid(20, 20);
    let values = [
        Number(completion),
        Number(start),
        At([10.0, 10.0]),
        Number(feather),
        Choice(direction),
    ];
    radial_wipe(&mut pixels, &values, &ONE);
    [(15, 4), (15, 15), (4, 15), (4, 4)].map(|(x, y)| pixels.get(x, y)[3])
}

#[test]
fn a_radial_wipe_opens_from_up_the_way_it_turns() {
    assert_eq!(radially_wiped(0.0, 0.0, 0.0, 0), [1.0; 4]);
    assert_eq!(radially_wiped(1.0, 0.0, 0.0, 0), [0.0; 4]);
    // A quarter turn clockwise from up hides the top right.
    assert_eq!(radially_wiped(0.25, 0.0, 0.0, 0), [0.0, 1.0, 1.0, 1.0]);
    // Anticlockwise, the top left.
    assert_eq!(radially_wiped(0.25, 0.0, 0.0, 1), [1.0, 1.0, 1.0, 0.0]);
    // Both ways, half as far each: a half turn hides the top half.
    assert_eq!(radially_wiped(0.5, 0.0, 0.0, 2), [0.0, 1.0, 1.0, 0.0]);
    // From 90 degrees, a half turn clockwise hides the bottom half.
    assert_eq!(radially_wiped(0.5, 90.0, 0.0, 0), [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_radial_wipe_fades_its_edges_over_its_feather() {
    // A wedge from up to the right, its edges along the axes; pixel
    // (15, 4)'s centre, (15.5, 4.5), lies 5.5 px inside both, so a 20 px
    // fade about the edge shows 0.5 - 5.5 / 20 of it.
    let mut pixels = solid(20, 20);
    let values = [
        Number(0.25),
        Number(0.0),
        At([10.0, 10.0]),
        Number(20.0),
        Choice(0),
    ];
    radial_wipe(&mut pixels, &values, &ONE);
    let alpha = pixels.get(15, 4)[3];
    assert!((alpha - (0.5 - 5.5 / 20.0)).abs() < 1e-4, "{alpha}");
    // Opposite the wedge, every edge is far: all shows.
    assert_eq!(pixels.get(2, 17)[3], 1.0);
}

/// A 21 by 21 grey layer with an iris about its middle pixel.
fn iris(values: &[ParamValue]) -> Pixels {
    let mut pixels = solid(21, 21);
    iris_wipe(&mut pixels, values, &ONE);
    pixels
}

fn iris_values(points: f32, outer: f32, inner: f32, feather: f32, star: u8) -> Vec<ParamValue> {
    vec![
        At([10.5, 10.5]),
        Number(points),
        Number(outer),
        Number(inner),
        Number(0.0),
        Number(feather),
        Choice(star),
    ]
}

#[test]
fn an_iris_cuts_a_polygon_hole() {
    let hole = iris(&iris_values(4.0, 8.0, 0.0, 0.0, 0));
    // A square turned 45°: its corners up, right, down and left.
    assert_eq!(hole.get(10, 10)[3], 0.0);
    assert_eq!(hole.get(10, 4)[3], 0.0);
    assert_eq!(hole.get(4, 4)[3], 1.0);
    assert_eq!(hole.get(0, 0)[3], 1.0);
    // Nothing at a radius of 0.
    assert!(
        iris(&iris_values(6.0, 0.0, 0.0, 5.0, 0))
            .data()
            .iter()
            .all(|p| p[3] == 1.0)
    );
}

#[test]
fn an_iris_with_an_inner_radius_is_a_star() {
    let star = iris(&iris_values(8.0, 9.0, 2.0, 0.0, 1));
    // Its tip straight up is cut, the gap between tips is not.
    assert_eq!(star.get(10, 6)[3], 0.0);
    assert_eq!(star.get(13, 7)[3], 1.0);
    let polygon = iris(&iris_values(8.0, 9.0, 2.0, 0.0, 0));
    assert_eq!(polygon.get(13, 7)[3], 0.0);
}

#[test]
fn an_iris_fades_inwards_over_its_feather() {
    let soft = iris(&iris_values(32.0, 8.0, 0.0, 4.0, 0));
    // Hidden within 4 px of the middle, shown from 8 px out.
    assert_eq!(soft.get(10, 10)[3], 0.0);
    let edge = soft.get(16, 10)[3];
    assert!(edge > 0.0 && edge < 1.0, "{edge}");
    assert_eq!(soft.get(20, 10)[3], 1.0);
}

fn noise_values(evolution: f32, seed: f32) -> Vec<ParamValue> {
    let mut values = vec![
        Number(1.0),
        Number(0.0),
        Number(0.0),
        Number(1.0),
        Number(1.0),
        Number(1.0),
        At([0.0, 0.0]),
        Number(6.0),
        Number(0.7),
        Number(0.56),
        Number(0.0),
        At([0.0, 0.0]),
        Number(evolution),
        Number(seed),
        Number(1.0),
    ];
    values.extend([Choice(0), Choice(0), Choice(0), Choice(0), Choice(1)]);
    values
}

#[test]
fn fractal_noise_is_grey_varied_and_moved_by_evolution_and_seed() {
    let render = |values: &[ParamValue]| {
        let mut pixels = solid(64, 64);
        fractal_noise(&mut pixels, values, &ONE);
        pixels
    };
    let base = render(&noise_values(0.0, 0.0));
    assert!(
        base.data()
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 1.0)
    );
    let levels: Vec<f32> = base.data().iter().map(|p| p[0]).collect();
    let (low, high) = levels
        .iter()
        .fold((1.0f32, 0.0f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    assert!(high - low > 0.2, "{low}..{high}");
    // The same settings give the same noise.
    assert_eq!(render(&noise_values(0.0, 0.0)), base);
    assert_ne!(render(&noise_values(90.0, 0.0)), base);
    assert_ne!(render(&noise_values(0.0, 7.0)), base);
}

/// Inverting comes before the brightness, which then moves the inverted
/// level: with brightness `b`, a level `v` reads `v + b` plain and
/// `1 - v + b` inverted, so the two add up to `1 + 2b` wherever neither is
/// clipped (inverting after would give 1).
#[test]
fn inverted_noise_is_turned_over_before_its_contrast_and_brightness() {
    let levels = |invert: u8| {
        let mut values = noise_values(0.0, 0.0);
        values[1] = Number(-0.1);
        values[18] = Choice(invert);
        let mut pixels = solid(64, 64);
        fractal_noise(&mut pixels, &values, &ONE);
        pixels.data().iter().map(|p| p[0]).collect::<Vec<f32>>()
    };
    let (plain, inverted) = (levels(0), levels(1));
    let inside = |v: f32| v > 0.001 && v < 0.999;
    let mut checked = 0;
    for (p, i) in plain.iter().zip(&inverted) {
        if inside(*p) && inside(*i) {
            assert!((p + i - 0.8).abs() < 1e-4, "{p} + {i}");
            checked += 1;
        }
    }
    assert!(checked > 1000, "{checked}");
}

/// A white beam along the middle row of a 20 by 5 layer, from x 0 to 20,
/// `length` and `time` given, 3 px thick, its edges hard.
fn beam_at(length: f32, time: f32, composite: u8) -> Pixels {
    let values = [
        At([0.0, 2.5]),
        At([20.0, 2.5]),
        Number(length),
        Number(time),
        Number(3.0),
        Number(3.0),
        Number(0.0),
        color(1.0, 1.0, 1.0),
        color(1.0, 1.0, 1.0),
        Choice(composite),
        Choice(0),
    ];
    let mut pixels = solid(20, 5);
    beam(&mut pixels, &values, &ONE);
    pixels
}

#[test]
fn a_beam_as_long_as_its_line_spans_it_halfway_through_its_time() {
    let row = |pixels: &Pixels| (0..20).map(|x| pixels.get(x, 2)[3]).collect::<Vec<_>>();
    // At 0.5 the front has reached the end and the back has not left the
    // start.
    assert!(row(&beam_at(1.0, 0.5, 0)).iter().all(|a| *a > 0.99));
    // At 0.25 the front is halfway; at 0.75 the back is.
    let quarter = beam_at(1.0, 0.25, 0);
    close(quarter.get(4, 2), [1.0; 4]);
    close(quarter.get(15, 2), [0.0; 4]);
    let three = beam_at(1.0, 0.75, 0);
    close(three.get(4, 2), [0.0; 4]);
    close(three.get(15, 2), [1.0; 4]);
    // At 0 and 1 it is gone, and in place of the layer nothing is left.
    for time in [0.0, 1.0] {
        assert!(row(&beam_at(1.0, time, 0)).iter().all(|a| *a == 0.0));
    }
}

#[test]
fn a_shorter_beam_runs_from_start_past_end() {
    // Half the line long: at 0.5 its front is three quarters along and its
    // back a quarter.
    let half = beam_at(0.5, 0.5, 0);
    close(half.get(2, 2), [0.0; 4]);
    close(half.get(10, 2), [1.0; 4]);
    close(half.get(17, 2), [0.0; 4]);
}

#[test]
fn a_beam_draws_in_place_of_its_layer_unless_it_composites() {
    // Off the beam, the grey layer is gone, or kept with `composite` on.
    close(beam_at(1.0, 0.5, 0).get(10, 0), [0.0; 4]);
    close(beam_at(1.0, 0.5, 1).get(10, 0), [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn a_beam_caps_its_ends_round_by_half_its_thickness() {
    // Half the line long (x 5..15) and 3 px thick (half 1.5): pixel (4, 2)
    // is 0.5 px past x=5 and inside the round cap, while pixel (2, 2) at
    // 2.5 px out and diagonal corner (3, 0) at 2.5 px out stay clear.
    let half = beam_at(0.5, 0.5, 0);
    close(half.get(4, 2), [1.0; 4]);
    close(half.get(15, 2), [1.0; 4]);
    close(half.get(2, 2), [0.0; 4]);
    close(half.get(3, 0), [0.0; 4]);

    // Thick beam (`length` 0.5, thickness 3000) covers the whole 20x5 layer
    // via its semicircular end caps.
    let wide = [
        At([0.0, 2.5]),
        At([20.0, 2.5]),
        Number(0.5),
        Number(0.5),
        Number(3000.0),
        Number(3000.0),
        Number(0.0),
        color(1.0, 1.0, 1.0),
        color(1.0, 1.0, 1.0),
        Choice(0),
        Choice(0),
    ];
    let mut pixels = solid(20, 5);
    beam(&mut pixels, &wide, &ONE);
    close(pixels.get(0, 2), [1.0; 4]);
    close(pixels.get(19, 2), [1.0; 4]);
}

#[test]
fn beam_perspective_interpolates_projectively_when_thicknesses_differ() {
    let make = |persp: u8| {
        let vals = [
            At([0.0, 10.0]),
            At([100.0, 10.0]),
            Number(0.5),
            Number(0.333_333_34), // front = 0.5, back = 0.0
            Number(40.0),
            Number(4.0),
            Number(0.0),
            color(1.0, 1.0, 1.0),
            color(1.0, 1.0, 1.0),
            Choice(0),
            Choice(persp),
        ];
        beam_plan(&vals, &ONE).stroke.expect("stroke")
    };
    let linear = make(0);
    let persp = make(1);
    // Linear midpoint is x=50, thickness=22; projective midpoint moves far forward (x≈90.9) and thins (w≈7.27).
    assert!((linear.to.x - 50.0).abs() < 1e-3);
    assert!((linear.thickness[1] - 22.0).abs() < 1e-3);
    assert!(persp.to.x > 85.0, "persp.to.x={}", persp.to.x);
    assert!(persp.thickness[1] < 10.0, "persp.w={}", persp.thickness[1]);
}

/// The index of `name` in `modes`, as a choice.
fn mode_of(modes: &[&str], name: &str) -> ParamValue {
    Choice(u8::try_from(modes.iter().position(|m| *m == name).unwrap()).unwrap())
}

#[test]
fn every_generator_mode_is_an_operation() {
    assert_eq!(GENERATOR_MODES[0], "replace");
    assert_eq!(NOISE_MODES[0], "over");
    for name in GENERATOR_MODES.iter().chain(NOISE_MODES) {
        assert!(Operation::named(name).is_ok(), "{name}");
    }
    let mut names = GENERATOR_MODES.to_vec();
    names.sort_unstable();
    let mut noise = NOISE_MODES.to_vec();
    noise.sort_unstable();
    assert_eq!(names, noise);
}

#[test]
fn four_colors_blend_with_the_layer_by_their_mode() {
    // Four whites over grey: multiply keeps the grey, screen whitens it,
    // difference halves it, over at half opacity goes half way.
    let blended = |name: &str, opacity: f32| {
        let mut values = vec![];
        for p in [[0.5, 0.5], [20.5, 0.5], [0.5, 20.5], [20.5, 20.5]] {
            values.extend([At(p), color(1.0, 1.0, 1.0)]);
        }
        values.extend([
            Number(100.0),
            Number(opacity),
            mode_of(GENERATOR_MODES, name),
        ]);
        let mut pixels = solid(21, 21);
        four_color(&mut pixels, &values, &ONE);
        pixels.get(10, 10)
    };
    close(blended("multiply", 1.0), [0.5, 0.5, 0.5, 1.0]);
    close(blended("screen", 1.0), [1.0; 4]);
    close(blended("difference", 1.0), [0.5, 0.5, 0.5, 1.0]);
    close(blended("over", 0.5), [0.75, 0.75, 0.75, 1.0]);
    close(blended("screen", 0.5), [0.75, 0.75, 0.75, 1.0]);
    close(blended("replace", 0.5), [0.5, 0.5, 0.5, 0.5]);
}

#[test]
fn a_grid_as_a_stencil_keeps_the_layer_on_its_lines() {
    let values = [
        At([0.0, 0.0]),
        At([0.0, 0.0]),
        Number(10.0),
        Number(10.0),
        Number(2.0),
        color(1.0, 0.0, 0.0),
        Number(1.0),
        Choice(1),
        Choice(0),
        mode_of(GENERATOR_MODES, "stencil-alpha"),
    ];
    let mut pixels = solid(20, 20);
    grid(&mut pixels, &values, &ONE);
    close(pixels.get(10, 5), [0.5, 0.5, 0.5, 1.0]);
    close(pixels.get(5, 5), [0.0; 4]);
}

#[test]
fn fractal_noise_screens_and_multiplies_the_layer() {
    let by = |name: &str| {
        let mut values = noise_values(0.0, 0.0);
        values[19] = mode_of(NOISE_MODES, name);
        let mut pixels = solid(32, 32);
        fractal_noise(&mut pixels, &values, &ONE);
        pixels
    };
    let noise = by("replace");
    let screened = by("screen");
    let multiplied = by("multiply");
    for ((n, s), m) in noise
        .data()
        .iter()
        .zip(screened.data())
        .zip(multiplied.data())
    {
        let v = n[0];
        close(
            *s,
            [0.5 + v - 0.5 * v, 0.5 + v - 0.5 * v, 0.5 + v - 0.5 * v, 1.0],
        );
        close(*m, [0.5 * v, 0.5 * v, 0.5 * v, 1.0]);
    }
}

#[rstest::rstest]
#[case::smeary(4)]
#[case::swirly(5)]
fn warping_fractal_types_move_each_octave_by_the_ones_before(#[case] fractal: u8) {
    let render = |fractal: u8, complexity: f32| {
        let mut values = noise_values(0.0, 0.0);
        values[7] = Number(complexity);
        values[15] = Choice(fractal);
        let mut pixels = solid(64, 64);
        fractal_noise(&mut pixels, &values, &ONE);
        pixels
    };
    let warped = render(fractal, 6.0);
    assert!(warped.data().iter().all(|p| (0.0..=1.0).contains(&p[0])));
    assert_ne!(warped, render(0, 6.0));
    // One octave has none before it to move it: it is the basic noise.
    assert_eq!(render(fractal, 1.0), render(0, 1.0));
}

#[test]
fn extended_fractal_types_and_center_subscale_produce_distinct_valid_noise() {
    let base = {
        let mut v = noise_values(0.0, 0.0).to_vec();
        v[7] = Number(4.0);
        v.push(Choice(0));
        let mut p = solid(32, 32);
        fractal_noise(&mut p, &v, &ONE);
        p
    };
    for fractal in 7u8..=16 {
        let mut v = noise_values(0.0, 0.0).to_vec();
        v[7] = Number(4.0);
        v[15] = Choice(fractal);
        v.push(Choice(0));
        let mut p = solid(32, 32);
        fractal_noise(&mut p, &v, &ONE);
        assert!(p.data().iter().all(|px| (0.0..=1.0).contains(&px[0])));
        assert_ne!(p, base, "fractal {fractal} should differ from basic");
    }
    let space = Space {
        bounds: Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 32.0, 32.0)),
        ..ONE
    };
    let mut off = noise_values(0.0, 0.0).to_vec();
    off[7] = Number(4.0);
    off.push(Choice(0));
    let mut on = off.clone();
    on[20] = Choice(1);
    let (mut p_off, mut p_on) = (solid(32, 32), solid(32, 32));
    fractal_noise(&mut p_off, &off, &space);
    fractal_noise(&mut p_on, &on, &space);
    assert_ne!(p_off, p_on);
}

fn black(width: u16, height: u16) -> Pixels {
    let mut pixels = Pixels::transparent(width, height);
    pixels.data_mut().fill([0.0, 0.0, 0.0, 1.0]);
    pixels
}

fn flare_space(width: u16, height: u16) -> Space {
    Space {
        bounds: Some(vello_cpu::kurbo::Rect::new(
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
        )),
        ..ONE
    }
}

fn flare_values(brightness: f32, center: [f32; 2], blend: f32, optic: u8) -> [ParamValue; 4] {
    [Number(brightness), At(center), Number(blend), Choice(optic)]
}

fn luma(px: [f32; 4]) -> f32 {
    0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]
}

#[test]
fn lens_flare_zero_brightness_or_full_blend_is_identity() {
    let space = flare_space(64, 64);
    let base = solid(64, 64);
    for optic in 0u8..=2 {
        let mut zero = base.clone();
        lens_flare(
            &mut zero,
            &flare_values(0.0, [32.0, 32.0], 0.0, optic),
            &space,
        );
        assert_eq!(zero.data(), base.data(), "zero brightness optic {optic}");

        let mut blended = base.clone();
        lens_flare(
            &mut blended,
            &flare_values(1.5, [32.0, 32.0], 1.0, optic),
            &space,
        );
        assert_eq!(blended.data(), base.data(), "full blend optic {optic}");
    }
}

#[test]
fn lens_flare_blend_interpolates_after_clamping_hot_core() {
    let space = flare_space(100, 100);
    let mut pixels = black(100, 100);
    lens_flare(
        &mut pixels,
        &flare_values(0.65, [50.0, 50.0], 0.72, 2),
        &space,
    );
    let got = pixels.get(50, 50);
    for (c, v) in got[..3].iter().enumerate() {
        assert!(
            (*v - 0.28).abs() < 1e-2,
            "channel {c} got {v}, expected ~0.28 in {got:?}"
        );
    }
    assert!((got[3] - 1.0).abs() < 1e-6);
}

#[test]
fn lens_flare_prime_105_is_isotropic_and_monotonically_decreasing() {
    let space = flare_space(200, 200);
    let mut p105 = black(200, 200);
    lens_flare(
        &mut p105,
        &flare_values(1.0, [100.5, 100.5], 0.0, 2),
        &space,
    );

    // Integer pixel offsets all at exact distance r = 25 px (3-4-5 triple scaled by 5).
    let pts = [
        (125, 100),
        (75, 100),
        (100, 125),
        (100, 75),
        (120, 115),
        (115, 120),
        (80, 115),
        (115, 80),
    ];
    let ring_lumas: Vec<f32> = pts.iter().map(|&(x, y)| luma(p105.get(x, y))).collect();
    let lo = ring_lumas.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = ring_lumas.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        hi - lo < 1e-5,
        "prime-105 should be isotropic at exact r=25, got {ring_lumas:?}"
    );

    let mut zoom = black(200, 200);
    lens_flare(
        &mut zoom,
        &flare_values(1.0, [100.5, 100.5], 0.0, 0),
        &space,
    );
    let z0 = luma(zoom.get(125, 100));
    let z_diag = luma(zoom.get(120, 115));
    assert!(
        (z0 - z_diag).abs() > 1e-2,
        "zoom-50-300 should keep diffraction spikes: axis={z0}, diag={z_diag}"
    );

    let mut prev = luma(p105.get(100, 100));
    for x in 101i64..=195 {
        let cur = luma(p105.get(x, 100));
        assert!(
            cur <= prev + 1e-6,
            "prime-105 must decrease monotonically at x={x}: {prev} -> {cur}"
        );
        prev = cur;
    }
}

#[test]
fn lens_flare_off_center_adds_coaxial_ghosts_and_preserves_alpha() {
    let space = flare_space(200, 200);
    let mut pixels = black(200, 200);
    for x in 0u16..200 {
        pixels.data_mut()[usize::from(x)] = [0.0; 4];
    }
    lens_flare(
        &mut pixels,
        &flare_values(1.0, [30.0, 100.0], 0.0, 2),
        &space,
    );

    for x in 0i64..200 {
        assert_eq!(pixels.get(x, 0), [0.0; 4]);
    }
    for px in pixels.data() {
        assert!(px[3] >= 0.0 && px[3] <= 1.0, "alpha out of range: {px:?}");
        for c in &px[..3] {
            assert!(*c >= 0.0 && *c <= px[3] + 1e-5, "bad premul pixel: {px:?}");
        }
    }
    // Compare coaxial ghost position (t = 1.25 -> x = 117.5, y = 100, r = 87.5)
    // against an off-axis point at the same distance from center (x = 30, y = 188).
    let on_axis = luma(pixels.get(118, 100));
    let off_axis = luma(pixels.get(30, 188));
    assert!(
        on_axis > off_axis + 5e-3,
        "expected coaxial ghost light: on_axis={on_axis}, off_axis={off_axis}"
    );
}

#[test]
fn lens_flare_brightness_scales_radius_and_intensity_monotonically() {
    let space = flare_space(200, 200);
    let sample = |brightness: f32| {
        let mut pixels = black(200, 200);
        lens_flare(
            &mut pixels,
            &flare_values(brightness, [100.0, 100.0], 0.0, 2),
            &space,
        );
        luma(pixels.get(140, 100))
    };
    let low = sample(0.25);
    let mid = sample(0.5);
    let high = sample(0.9);
    assert!(
        low < mid && mid < high,
        "expected monotonic r=40 falloff: low={low}, mid={mid}, high={high}"
    );
}
