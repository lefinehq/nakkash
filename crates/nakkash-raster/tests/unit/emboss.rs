//! Unit tests for `src/emboss.rs`.

use vello_cpu::kurbo::Affine;

use super::*;

fn apply(
    pixels: &mut Pixels,
    relief: f32,
    direction: f32,
    contrast: f32,
    blend: f32,
    transform: Affine,
) {
    let values = [
        ParamValue::Number(relief),
        ParamValue::Number(direction),
        ParamValue::Number(contrast),
        ParamValue::Number(blend),
    ];
    let space = Space {
        transform,
        ..Space::default()
    };
    emboss(pixels, &values, &space);
}

fn approx(a: Pixel, b: Pixel, eps: f32) {
    for c in 0..4 {
        assert!(
            (a[c] - b[c]).abs() <= eps,
            "channel {c}: got {a:?}, expected {b:?} (eps={eps})"
        );
    }
}

#[test]
fn uniform_and_zero_relief_turn_opaque_pixels_mid_grey_and_preserve_alpha() {
    let mut pixels = Pixels::made(6, 6, |i| {
        if i % 2 == 0 {
            [0.4, 0.2, 0.6, 0.8]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    });
    // Zero relief yields mid-grey scaled by existing alpha.
    let mut zero = pixels.clone();
    apply(&mut zero, 0.0, 45.0, 2.0, 0.0, Affine::IDENTITY);
    for (i, p) in zero.data().iter().enumerate() {
        if i % 2 == 0 {
            approx(*p, [0.4, 0.4, 0.4, 0.8], 1e-6);
        } else {
            assert_eq!(*p, [0.0; 4]);
        }
    }

    // Uniform opaque field with non-zero relief also evaluates to mid-grey.
    let mut flat = Pixels::made(8, 8, |_| [0.3, 0.9, 0.1, 1.0]);
    apply(&mut flat, 3.0, 45.0, 1.5, 0.0, Affine::IDENTITY);
    for p in flat.data() {
        approx(*p, [0.5, 0.5, 0.5, 1.0], 1e-6);
    }

    // Transparent pixels stay transparent even when next to opaque ones.
    let mut half_empty = Pixels::made(8, 4, |i| {
        if i % 8 >= 4 {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.0; 4]
        }
    });
    apply(&mut half_empty, 1.0, 90.0, 1.0, 0.0, Affine::IDENTITY);
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(half_empty.get(x, y), [0.0; 4]);
        }
    }
    let _ = &mut pixels;
}

#[test]
fn blend_mixes_back_the_original_pixels() {
    let orig = Pixels::made(8, 4, |i| {
        if i % 8 >= 4 {
            [0.8, 0.2, 0.4, 1.0]
        } else {
            [0.2, 0.2, 0.2, 1.0]
        }
    });

    let mut full_blend = orig.clone();
    apply(&mut full_blend, 1.0, 90.0, 1.5, 1.0, Affine::IDENTITY);
    assert_eq!(full_blend.data(), orig.data());

    let mut unblended = orig.clone();
    apply(&mut unblended, 1.0, 90.0, 1.5, 0.0, Affine::IDENTITY);

    let mut half_blend = orig.clone();
    apply(&mut half_blend, 1.0, 90.0, 1.5, 0.5, Affine::IDENTITY);
    for ((got, a), b) in half_blend
        .data()
        .iter()
        .zip(unblended.data())
        .zip(orig.data())
    {
        let want = std::array::from_fn(|c| 0.5 * a[c] + 0.5 * b[c]);
        approx(*got, want, 1e-6);
    }
}

