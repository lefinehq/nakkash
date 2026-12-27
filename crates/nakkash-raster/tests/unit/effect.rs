//! Unit tests for `src/effect.rs`.

use super::*;
use crate::oracle::{every_effect_set, textured};

#[test]
fn every_effect_has_a_unique_name_and_documented_parameters() {
    for spec in EFFECTS {
        assert_eq!(EFFECTS.iter().filter(|s| s.name == spec.name).count(), 1);
        assert!(!spec.doc.is_empty(), "{}", spec.name);
        for param in spec.params {
            assert!(!param.doc.is_empty(), "{}.{}", spec.name, param.name);
            if let (ParamValue::Number(n), Some((lo, hi))) = (param.default, param.range) {
                assert!((lo..=hi).contains(&n), "{}.{}", spec.name, param.name);
            }
        }
    }
}

#[test]
fn spreading_effects_spill_past_the_box_by_their_reach() {
    let effect = |name: &str, params: &[(&str, ParamValue)]| Effect::new(name, params).unwrap();
    let blur = |edges| {
        effect(
            "gaussian-blur",
            &[
                ("blurriness", ParamValue::Number(20.0)),
                ("edges", ParamValue::Choice(edges)),
            ],
        )
    };
    // Four standard deviations of the Gaussian a blurriness gives.
    assert!((blur(0).spills().unwrap() - 24.0).abs() < 1e-4);
    assert_eq!(blur(1).spills(), None);
    let boxes = |edges| {
        effect(
            "box-blur",
            &[
                ("radius", ParamValue::Number(3.0)),
                ("edges", ParamValue::Choice(edges)),
            ],
        )
    };
    // The radius and the px beyond it, once for each of its three default passes.
    assert_eq!(boxes(0).spills(), Some(12.0));
    assert_eq!(boxes(1).spills(), None);
    assert_eq!(
        effect("drop-shadow", &[("distance", ParamValue::Number(30.0))]).spills(),
        Some(30.0)
    );
    assert!(
        effect("glow", &[("radius", ParamValue::Number(87.0))])
            .spills()
            .unwrap()
            > 87.0
    );
    // Nothing spreads at a reach of 0, and effects that do not spread stay put.
    assert_eq!(
        effect("gaussian-blur", &[("blurriness", ParamValue::Number(0.0))]).spills(),
        None
    );
    assert_eq!(effect("invert", &[]).spills(), None);
    assert_eq!(effect("wrap", &[]).spills(), None);
    assert_eq!(
        effect("minimax", &[("radius", ParamValue::Number(10.0))]).spills(),
        None
    );
    assert_eq!(
        effect("roughen-edges", &[("border", ParamValue::Number(24.0))]).spills(),
        None
    );
    // The box grows by the spill on every side.
    let grown = effect("drop-shadow", &[("distance", ParamValue::Number(30.0))])
        .grown(Rect::new(0.0, 0.0, 100.0, 50.0));
    assert_eq!(grown, Rect::new(-30.0, -30.0, 130.0, 80.0));
}

#[test]
fn a_blur_in_linear_space_averages_light() {
    // Black meets white in the middle of 40 opaque pixels.
    let drawn = |space| {
        let data = (0..40)
            .map(|x| match x < 20 {
                true => [0.0, 0.0, 0.0, 1.0],
                false => [1.0; 4],
            })
            .collect();
        let mut pixels = Pixels::from_data(40, 1, data);
        let blur = Effect::new(
            "gaussian-blur",
            &[
                ("blurriness", ParamValue::Number(10.0)),
                ("dimensions", ParamValue::Choice(1)),
                ("edges", ParamValue::Choice(1)),
                ("space", ParamValue::Choice(space)),
            ],
        )
        .unwrap();
        blur.apply(&mut pixels, &Space::default());
        (pixels.data()[19][0] + pixels.data()[20][0]) / 2.0
    };
    assert!((drawn(0) - 0.5).abs() < 0.01, "{}", drawn(0));
    // Half the light is the value 0.735.
    assert!((drawn(1) - 0.735).abs() < 0.01, "{}", drawn(1));
}

