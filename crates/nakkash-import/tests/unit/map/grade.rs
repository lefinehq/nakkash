//! Unit tests for `src/map/grade.rs`: what a colour panel's effect becomes,
//! and what of it is reported, each part by its own name.

use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::json;

use super::*;
use crate::map::{Import, Options};
use crate::model::{Ease, Interpolation, LayerKind};
use crate::test_support::build::{comp, layer, project};

/// A parameter of the effect holding `value`.
fn param(id: u32, value: Value) -> Property {
    Property::new(format!("{EFFECT}-{id:04}"), Stream::Static(value))
}

fn n(id: u32, value: f64) -> Property {
    param(id, Value::Number(value))
}

/// A shape layer under `effects`, imported.
fn imported_effects(effects: Vec<Child>) -> Import {
    let rect = Group::new("ADBE Vector Shape - Rect", vec![]);
    let vectors = Group::new("ADBE Root Vectors Group", vec![Child::Group(rect)]);
    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    shape.properties.children = vec![
        Child::Group(vectors),
        Child::Group(Group::new("ADBE Effect Parade", effects)),
    ];
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
    crate::map::import(&project, &options).expect("imports")
}

/// A layer under the effect with `properties`, imported.
fn import(properties: Vec<Property>) -> Import {
    let children = properties.into_iter().map(Child::Property).collect();
    imported_effects(vec![Child::Group(Group::new(EFFECT, children))])
}

/// The layer's effects, and what the report says of them.
fn drawn(properties: Vec<Property>) -> (Json, Vec<String>) {
    let import = import(properties);
    let what = import.mapping.unsupported.iter();
    (
        import.json["layers"][0]["fx"].clone(),
        what.map(|finding| finding.what.clone()).collect(),
    )
}

