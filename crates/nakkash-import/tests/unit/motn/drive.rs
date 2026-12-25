//! Unit tests for `src/motn/layers/drive.rs` and `slots.rs`: what links,
//! controls and behaviours make of the parameters they set, and which of
//! those a file publishes become slots.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::map::Options;
use crate::model::Value;
use crate::motn::layers::tests::{at, even, layers, made, named, property, sides};
use crate::motn::test_support::{
    a_box, always, behavior, file, group, keyed, node, properties, rectangle, text, timing, under,
    value,
};

/// A behaviour of `kind` that sets the parameter `path` of the object
/// `object`.
fn sets(kind: &str, id: u32, object: u32, path: &str, inner: &str) -> String {
    let channel =
        format!("<channelBehavior affectingFactory=\"x\" affectingChannel=\"./{path}\"/>");
    let object = value("Affecting Object", 199, f64::from(object));
    behavior(kind, id, &(channel + &object + inner))
}

/// A link to the parameter `from` of `source`, for the side `to`.
fn link(
    id: u32,
    [object, source]: [u32; 2],
    path: &str,
    [from, to]: [&str; 2],
    inner: &str,
) -> String {
    let parts = format!(
        "<expressionChannels><sourceChannelRef>./{from}</sourceChannelRef>\
         <targetChannelID>{to}</targetChannelID><offsetChannelRef>./60</offsetChannelRef>\
         <minChannelRef>./61</minChannelRef><maxChannelRef>./62</maxChannelRef></expressionChannels>"
    );
    let source = value("Source Object", 201, f64::from(source));
    sets("Link", id, object, path, &(source + inner + &parts))
}

/// A control of the sort `sort`, in the state `state`, with values kept for
/// `states`.
fn control(id: u32, sort: u32, state: &str, states: &[f64]) -> String {
    let kept: String = states
        .iter()
        .zip(1..)
        .map(|(at, i)| {
            under(
                "Snapshots",
                i,
                &(value("Value", 1, *at) + &value("Interpolation", 2, 1.0)),
            )
        })
        .collect();
    let object = under(
        "Object",
        2,
        &(state.to_owned() + &under("Snapshots", 101, &kept)),
    );
    let inner = format!("{}<affecting>{sort}</affecting>{object}", always());
    node(
        "Rig",
        "Rig",
        id + 1,
        &(always() + &node("Widget", "Control", id, &inner)),
    )
}

/// A rig behaviour that sets `path` of `object` to one of `values`.
fn rigged(id: u32, object: u32, path: &str, control: u32, values: &[f64]) -> String {
    let kept: String = values
        .iter()
        .zip(1..)
        .map(|(v, i)| value("Kept", i, *v))
        .collect();
    let inner = value("Widget", 200, f64::from(control)) + &under("Snapshots", 202, &kept);
    sets("Rig Behavior", id, object, path, &inner)
}

const NONE: [&str; 0] = [];
const TURN: &str = "1/100/109/3";

/// The degrees, against the clock, of the box in `scene` at `time`.
fn turned(scene: &str, time: f64) -> f64 {
    let (layers, notes) = layers(scene);
    assert_eq!(notes, NONE);
    match property(named(&layers, "Box"), "ADBE Rotate Z") {
        Some(_) => match at(named(&layers, "Box"), "ADBE Rotate Z", time) {
            Value::Number(degrees) => -degrees,
            other => panic!("{other:?}"),
        },
        None => 0.0,
    }
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.02, "{a} is not {b}");
}

// --- controls ----------------------------------------------------------------

