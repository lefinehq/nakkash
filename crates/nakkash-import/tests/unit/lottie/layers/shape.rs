//! Unit tests for `src/lottie/layers/shape.rs`.

use pretty_assertions::assert_eq;

use super::*;

#[test]
fn a_web_color_has_three_or_six_digits() {
    let of = |text| {
        let Color { r, g, b, a } = web_color(text);
        [r, g, b, a].map(|n| (n * 255.0).round())
    };
    assert_eq!(of("#ff8000"), [255.0, 128.0, 0.0, 255.0]);
    assert_eq!(of("#0f0"), [0.0, 255.0, 0.0, 255.0]);
    assert_eq!(of("nonsense"), [0.0, 0.0, 0.0, 255.0]);
}

#[test]
fn stops_are_colours_then_alphas() {
    let raw = Raw::Numbers(vec![
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.25,
    ]);
    let Value::Gradient(stops) = gradient(&raw, 2) else {
        panic!("not a gradient");
    };
    let colors: Vec<_> = stops.colors.iter().map(|s| (s.offset, s.color)).collect();
    assert_eq!(
        colors,
        [(0.0, [1.0, 0.0, 0.0, 1.0]), (1.0, [0.0, 0.0, 1.0, 1.0])]
    );
    let alphas: Vec<_> = stops.alphas.iter().map(|s| (s.offset, s.alpha)).collect();
    assert_eq!(alphas, [(0.0, 1.0), (1.0, 0.25)]);
}

#[test]
fn a_stop_stands_at_a_whole_percent_as_the_player_sets_it() {
    let raw = Raw::Numbers(vec![0.345, 1.0, 0.0, 0.0, 0.688, 0.0, 0.0, 1.0]);
    let Value::Gradient(stops) = gradient(&raw, 2) else {
        panic!("not a gradient");
    };
    let offsets: Vec<_> = stops.colors.iter().map(|s| s.offset).collect();
    assert_eq!(offsets, [0.34, 0.69]);
}

#[test]
fn a_path_turned_back_runs_the_other_way_from_the_same_point() {
    let at = |x: f64| Vertex {
        point: [x, 0.0],
        in_tangent: [x, 1.0],
        out_tangent: [x, 2.0],
    };
    let mut stream = Stream::Static(Value::Path(Path {
        closed: true,
        vertices: vec![at(1.0), at(2.0), at(3.0)],
    }));
    backwards(&mut stream);
    let Stream::Static(Value::Path(path)) = stream else {
        panic!("not a path");
    };
    let points: Vec<_> = path.vertices.iter().map(|v| v.point[0]).collect();
    assert_eq!(points, [1.0, 3.0, 2.0]);
    assert_eq!(path.vertices[0].in_tangent, [1.0, 2.0]);
}
