//! Unit tests for `src/noise.rs`.

use vello_cpu::kurbo::{Affine, Rect};

use super::*;
use crate::effect::Effect;

use ParamValue::{Choice, Number};

/// A space with the layer drawn by `transform` at the layer's `time`.
fn space(transform: Affine, time: f64) -> Space {
    Space {
        transform,
        bounds: Some(Rect::new(0.0, 0.0, 48.0, 32.0)),
        frame: None,
        input: None,
        time,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    }
}

/// A 48 by 32 grid of one straight colour.
fn flat(rgba: [f32; 4]) -> Pixels {
    let a = rgba[3];
    Pixels::made(48, 32, |_| [rgba[0] * a, rgba[1] * a, rgba[2] * a, a])
}

/// `noise` with `amount`, `seed`, colour noise and clipping on `pixels`.
fn noised(mut pixels: Pixels, values: [f32; 4], space: &Space) -> Pixels {
    let [amount, seed, color, clipping] = values;
    noise(
        &mut pixels,
        &[
            Number(amount),
            Number(seed),
            // `on` is each setting's first choice.
            Choice(1 - color as u8),
            Choice(1 - clipping as u8),
        ],
        space,
    );
    pixels
}

fn bits(pixels: &Pixels) -> Vec<[u32; 4]> {
    pixels.data().iter().map(|p| p.map(f32::to_bits)).collect()
}

#[test]
fn no_amount_leaves_every_bit() {
    let before = flat([0.3, 0.6, 0.9, 0.8]);
    let after = noised(
        before.clone(),
        [0.0, 4.0, 1.0, 1.0],
        &space(Affine::IDENTITY, 2.0),
    );
    assert_eq!(bits(&after), bits(&before));
}

#[test]
fn the_same_moment_draws_the_same_bits_and_another_moment_does_not() {
    let at = |time: f64, seed: f32| {
        bits(&noised(
            flat([0.5, 0.5, 0.5, 1.0]),
            [0.2, seed, 1.0, 1.0],
            &space(Affine::IDENTITY, time),
        ))
    };
    assert_eq!(at(10.0, 0.0), at(10.0, 0.0));
    // The next frame at 29.97 fps, and the same moment with another seed,
    // draw other patterns: most pixels change.
    for other in [at(10.0 + 1001.0 / 30_000.0, 0.0), at(10.0, 1.0)] {
        let changed = at(10.0, 0.0)
            .iter()
            .zip(&other)
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 48 * 32 * 9 / 10, "{changed}");
    }
    // -0 is 0.
    assert_eq!(Noise::moment_seed(-0.0, 3), Noise::moment_seed(0.0, 3));
}

#[test]
fn draws_spread_evenly_between_minus_one_and_one() {
    let plan = Noise {
        amount: 1.0,
        color: true,
        clipping: Clipping::Clip,
        seed: Noise::moment_seed(1.5, 0),
    };
    let draws: Vec<f32> = (0..200)
        .flat_map(|x| (0..50).map(move |y| [x, y]))
        .map(|at| plan.draw(at, 0))
        .collect();
    assert!(draws.iter().all(|d| (-1.0..1.0).contains(d)));
    let mean = draws.iter().sum::<f32>() / draws.len() as f32;
    assert!(mean.abs() < 0.02, "{mean}");
    // A uniform draw on -1 to 1 has a variance of a third.
    let variance = draws.iter().map(|d| d * d).sum::<f32>() / draws.len() as f32;
    assert!((variance - 1.0 / 3.0).abs() < 0.02, "{variance}");
    // Each of the ten tenths holds about a tenth of the draws.
    for tenth in 0..10 {
        let low = -1.0 + tenth as f32 * 0.2;
        let share = draws
            .iter()
            .filter(|d| (low..low + 0.2).contains(*d))
            .count() as f32
            / draws.len() as f32;
        assert!((share - 0.1).abs() < 0.015, "{tenth}: {share}");
    }
}

#[test]
fn grey_noise_moves_all_three_channels_alike_and_colour_noise_each_its_own() {
    let grey = noised(
        flat([0.5, 0.5, 0.5, 1.0]),
        [0.3, 0.0, 0.0, 1.0],
        &space(Affine::IDENTITY, 1.0),
    );
    assert!(grey.data().iter().all(|[r, g, b, _]| r == g && g == b));
    let colour = noised(
        flat([0.5, 0.5, 0.5, 1.0]),
        [0.3, 0.0, 1.0, 1.0],
        &space(Affine::IDENTITY, 1.0),
    );
    let apart = colour
        .data()
        .iter()
        .filter(|[r, g, b, _]| r != g && g != b)
        .count();
    assert!(apart > 48 * 32 * 9 / 10, "{apart}");
}

#[test]
fn levels_move_at_most_half_the_amount_and_alpha_is_kept() {
    let before = flat([0.4, 0.5, 0.6, 0.5]);
    let after = noised(
        before.clone(),
        [0.06, 0.0, 1.0, 1.0],
        &space(Affine::IDENTITY, 3.0),
    );
    for (b, a) in before.data().iter().zip(after.data()) {
        assert_eq!(a[3], b[3]);
        for c in 0..3 {
            // Straight levels: premultiplied over alpha.
            let moved = (a[c] - b[c]).abs() / b[3];
            assert!(moved <= 0.03 + 1e-6, "{moved}");
        }
    }
}