#[rstest]
#[case::the_first_of_a_menu(2, 0.0, &[0.0, 1.0, 2.0], 0.1)]
#[case::the_last_of_a_menu(2, 2.0, &[0.0, 1.0, 2.0], 0.3)]
#[case::a_checkbox(1, 1.0, &[0.0, 1.0, 2.0], 0.2)]
#[case::halfway_along_a_slider(3, 0.25, &[0.0, 0.5, 1.0], 0.15)]
#[case::past_the_end_of_a_slider(3, 7.0, &[0.0, 0.5, 1.0], 0.3)]
fn a_control_sets_the_value_kept_for_its_state(
    #[case] sort: u32,
    #[case] state: f64,
    #[case] states: &[f64],
    #[case] radians: f64,
) {
    let rig = control(90, sort, &value("Control", 100, state), states);
    let on = rigged(80, 10, TURN, 90, &[0.1, 0.2, 0.3]);
    near(turned(&(rig + &a_box("", &on)), 0.0), radians.to_degrees());
}

#[test]
fn a_control_with_keys_moves_what_it_sets() {
    let state = even("Control", 100, [(0, 0.0), (40, 1.0)]);
    let rig = control(90, 3, &state, &[0.0, 1.0]);
    let on = rigged(80, 10, TURN, 90, &[0.0, 1.0]);
    let scene = rig + &a_box("", &on);
    near(turned(&scene, 0.8), 0.5_f64.to_degrees());
    near(turned(&scene, 1.9), 1.0_f64.to_degrees());
}

/// The degrees of a box that stores `stored` radians and that a slider at
/// `state`, from 0 to 1, sets to between 0 and 1, and the notes.
fn slid(stored: f64, state: &str) -> (f64, Vec<String>) {
    let rig = control(90, 3, state, &[0.0, 1.0]);
    let on = rigged(80, 10, TURN, 90, &[0.0, 1.0]);
    let turn = under("Rotation", 109, &value("Z", 3, stored));
    let (layers, notes) = layers(&(rig + &a_box(&turn, &on)));
    match at(named(&layers, "Box"), "ADBE Rotate Z", 1.0) {
        Value::Number(degrees) => (-degrees, notes),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_slider_gives_way_to_the_stored_value() {
    let halfway = value("Control", 100, 0.5);
    let (turn, notes) = slid(0.5, &halfway);
    near(turn, 0.5_f64.to_degrees());
    assert_eq!(notes, NONE);
    let moving = even("Control", 100, [(0, 0.0), (40, 1.0)]);
    for state in [halfway, moving] {
        let (turn, notes) = slid(0.2, &state);
        near(turn, 0.2_f64.to_degrees());
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("the slider `Control`"), "{notes:?}");
    }
}

// --- links -------------------------------------------------------------------

/// The box, turned by `on`, and beside it a shape turned by `source`.
fn beside(source: &str, on: &str) -> String {
    let turn = under("Rotation", 109, source);
    let other = always() + &properties(&turn, "") + &rectangle([10.0, 10.0]);
    a_box(&under("Rotation", 109, &value("Z", 3, 0.5)), on) + &node("Shape", "Other", 11, &other)
}

#[rstest]
#[case::replaces("", 0.2)]
#[case::adds(&value("Apply Mode", 200, 0.0), 0.7)]
#[case::multiplies(&value("Apply Mode", 200, 1.0), 0.1)]
#[case::shifted_and_then_scaled(&(value("Offset", 60, 0.1) + &value("Scale", 204, 2.0)), 0.6)]
#[case::in_part(&value("Custom Mix", 207, 0.5), 0.35)]
#[case::not_at_all(&value("Custom Mix", 207, 0.0), 0.5)]
#[case::bounded(&(value("Min", 61, 0.3) + &value("Max", 62, 1.0)), 0.3)]
fn a_link_takes_the_value_of_another_parameter(#[case] inner: &str, #[case] radians: f64) {
    let on = link(80, [10, 11], TURN, [TURN, "3"], inner);
    near(
        turned(&beside(&value("Z", 3, 0.2), &on), 0.0),
        radians.to_degrees(),
    );
}

#[test]
fn bounds_nobody_set_do_not_bound() {
    let bounds = value("Min", 61, -100.0) + &value("Max", 62, 100.0);
    let on = link(80, [10, 11], "1/100/101/1", ["1/100/101/1", "1"], &bounds);
    let far = always() + &properties(&sides(101, [500.0, 0.0]), "") + &rectangle([10.0, 10.0]);
    let (layers, _) = layers(&(a_box("", &on) + &node("Shape", "Other", 11, &far)));
    assert_eq!(
        at(named(&layers, "Box"), "ADBE Position", 0.0),
        Value::Vector3([600.0, 50.0, 0.0])
    );
}

#[test]
fn a_link_follows_keys_exactly() {
    let on = link(80, [10, 11], TURN, [TURN, "3"], &value("Scale", 204, -1.0));
    let scene = beside(&even("Z", 3, [(0, 0.0), (10, 1.0)]), &on);
    let (layers, _) = layers(&scene);
    let turn = property(named(&layers, "Box"), "ADBE Rotate Z").expect("a turn");
    let crate::model::Stream::Animated(keys) = &turn.value else {
        panic!("keys");
    };
    assert_eq!(keys.len(), 2);
    near(turned(&scene, 0.2), -0.5_f64.to_degrees());
}

#[test]
fn the_first_of_several_is_applied_last() {
    let adds = link(
        80,
        [10, 11],
        TURN,
        [TURN, "3"],
        &value("Apply Mode", 200, 0.0),
    );
    let replaces = link(81, [10, 11], TURN, [TURN, "3"], &value("Scale", 204, 10.0));
    let scene = beside(&value("Z", 3, 0.2), &(adds + &replaces));
    near(turned(&scene, 0.0), 2.2_f64.to_degrees());
}

#[test]
fn parameters_that_set_each_other_end() {
    let one = link(80, [10, 11], TURN, [TURN, "3"], "");
    let other = link(81, [11, 10], TURN, [TURN, "3"], "");
    let inner = always() + &rectangle([10.0, 10.0]) + &other;
    let (_, notes) = layers(&(a_box("", &one) + &node("Shape", "Other", 11, &inner)));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("sets itself"));
}