#[test]
fn every_effect_says_how_far_it_reaches() {
    for spec in EFFECTS {
        let effect = Effect::new(spec.name, &[]).unwrap();
        if let Reach::Within(by) = effect.reach() {
            assert!(by.is_finite() && by >= 0.0, "{}: {by}", spec.name);
        }
    }
    let reach =
        |name: &str, params: &[(&str, ParamValue)]| Effect::new(name, params).unwrap().reach();
    // Four standard deviations of the Gaussian a blurriness gives.
    let Reach::Within(blur) = reach("gaussian-blur", &[("blurriness", ParamValue::Number(20.0))])
    else {
        panic!("a blur reaches a distance");
    };
    assert!((blur - 24.0).abs() < 1e-4);
    assert_eq!(
        reach("drop-shadow", &[("distance", ParamValue::Number(30.0))]),
        Reach::Within(30.0)
    );
    assert_eq!(reach("invert", &[]), Reach::Within(0.0));
    assert_eq!(
        reach("minimax", &[("radius", ParamValue::Number(5.2))]),
        Reach::Within(6.0)
    );
    assert_eq!(
        reach(
            "minimax",
            &[
                ("radius", ParamValue::Number(5.2)),
                ("operation", ParamValue::Choice(3)),
            ]
        ),
        Reach::Within(12.0)
    );
    assert_eq!(
        reach("roughen-edges", &[("border", ParamValue::Number(0.0))]),
        Reach::Within(0.0)
    );
    let Reach::Within(roughen_r) = reach("roughen-edges", &[("border", ParamValue::Number(20.0))])
    else {
        panic!("roughen-edges reaches a distance");
    };
    assert!((roughen_r - 11.2).abs() < 1e-4);
    assert_eq!(reach("wrap", &[]), Reach::Bounds);
    assert_eq!(
        reach("displacement-map", &[("edges", ParamValue::Choice(1))]),
        Reach::Bounds
    );
    assert_eq!(reach("particles", &[]), Reach::Anywhere);
    // A warp grows the box by its farthest move each way, and a pixel.
    assert_eq!(
        reach(
            "bezier-warp",
            &[
                ("top-left", ParamValue::Point([-10.0, -5.0])),
                ("bottom-right", ParamValue::Point([20.0, 0.0])),
            ]
        ),
        Reach::Grows(Growth::By([11.0, 6.0, 21.0, 1.0]))
    );
}

#[test]
fn left_out_parameters_take_their_defaults() {
    let fill = Effect::new("fill", &[]).unwrap();
    assert_eq!(fill.spec().name, "fill");
    assert_eq!(
        fill.values(),
        [
            ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)),
            ParamValue::Number(1.0),
            ParamValue::Number(1.0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ]
    );
    let blue = Effect::new(
        "fill",
        &[("color", ParamValue::Color(Color::rgba(0.0, 0.0, 1.0, 1.0)))],
    )
    .unwrap();
    assert_eq!(
        blue.values()[0],
        ParamValue::Color(Color::rgba(0.0, 0.0, 1.0, 1.0))
    );
    assert_eq!(blue.values()[1], ParamValue::Number(1.0));
}

#[test]
fn unknown_names_wrong_types_and_ranges_are_reported_at_the_parameter() {
    let e = Effect::new("sparkle", &[]).unwrap_err();
    assert_eq!(e.kind, Kind::UnknownName);
    let names: Vec<&str> = EFFECTS.iter().map(|spec| spec.name).collect();
    assert_eq!(
        e.expected.as_deref(),
        Some(format!("one of {}", names.join(", ")).as_str())
    );

    let e = Effect::new("fill", &[("colour", ParamValue::Number(1.0))]).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::UnknownName, Some("colour"))
    );
    assert_eq!(
        e.expected.as_deref(),
        Some("one of color, opacity, layer-opacity, inverted, masks")
    );

    let e = Effect::new("fill", &[("color", ParamValue::Number(1.0))]).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::WrongType, Some("color"))
    );
    assert_eq!(e.expected.as_deref(), Some("color"));

    let e = Effect::new("fill", &[("opacity", ParamValue::Number(1.5))]).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::OutOfRange, Some("opacity"))
    );
    assert_eq!(e.expected.as_deref(), Some("a number from 0 to 1"));
}

#[test]
fn values_know_their_type() {
    assert_eq!(ParamValue::Number(0.0).param_type(), ParamType::Number);
    assert_eq!(
        ParamValue::Color(Color::BLACK).param_type(),
        ParamType::Color
    );
}

