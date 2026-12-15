//! Unit tests for `src/grain.rs`.

use vello_cpu::kurbo::Affine;

use super::*;

/// The layer's own coordinates are the grid's, at `time` seconds.
fn at(time: f64) -> Space {
    Space {
        transform: Affine::IDENTITY,
        bounds: None,
        input: None,
        time,
        sound: None,
        outline: None,
        outlines: Vec::new(),
        totals: Vec::new(),
        original: None,
    }
}

/// `grain`'s values, in registry order.
struct Values {
    amount: f32,
    size: f32,
    softness: f32,
    chroma: f32,
    shadows: f32,
    highlights: f32,
    rate: f32,
    seed: f32,
}

impl Default for Values {
    fn default() -> Values {
        Values {
            amount: 0.05,
            size: 1.0,
            softness: 0.0,
            chroma: 0.0,
            shadows: 1.0,
            highlights: 1.0,
            rate: 0.0,
            seed: 0.0,
        }
    }
}

impl Values {
    fn params(&self) -> Vec<ParamValue> {
        [
            self.amount,
            self.size,
            self.softness,
            self.chroma,
            self.shadows,
            self.highlights,
            self.rate,
            self.seed,
        ]
        .map(ParamValue::Number)
        .to_vec()
    }
}

/// A `size` square opaque grey layer of straight `level`.
fn grey(size: u16, level: f32) -> Pixels {
    let mut pixels = Pixels::transparent(size, size);
    pixels.data_mut().fill([level, level, level, 1.0]);
    pixels
}

/// `layer` with grain of `values` at `space`.
fn grained(mut layer: Pixels, values: &Values, space: &Space) -> Pixels {
    grain(&mut layer, &values.params(), space);
    layer
}

/// The mean and standard deviation of channel `c` over every pixel.
fn moments(pixels: &Pixels, c: usize) -> (f64, f64) {
    let values: Vec<f64> = pixels.data().iter().map(|p| f64::from(p[c])).collect();
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    (mean, variance.sqrt())
}

#[test]
fn no_amount_changes_nothing() {
    let layer = grey(16, 0.4);
    let values = Values {
        amount: 0.0,
        ..Values::default()
    };
    assert_eq!(grained(layer.clone(), &values, &at(0.0)), layer);
}

#[test]
fn grain_keeps_alpha_and_leaves_clear_pixels_clear() {
    let mut layer = Pixels::transparent(8, 8);
    layer.data_mut()[9] = [0.25, 0.25, 0.25, 0.5];
    let out = grained(layer, &Values::default(), &at(0.0));
    for (i, p) in out.data().iter().enumerate() {
        match i {
            9 => assert_eq!(p[3], 0.5),
            _ => assert_eq!(*p, [0.0; 4]),
        }
    }
}

#[test]
fn the_grain_of_a_mid_grey_has_the_amount_as_its_deviation() {
    let out = grained(grey(256, 0.5), &Values::default(), &at(0.0));
    let (mean, deviation) = moments(&out, 0);
    assert!((mean - 0.5).abs() < 0.002, "mean {mean}");
    assert!(
        (deviation / 0.05 - 1.0).abs() < 0.03,
        "deviation {deviation}"
    );
}

#[test]
fn without_chroma_the_three_channels_move_together() {
    let out = grained(grey(32, 0.5), &Values::default(), &at(0.0));
    for p in out.data() {
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
    }
}

#[test]
fn with_full_chroma_each_channel_has_its_own_grain_at_the_same_deviation() {
    let values = Values {
        chroma: 1.0,
        ..Values::default()
    };
    let out = grained(grey(256, 0.5), &values, &at(0.0));
    let differ = out.data().iter().filter(|p| p[0] != p[1]).count();
    assert!(differ > out.data().len() * 9 / 10);
    for c in 0..3 {
        let (_, deviation) = moments(&out, c);
        assert!(
            (deviation / 0.05 - 1.0).abs() < 0.03,
            "channel {c}: {deviation}"
        );
    }
}

#[test]
fn half_chroma_keeps_the_amount_as_the_deviation() {
    let values = Values {
        chroma: 0.5,
        ..Values::default()
    };
    let out = grained(grey(256, 0.5), &values, &at(0.0));
    let (_, deviation) = moments(&out, 1);
    assert!(
        (deviation / 0.05 - 1.0).abs() < 0.03,
        "deviation {deviation}"
    );
}

#[rstest::rstest]
// Luma 0.1 is a fifth of the way from black to mid grey; 0.9 four fifths
// of the way from mid grey to white.
#[case(0.1, 0.5, 1.0, 0.6)]
#[case(0.9, 1.0, 0.25, 0.4)]
#[case(0.5, 0.0, 0.0, 1.0)]
fn shadows_and_highlights_scale_the_grain_by_luma(
    #[case] level: f32,
    #[case] shadows: f32,
    #[case] highlights: f32,
    #[case] share: f64,
) {
    let values = Values {
        amount: 0.02,
        shadows,
        highlights,
        ..Values::default()
    };
    let out = grained(grey(256, level), &values, &at(0.0));
    let (_, deviation) = moments(&out, 0);
    let want = 0.02 * share;
    assert!(
        (deviation / want - 1.0).abs() < 0.04,
        "{deviation} is not {want}"
    );
}