#[test]
fn a_link_to_what_the_file_does_not_state_is_left_out() {
    let on = link(80, [10, 11], TURN, ["2/7/7", "3"], "");
    let (_, notes) = layers(&beside("", &on));
    assert_eq!(notes, ["Box: the behaviour `Link` (left out)"]);
}

#[test]
fn a_link_to_the_size_of_a_shape_takes_its_sides() {
    let inner = value("Source Attribute", 213, 2.0) + &value("X Offset", 214, 5.0);
    let on = link(80, [10, 11], "2/353/160/1", ["2/7", "1"], &inner);
    let (layers, notes) = layers(&beside("", &on));
    assert_eq!(notes, NONE);
    assert_eq!(
        at(named(&layers, "Box"), "ADBE Vector Rect Size", 0.0),
        Value::Vector2([15.0, 20.0])
    );
}

/// Where the box is that a link with `inner` puts at the parameter `from` of
/// another box, which has `other`, in the file's px from the middle.
fn put(from: [&str; 2], other: &str, inner: &str) -> f64 {
    let on = link(80, [10, 11], "1/100/101/1", from, inner);
    let shape = always() + other + &rectangle([500.0, 20.0]);
    let (layers, _) = layers(&(a_box("", &on) + &node("Shape", "Other", 11, &shape)));
    match at(named(&layers, "Box"), "ADBE Position", 0.0) {
        Value::Vector3([x, ..]) => x - 100.0,
        other => panic!("{other:?}"),
    }
}