#[test]
fn specs_compare_and_print_by_name() {
    let a = Effect::new("fill", &[]).unwrap();
    assert_eq!(a.spec(), &EFFECTS[0]);
    assert_eq!(format!("{:?}", a.spec()), r#"EffectSpec { name: "fill" }"#);
}

#[test]
fn every_effect_gives_the_same_bits_on_one_thread_and_on_many() {
    let space = Space {
        transform: Affine::translate((150.0, 100.0))
            * Affine::rotate(0.3)
            * Affine::scale(0.5)
            * Affine::translate((-120.0, -80.0)),
        bounds: Some(Rect::new(0.0, 0.0, 240.0, 160.0)),
        frame: None,
        input: Some(Input::new(textured(), None)),
        time: 0.75,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    let on = |threads: usize, effect: &Effect| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let mut pixels = textured();
            effect.apply(&mut pixels, &space);
            pixels
        })
    };
    for (what, effect) in every_effect_set() {
        let one = on(1, &effect);
        let many = on(6, &effect);
        let same = one
            .data()
            .iter()
            .zip(many.data())
            .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits));
        assert!(same, "{what} differs between one thread and six");
    }
}

#[test]
fn only_the_effects_that_say_so_draw_their_layers_time() {
    let at = |time: f64, effect: &Effect| {
        let space = Space {
            transform: Affine::translate((30.0, 20.0)),
            bounds: Some(Rect::new(0.0, 0.0, 240.0, 160.0)),
            frame: None,
            input: Some(Input::new(textured(), None)),
            time,
            sound: None,
            outline: None,
            totals: Vec::new(),
            original: None,
        };
        let mut pixels = textured();
        effect.apply(&mut pixels, &space);
        pixels
            .data()
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>()
    };
    for (what, effect) in every_effect_set() {
        if effect.reads_time() {
            continue;
        }
        assert!(
            at(0.25, &effect) == at(7.5, &effect),
            "{what} draws its layer's time: list it in READS_TIME"
        );
    }
}

/// Whether the transform effect with `params` on a 960 by 540 layer, laid
/// with its top-left corner at (480, 270) of a 1920 by 1080 frame, covers
/// the centre of each frame pixel as the original draws it.
fn transform_covers(params: &[(&str, ParamValue)], points: &[(u32, u32, bool)]) -> usize {
    let effect = Effect::new("transform", params).unwrap();
    let moved = effect.movement().unwrap().transform.inverse();
    points
        .iter()
        .filter(|&&(x, y, inside)| {
            let at = moved * Point::new(f64::from(x) + 0.5 - 480.0, f64::from(y) + 0.5 - 270.0);
            let covers = (0.0..960.0).contains(&at.x) && (0.0..540.0).contains(&at.y);
            covers != inside
        })
        .count()
}

