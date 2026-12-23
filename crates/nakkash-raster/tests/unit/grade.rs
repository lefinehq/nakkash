//! Unit tests for `src/grade.rs`: each control against the numbers published
//! for renders of the original, the rest that changes no bit, alpha and
//! values that are no numbers.
//!
//! The published numbers are of two sorts ([D375]). Some are colours of a
//! chart read off a render. The rest are, for one control at a time, the mean
//! and the greatest difference in 8-bit codes between the original's render
//! of a test ramp and a simpler grade's. The ramp and that grade's scales are
//! published; [`simpler`] is its arithmetic, recovered from its description,
//! and it returns the published numbers to the digit for every control whose
//! own model is exact. So a control here is right when the simpler grade
//! lies as far from it as it lay from the original.
//!
//! [D375]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md

use rstest::rstest;

use super::*;
use crate::effect::Effect;

const NAMES: [&str; 10] = [
    "exposure",
    "temperature",
    "magenta",
    "contrast",
    "highlights",
    "shadows",
    "whites",
    "blacks",
    "saturation",
    "vibrance",
];

/// The values of a grade with `controls` off their rest.
fn values(controls: &[(&str, f32)]) -> Vec<ParamValue> {
    let mut values = [0.0; 10];
    values[8] = 1.0;
    for (name, value) in controls {
        let at = NAMES.iter().position(|n| n == name).expect("a control");
        values[at] = *value;
    }
    values.map(ParamValue::Number).to_vec()
}

fn plan(controls: &[(&str, f32)]) -> Grade {
    grade_plan(&values(controls), &Space::default())
}

/// An 8-bit colour graded, in 8-bit codes.
fn graded(plan: &Grade, codes: [f32; 3]) -> [f32; 3] {
    plan.level(codes.map(|c| c / 255.0)).map(|c| c * 255.0)
}

/// A colour of a hue in turns, a saturation and a value, in whole codes.
fn hsv(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + hue * 6.0) % 6.0;
        let c = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
        (c * 255.0).round() / 255.0
    })
}

/// The published ramp, a pixel of each column of its four bands: greys, pure
/// hues, pastel hues, and an orange from grey to pure.
fn ramp() -> Vec<[f32; 3]> {
    let columns = 1920;
    let share = |x: usize| x as f32 / columns as f32;
    (0..columns)
        .map(|x| [(x * 256 / columns) as f32 / 255.0; 3])
        .chain((0..columns).map(|x| hsv(share(x), 1.0, 1.0)))
        .chain((0..columns).map(|x| hsv(share(x), 0.5, 0.75)))
        .chain((0..columns).map(|x| hsv(30.0 / 360.0, x as f32 / (columns - 1) as f32, 0.9)))
        .collect()
}

