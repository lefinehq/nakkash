//! Unit tests for `src/render/text.rs`.

use nakkash_raster::kurbo::Point;
use nakkash_scene::ContentState;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::render::tests::{scene, session};

/// The leaves of text layer `layer` (its keys after the id) at `frame`,
/// drawn straight from the module.
fn text_draws(layer: &str, frame: f64) -> Vec<Node> {
    let session = session(&scene(&format!(r#"{{"id":"t",{layer}}}"#)));
    let state = session.frame(frame).unwrap();
    match &state.nodes[0].content {
        ContentState::Text { text, glyphs } => {
            let space = state.nodes[0].space.map(|w| (&state.view, w));
            draws(text, glyphs, space, false)
        }
        other => panic!("not text: {other:?}"),
    }
}

fn glyphs_of(node: &Node) -> &GlyphDraw {
    match node {
        Node::Glyphs(glyphs) => glyphs,
        other => panic!("not glyphs: {other:?}"),
    }
}

/// What each leaf draws: `fill` or the stroke's width.
fn styles(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .map(|node| match &glyphs_of(node).style {
            DrawStyle::Fill(_) => "fill".to_owned(),
            DrawStyle::Stroke(stroke) => format!("stroke {}", stroke.width),
        })
        .collect()
}

#[rstest]
#[case::small(4.5, 4.5 / 24.0)]
#[case::at_the_small_end(9.0, 9.0 / 24.0)]
#[case::half_way(22.5, 22.5 * (1.0 / 24.0 + 1.0 / 32.0) / 2.0)]
#[case::at_the_large_end(36.0, 36.0 / 32.0)]
#[case::large(64.0, 2.0)]
fn faux_bold_thickens_by_a_share_of_the_size(#[case] size: f64, #[case] width: f64) {
    assert!(
        (bold_width(size) - width).abs() < 1e-12,
        "{}",
        bold_width(size)
    );
}

#[test]
fn a_plain_run_is_one_fill() {
    let nodes = text_draws(
        r##""text":"Hi","font":"Inter Variable 20","fill":"#FF0000""##,
        0.0,
    );
    let [leaf] = nodes.as_slice() else {
        panic!("one leaf: {nodes:?}")
    };
    let run = glyphs_of(leaf);
    assert_eq!(run.glyphs.len(), 2);
    assert_eq!(run.size, 20.0);
    assert_eq!(run.glyph_transform, None);
    assert_eq!(
        run.paint,
        Paint::Solid(nakkash_raster::Color::rgba(1.0, 0.0, 0.0, 1.0))
    );
    // Point text starts at the first baseline.
    assert_eq!(run.glyphs[0].y, 0.0);
}

#[rstest]
#[case::fill_over("fill-over", ["stroke 4", "fill"])]
#[case::stroke_over("stroke-over", ["fill", "stroke 4"])]
fn the_paint_order_sets_which_is_drawn_last(#[case] order: &str, #[case] expected: [&str; 2]) {
    let nodes = text_draws(
        &format!(
            r##""text":"Hi","font":"Inter Variable 20","style":{{"stroke":"#000000","stroke-width":4,"paint":"{order}"}}"##
        ),
        0.0,
    );
    assert_eq!(styles(&nodes), expected);
}

#[rstest]
#[case::clear(r##""stroke":"#00000000","stroke-width":4"##)]
#[case::no_width(r##""stroke":"#000000","stroke-width":0"##)]
fn a_stroke_that_leaves_no_mark_is_not_drawn(#[case] style: &str) {
    let nodes = text_draws(
        &format!(r#""text":"Hi","font":"Inter Variable 20","style":{{{style}}}"#),
        0.0,
    );
    assert_eq!(styles(&nodes), ["fill"]);
}

#[test]
fn a_text_stroke_cuts_its_sharp_corners() {
    let nodes = text_draws(
        r##""text":"M","font":"Inter Variable 20","style":{"stroke":"#000000","stroke-width":4}"##,
        0.0,
    );
    let DrawStyle::Stroke(stroke) = &glyphs_of(&nodes[0]).style else {
        panic!("the stroke first: {nodes:?}");
    };
    assert_eq!(stroke.miter_limit, STROKE_MITER_LIMIT);
}

#[test]
fn faux_bold_strokes_the_fill_and_widens_the_stroke() {
    let nodes = text_draws(
        r##""text":"Hi","font":"Inter Variable 36","style":{"faux-bold":true,"stroke":"#000000","stroke-width":2}"##,
        0.0,
    );
    let bold = 36.0 / 32.0;
    assert_eq!(
        styles(&nodes),
        [
            format!("stroke {}", 2.0 + bold),
            "fill".to_owned(),
            format!("stroke {bold}")
        ]
    );
    // The thickening stroke is the fill's colour.
    assert_eq!(glyphs_of(&nodes[1]).paint, glyphs_of(&nodes[2]).paint);
}

#[test]
fn a_translucent_faux_bold_fill_takes_its_alpha_once() {
    let nodes = text_draws(
        r##""text":"Hi","font":"Inter Variable 36","fill":"#FF000080","style":{"faux-bold":true}"##,
        0.0,
    );
    let [Node::Layer(layer)] = nodes.as_slice() else {
        panic!("one layer: {nodes:?}")
    };
    assert_eq!(layer.opacity, 128.0 / 255.0);
    assert!(layer.is_isolated());
    assert_eq!(
        styles(&layer.children),
        ["fill".to_owned(), format!("stroke {}", 36.0 / 32.0)]
    );
    for leaf in &layer.children {
        assert_eq!(
            glyphs_of(leaf).paint,
            Paint::Solid(nakkash_raster::Color::rgba(1.0, 0.0, 0.0, 1.0))
        );
    }
}

#[test]
fn faux_italic_slants_each_glyph_about_its_origin() {
    let nodes = text_draws(
        r#""text":"Hi","font":"Inter Variable 20","style":{"faux-italic":true}"#,
        0.0,
    );
    let slant = glyphs_of(&nodes[0]).glyph_transform.expect("a slant");
    // A point 10 px above the baseline leans right by tan 10.5° of that.
    let top = slant * nakkash_raster::kurbo::Point::new(0.0, -10.0);
    assert!((top.x - 10.0 * 10.5f64.to_radians().tan()).abs() < 1e-12);
    assert_eq!(top.y, -10.0);
    assert_eq!(
        slant * nakkash_raster::kurbo::Point::ORIGIN,
        nakkash_raster::kurbo::Point::ORIGIN
    );
}

#[test]
fn a_grown_glyph_keeps_its_origin_and_grows_before_it_leans() {
    assert_eq!(shape_of(1.0, 1.0, 0.0), None);
    let grown = shape_of(1.007, 2.0, 0.0).expect("a scale");
    assert_eq!(grown * Point::ORIGIN, Point::ORIGIN);
    let corner = grown * Point::new(100.0, -100.0);
    assert!(corner.distance(Point::new(100.7, -201.4)) < 1e-9);
    // The slant leans the grown height.
    let leaning = shape_of(1.007, 1.0, 11.0).expect("a scale and a slant");
    let top = leaning * Point::new(0.0, -100.0);
    assert!((top.x - 100.7 * 11f64.to_radians().tan()).abs() < 1e-9);
}

#[test]
fn a_faux_italic_leans_before_the_scales_stretch_it() {
    // Set at 93 % width: the glyph is stretched up by 1 / 0.93, so the lean
    // of its tops narrows with it.
    let shape = shape_of(1.0, 1.0 / 0.93, 11.0).expect("a slant and a scale");
    let top = shape * Point::new(0.0, -100.0);
    let across = 100.0 * 11f64.to_radians().tan();
    assert!(top.distance(Point::new(across, -100.0 / 0.93)) < 1e-9);
}

#[test]
fn a_faux_italic_leans_by_the_angle_the_style_gives() {
    let nodes = text_draws(
        r#""text":"Hi","font":"Inter Variable 20","style":{"faux-italic":11}"#,
        0.0,
    );
    let slant = glyphs_of(&nodes[0]).glyph_transform.expect("a slant");
    let top = slant * Point::new(0.0, -10.0);
    assert!((top.x - 10.0 * 11f64.to_radians().tan()).abs() < 1e-12);
}

/// Two letters, the second chosen by an animator that sets `offsets`.
fn chosen_second(style: &str, offsets: &str) -> Vec<Node> {
    text_draws(
        &format!(
            r#""text":"ab","font":"Inter Variable 20","style":{{{style}}},"animate":[{{"animator":[{{"range":"char","start":0.5}}],{offsets}}}]"#
        ),
        0.0,
    )
}

#[test]
fn glyphs_in_the_same_state_are_drawn_together() {
    let nodes = chosen_second("", r#""position":[0,10]"#);
    // a, then b moved by a layer of its own.
    let [Node::Glyphs(a), Node::Layer(b)] = nodes.as_slice() else {
        panic!("two draws: {nodes:?}")
    };
    assert_eq!(a.glyphs.len(), 1);
    assert_eq!(b.transform, Affine::translate((0.0, 10.0)));
    assert!(!b.is_isolated());
}

/// The draws of "ab" on a 3D layer at the canvas's centre, whose second
/// glyph an animator moves `z` px in depth.
fn second_in_depth(z: f64) -> Vec<Node> {
    text_draws(
        &format!(
            r#""3d":true,"at":"100 50","text":"ab","font":"Inter Variable 20","animate":[{{"animator":[{{"range":"char","start":0.5}}],"z":{z}}}]"#
        ),
        0.0,
    )
}

/// The default camera's zoom on the 200 px wide test canvas.
fn zoom() -> f64 {
    nakkash_format::property::default_zoom(200.0)
}

#[test]
fn a_glyph_moved_in_depth_scales_about_the_point_in_line_with_the_camera() {
    let mut fixed = Vec::new();
    for (zooms, scale) in [(-0.5, 2.0), (1.0, 0.5), (3.0, 0.25)] {
        let nodes = second_in_depth(zooms * zoom());
        // a in the plane, then b scaled about the point of the layer's
        // plane the default camera sees straight ahead.
        let [Node::Glyphs(a), Node::Layer(b)] = nodes.as_slice() else {
            panic!("two draws: {nodes:?}")
        };
        assert_eq!(a.glyphs.len(), 1);
        let [xx, yx, xy, yy, x, y] = b.transform.as_coeffs();
        for (got, want) in [(xx, scale), (yx, 0.0), (xy, 0.0), (yy, scale)] {
            assert!((got - want).abs() < 1e-9, "{zooms}: {:?}", b.transform);
        }
        fixed.push(Point::new(x / (1.0 - scale), y / (1.0 - scale)));
    }
    // One point, whatever the depth.
    for p in &fixed[1..] {
        assert!(p.distance(fixed[0]) < 1e-6, "{fixed:?}");
    }
}

#[rstest]
#[case::at_the_camera(-1.0)]
#[case::beyond_the_camera(-2.0)]
fn a_glyph_moved_to_or_past_the_camera_is_not_drawn(#[case] zooms: f64) {
    let nodes = second_in_depth(zooms * zoom());
    let [Node::Glyphs(a)] = nodes.as_slice() else {
        panic!("a alone: {nodes:?}")
    };
    assert_eq!(a.glyphs.len(), 1);
}

#[test]
fn glyphs_at_one_depth_are_drawn_together() {
    let nodes = text_draws(
        r#""3d":true,"text":"ab","font":"Inter Variable 20","animate":[{"animator":[{"range":"char"}],"z":-100}]"#,
        0.0,
    );
    let [Node::Layer(both)] = nodes.as_slice() else {
        panic!("one draw: {nodes:?}")
    };
    let [Node::Glyphs(glyphs)] = both.children.as_slice() else {
        panic!("one run: {both:?}")
    };
    assert_eq!(glyphs.glyphs.len(), 2);
}

#[test]
fn a_fading_glyph_with_one_paint_folds_its_opacity() {
    let nodes = chosen_second("", r#""opacity":0.25"#);
    let Node::Glyphs(b) = &nodes[1] else {
        panic!("b drawn straight: {nodes:?}")
    };
    let Paint::Solid(color) = &b.paint else {
        panic!("a colour")
    };
    assert_eq!(color.a, 0.25);
}

#[test]
fn a_fading_glyph_with_fill_and_stroke_fades_as_one_shape() {
    let nodes = chosen_second(
        r##""stroke":"#000000","stroke-width":2"##,
        r#""opacity":0.25"#,
    );
    // a's stroke and fill, then b in a buffer of its own.
    let [_, _, Node::Layer(b)] = nodes.as_slice() else {
        panic!("three draws: {nodes:?}")
    };
    assert_eq!(b.opacity, 0.25);
    assert!(b.is_isolated());
    assert_eq!(styles(&b.children), ["stroke 2", "fill"]);
}

#[test]
fn an_invisible_glyph_is_not_drawn() {
    let nodes = chosen_second("", r#""opacity":0"#);
    let counts: Vec<usize> = nodes.iter().map(|n| glyphs_of(n).glyphs.len()).collect();
    assert_eq!(counts, [1]);
}

#[test]
fn a_glyph_takes_its_animated_colours_and_stroke_width() {
    let nodes = chosen_second(
        r##""stroke":"#000000","stroke-width":2"##,
        r##""fill":"#00FF00","stroke":"#0000FF","stroke-width":3"##,
    );
    // b is not moved, so its stroke and fill follow a's, drawn straight.
    assert_eq!(styles(&nodes), ["stroke 2", "fill", "stroke 3", "fill"]);
    let paint = |i: usize| glyphs_of(&nodes[i]).paint.clone();
    assert_eq!(
        paint(2),
        Paint::Solid(nakkash_raster::Color::rgba(0.0, 0.0, 1.0, 1.0))
    );
    assert_eq!(
        paint(3),
        Paint::Solid(nakkash_raster::Color::rgba(0.0, 1.0, 0.0, 1.0))
    );
}

/// The blurs of the layer `node` draws in: each effect's blurriness and way.
fn blurs_of(node: &Node) -> Vec<(f32, u8)> {
    let Node::Layer(layer) = node else {
        panic!("a blurred glyph is a layer: {node:?}")
    };
    assert_eq!(layer.transform, Affine::IDENTITY);
    layer
        .effects
        .iter()
        .map(|effect| {
            assert_eq!(effect.spec().name, "gaussian-blur");
            match effect.values() {
                [ParamValue::Number(amount), ParamValue::Choice(way), ..] => (*amount, *way),
                other => panic!("a blurriness and a way: {other:?}"),
            }
        })
        .collect()
}

#[rstest]
#[case::both(r#""blur":4"#, vec![(4.0, 0)])]
#[case::apart(r#""blur":[4,2]"#, vec![(4.0, 1), (2.0, 2)])]
#[case::down_only(r#""blur":[0,6]"#, vec![(6.0, 2)])]
fn a_blurred_glyph_is_drawn_in_a_layer_that_blurs_it(
    #[case] blur: &str,
    #[case] expected: Vec<(f32, u8)>,
) {
    let nodes = chosen_second("", blur);
    // a drawn straight, then b in a layer of its own that blurs it.
    let [Node::Glyphs(_), b] = nodes.as_slice() else {
        panic!("two draws: {nodes:?}")
    };
    assert_eq!(blurs_of(b), expected);
}

#[test]
fn a_negative_blur_blurs_nothing() {
    let nodes = chosen_second("", r#""blur":-3"#);
    assert!(nodes.iter().all(|node| matches!(node, Node::Glyphs(_))));
}

#[test]
fn a_shrunk_text_draws_its_glyphs_and_stroke_at_the_fitted_size() {
    let layer = |fit: &str| {
        format!(
            r##""text":"Extraordinarily","font":"Inter Variable 40","style":{{"stroke":"#000000","stroke-width":4}}{fit}"##
        )
    };
    let written = text_draws(&layer(""), 0.0);
    let fitted = text_draws(&layer(r#","fit":"shrink 150x100""#), 0.0);
    let session = session(&scene(&format!(
        r#"{{"id":"t",{}}}"#,
        layer(r#","fit":"shrink 150x100""#)
    )));
    let state = session.frame(0.0).unwrap();
    let ContentState::Text { text, .. } = &state.nodes[0].content else {
        panic!("not text");
    };
    let s = text.layout.scale;
    assert!(s < 1.0 && text.layout.size().width <= 150.0, "{s}");
    assert_eq!(styles(&written), ["stroke 4", "fill"]);
    let DrawStyle::Stroke(stroke) = &glyphs_of(&fitted[0]).style else {
        panic!("the stroke first: {fitted:?}");
    };
    assert!((stroke.width - 4.0 * s).abs() < 1e-4, "{}", stroke.width);
    assert!((f64::from(glyphs_of(&fitted[1]).size) - 40.0 * s).abs() < 1e-3);
}

#[test]
fn a_box_lies_behind_the_letters() {
    let nodes = text_draws(
        r##""text":"Hi yo","font":"Inter Variable 20","style":{"box":{"around":"word",
            "pad":[4,2],"round":3,"fill":"#112233","stroke":"#FFFFFF","stroke-width":2}}"##,
        0.0,
    );
    // Two words, each filled and edged, and then the letters.
    let kinds: Vec<&str> = nodes
        .iter()
        .map(|node| match node {
            Node::Path(path) if matches!(path.style, DrawStyle::Fill(_)) => "fill",
            Node::Path(_) => "edge",
            Node::Glyphs(_) => "letters",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["fill", "edge", "fill", "edge", "letters"]);
}

#[test]
fn a_gradient_is_laid_over_each_letter_anew() {
    let nodes = text_draws(
        r##""text":"Hi","font":"Inter Variable 20","style":{"gradient":{
            "stops":["#FF0000",[0.25,"#00FF00"],"#0000FF"],"angle":90,"around":"char"}}"##,
        0.0,
    );
    assert_eq!(nodes.len(), 2);
    let ends: Vec<(Point, Point)> = nodes
        .iter()
        .map(|node| match &glyphs_of(node).paint {
            Paint::Gradient(gradient) => {
                assert_eq!(gradient.stops.len(), 3);
                match gradient.shape {
                    GradientShape::Linear { start, end } => (start, end),
                    _ => panic!("a line"),
                }
            }
            Paint::Solid(_) => panic!("a gradient"),
        })
        .collect();
    // Down through the middle of each letter.
    for (start, end) in &ends {
        assert!((start.x - end.x).abs() < 1e-9 && end.y > start.y);
    }
    assert!(ends[1].0.x > ends[0].0.x);
}

#[rstest]
#[case::default("", Join::Miter)]
#[case::round(r#","stroke-join":"round""#, Join::Round)]
#[case::bevel(r#","stroke-join":"bevel""#, Join::Bevel)]
fn a_stroke_joins_as_its_style_says(#[case] key: &str, #[case] join: Join) {
    let nodes = text_draws(
        &format!(r##""text":"H","font":"Inter Variable 20","style":{{"stroke":"#FF0000"{key}}}"##),
        0.0,
    );
    let DrawStyle::Stroke(stroke) = &glyphs_of(&nodes[0]).style else {
        panic!("a stroke first");
    };
    assert_eq!(stroke.join, join);
}

#[rstest]
#[case::default("", nakkash_raster::WidthSpace::Layer)]
#[case::screen(r#","stroke-space":"screen""#, nakkash_raster::WidthSpace::Screen)]
#[case::canvas(r#","stroke-space":"canvas""#, nakkash_raster::WidthSpace::Canvas)]
fn a_stroke_is_measured_as_its_style_says(
    #[case] key: &str,
    #[case] space: nakkash_raster::WidthSpace,
) {
    let nodes = text_draws(
        &format!(r##""text":"H","font":"Inter Variable 20","style":{{"stroke":"#FF0000"{key}}}"##),
        0.0,
    );
    let DrawStyle::Stroke(stroke) = &glyphs_of(&nodes[0]).style else {
        panic!("a stroke first");
    };
    assert_eq!(stroke.space, space);
}