/// The transform effect's skew shears after the turn, across its axis:
/// three renders of the original of a grey 960 by 540 solid centred in a
/// 1920 by 1080 composition, sampled at 24 pixels each at least 3 px from
/// an edge, as EffectCraft recorded them (`effects/src/distort.rs`, cases
/// 723, 819 and 820). Every pixel lands on the side of the edge it shows.
#[test]
fn the_transform_skew_shears_after_the_turn_as_the_original_draws_it() {
    let point = |x: f32, y: f32| ParamValue::Point([x, y]);
    let n = ParamValue::Number;
    let centred = [
        ("anchor", point(480.0, 270.0)),
        ("position", point(480.0, 270.0)),
    ];
    let case_723 = [
        ("anchor", point(400.0, 200.0)),
        ("position", point(500.0, 300.0)),
        ("scale", point(1.2, 0.8)),
        ("skew", n(10.0)),
        ("skew-axis", n(20.0)),
        ("rotate", n(30.0)),
    ];
    let points_723 = [
        (1465, 954, true),
        (1127, 821, true),
        (1378, 846, true),
        (1416, 878, true),
        (1486, 850, true),
        (492, 467, true),
        (706, 239, true),
        (1402, 1021, true),
        (518, 440, true),
        (1218, 882, true),
        (454, 448, true),
        (1473, 920, true),
        (1048, 654, true),
        (1050, 486, true),
        (1060, 736, true),
        (932, 804, true),
        (1074, 562, true),
        (653, 591, true),
        (1353, 466, false),
        (88, 1021, false),
        (1855, 886, false),
        (1796, 401, false),
        (497, 913, false),
        (1445, 515, false),
    ];
    assert_eq!(transform_covers(&case_723, &points_723), 0);
    let mut case_819 = centred.to_vec();
    case_819.extend([("skew", n(15.0)), ("skew-axis", n(60.0))]);
    let points_819 = [
        (465, 367, true),
        (554, 793, false),
        (481, 529, true),
        (1451, 599, true),
        (428, 575, true),
        (432, 600, true),
        (463, 444, true),
        (759, 803, false),
        (445, 684, true),
        (1411, 757, true),
        (915, 784, false),
        (480, 737, true),
        (758, 620, true),
        (975, 705, true),
        (1289, 376, true),
        (575, 420, true),
        (1015, 507, true),
        (1377, 448, true),
        (1679, 171, false),
        (194, 435, false),
        (413, 159, false),
        (327, 741, false),
        (1824, 138, false),
        (1093, 29, false),
    ];
    assert_eq!(transform_covers(&case_819, &points_819), 0);
    let case_820 = [
        ("anchor", point(100.0, 50.0)),
        ("position", point(480.0, 270.0)),
        ("scale", point(1.3, 0.7)),
        ("skew", n(15.0)),
        ("skew-axis", n(60.0)),
        ("rotate", n(-25.0)),
    ];
    let points_820 = [
        (1674, 566, true),
        (1425, 317, false),
        (1788, 278, true),
        (1530, 390, true),
        (1531, 652, true),
        (1589, 545, true),
        (1890, 441, true),
        (1724, 400, true),
        (1657, 511, true),
        (1895, 261, true),
        (1697, 344, true),
        (933, 840, true),
        (1413, 467, true),
        (1295, 691, true),
        (1353, 548, true),
        (1293, 548, true),
        (1103, 551, true),
        (973, 758, true),
        (446, 484, false),
        (1009, 420, false),
        (144, 761, false),
        (1812, 111, false),
        (1241, 10, false),
        (900, 854, false),
    ];
    assert_eq!(transform_covers(&case_820, &points_820), 0);
    // A slant like a group's, before the turn, misses some of them.
    let wrong = |params: &[(&str, ParamValue)]| {
        let mut skewless = params.to_vec();
        skewless.retain(|(name, _)| !name.starts_with("skew"));
        transform_covers(&skewless, &points_820)
    };
    assert!(wrong(&case_820) > 0);
}

#[test]
fn effect_mix_blends_pre_and_post_pixels_and_zero_mix_is_a_no_op() {
    let err = Effect::new("fill", &[]).unwrap().with_mix(1.2).unwrap_err();
    assert_eq!(err.kind, Kind::OutOfRange);

    let full = Effect::new(
        "fill",
        &[("color", ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)))],
    )
    .unwrap();
    let half = full.clone().with_mix(0.25).unwrap();
    let off = full.clone().with_mix(0.0).unwrap();
    assert_eq!(off.reach(), Reach::Within(0.0));
    assert!(!off.reads_pixels());
    assert!(half.reads_pixels());

    let identity = |effect: &Effect| {
        let mut h = crate::identity::Hasher::new("effect");
        effect.ident(&mut h, None, &[]);
        std::hash::Hasher::finish(&h)
    };
    assert_ne!(identity(&full), identity(&half));
    assert_ne!(identity(&half), identity(&off));

    let base = textured();
    let space = Space {
        bounds: Some(Rect::new(
            0.0,
            0.0,
            f64::from(base.width()),
            f64::from(base.height()),
        )),
        ..Space::default()
    };

    let mut untouched = base.clone();
    off.apply(&mut untouched, &space);
    assert_eq!(untouched.data(), base.data());

    let mut zero_move = base.clone();
    Effect::new("transform", &[("position", ParamValue::Point([6.0, 0.0]))])
        .unwrap()
        .with_mix(0.0)
        .unwrap()
        .apply(&mut zero_move, &space);
    assert_eq!(zero_move.data(), base.data());

    let mut expected_full = base.clone();
    full.apply(&mut expected_full, &space);

    let mut actual_half = base.clone();
    half.apply(&mut actual_half, &space);
    for ((got, src), full_px) in actual_half
        .data()
        .iter()
        .zip(base.data())
        .zip(expected_full.data())
    {
        for c in 0..4 {
            let want = src[c] * 0.75 + full_px[c] * 0.25;
            assert!(
                (got[c] - want).abs() < 1e-6,
                "channel {c}: {got:?} vs {want}"
            );
        }
    }
}