/// The simpler grade the original was compared with: `control` at the value
/// the original's `value` was matched by.
fn simpler(control: &str, value: f32, c: [f32; 3]) -> [f32; 3] {
    let y = luminance(c);
    let smooth = |from: f32, to: f32| {
        let t = ((y - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let window = |share: f32, by: f32| c.map(|x| x + 0.25 * by * share);
    let gains = |stops: [f32; 3]| std::array::from_fn(|i| c[i] * stops[i].exp2());
    let from_grey = |k: f32| c.map(|x| y + (x - y) * k);
    match control {
        "exposure" => gains([value / 2.6; 3]),
        "temperature" => {
            let t = value / 1.16;
            gains([t / 2.0, 0.0, -t / 2.0])
        }
        "magenta" => gains([value / 4.0, -value / 2.0, value / 4.0]),
        "contrast" => c.map(|x| (x - 0.5) * (value / 3.6).exp2() + 0.5),
        "highlights" => window(smooth(0.5, 1.0), value / 2.4),
        "shadows" => window(1.0 - smooth(0.0, 0.5), value / 5.1),
        "whites" => window(smooth(0.75, 1.0), value / 0.54),
        "blacks" => window(1.0 - smooth(0.0, 0.25), value / 1.24),
        "saturation" => from_grey(1.0 + (value - 1.0) / 1.1),
        "vibrance" => from_grey(1.0 + value / 1.67 * (1.0 - (most(c) - least(c)))),
        other => panic!("no control {other}"),
    }
}

/// The mean and the greatest published difference, and how far from the mean
/// this grade may lie: 0.1 where the control's model is exact, more where it
/// is a curve fitted to these numbers. The greatest is within 2 codes.
#[rstest]
#[case("exposure", -0.5, 1.4, 3.0, 0.1)]
#[case("exposure", 0.5, 5.7, 32.0, 1.7)]
#[case("temperature", -1.0, 1.7, 5.0, 0.1)]
#[case("temperature", 1.0, 6.9, 19.0, 0.1)]
#[case("magenta", -1.0, 22.7, 59.0, 0.1)]
#[case("magenta", 1.0, 11.6, 34.0, 0.1)]
#[case("contrast", -0.5, 4.0, 12.0, 0.2)]
#[case("contrast", 0.5, 2.3, 12.0, 0.2)]
#[case("highlights", -0.5, 6.2, 21.0, 0.4)]
#[case("highlights", 0.5, 6.1, 19.0, 0.2)]
#[case("shadows", -0.5, 6.7, 20.0, 0.1)]
#[case("shadows", 0.5, 6.8, 22.0, 0.1)]
#[case("whites", -0.5, 16.5, 34.0, 0.1)]
#[case("whites", 0.5, 14.9, 47.0, 0.1)]
#[case("blacks", -0.5, 2.6, 37.0, 0.1)]
#[case("blacks", 0.5, 5.2, 37.0, 0.1)]
#[case("saturation", 0.5, 13.3, 83.0, 0.1)]
#[case("saturation", 1.5, 5.0, 61.0, 0.2)]
#[case("vibrance", -0.5, 20.1, 118.0, 0.1)]
fn each_control_lies_as_far_from_the_simpler_grade_as_was_published(
    #[case] control: &str,
    #[case] value: f32,
    #[case] mean: f32,
    #[case] most_: f32,
    #[case] tolerance: f32,
) {
    let plan = plan(&[(control, value)]);
    let codes = |c: [f32; 3]| c.map(|x| (hold(x) * 255.0).round());
    let differences: Vec<f32> = ramp()
        .into_iter()
        .flat_map(|c| {
            let (here, there) = (codes(plan.level(c)), codes(simpler(control, value, c)));
            std::array::from_fn::<f32, 3, _>(|i| (here[i] - there[i]).abs())
        })
        .collect();
    let average = differences.iter().sum::<f32>() / differences.len() as f32;
    let greatest = differences.iter().copied().fold(0.0, f32::max);
    assert!(
        (average - mean).abs() <= tolerance && (greatest - most_).abs() <= 2.0,
        "{control} {value}: {average:.2} and {greatest}, published {mean} and {most_}"
    );
}

/// A vibrance above 0 is the simpler grade itself, which the published
/// numbers put 2.0 codes from the original on the mean and 15 at most.
#[test]
fn vibrance_above_rest_is_the_measured_simpler_grade() {
    let plan = plan(&[("vibrance", 0.5)]);
    for c in ramp() {
        let (here, there) = (plan.level(c), simpler("vibrance", 0.5, c));
        for i in 0..3 {
            assert!((here[i] - hold(there[i])).abs() * 255.0 < 0.5, "{c:?}");
        }
    }
}

/// The means of a chart of six even fields read off renders of the
/// original, exposed by half a stop and graded by nine controls at once.
#[rstest]
#[case(&[("exposure", 0.5)], [130.17, 139.98, 131.06], 0.5)]
#[case(
    &[
        ("temperature", 0.3), ("magenta", -0.15), ("exposure", 0.5), ("contrast", 0.3),
        ("highlights", -0.25), ("shadows", 0.25), ("whites", 0.15), ("blacks", -0.15),
        ("saturation", 1.3),
    ],
    [131.68, 144.3, 104.58],
    1.3
)]
fn a_chart_comes_out_as_it_was_rendered(
    #[case] controls: &[(&str, f32)],
    #[case] rendered: [f32; 3],
    #[case] tolerance: f32,
) {
    let chart = [
        [40.0, 40.0, 40.0],
        [60.0, 150.0, 220.0],
        [90.0, 190.0, 90.0],
        [120.0, 120.0, 120.0],
        [200.0, 70.0, 50.0],
        [200.0, 200.0, 200.0],
    ];
    let plan = plan(controls);
    for (i, rendered) in rendered.into_iter().enumerate() {
        let mean = chart.iter().map(|c| graded(&plan, *c)[i]).sum::<f32>() / 6.0;
        assert!(
            (mean - rendered).abs() <= tolerance,
            "channel {i}: {mean}, rendered {rendered}"
        );
    }
}

#[test]
fn greys_and_pure_colours_come_out_as_they_were_rendered() {
    // Two stops over a grey of 92 and one of 163, read as 144 and 218.5.
    let two_stops = plan(&[("exposure", 2.0)]);
    assert!((graded(&two_stops, [92.0; 3])[0] - 144.0).abs() < 4.5);
    assert!((graded(&two_stops, [163.0; 3])[0] - 218.5).abs() < 2.0);
    // Red without saturation is the grey of its luminance, 134.
    let grey = graded(&plan(&[("saturation", 0.0)]), [255.0, 0.0, 0.0]);
    assert!(grey.iter().all(|c| (c - 134.0).abs() < 0.5), "{grey:?}");
    // An exposure leaves a colour with a channel at white as it is.
    let bright = graded(&two_stops, [255.0, 128.0, 20.0]);
    assert!((bright[1] - 128.0).abs() < 0.01 && (bright[2] - 20.0).abs() < 0.01);
}

#[test]
fn a_grade_at_rest_changes_no_bit() {
    let mut pixels = Pixels::transparent(4, 1);
    let given = [
        [0.1, 0.2, 0.3, 0.7],
        [f32::NAN, 0.5, 2.0, 1.0],
        [-0.25, 0.0, 1e-20, 1e-3],
        [0.3, 0.3, 0.3, 0.0],
    ];
    pixels.data_mut().copy_from_slice(&given);
    grade(&mut pixels, &values(&[]), &Space::default());
    let bits = |p: &[f32; 4]| p.map(f32::to_bits);
    assert!(pixels.data().iter().map(bits).eq(given.iter().map(bits)));
    let effect = Effect::new("grade", &[]).unwrap();
    assert_eq!(effect.values(), values(&[]));
}

#[test]
fn alpha_is_kept_and_colour_is_graded_straight() {
    let controls = values(&[("exposure", -1.0), ("contrast", 0.4), ("saturation", 1.6)]);
    let straight = [0.8, 0.4, 0.2];
    let mut pixels = Pixels::transparent(3, 1);
    for (pixel, alpha) in pixels.data_mut().iter_mut().zip([1.0, 0.25, 0.0]) {
        *pixel = [
            straight[0] * alpha,
            straight[1] * alpha,
            straight[2] * alpha,
            alpha,
        ];
    }
    grade(&mut pixels, &controls, &Space::default());
    let [opaque, thin, clear] = [pixels.data()[0], pixels.data()[1], pixels.data()[2]];
    assert_eq!((opaque[3], thin[3], clear), (1.0, 0.25, [0.0; 4]));
    for i in 0..3 {
        assert!((thin[i] / 0.25 - opaque[i]).abs() < 1e-6);
    }
}

/// Every value a control takes, on colours in and out of range, gives a
/// number from 0 to 1.
#[test]
fn what_is_no_number_comes_out_as_one() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0,
        0.0,
        0.5,
        9.0,
    ];
    let spec = Effect::new("grade", &[]).unwrap().spec();
    for param in spec.params {
        let (low, high) = param.range.unwrap();
        for value in [low, high, (low + high) / 2.0 + 0.1] {
            let plan = plan(&[(param.name, value)]);
            for r in odd {
                for g in odd {
                    let out = plan.level([r, g, 0.25]);
                    assert!(
                        out.iter().all(|c| (0.0..=1.0).contains(c)),
                        "{} {value} of {r} {g}: {out:?}",
                        param.name
                    );
                }
            }
        }
    }
    let mut pixels = Pixels::transparent(1, 1);
    pixels.data_mut()[0] = [0.5, 0.5, 0.5, f32::NAN];
    grade(
        &mut pixels,
        &values(&[("exposure", 1.0)]),
        &Space::default(),
    );
    assert_eq!(pixels.data()[0][..3], [0.5; 3]);
}

/// Greys keep their order under every tone control over its whole range.
#[test]
fn a_brighter_grey_stays_the_brighter() {
    for name in [
        "exposure",
        "contrast",
        "highlights",
        "shadows",
        "whites",
        "blacks",
    ] {
        let (low, high) = Effect::new("grade", &[])
            .unwrap()
            .spec()
            .params
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| p.range)
            .unwrap();
        for step in 0..=20 {
            let value = low + (high - low) * step as f32 / 20.0;
            let plan = plan(&[(name, value)]);
            let mut last = 0.0;
            for code in 0..=255 {
                let [c, ..] = graded(&plan, [code as f32; 3]);
                assert!(
                    c >= last - 0.02,
                    "{name} {value} at {code}: {c} after {last}"
                );
                last = c;
            }
        }
    }
}