/// The frame is 200 by 100.
#[test]
fn a_link_counts_places_in_frames_and_sizes_in_thousands() {
    let shown = properties("", &under("Blending", 200, &value("Opacity", 202, 0.75)));
    let shift = value("Opacity offset", 60, -0.5);
    near(put(["1/200/202", "1"], &shown, &shift), 50.0);
    let up = properties(&sides(101, [0.0, 10.0]), "");
    near(put(["1/100/101/2", "1"], &up, ""), 20.0);
    // As a file at hand puts the end of a gradient at half the width of its
    // box; bounded by a thousand sizes, not by 1000 px.
    let half = value("Scale", 204, 2.5) + &value("max", 62, 1000.0) + &value("min", 61, 0.0);
    near(put(["2/353/160/1", "1"], "", &half), 250.0);
}

#[test]
fn a_link_between_units_gives_way_to_the_stored_value() {
    let place = |stored: f64| {
        let on = link(80, [10, 11], "1/100/101/1", ["1/200/202", "1"], "");
        let shown = properties("", &under("Blending", 200, &value("Opacity", 202, 0.25)));
        let other = always() + &shown + &rectangle([20.0, 20.0]);
        let scene = a_box(&sides(101, [stored, 0.0]), &on) + &node("Shape", "Other", 11, &other);
        let (layers, notes) = layers(&scene);
        match at(named(&layers, "Box"), "ADBE Position", 0.0) {
            Value::Vector3([x, ..]) => (x - 100.0, notes.len()),
            other => panic!("{other:?}"),
        }
    };
    // A quarter of the frame's 200 px.
    assert_eq!(place(50.0), (50.0, 0));
    assert_eq!(place(-70.0), (-70.0, 1));
}

#[test]
fn a_link_that_multiplies_counts_in_the_same_units() {
    // Whole, an opacity leaves the width as it is by a factor of 1/1000.
    let by = value("Apply Mode", 200, 1.0) + &value("Scale", 204, 0.001);
    let on = link(80, [10, 11], "2/353/160", ["1/200/202", "1"], &by);
    let shown = properties("", &under("Blending", 200, &value("Opacity", 202, 0.5)));
    let other = always() + &shown + &rectangle([20.0, 20.0]);
    let (layers, _) = layers(&(a_box("", &on) + &node("Shape", "Other", 11, &other)));
    let size = at(named(&layers, "Box"), "ADBE Vector Rect Size", 0.0);
    let Value::Vector2([wide, _]) = size else {
        panic!("{size:?}")
    };
    // Half of the 40 px of the box.
    near(wide, 20.0);
}

#[test]
fn a_link_between_units_nobody_has_told_is_left_out() {
    let on = link(80, [10, 11], "1/100/101/1", ["2/353/102", "1"], "");
    let other = always() + &rectangle([20.0, 20.0]);
    let (_, notes) = layers(&(a_box("", &on) + &node("Shape", "Other", 11, &other)));
    assert_eq!(notes, ["Box: the behaviour `Link` (left out)"]);
}

#[test]
fn a_box_around_a_text_measures_it() {
    let inner = value("Source Attribute", 213, 1.0)
        + &value("X Offset", 214, 8.0)
        + &value("Y Offset", 215, 4.0);
    let on = link(80, [10, 30], "2/353/160", ["2/7", "1"], &inner);
    let (layers, _) = layers(&(text("Hi", "") + &a_box("", &on)));
    let size = property(named(&layers, "Box"), "ADBE Vector Rect Size").expect("a size");
    // One line of 24 px and the space around.
    assert_eq!(size.value.value_at(0.0), Value::Vector2([40.0, 32.8]));
    assert_eq!(
        size.expression.as_ref().expect("an expression").text,
        "var v = value.slice(); v[0] = (thisComp.layer(1).sourceRectAtTime(time, false).width \
         + (8.0)) * (1.0) * (1.0) + (0.0); v"
    );
}