#[test]
fn directional_step_highlights_facing_side_and_scales_with_contrast() {
    // Vertical step at y = 5: top (y < 5) is black [0,0,0,1], bottom (y >= 5) is white [1,1,1,1].
    // With direction = 0 (up: offset (0, -1)): pos is above (darker), neg is below (brighter).
    // At y = 5 (white side facing up toward black): pos = 0, neg = 1 -> pos - neg = -1 -> dark!
    // Wait: with direction = 180 (down: offset (0, +1)): pos is below (1), neg is above (0) -> bright!
    let make_vstep = || {
        Pixels::made(6, 10, |i| {
            if i / 6 >= 5 {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.0, 0.0, 0.0, 1.0]
            }
        })
    };

    let mut up = make_vstep();
    apply(&mut up, 1.0, 0.0, 0.4, 0.0, Affine::IDENTITY);
    // At y=4: pos=(4-1=3 -> 0), neg=(4+1=5 -> 1) -> e = 0.5 + 0.4*(0 - 1) = 0.1.
    approx(up.get(3, 4), [0.1, 0.1, 0.1, 1.0], 1e-6);
    // At y=5: pos=(5-1=4 -> 0), neg=(5+1=6 -> 1) -> e = 0.1.
    approx(up.get(3, 5), [0.1, 0.1, 0.1, 1.0], 1e-6);

    let mut down = make_vstep();
    apply(&mut down, 1.0, 180.0, 0.4, 0.0, Affine::IDENTITY);
    approx(down.get(3, 4), [0.9, 0.9, 0.9, 1.0], 1e-6);
    approx(down.get(3, 5), [0.9, 0.9, 0.9, 1.0], 1e-6);

    // Horizontal step at x = 6 (left = 0.2, right = 0.8), direction = 90 (right), relief = 2:
    // Band spans x = 4..=7, pixels x = 3 and x = 8 remain mid-grey 0.5.
    let mut hstep = Pixels::made(12, 4, |i| {
        if i % 12 >= 6 {
            [0.8, 0.8, 0.8, 1.0]
        } else {
            [0.2, 0.2, 0.2, 1.0]
        }
    });
    apply(&mut hstep, 2.0, 90.0, 0.5, 0.0, Affine::IDENTITY);
    approx(hstep.get(3, 2), [0.5, 0.5, 0.5, 1.0], 1e-6);
    approx(hstep.get(4, 2), [0.8, 0.8, 0.8, 1.0], 1e-6);
    approx(hstep.get(7, 2), [0.8, 0.8, 0.8, 1.0], 1e-6);
    approx(hstep.get(8, 2), [0.5, 0.5, 0.5, 1.0], 1e-6);
}

#[test]
fn emboss_operates_independently_per_channel_and_respects_transform() {
    // Left half red [1, 0, 0, 1], right half blue [0, 0, 1, 1] -> R drops, B rises across x = 4.
    let mut split = Pixels::made(8, 4, |i| {
        if i % 8 < 4 {
            [1.0, 0.0, 0.0, 1.0]
        } else {
            [0.0, 0.0, 1.0, 1.0]
        }
    });
    apply(&mut split, 1.0, 90.0, 0.25, 0.0, Affine::IDENTITY);
    // At boundary x = 4: pos(x=5) - neg(x=3) = [-1, 0, +1] -> [0.25, 0.5, 0.75, 1.0].
    approx(split.get(4, 2), [0.25, 0.5, 0.75, 1.0], 1e-6);

    // Mirrored X scale flips a 90° rightward sample vector to point left.
    let mut mirrored = Pixels::made(8, 4, |i| {
        if i % 8 < 4 {
            [1.0, 0.0, 0.0, 1.0]
        } else {
            [0.0, 0.0, 1.0, 1.0]
        }
    });
    apply(
        &mut mirrored,
        1.0,
        90.0,
        0.25,
        0.0,
        Affine::scale_non_uniform(-1.0, 1.0),
    );
    approx(mirrored.get(4, 2), [0.75, 0.5, 0.25, 1.0], 1e-6);

    // Scale 2x stretches relief=1 to 2 grid px, widening band to x = 2..=5.
    let mut scaled = Pixels::made(10, 4, |i| {
        if i % 10 < 5 {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        }
    });
    apply(&mut scaled, 1.0, 90.0, 0.3, 0.0, Affine::scale(2.0));
    approx(scaled.get(3, 2), [0.8, 0.8, 0.8, 1.0], 1e-6);
    approx(scaled.get(2, 2), [0.5, 0.5, 0.5, 1.0], 1e-6);
}
