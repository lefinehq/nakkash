use vello_cpu::kurbo::Affine;

use super::light_sweep;
use crate::Color;
use crate::effect::{ParamValue, Space};
use crate::pixels::Pixels;

#[test]
fn light_sweep_brightens_pixels_along_its_band_and_cutout_isolates_beam() {
    let mut pixels = Pixels::transparent(100, 100);
    for p in pixels.data_mut() {
        *p = [0.2, 0.2, 0.2, 1.0];
    }
    let space = Space {
        transform: Affine::IDENTITY,
        ..Space::default()
    };
    let values = [
        ParamValue::Number(0.5),
        ParamValue::Point([50.0, 50.0]),
        ParamValue::Number(0.0), // vertical bar at x=50
        ParamValue::Number(40.0),
        ParamValue::Number(0.0),
        ParamValue::Number(4.0),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        ParamValue::Choice(2), // linear
        ParamValue::Choice(0), // add
    ];
    light_sweep(&mut pixels, &values, &space);
    let center = pixels.data()[50 * 100 + 50];
    let far = pixels.data()[50 * 100 + 5];
    assert!(center[0] > 0.65 && center[0] < 0.75, "{center:?}");
    assert!((far[0] - 0.2).abs() < 1e-6, "{far:?}");

    // Cutout keeps only the beam, zero outside.
    let mut cut = Pixels::transparent(100, 100);
    for p in cut.data_mut() {
        *p = [0.2, 0.2, 0.2, 1.0];
    }
    let mut cut_vals = values;
    cut_vals[8] = ParamValue::Choice(2);
    light_sweep(&mut cut, &cut_vals, &space);
    assert!(cut.data()[50 * 100 + 50][3] > 0.45);
    assert_eq!(cut.data()[50 * 100 + 5][3], 0.0);
}