fn bytes(numbers: &[f64]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// Curves with `points` each, as the effect keeps them.
fn curves(points: &[&[[f64; 2]]]) -> Vec<u8> {
    points
        .iter()
        .flat_map(|points| {
            let mut curve = 0_u32.to_le_bytes().to_vec();
            curve.extend((points.len() as u32).to_le_bytes());
            curve.extend(bytes(points.as_flattened()));
            curve.resize(CURVE, 0);
            curve
        })
        .collect()
}

/// The parameter of the curves of levels: those of `luma` and of `green`,
/// and straight ones for red and blue.
fn levels(luma: &[[f64; 2]], green: &[[f64; 2]]) -> Property {
    param(39, Value::Data(curves(&[luma, &[], green, &[]])))
}

/// The effect as a project keeps it untouched: every control it has at rest.
fn at_rest() -> Vec<Property> {
    let straight: &[[f64; 2]] = &[[0.0, 0.0], [1.0, 1.0]];
    let sections = [3, 23, 37, 46, 50, 68].map(|id| n(id, 1.0));
    let zeros = [
        7, 8, 11, 12, 13, 14, 15, 16, 28, 29, 30, 33, 51, 53, 62, 64, 74, 76, 81, 82, 86, 87, 88,
        89,
    ]
    .map(|id| n(id, 0.0));
    let hundreds = [20, 26, 31, 63, 65, 66, 90].map(|id| n(id, 100.0));
    let halves = [52, 54].map(|id| n(id, 50.0));
    let menus = [5, 25, 75].map(|id| n(id, 1.0));
    let paths = [4, 24, 60, 98, 100].map(|id| param(id, Value::Data(vec![0xfe, 0xfe])));
    let data = [
        (32, bytes(&[0.0; 4])),
        (39, curves(&[straight; 4])),
        (42, curves(&[&[]])),
        (47, bytes(&[0.0, 0.5, 0.0].repeat(4))),
        (85, bytes(&[0.0, 0.5, 0.0].repeat(8))),
        (106, curves(&[&[]])),
        (108, curves(&[&[]])),
        (110, curves(&[&[]])),
        (112, curves(&[&[]])),
    ]
    .map(|(id, data)| param(id, Value::Data(data)));
    let mut all: Vec<Property> = sections.into_iter().collect();
    all.extend(zeros);
    all.extend(hundreds);
    all.extend(halves);
    all.extend(menus);
    all.extend(paths);
    all.extend(data);
    all
}

/// The effect at rest but for `changes`.
fn with(changes: Vec<Property>) -> Vec<Property> {
    let mut all = at_rest();
    for change in changes {
        match all.iter_mut().find(|p| p.match_name == change.match_name) {
            Some(property) => *property = change,
            None => all.push(change),
        }
    }
    all
}

#[test]
fn an_effect_at_rest_draws_nothing_and_reports_nothing() {
    let (fx, what) = drawn(at_rest());
    assert_eq!((fx, what), (Json::Null, vec![]));
}

#[test]
fn the_basic_controls_become_one_grade_with_nothing_left_to_report() {
    let (fx, what) = drawn(with(vec![
        n(7, 30.0),
        n(8, -15.0),
        n(11, 0.5),
        n(12, 30.0),
        n(13, -25.0),
        n(14, 25.0),
        n(15, 15.0),
        n(16, -15.0),
        n(20, 130.0),
        n(30, 40.0),
    ]));
    assert_eq!(
        fx,
        json!([{
            "grade": 0.5, "temperature": 0.3, "magenta": -0.15, "contrast": 0.3,
            "highlights": -0.25, "shadows": 0.25, "whites": 0.15, "blacks": -0.15,
            "saturation": 1.3, "vibrance": 0.4
        }])
    );
    assert_eq!(what, Vec::<String>::new());
}

#[test]
fn only_what_is_off_rest_is_written() {
    let (fx, _) = drawn(with(vec![n(12, -20.0)]));
    assert_eq!(fx, json!([{"grade": 0, "contrast": -0.2}]));
}

#[test]
fn a_second_saturation_grades_a_second_time() {
    let (fx, what) = drawn(with(vec![n(11, 1.0), n(30, -30.0), n(31, 168.0)]));
    assert_eq!(
        fx,
        json!([{"grade": 1}, {"grade": 0, "vibrance": -0.3, "saturation": 1.68}])
    );
    assert_eq!(what, Vec::<String>::new());
}

#[test]
fn a_vignette_follows_the_layer_s_box() {
    let (fx, what) = drawn(with(vec![
        n(51, -2.0),
        n(52, 40.0),
        n(53, 25.0),
        n(54, 60.0),
    ]));
    assert_eq!(
        fx,
        json!([{
            "vignette": 0.444, "falloff": "frame",
            "midpoint": 0.4, "roundness": 0.25, "feather": 0.6
        }])
    );
    assert_eq!(what, Vec::<String>::new());
}

#[test]
fn a_curve_of_one_channel_lies_between_the_grade_and_the_vignette() {
    let green = levels(&[], &[[0.0, 0.25], [0.5, 0.5], [0.75, 1.0]]);
    let (fx, what) = drawn(with(vec![green, n(11, 1.0), n(51, -1.0)]));
    assert_eq!(what, Vec::<String>::new());
    let fx = fx.as_array().expect("effects").clone();
    let kinds: Vec<_> = fx
        .iter()
        .filter_map(|item| item.as_object()?.keys().next().cloned())
        .collect();
    assert_eq!(fx.len(), 3, "{kinds:?}");
    assert!(fx[0].get("grade").is_some() && fx[2].get("vignette").is_some());
    assert_eq!(
        fx[1],
        json!({"curves": "M 0,0 L 1,1", "green": "M 0,0.25 L 0.5,0.5 L 0.75,1"})
    );
}

#[test]
fn a_section_switched_off_draws_and_reports_nothing() {
    let changes = |on: f64| {
        with(vec![
            n(3, on),
            n(23, on),
            n(37, on),
            n(46, on),
            n(50, on),
            n(68, on),
            n(11, 1.0),
            n(28, 30.0),
            n(51, -1.0),
            n(86, 20.0),
            param(47, Value::Data(bytes(&[0.0, 0.5, 0.2].repeat(4)))),
            param(42, Value::Data(curves(&[&[[0.2, 0.3]]]))),
        ])
    };
    assert_eq!(drawn(changes(0.0)), (Json::Null, vec![]));
    let (fx, what) = drawn(changes(1.0));
    assert_eq!(fx.as_array().map(Vec::len), Some(2));
    assert_eq!(what.len(), 4, "{what:?}");
}

#[rstest]
#[case::an_input_table(n(5, 3.0), "an input colour table (LUT)")]
#[case::a_look(n(25, 50.0), "a look, a colour table (LUT) by its number or file")]
#[case::a_look_file(
    param(24, Value::Data(b"a\0b\0".to_vec())),
    "a look, a colour table (LUT) by its number or file"
)]
#[case::film(n(28, 30.0), "faded film")]
#[case::sharpening(n(29, -48.0), "sharpening in a colour effect")]
#[case::a_tint(
    param(32, Value::Data(bytes(&[295.7, 0.15, 0.0, 0.0]))),
    "a tint of the shadows and the highlights apart"
)]
#[case::a_luma_curve(levels(&[[0.0, 0.0], [0.7, 0.8], [1.0, 1.0]], &[]), "a curve of luma")]
#[case::a_curve_that_ends_short(
    levels(&[], &[[0.0, 0.0], [0.7, 0.8]]),
    "curves of red, green or blue the import does not read"
)]
#[case::a_curve_that_runs_back(
    levels(&[], &[[0.0, 0.0], [0.7, 0.8], [0.6, 0.9], [1.0, 1.0]]),
    "curves of red, green or blue the import does not read"
)]
#[case::a_hue_curve(
    param(106, Value::Data(curves(&[&[[0.77, -0.03], [0.92, -0.14]]]))),
    "a curve of hue by hue"
)]
#[case::wheels(
    param(47, Value::Data(bytes(&[0.0, 0.4, 0.0].repeat(4)))),
    "colour wheels of shadows, midtones and highlights"
)]
#[case::a_range_of_colour(
    n(90, 80.0),
    "a correction of one range of colour, picked by hue, saturation and luma"
)]
#[case::high_dynamic_range(n(62, 1.0), "controls of high dynamic range")]
// Data the import cannot tell is at rest is not passed over.
#[case::data_laid_out_otherwise(
    param(47, Value::Data(vec![0; 20])),
    "colour wheels of shadows, midtones and highlights"
)]
fn each_part_the_scene_does_not_draw_is_reported_alone(
    #[case] change: Property,
    #[case] name: &str,
) {
    let (fx, what) = drawn(with(vec![change]));
    assert_eq!((fx, what), (Json::Null, vec![name.to_owned()]));
}