#[test]
fn an_object_beside_a_text_measures_it() {
    let to = value("Object", 200, 30.0)
        + &value("To", 202, 2.0)
        + &under("Offset", 203, &value("X", 1, -20.0));
    let on = behavior("Align To", 80, &to);
    let (layers, _) = layers(&(text("Hi", "") + &a_box("", &on)));
    let place = property(named(&layers, "Box"), "ADBE Position").expect("a position");
    let expression = &place.expression.as_ref().expect("an expression").text;
    assert!(
        expression.starts_with("var s = thisComp.layer(1), r ="),
        "{expression}"
    );
    assert!(
        expression.contains("r.left + r.width * 0.0"),
        "{expression}"
    );
    assert!(expression.contains("p[0] + (-20.0)"), "{expression}");
}

#[test]
fn an_object_beside_a_text_stays_there_in_a_group_that_grows_from_nothing() {
    let to = value("Object", 200, 30.0) + &value("To", 202, 2.0);
    let on = behavior("Align To", 80, &to);
    let size = |id: u32, name: &str| even(name, id, [(0, 0.0), (10, 1.0)]);
    let grown = properties(&under("Scale", 105, &(size(1, "X") + &size(2, "Y"))), "");
    let scene = group("G", 1, &(grown + &text("Hi", "") + &a_box("", &on)));
    let (layers, _) = layers(&scene);
    let place = property(named(&layers, "Box"), "ADBE Position").expect("a position");
    let expression = &place.expression.as_ref().expect("an expression").text;
    // The way through the composition would divide by that size.
    assert!(!expression.contains("fromComp"), "{expression}");
    assert!(expression.contains("s.transform"), "{expression}");
}

#[test]
fn a_text_in_another_composition_is_not_measured() {
    let to = value("Object", 200, 30.0) + &value("To", 202, 2.0);
    let on = behavior("Align To", 80, &to);
    let faded = properties("", &under("Blending", 200, &value("Opacity", 202, 0.5)));
    let (layers, notes) = layers(&(group("G", 1, &(faded + &text("Hi", ""))) + &a_box("", &on)));
    let place = property(named(&layers, "Box"), "ADBE Position").expect("a position");
    assert_eq!(place.expression, None);
    assert!(
        notes
            .iter()
            .any(|note| note.contains("from another composition")),
        "{notes:?}"
    );
}

// --- behaviours --------------------------------------------------------------

/// How much the box with `on` shows, at each of `times`.
fn shown(on: &str, times: &[f64]) -> Vec<f64> {
    let (layers, _) = layers(&a_box("", on));
    let shown = |time: &f64| match at(&layers[0], "ADBE Opacity", *time) {
        Value::Number(shown) => shown,
        other => panic!("{other:?}"),
    };
    times.iter().map(shown).collect()
}

#[test]
fn a_fade_comes_in_and_goes_out_over_its_frames() {
    let fade = value("Fade In Time", 200, 10.0) + &value("Fade Out Time", 201, 5.0);
    let on = behavior("Einblenden/Ausblenden", 80, &fade);
    let shown = shown(&on, &[0.0, 0.2, 0.4, 1.0, 1.76, 1.96]);
    for (shown, expected) in shown.iter().zip([0.0, 0.5, 1.0, 1.0, 1.0, 0.0]) {
        near(*shown, expected);
    }
}

#[test]
fn a_fade_too_short_for_both_never_shows_all() {
    let fade = value("Fade In Time", 200, 49.0) + &value("Fade Out Time", 201, 49.0);
    let on = behavior("Einblenden/Ausblenden", 80, &fade);
    let shown = shown(&on, &[0.0, 0.96, 1.96]);
    near(shown[1], 0.49);
    near(shown[2], 0.0);
}

/// The box turned by a behaviour of `kind` with `inner`, over the frames 10
/// to 35, at `time`.
fn moved(kind: &str, inner: &str, time: f64) -> f64 {
    let number = crate::motn::test_support::number(kind);
    let on = format!(
        "<behavior name=\"b\" id=\"80\" factoryID=\"{number}\"><channelBehavior \
         affectingFactory=\"x\" affectingChannel=\"./{TURN}\"/>{}{inner}</behavior>",
        timing(10, 35, 0)
    );
    let (layers, _) = layers(&a_box(&under("Rotation", 109, &value("Z", 3, 1.0)), &on));
    match at(&layers[0], "ADBE Rotate Z", time) {
        Value::Number(degrees) => -degrees.to_radians(),
        other => panic!("{other:?}"),
    }
}