#[test]
fn the_same_seed_and_step_give_the_same_grain_and_others_another() {
    let layer = grey(32, 0.5);
    let base = grained(layer.clone(), &Values::default(), &at(0.0));
    assert_eq!(grained(layer.clone(), &Values::default(), &at(0.0)), base);
    let reseeded = Values {
        seed: 7.0,
        ..Values::default()
    };
    assert_ne!(grained(layer, &reseeded, &at(0.0)), base);
}

#[test]
fn a_still_grain_is_the_same_at_every_time() {
    let layer = grey(32, 0.5);
    let still = grained(layer.clone(), &Values::default(), &at(0.0));
    assert_eq!(grained(layer, &Values::default(), &at(12.5)), still);
}

#[test]
fn a_changing_grain_changes_on_whole_steps_of_its_rate() {
    let layer = grey(32, 0.5);
    let values = Values {
        rate: 24.0,
        ..Values::default()
    };
    let first = grained(layer.clone(), &values, &at(0.0));
    // Halfway through the first step: the same grain.
    assert_eq!(grained(layer.clone(), &values, &at(0.5 / 24.0)), first);
    // The next frame at 24 fps, whose time rounding may leave a hair
    // short of 1/24: the next step.
    let second = grained(layer.clone(), &values, &at(1.0 / 24.0));
    assert_ne!(second, first);
    let frame = 3.0_f64 * (1.0 / 24.0);
    assert_eq!(
        grain_plan(&values.params(), &at(frame)).step,
        3,
        "frame 3 at {frame}"
    );
}

#[test]
fn grain_says_it_reads_its_layers_time() {
    // A layer's frames are known to repeat only when no effect on it reads
    // its time; a grain that changes must not be taken for a still one.
    assert!(crate::effect::READS_TIME.contains(&"grain"));
}

#[test]
fn a_cell_of_size_four_covers_four_by_four_pixels() {
    let values = Values {
        size: 4.0,
        ..Values::default()
    };
    let out = grained(grey(16, 0.5), &values, &at(0.0));
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(out.get(x, y), out.get(0, 0));
        }
    }
    assert_ne!(out.get(4, 0), out.get(0, 0));
    assert_ne!(out.get(0, 4), out.get(0, 0));
}

#[test]
fn cells_follow_the_layer_through_its_transform() {
    // Scaled 2×, a cell of 1 layer px covers 2 × 2 px of the grid.
    let space = Space {
        transform: Affine::scale(2.0),
        ..at(0.0)
    };
    let out = grained(grey(16, 0.5), &Values::default(), &space);
    assert_eq!(out.get(1, 1), out.get(0, 0));
    assert_ne!(out.get(2, 0), out.get(0, 0));
}

#[test]
fn softness_blurs_the_grain_so_neighbours_agree() {
    let values = Values {
        softness: 1.5,
        ..Values::default()
    };
    let out = grained(grey(128, 0.5), &values, &at(0.0));
    let (mean, deviation) = moments(&out, 0);
    assert!(deviation < 0.05 * 0.5, "softened deviation {deviation}");
    // Neighbours along a row correlate strongly.
    let width = usize::from(out.width());
    let data = out.data();
    let (mut together, mut apart) = (0.0, 0.0);
    for (i, p) in data.iter().enumerate() {
        if i % width + 1 < width {
            let (a, b) = (f64::from(p[0]) - mean, f64::from(data[i + 1][0]) - mean);
            together += a * b;
            apart += a * a;
        }
    }
    assert!(together / apart > 0.5, "correlation {}", together / apart);
}

#[test]
fn a_pixels_grain_does_not_depend_on_the_grid_it_is_drawn_on() {
    // The same layer point on a 64 px grid and on a 24 px grid whose
    // origin lies 20 px into the layer: the same soft grain, blur and all.
    let values = Values {
        softness: 2.0,
        ..Values::default()
    };
    let whole = grained(grey(64, 0.5), &values, &at(0.0));
    let space = Space {
        transform: Affine::translate((-20.0, -20.0)),
        ..at(0.0)
    };
    let part = grained(grey(24, 0.5), &values, &space);
    for y in 0..24 {
        for x in 0..24 {
            let (got, want) = (part.get(x, y)[0], whole.get(x + 20, y + 20)[0]);
            assert!((got - want).abs() < 1e-5, "at {x},{y}: {got} is not {want}");
        }
    }
}

#[test]
fn the_response_runs_straight_through_mid_grey() {
    let plan = Grain {
        shadows: 0.2,
        highlights: 0.6,
        ..grain_plan(&Values::default().params(), &at(0.0))
    };
    assert_eq!(plan.response(0.0), 0.2);
    assert_eq!(plan.response(0.25), 0.6);
    assert_eq!(plan.response(0.5), 1.0);
    assert_eq!(plan.response(1.0), 0.6);
    assert_eq!(plan.response(-1.0), 0.2);
}