#[test]
fn a_look_at_no_intensity_is_none() {
    let (_, what) = drawn(with(vec![n(25, 50.0), n(26, 0.0)]));
    assert_eq!(what, Vec::<String>::new());
}

#[test]
fn a_range_of_colour_picked_and_left_alone_is_none() {
    let picked = param(73, Value::Data(vec![1; 40]));
    let (_, what) = drawn(with(vec![picked, n(75, 3.0)]));
    assert_eq!(what, Vec::<String>::new());
}

#[test]
fn a_parameter_the_table_does_not_know_is_reported() {
    let (_, what) = drawn(with(vec![n(200, 1.0)]));
    assert_eq!(what, ["`ADBE Lumetri-0200`"]);
}

#[test]
fn an_effect_switched_off_stays_switched_off() {
    let mut effect = Group::new(EFFECT, vec![Child::Property(n(11, 1.0))]);
    effect.enabled = false;
    let import = imported_effects(vec![Child::Group(effect)]);
    assert_eq!(
        import.json["layers"][0]["fx"],
        json!([{"grade": 1, "hidden": true}])
    );
}

/// A key at `time` of `value`, eased at `speed`.
fn key(time: f64, value: f64, speed: f64) -> Keyframe {
    let ease = vec![Ease {
        speed,
        influence: 0.5,
    }];
    Keyframe {
        time,
        value: Value::Number(value),
        in_interpolation: Interpolation::Bezier,
        out_interpolation: Interpolation::Bezier,
        in_ease: ease.clone(),
        out_ease: ease,
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    }
}

#[test]
fn a_keyed_control_moves_from_key_to_key() {
    let exposure = Property::new(
        format!("{EFFECT}-0011"),
        Stream::Animated(vec![key(0.0, 0.0, 0.0), key(1.0, 2.0, 0.0)]),
    );
    let (fx, _) = drawn(vec![exposure]);
    assert_eq!(fx[0]["grade"], json!(0));
    assert_eq!(fx[0]["anim"]["exposure"][1]["v"], json!(2));
}

#[test]
fn a_keyed_amount_eases_as_fast_as_its_share_changes() {
    let amount = Stream::Animated(vec![key(0.0, 0.0, -1.0), key(1.0, -2.5, 2.0)]);
    let Some(Stream::Animated(keys)) = corners(&amount) else {
        panic!("keys");
    };
    let value = |i: usize| match keys[i].value {
        Value::Number(n) => n,
        _ => f64::NAN,
    };
    assert_eq!(value(0), 0.0);
    assert!((value(1) - 0.528).abs() < 1e-12);
    // From -3 to -2 an amount loses 0.168 more.
    assert!((keys[1].in_ease[0].speed - 2.0 * -0.168).abs() < 1e-12);
}

#[rstest]
#[case(-3.0, 0.612)]
#[case(-1.0, 0.256)]
#[case(-0.5, 0.128)]
#[case(0.0, 0.0)]
#[case(1.0, -0.231)]
#[case(2.0, -0.369)]
fn a_corner_loses_the_published_share(#[case] amount: f64, #[case] share: f64) {
    assert!((corner(amount)[0] - share).abs() < 1e-12);
}

#[test]
fn past_the_measured_amounts_what_is_left_goes_on_by_its_last_factor() {
    // From -2 to -3 it falls to 0.388 / 0.556 of itself.
    let factor = 0.388 / 0.556;
    assert!((corner(-4.0)[0] - (1.0 - 0.388 * factor)).abs() < 1e-12);
    let [share, slope] = corner(-5.0);
    assert!(share < 1.0 && slope < 0.0);
    assert!((corner(3.0)[0] - (1.0 - 1.369 * 1.369 / 1.231)).abs() < 1e-12);
    // It never turns back, and meets the fit at its ends.
    let shares: Vec<f64> = (-50..=50).map(|a| corner(f64::from(a) / 10.0)[0]).collect();
    assert!(
        shares.windows(2).all(|pair| pair[0] > pair[1]),
        "{shares:?}"
    );
}

#[test]
fn numbers_of_the_effect_are_its_parameters_alone() {
    assert_eq!(number("ADBE Lumetri-0011"), Some(11));
    assert_eq!(number("ADBE Lumetri"), None);
    assert_eq!(number("ADBE Other-0011"), None);
}