fn swivel_tilt(swivel: f32, tilt: f32) -> Effect {
    Effect::new(
        "swivel-tilt",
        &[
            ("swivel", ParamValue::Number(swivel)),
            ("tilt", ParamValue::Number(tilt)),
        ],
    )
    .unwrap()
}

#[test]
fn an_unturned_swivel_tilt_leaves_the_box_where_it_was() {
    let from = Rect::new(10.0, 20.0, 410.0, 320.0);
    let map = swivel_tilt(0.0, 0.0).pin_map(from).unwrap();
    for p in [from.origin(), Point::new(from.x1, from.y1), from.center()] {
        let q = map.project(p).unwrap();
        assert!((q - p).hypot() < 1e-9, "{p:?} -> {q:?}");
    }
    assert_eq!(swivel_tilt(0.0, 0.0).grown(from), from.inflate(1.0, 1.0));
}

#[test]
fn a_swivel_brings_the_right_side_nearer_and_narrows_the_box() {
    let from = Rect::new(0.0, 0.0, 400.0, 300.0);
    let to =
        swivel_tilt_corners(&[ParamValue::Number(30.0), ParamValue::Number(0.0)], from).unwrap();
    let (left, right) = (to[3].y - to[0].y, to[2].y - to[1].y);
    assert!(right > 300.0 && left < 300.0, "{left} {right}");
    // Level about the middle line, and narrower than the box.
    assert!((to[0].y + to[3].y - 300.0).abs() < 1e-9);
    assert!(to[1].x - to[0].x < 400.0);
    // The eye sits the default camera's distance from the box: the near
    // side's half-height grows by that distance over what is left of it.
    let eye = nakkash_format::property::default_zoom(400.0);
    let near = 200.0 * 30f64.to_radians().sin();
    assert!((right - 300.0 * eye / (eye - near)).abs() < 1e-9);
}

#[test]
fn a_tilt_brings_the_top_nearer() {
    let from = Rect::new(0.0, 0.0, 400.0, 300.0);
    let to =
        swivel_tilt_corners(&[ParamValue::Number(0.0), ParamValue::Number(40.0)], from).unwrap();
    let (top, bottom) = (to[1].x - to[0].x, to[2].x - to[3].x);
    assert!(top > 400.0 && bottom < 400.0, "{top} {bottom}");
}

fn slant(lean: f32, floor: f32) -> Effect {
    Effect::new(
        "slant",
        &[
            ("lean", ParamValue::Number(lean)),
            ("floor", ParamValue::Number(floor)),
        ],
    )
    .unwrap()
}

#[test]
fn a_slant_leans_each_row_by_its_height_above_the_floor() {
    let from = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    // The floor at the bottom by default: the bottom stays, the top moves
    // by the lean times the box's height.
    let map = slant(-0.23, 1.0).pin_map(from).unwrap();
    for (p, want) in [
        (Point::new(1170.0, 1080.0), Point::new(1170.0, 1080.0)),
        (Point::new(1170.0, 0.0), Point::new(1170.0 - 248.4, 0.0)),
        (Point::new(1170.0, 540.0), Point::new(1170.0 - 124.2, 540.0)),
    ] {
        let q = map.project(p).unwrap();
        assert!((q - want).hypot() < 1e-3, "{p:?} -> {q:?}, not {want:?}");
    }
    // A floor in the middle moves the rows below it the other way.
    let map = slant(0.5, 0.5).pin_map(from).unwrap();
    let q = map.project(Point::new(100.0, 1080.0)).unwrap();
    assert!((q - Point::new(-170.0, 1080.0)).hypot() < 1e-3, "{q:?}");
}