#[rstest]
#[case::before(0.0, 1.0)]
#[case::halfway(0.9, 1.5)]
#[case::after(1.9, 2.0)]
fn a_ramp_adds_what_it_goes_through(#[case] time: f64, #[case] radians: f64) {
    near(moved("Ramp", &value("End Value", 203, 1.0), time), radians);
}

#[rstest]
#[case::before(0.0, 1.0)]
#[case::halfway(0.9, 2.0)]
#[case::after(1.9, 3.0)]
fn a_rate_adds_so_much_a_second_and_stays(#[case] time: f64, #[case] radians: f64) {
    near(moved("Rate", &value("Rate", 200, 2.0), time), radians);
}

#[test]
fn a_swing_goes_both_ways_so_often_a_minute() {
    let swing = value("Amplitude", 201, 0.5) + &value("Speed", 202, 60.0);
    // Once a second, from frame 10.
    near(moved("Oscillate", &swing, 0.65), 1.5);
    near(moved("Oscillate", &swing, 1.15), 0.5);
    near(moved("Oscillate", &swing, 0.0), 1.0);
}

#[test]
fn a_path_goes_from_one_place_to_another() {
    let place = |id: u32, x: f64| under("Position", id, &value("X", 1, x));
    let on = behavior(
        "Motion Path",
        80,
        &(place(200, 0.0) + &place(206, 40.0) + &value("Speed", 202, 3.0)),
    );
    let (layers, notes) = layers(&a_box("", &on));
    let x = |time: f64| match at(&layers[0], "ADBE Position_0", time) {
        Value::Number(x) => x,
        other => panic!("{other:?}"),
    };
    near(x(0.0), 100.0);
    near(x(0.98), 120.0);
    near(x(1.96), 140.0);
    assert_eq!(notes.len(), 1, "{notes:?}");
}

#[test]
fn a_spin_turns_so_far_a_second() {
    let on = behavior("Spin", 80, &value("Spin Rate", 400, 1.0));
    near(turned(&a_box("", &on), 1.0), 1.0_f64.to_degrees());
}

#[test]
fn what_nobody_has_explained_is_left_out() {
    let (_, notes) = layers(&a_box(
        "",
        &(behavior("Spring", 80, "") + &behavior("Move", 81, "")),
    ));
    assert_eq!(
        notes,
        [
            "Box: the behaviour `Spring` (left out)",
            "Box: the behaviour `Move` (left out)",
        ]
    );
}

// --- what a file publishes ---------------------------------------------------

/// The import of a file that publishes `targets`, each an object, a
/// parameter and a name, and whose scene holds `scene`.
fn published(targets: &[(u32, &str, &str)], scene: &str) -> crate::map::Import {
    let targets: String = targets
        .iter()
        .map(|(object, channel, name)| {
            format!("<target object=\"{object}\" channel=\"./{channel}\" name=\"{name}\"/>")
        })
        .collect();
    let xml = file(&format!(
        "<publishSettings><version>2</version>{targets}</publishSettings>{scene}"
    ));
    let made = crate::format::open(xml.as_bytes()).expect("reads");
    made.layered().import(&Options::default()).expect("imports")
}

#[test]
fn what_a_file_publishes_is_a_slot_where_one_property_follows_it() {
    let import = published(
        &[
            (10, "2/353/113/111", "Paint"),
            (30, "2/369", "Words"),
            (10, "1/200/202", "How Much"),
            (10, "2/353/144", "Round"),
        ],
        &(text("Hi", "") + &a_box("", "")),
    );
    let slot = |id: &str| import.json["slots"][id].clone();
    assert_eq!(slot("paint")["color"], serde_json::json!([1, 0, 0, 1]));
    assert_eq!(slot("words")["text"], serde_json::json!("Hi"));
    assert_eq!(slot("how-much")["number"], serde_json::json!(1));
    let panel = import.mapping.panel.expect("a panel");
    assert_eq!((panel.controls, panel.slots), (4, 3));
    assert_eq!(panel.left_out[0].at, "Round");
}

