//! Unit tests for `src/nodes/layers/shape.rs`: the outlines the shape tools
//! draw, their paints, and how they are joined and moved.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::Layer;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top, value};

/// A render of the tool `S`, which `tools` holds.
fn rendered(tools: &str) -> Lowered {
    lowered(&format!(
        "{tools} Draw = sRender {{ Inputs = {{ Input = Input {{ SourceOp = \"S\" }} }} }},"
    ))
}

/// A render of the shape `kind` with `inputs`.
fn shape(kind: &str, inputs: &str) -> Lowered {
    rendered(&format!("S = {kind} {{ Inputs = {{ {inputs} }} }},"))
}

fn layer(made: &Lowered) -> &Layer {
    &top(made)[0]
}

/// The points of the first outline at `time`.
fn points(made: &Lowered, time: f64) -> Vec<[f64; 2]> {
    let Some(Kept::Path(path)) = value(layer(made), "ADBE Vector Shape", time) else {
        panic!("an outline");
    };
    path.vertices.iter().map(|vertex| vertex.point).collect()
}

fn near(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6)
}

#[test]
fn a_rectangle_is_sized_in_widths_from_the_middle() {
    let made = shape(
        "sRectangle",
        "Width = Input { Value = 0.4 }, Height = Input { Value = 0.2 },
         [\"Translate.X\"] = Input { Value = 0.1 }, [\"Translate.Y\"] = Input { Value = 0.1 },
         Angle = Input { Value = 30 }, Opacity = Input { Value = 0.5 },
         CornerRadius = Input { Value = 0.5 }",
    );
    let layer = layer(&made);
    let number = |n| Some(Kept::Number(n));
    assert_eq!(
        value(layer, "ADBE Vector Rect Size", 0.0),
        Some(Kept::Vector2([80.0, 40.0]))
    );
    assert_eq!(
        value(layer, "ADBE Vector Rect Roundness", 0.0),
        number(10.0)
    );
    assert_eq!(
        value(layer, "ADBE Vector Position", 0.0),
        Some(Kept::Vector2([20.0, -20.0]))
    );
    assert_eq!(value(layer, "ADBE Vector Rotation", 0.0), number(-30.0));
    assert_eq!(value(layer, "ADBE Vector Group Opacity", 0.0), number(50.0));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn an_ellipse_stays_an_ellipse() {
    let made = shape("sEllipse", "Width = Input { Value = 0.4 }");
    assert_eq!(
        value(layer(&made), "ADBE Vector Ellipse Size", 0.0),
        Some(Kept::Vector2([80.0, 100.0]))
    );
}

#[test]
fn corners_start_at_the_right_and_run_counter_clockwise() {
    let made = shape("sNGon", "Sides = Input { Value = 4 }");
    let expected = [[50.0, 0.0], [0.0, -50.0], [-50.0, 0.0], [0.0, 50.0]];
    assert!(
        near(&points(&made, 0.0), &expected),
        "{:?}",
        points(&made, 0.0)
    );
}

#[test]
fn a_star_goes_in_as_deep_as_it_says() {
    let made = shape(
        "sStar",
        "Points = Input { Value = 2 }, Depth = Input { Value = 0.2 }, Height = Input { Value = 0.4 }",
    );
    let expected = [[50.0, 0.0], [0.0, -8.0], [-50.0, 0.0], [0.0, 8.0]];
    assert!(
        near(&points(&made, 0.0), &expected),
        "{:?}",
        points(&made, 0.0)
    );
}

#[test]
fn an_outline_drawn_by_hand_is_sized_but_not_its_line() {
    let made = shape(
        "sPolygon",
        "Size = Input { Value = 2 }, Center = Input { Value = { 0.1, 0 } },
         Solid = Input { Value = 0 }, BorderWidth = Input { Value = 0.05 },
         Polyline = Input { Value = Polyline { Points = {
             { X = -0.1, Y = 0, RX = 0.1, RY = 0.1 }, { X = 0.1, Y = 0.05 } } } }",
    );
    assert!(near(&points(&made, 0.0), &[[-40.0, 0.0], [40.0, -20.0]]));
    let Some(Kept::Path(path)) = value(layer(&made), "ADBE Vector Shape", 0.0) else {
        panic!("an outline");
    };
    assert!(!path.closed);
    assert_eq!(path.vertices[0].out_tangent, [40.0, -40.0]);
    assert_eq!(
        value(layer(&made), "ADBE Vector Stroke Width", 0.0),
        Some(Kept::Number(10.0))
    );
}

#[test]
fn an_outline_changes_as_its_keys_do() {
    let line = |y: f64| {
        format!("Polyline {{ Points = {{ {{ X = 0, Y = 0 }}, {{ X = 0.1, Y = {y} }} }} }}")
    };
    let made = rendered(&format!(
        "S = sPolygon {{ Inputs = {{ Polyline = Input {{ SourceOp = \"Keys\", Source = \"Value\" }} }} }},
         Keys = BezierSpline {{ KeyFrames = {{
             [0] = {{ 0, Flags = {{ Linear = true }}, Value = {} }}, [10] = {{ 1, Value = {} }} }} }},",
        line(0.0),
        line(0.4)
    ));
    assert!(near(&points(&made, 0.0), &[[0.0, 0.0], [20.0, 0.0]]));
    assert!(near(&points(&made, 1.0), &[[0.0, 0.0], [20.0, -80.0]]));
}

#[test]
fn an_outline_between_two_shapes_is_as_far_as_its_number() {
    let line = |y: f64| Polyline {
        closed: false,
        points: vec![crate::nodes::model::PathPoint {
            at: [0.0, y],
            left: [0.0; 2],
            right: [0.0, y],
        }],
        published: Vec::new(),
    };
    let (low, high) = (line(0.0), line(1.0));
    let lines = Lines {
        at: Channel::Still(0.0),
        shapes: vec![(1.0, &low), (3.0, &high)],
        pins: Vec::new(),
    };
    let at = |number: f64| lines.between(&[number], 2.0)[0].point[1];
    assert_eq!([0.0, 1.0, 1.5, 3.0, 9.0].map(at), [0.0, 0.0, 0.5, 2.0, 2.0]);
}

#[rstest]
#[case::bevel_butt(0, 0, 3.0, 1.0)]
#[case::round_round(1, 1, 2.0, 2.0)]
#[case::miter_square(2, 2, 1.0, 3.0)]
fn an_outline_has_its_joins_and_caps(
    #[case] join: u8,
    #[case] cap: u8,
    #[case] kept_join: f64,
    #[case] kept_cap: f64,
) {
    let made = shape(
        "sRectangle",
        &format!(
            "Solid = Input {{ Value = 0 }}, JoinStyle = Input {{ Value = {join} }},
             CapStyle = Input {{ Value = {cap} }}"
        ),
    );
    let layer = layer(&made);
    assert_eq!(
        value(layer, "ADBE Vector Stroke Line Join", 0.0),
        Some(Kept::Number(kept_join))
    );
    assert_eq!(
        value(layer, "ADBE Vector Stroke Line Cap", 0.0),
        Some(Kept::Number(kept_cap))
    );
}

#[rstest]
#[case::a_solid(1, 1, 0.0)]
#[case::round_caps_leave_a_dot(0, 1, SLIVER)]
#[case::butt_caps_leave_none(0, 0, 0.0)]
#[case::square_caps_leave_none(0, 2, 0.0)]
fn an_outline_written_on_is_trimmed(#[case] solid: u8, #[case] cap: u8, #[case] least: f64) {
    let made = shape(
        "sEllipse",
        &format!(
            "Solid = Input {{ Value = {solid} }}, CapStyle = Input {{ Value = {cap} }},
             WriteLength = Input {{ Value = 0 }}, WritePosition = Input {{ Value = 0.25 }}"
        ),
    );
    let layer = layer(&made);
    assert_eq!(
        value(layer, "ADBE Vector Trim End", 0.0),
        Some(Kept::Number(least))
    );
    assert_eq!(
        value(layer, "ADBE Vector Trim Offset", 0.0),
        Some(Kept::Number(90.0))
    );
    // From the right end upwards, as it is written.
    assert_eq!(points(&made, 0.0)[..2], [[50.0, 0.0], [0.0, -50.0]]);
}

/// The names of the groups in `group`, the first on top, each followed by
/// those in it.
fn groups(group: &Group) -> Vec<String> {
    let mut names = Vec::new();
    for child in &group.children {
        if let Child::Group(inner) = child {
            names.extend(inner.name.clone());
            names.extend(groups(inner));
        }
    }
    names
}

#[test]
fn the_last_input_of_a_merge_is_on_top() {
    let made = rendered(
        "A = sEllipse { }, B = sRectangle { },
         S = sMerge { Inputs = { Input1 = Input { SourceOp = \"A\" }, Input10 = Input { SourceOp = \"B\" } } },",
    );
    assert_eq!(groups(&layer(&made).properties), ["S", "B", "A"]);
}

#[test]
fn a_transform_of_shapes_moves_them_about_its_pivot() {
    let made = rendered(
        "A = sEllipse { },
         S = sTransform { Inputs = { Input = Input { SourceOp = \"A\" }, XOffset = Input { Value = 0.1 },
             XPivot = Input { Value = 0.2 }, YSize = Input { Value = -1 }, ZRotation = Input { Value = 10 } } },",
    );
    let layer = layer(&made);
    let pair = |x, y| Some(Kept::Vector2([x, y]));
    assert_eq!(value(layer, "ADBE Vector Anchor", 0.0), pair(40.0, 0.0));
    assert_eq!(value(layer, "ADBE Vector Scale", 0.0), pair(100.0, -100.0));
}

/// The copies of a circle by the `inputs` of what repeats it.
fn copies(inputs: &str) -> Lowered {
    rendered(&format!(
        "A = sEllipse {{ }},
         S = sDuplicate {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},"
    ))
}

#[test]
fn copies_are_drawn_besides_the_shape_each_a_step_further() {
    let made = copies(
        "Copies = Input { Value = 3 }, XOffset = Input { Value = 0.1 }, YOffset = Input { Value = 0.05 }",
    );
    let value = |name| value(layer(&made), name, 0.0);
    assert_eq!(groups(&layer(&made).properties), ["S", "A"]);
    assert_eq!(
        value("ADBE Vector Repeater Copies"),
        Some(Kept::Number(4.0))
    );
    assert_eq!(
        value("ADBE Vector Repeater Position"),
        Some(Kept::Vector2([20.0, -10.0]))
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn copies_turn_and_grow_by_the_step() {
    let made = copies(
        "XSize = Input { Value = 0.5 }, YSize = Input { Value = 2 }, ZRotation = Input { Value = 30 }",
    );
    let value = |name| value(layer(&made), name, 0.0);
    // One copy where the file states no number.
    assert_eq!(
        value("ADBE Vector Repeater Copies"),
        Some(Kept::Number(2.0))
    );
    assert_eq!(
        value("ADBE Vector Repeater Scale"),
        Some(Kept::Vector2([50.0, 200.0]))
    );
    assert_eq!(
        value("ADBE Vector Repeater Rotation"),
        Some(Kept::Number(-30.0))
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn copies_that_go_the_way_they_turn_are_named() {
    let made = copies("XOffset = Input { Value = 0.1 }, ZRotation = Input { Value = 30 }");
    assert_eq!(notes(&made), Vec::<String>::new());
    let made = copies(
        "XOffset = Input { Value = 0.1 }, ZRotation = Input { Value = 30 },
         AxisMode = Input { Value = FuID { \"Progressive\" } }",
    );
    assert_eq!(
        notes(&made),
        ["S: copies that go the way they are turned (all the same way)"]
    );
}

#[test]
fn copies_are_bounded_and_never_fewer_than_the_shape() {
    for (stated, expected) in [("-4", 1.0), ("1e12", 10_001.0)] {
        let made = copies(&format!("Copies = Input {{ Value = {stated} }}"));
        assert_eq!(
            value(layer(&made), "ADBE Vector Repeater Copies", 0.0),
            Some(Kept::Number(expected))
        );
    }
}

#[rstest]
#[case::bent("sBend", &["S: `sBend` (its input goes through as it is)"])]
#[case::wire("PipeRouter", &[])]
fn a_shape_tool_it_does_not_draw_is_named(#[case] kind: &str, #[case] named: &[&str]) {
    let made = rendered(&format!(
        "A = sEllipse {{ }}, S = {kind} {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, Rows = Input {{ Value = 3 }} }} }},"
    ));
    assert_eq!(groups(&layer(&made).properties), ["A"]);
    assert_eq!(notes(&made), named);
}

#[test]
fn a_shape_that_is_off_draws_nothing() {
    let made = rendered("S = sEllipse { PassThrough = true },");
    assert_eq!(groups(&layer(&made).properties), Vec::<String>::new());
}

#[test]
fn a_painted_line_lies_over_the_picture() {
    let made = lowered(
        "A = Background { },
         Line = PolylineStroke { Inputs = { BrushShape = Input { Value = FuID { \"RectBrush\" } },
             [\"RectBrush.Size\"] = Input { Value = 0.05 }, Center = Input { Value = { 0.5, 0.5 } },
             WriteOnEnd = Input { Value = 0.5 },
             Polyline = Input { Value = Polyline { Points = { { X = -0.2, Y = 0 }, { X = 0.2, Y = 0 } } } } } },
         T = Paint { Inputs = { Input = Input { SourceOp = \"A\" },
             Paint = Input { SourceOp = \"Line\", Source = \"Out\" } } },
         Out = Saver { Inputs = { Input = Input { SourceOp = \"T\" } } },",
    );
    let layers = top(&made);
    assert_eq!(layers.len(), 2);
    let drawn = format!("{:?}", layers[0].properties);
    for (name, number) in [
        ("ADBE Vector Stroke Width", "Number(10.0)"),
        ("ADBE Vector Trim End", "Number(50.0)"),
    ] {
        let at = drawn.find(name).expect(name);
        assert!(
            drawn[at..].find(number).is_some_and(|far| far < 300),
            "{name}"
        );
    }
    assert_eq!(
        notes(&made),
        ["Line: a brush with corners, an upright square at each point (a line with corners)"]
    );
}

/// The two shapes `A` and `B` cut from each other, as `inputs` say.
fn of_two(inputs: &str) -> Lowered {
    rendered(&format!(
        "A = sEllipse {{ }}, B = sRectangle {{ }},
         S = sBoolean {{ Inputs = {{ Input1 = Input {{ SourceOp = \"A\" }},
             Input2 = Input {{ SourceOp = \"B\" }}, {inputs} }} }},"
    ))
}

#[rstest]
#[case::as_usual("", 4.0)]
#[case::either("Union", 2.0)]
#[case::without("Subtract", 3.0)]
#[case::both("Intersection", 4.0)]
#[case::one("Xor", 5.0)]
fn two_shapes_are_one_outline(#[case] operation: &str, #[case] mode: f64) {
    let stated = match operation {
        "" => String::new(),
        operation => format!("Operation = Input {{ Value = FuID {{ \"{operation}\" }} }}"),
    };
    let made = of_two(&stated);
    assert_eq!(
        value(layer(&made), "ADBE Vector Merge Type", 0.0),
        Some(Kept::Number(mode))
    );
    // It is painted once, by the tool.
    let drawn = format!("{:?}", layer(&made).properties);
    assert_eq!(drawn.matches("ADBE Vector Graphic - Fill").count(), 1);
}

#[test]
fn a_grid_is_three_by_three_about_the_shape() {
    let made = rendered(
        "A = sEllipse { },
         S = sGrid { Inputs = { Input = Input { SourceOp = \"A\" },
             XOffset = Input { Value = 0.1 }, YOffset = Input { Value = 0.2 } } },",
    );
    let drawn = format!("{:?}", layer(&made).properties);
    assert_eq!(drawn.matches("ADBE Vector Repeater Copies").count(), 2);
    assert_eq!(
        value(layer(&made), "ADBE Vector Repeater Copies", 0.0),
        Some(Kept::Number(3.0))
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn an_outline_of_a_rectangle_goes_against_the_clock_from_its_right() {
    let made = rendered(
        "A = sRectangle { Inputs = { Width = Input { Value = 0.3 }, Height = Input { Value = 0.1 } } },
         S = sOutline { Inputs = { Input = Input { SourceOp = \"A\" },
             WritePosition = Input { Value = 0.25 }, WriteLength = Input { Value = 0.5 } } },",
    );
    let number = |name| match value(layer(&made), name, 0.0) {
        Some(Kept::Number(n)) => n,
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(number("ADBE Vector Trim Offset"), 90.0);
    let around = [
        [30.0, 0.0],
        [30.0, -10.0],
        [-30.0, -10.0],
        [-30.0, 10.0],
        [30.0, 10.0],
    ];
    assert!(
        near(&points(&made, 0.0), &around),
        "{:?}",
        points(&made, 0.0)
    );
    // 0.01 widths thick where the file says nothing.
    assert_eq!(number("ADBE Vector Stroke Width"), 2.0);
}

#[test]
fn a_shape_grows_by_half_the_amount_on_each_side() {
    let made = rendered(
        "A = sEllipse { },
         S = sExpand { Inputs = { Input = Input { SourceOp = \"A\" }, Amount = Input { Value = 0.1 } } },",
    );
    assert_eq!(
        value(layer(&made), "ADBE Vector Offset Amount", 0.0),
        Some(Kept::Number(10.0))
    );
}

#[test]
fn a_text_among_shapes_stays_a_text() {
    let made = rendered(
        "W = sText { Inputs = { StyledText = Input { Value = \"Hello\" } } },
         G = sGrid { Inputs = { Input = Input { SourceOp = \"W\" }, CellsX = Input { Value = 1 },
             CellsY = Input { Value = 4 }, YOffset = Input { Value = 0.1 } } },
         B = sRectangle { },
         S = sMerge { Inputs = { Input1 = Input { SourceOp = \"B\" }, Input2 = Input { SourceOp = \"G\" } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let all = crate::nodes::layers::tests::stacks(&made);
    let kinds = |kind: fn(&crate::model::LayerKind) -> bool| {
        let layers = all.iter().flat_map(|(_, stack)| &stack.layers);
        layers.filter(|layer| kind(&layer.kind)).count()
    };
    assert_eq!(
        kinds(|kind| matches!(kind, crate::model::LayerKind::Text)),
        4
    );
    assert_eq!(
        kinds(|kind| matches!(kind, crate::model::LayerKind::Shape)),
        1
    );
}

#[test]
fn a_filled_shape_is_as_much_larger_as_half_its_border() {
    let made = lowered(
        "S = sStar { Inputs = { BorderWidth = Input { Value = 0.04 },
             JoinStyle = Input { Value = 3 } } },
         R = sRender { Inputs = { Input = Input { SourceOp = \"S\", Source = \"Output\" } } },",
    );
    let written = format!("{:?}", top(&made)[0].properties);
    // Half of 0.04 of a picture 200 px wide, and corners drawn to a point.
    let amount = written.split("ADBE Vector Offset Amount").nth(1);
    let amount = amount.expect("an offset");
    assert!(amount.contains("Number(4.0)") || amount.contains("Number(-4.0)"));
    let join = written.split("ADBE Vector Offset Line Join").nth(1);
    let join = join.expect("a join").split("Number(").nth(1);
    assert!(join.is_some_and(|join| join.starts_with("1.0)")));
    assert_eq!(notes(&made), [""; 0]);
}