#[test]
fn a_slant_grows_the_box_to_the_leaning_corners() {
    let from = Rect::new(0.0, 0.0, 400.0, 300.0);
    assert_eq!(slant(0.0, 1.0).grown(from), from.inflate(1.0, 1.0));
    let grown = slant(0.5, 1.0).grown(from);
    assert_eq!(grown, Rect::new(-1.0, -1.0, 551.0, 301.0));
}

#[test]
fn a_swivel_tilt_seen_edge_on_or_through_the_eye_draws_nothing() {
    let from = Rect::new(0.0, 0.0, 400.0, 300.0);
    assert!(swivel_tilt(90.0, 0.0).pin_map(from).is_none());
    assert_eq!(swivel_tilt(90.0, 0.0).grown(from), from);
    // A box far taller than wide reaches past the eye, which sits the
    // default camera's distance for its width away.
    let tall = Rect::new(0.0, 0.0, 100.0, 1000.0);
    assert!(swivel_tilt(0.0, 60.0).pin_map(tall).is_none());
    assert_eq!(swivel_tilt(0.0, 60.0).grown(tall), tall);
}

#[test]
fn a_swivel_tilt_grows_its_box_over_the_corners_it_lays() {
    let from = Rect::new(0.0, 0.0, 400.0, 300.0);
    let values = [ParamValue::Number(-35.0), ParamValue::Number(20.0)];
    let to = swivel_tilt_corners(&values, from).unwrap();
    let grown = swivel_tilt(-35.0, 20.0).grown(from);
    assert!(to.iter().all(|p| grown.contains(*p)));
    assert!(grown.contains(from.origin()) && grown.x1 >= from.x1 && grown.y1 >= from.y1);
}

/// A `fill` whose paint is translucent is premultiplied and rounded to a
/// level before an 8-bit canvas composes it, so `fast` runs it on its
/// layer's pixels in floats and rounds once (D311). White columns sweep an
/// edge px's coverage, take `#49A86F` at 46 % (repro `d57734b7d75a`, an
/// `overlay` finish, which the import lays as this fill) and are laid at
/// 93 % over white: the two qualities stay within a level, where the
/// rounded paint leaned every red the same way, 2 levels and more.
#[test]
fn a_translucent_fill_is_laid_the_same_at_either_quality() {
    use crate::list::{Frame, Layer, PathDraw};
    use crate::render::{Quality, RenderOptions, Simd, render_with};
    use crate::style::{DrawStyle, FillRule, Paint};
    use vello_cpu::kurbo::Shape;
    let fill = |opacity: f32| {
        Effect::new(
            "fill",
            &[
                (
                    "color",
                    ParamValue::Color(Color::rgba(73.0 / 255.0, 168.0 / 255.0, 111.0 / 255.0, 1.0)),
                ),
                ("opacity", ParamValue::Number(opacity)),
            ],
        )
        .unwrap()
    };
    assert!(fill(1.0).paints_exactly_in_8_bits());
    assert!(fill(0.0).paints_exactly_in_8_bits());
    assert!(!fill(0.46).paints_exactly_in_8_bits());
    // One white rectangle a column, each ending a 128th of a px further
    // into its last px, so the columns sweep that px's coverage.
    let columns: Vec<Node> = (0..128)
        .map(|i| {
            let x = f64::from(i);
            Node::Path(PathDraw {
                path: Rect::new(x, 0.0, x + f64::from(i) / 128.0, 8.0).to_path(0.1),
                paint: Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                style: DrawStyle::Fill(FillRule::NonZero),
            })
        })
        .collect();
    let frame = Frame {
        background: Some(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        nodes: vec![Node::Layer(Layer {
            opacity: 0.93,
            effects: vec![fill(0.46)],
            ..Layer::new(columns)
        })],
        ..Frame::default()
    };
    let draw = |quality| {
        let options = RenderOptions {
            quality,
            simd: Simd::Portable,
            dither: false,
        };
        render_with(&frame, 128, 8, options).unwrap()
    };
    let (fast, precise) = (draw(Quality::Fast), draw(Quality::Precise));
    let most = (0..128)
        .flat_map(|x| {
            let (f, p) = (fast.pixel(x, 4).unwrap(), precise.pixel(x, 4).unwrap());
            (0..4).map(move |c| f[c].abs_diff(p[c]))
        })
        .max()
        .unwrap();
    assert!(most <= 1, "{most} levels apart");
}