/// D198: the amount is the width of the whole spread, half up and half
/// down, as the original's 7 % noise measures through its encoder.
#[test]
fn the_moves_span_the_amount_half_up_and_half_down() {
    let plan = Noise {
        amount: 0.2,
        color: true,
        clipping: Clipping::Clip,
        seed: Noise::moment_seed(2.0, 7),
    };
    let moves: Vec<f32> = (0..200)
        .flat_map(|x| (0..50).map(move |y| [x, y]))
        .flat_map(|at| plan.offsets(at))
        .collect();
    let (low, high) = moves
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), m| (l.min(*m), h.max(*m)));
    assert!((-0.1..-0.099).contains(&low), "{low}");
    assert!((0.099..=0.1).contains(&high), "{high}");
    // Uniform on ±0.1: a variance of 0.1² / 3.
    let variance = moves.iter().map(|m| m * m).sum::<f32>() / moves.len() as f32;
    assert!((variance - 0.01 / 3.0).abs() < 0.0002, "{variance}");
}

#[test]
fn transparent_pixels_stay_transparent() {
    let after = noised(
        flat([0.0; 4]),
        [1.0, 0.0, 1.0, 0.0],
        &space(Affine::IDENTITY, 3.0),
    );
    assert!(after.data().iter().all(|p| *p == [0.0; 4]));
}

#[test]
fn clipping_holds_levels_at_the_ends_and_wrapping_brings_them_round() {
    let plan = |clipping| Noise {
        amount: 0.5,
        color: false,
        clipping,
        seed: 0,
    };
    let (clip, wrap) = (plan(Clipping::Clip), plan(Clipping::Wrap));
    assert_eq!(clip.moved(0.9, 0.3), 1.0);
    assert_eq!(clip.moved(0.1, -0.3), 0.0);
    assert!((wrap.moved(0.9, 0.3) - 0.2).abs() < 1e-6);
    assert!((wrap.moved(0.1, -0.3) - 0.8).abs() < 1e-6);
    // Inside the range both are the plain sum, and white stays white.
    assert!((clip.moved(0.5, 0.2) - 0.7).abs() < 1e-6);
    assert!((wrap.moved(0.5, 0.2) - 0.7).abs() < 1e-6);
    assert_eq!(wrap.moved(1.0, 0.0), 1.0);
    // The extremes of a full amount still land in 0 to 1.
    for (level, offset) in [(1.0, 1.0), (0.0, -1.0), (0.0, 0.999), (1.0, -0.999)] {
        let moved = wrap.moved(level, offset);
        assert!((0.0..=1.0).contains(&moved), "{level} {offset}: {moved}");
    }
}

#[test]
fn white_noise_with_wrapping_turns_some_white_pixels_dark() {
    let wrapped = noised(
        flat([1.0, 1.0, 1.0, 1.0]),
        [0.5, 0.0, 0.0, 0.0],
        &space(Affine::IDENTITY, 0.5),
    );
    let clipped = noised(
        flat([1.0, 1.0, 1.0, 1.0]),
        [0.5, 0.0, 0.0, 1.0],
        &space(Affine::IDENTITY, 0.5),
    );
    // Clipped, white only darkens down to 0.5; wrapped, half of it comes
    // round from black and lands in 0 to 0.5.
    assert!(clipped.data().iter().all(|p| p[0] >= 0.5 - 1e-6));
    let dark = wrapped.data().iter().filter(|p| p[0] < 0.5).count();
    assert!(dark > 48 * 32 / 3, "{dark}");
}

#[test]
fn the_pattern_sticks_to_the_layer_px_as_it_moves() {
    // The layer moved 5 px right and 3 down on the grid: grid pixel
    // (x + 5, y + 3) shows layer px (x, y), and draws what it drew.
    let still = noised(
        flat([0.5, 0.5, 0.5, 1.0]),
        [0.4, 0.0, 1.0, 1.0],
        &space(Affine::IDENTITY, 2.0),
    );
    let moved = noised(
        flat([0.5, 0.5, 0.5, 1.0]),
        [0.4, 0.0, 1.0, 1.0],
        &space(Affine::translate((5.0, 3.0)), 2.0),
    );
    for (x, y) in [(0, 0), (10, 7), (40, 20)] {
        assert_eq!(moved.get(x + 5, y + 3), still.get(x, y), "{x} {y}");
    }
    // Drawn at twice its size, each layer px covers two by two pixels.
    let doubled = noised(
        flat([0.5, 0.5, 0.5, 1.0]),
        [0.4, 0.0, 1.0, 1.0],
        &space(Affine::scale(2.0), 2.0),
    );
    for (x, y) in [(0, 0), (6, 4), (20, 12)] {
        let want = still.get(x, y);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(doubled.get(2 * x + dx, 2 * y + dy), want);
        }
    }
}

#[test]
fn the_plan_reads_its_values_in_order() {
    let plan = noise_plan(
        &[Number(0.25), Number(7.0), Choice(1), Choice(1)],
        &space(Affine::IDENTITY, 4.0),
    );
    assert_eq!(
        plan,
        Noise {
            amount: 0.25,
            color: false,
            clipping: Clipping::Wrap,
            seed: Noise::moment_seed(4.0, 7),
        }
    );
    // The defaults: colour noise, clipped.
    let effect = Effect::new("add-noise", &[("amount", Number(0.1))]).unwrap();
    assert!(effect.reads_time());
}
