use rstest::rstest;

use super::*;

/// The `scale` the layer drawing a master at `scale` is written with.
fn written(scale: [f64; 2]) -> Option<Json> {
    let layout = Layout {
        width: 1080,
        height: 1920,
        shown: vec![Shown {
            hide: Vec::new(),
            anchor: [960.0, 540.0],
            position: [540.0, 960.0],
            scale,
        }],
    };
    let wrap = Wrap::new((1920.0, 1080.0), None, Some(layout), None, Vec::new());
    let raw = json!({"nakkash": 1, "size": "1920x1080", "layers": []});
    wrap.apply(&raw)["layers"][0].get("scale").cloned()
}

#[rstest]
#[case::as_large([1.0, 1.0], None)]
#[case::alike([0.5, 0.5], Some(json!(0.5)))]
#[case::stretched([0.5648, 1.0], Some(json!([0.5648, 1.0])))]
fn a_layer_is_written_with_one_scale_or_two(
    #[case] scale: [f64; 2],
    #[case] expected: Option<Json>,
) {
    assert_eq!(written(scale), expected);
}

#[test]
fn a_finding_is_read_back_at_the_smaller_scale() {
    let layout = Layout {
        width: 1080,
        height: 1920,
        shown: vec![Shown {
            hide: Vec::new(),
            anchor: [960.0, 820.0],
            position: [540.0, 1400.0],
            scale: [0.5648, 1.0],
        }],
    };
    let wrap = Wrap::new((1920.0, 1080.0), None, Some(layout), None, Vec::new());
    let address = Address::layer(vec![
        "vary-1".parse().expect("an id"),
        "band".parse().expect("an id"),
    ]);
    let (back, scale) = wrap.read_back(&address).expect("the master's layer");
    assert_eq!(back, Address::layer(vec!["band".parse().expect("an id")]));
    assert_eq!(scale, 0.5648);
}