/// The widths of the lines of three boxes that follow one another, by links
/// with `inner`, the first of which is published, as a scene has them.
fn lines(inner: &str) -> crate::map::Import {
    let a_box = |id: u32, more: &str| {
        let line = under("Outline", 108, &value("Width", 105, 3.0));
        let sort = value("Shape Type", 100, 5.0);
        let shape = under("Shape", 353, &(sort + &sides(160, [9.0, 9.0]) + &line));
        let inner = always() + &under("Object", 2, &shape) + more;
        node("Shape", &format!("Box {id}"), id, &inner)
    };
    let wide = "2/353/108/105";
    let second = link(80, [11, 10], wide, [wide, "105"], "");
    let third = link(81, [12, 11], wide, [wide, "105"], inner);
    published(
        &[(10, wide, "Thickness")],
        &(a_box(10, "") + &a_box(11, &second) + &a_box(12, &third)),
    )
}

#[test]
fn a_slot_sets_all_that_repeats_it() {
    let import = lines("");
    assert_eq!(import.json.to_string().matches("$thickness").count(), 3);
    assert!(!import.mapping.to_string().contains("follows the slot"));
}

#[test]
fn what_a_slot_does_not_reach_is_named() {
    let import = lines(&value("Scale", 204, 2.0));
    assert_eq!(import.json.to_string().matches("$thickness").count(), 2);
    let report = import.mapping.to_string();
    assert!(
        report.contains("what follows the slot of `Thickness`"),
        "{report}"
    );
}

#[test]
fn a_slider_that_sets_one_value_is_a_slot_of_that_value() {
    let line = under("Outline", 108, &value("Width", 105, 7.0));
    let inner = under(
        "Object",
        2,
        &under(
            "Shape",
            353,
            &(value("Shape Type", 100, 5.0) + &sides(160, [9.0, 9.0]) + &line),
        ),
    );
    let rig = control(90, 3, &value("Control", 100, 0.5), &[0.0, 1.0]);
    let on = rigged(80, 10, "2/353/108/105", 90, &[2.0, 12.0]);
    let shape = node("Shape", "Box", 10, &(always() + &inner + &on));
    let import = published(&[(90, "2/100", "Thickness")], &(rig + &shape));
    let slot = &import.json["slots"]["thickness"];
    assert_eq!(slot["number"], serde_json::json!(7));
}

#[test]
fn keys_of_a_published_parameter_stay() {
    let on = even("Opacity", 202, [(0, 0.0), (10, 1.0)]);
    let shape = always() + &properties("", &under("Blending", 200, &on)) + &rectangle([9.0, 9.0]);
    let import = published(
        &[(10, "1/200/202", "Shown")],
        &node("Shape", "Box", 10, &shape),
    );
    let layer = &import.json["layers"][0];
    assert!(layer["anim"]["opacity"].is_array(), "{layer}");
}

#[test]
fn many_links_in_a_row_end() {
    // Each shape is turned as the one before it is, further than any file
    // goes.
    let scene: String = (0..200_u32)
        .map(|i| {
            let on = link(1000 + i, [10 + i, 11 + i], TURN, [TURN, "3"], "");
            let inner = always() + &rectangle([1.0, 1.0]) + &on;
            node("Shape", "One", 10 + i, &inner)
        })
        .collect();
    let (project, notes) = made(&scene);
    assert!(!project.items.is_empty());
    assert!(
        notes.iter().any(|note| note.contains("sets itself")),
        "{notes:?}"
    );
    let _ = keyed("X", 1, &[]);
}
