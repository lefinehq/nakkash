//! Unit tests for `src/nodes/layers/shine.rs`: glows, keys and tints.

use super::*;

/// A tint is as light as grey: its parts weighed as light are 0 together.
#[test]
fn a_tone_adds_no_light() {
    for angle in [0.0, 0.25, 0.5, 0.588_220_778, -0.155] {
        let tone = Lowering::tone(angle);
        let light: f64 = tone.iter().zip(LUMA).map(|(part, luma)| part * luma).sum();
        assert!(light.abs() < 1e-12, "{angle}: {light}");
    }
    let red = Lowering::tone(0.0);
    assert!((red[0] - 0.701).abs() < 1e-9 && (red[1] + 0.299).abs() < 1e-9);
}
