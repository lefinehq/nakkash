//! Unit tests for `src/nodes/layers/strewn.rs`: what each shape strays by.

use super::*;

/// The original drew the first shapes of the seed 13 so large, with widths
/// from 0.4 to 4.4 and heights from 0.4 to 2.4.
#[test]
fn each_shape_has_a_size_of_its_own() {
    let still = [[0.0; 2]; 3];
    let ranges = Ranges([[0.4, 4.4], [0.4, 2.4], still[0], still[1], still[2]]);
    for (number, wide, high) in [
        (0, 3.5111, 1.6146),
        (1, 4.3639, 1.0254),
        (2, 0.7702, 1.9368),
        (3, 0.8757, 0.4470),
    ] {
        let step = ranges.of(13.0, number);
        assert!((step.size[0] - wide).abs() < 4e-4, "{number}: {step:?}");
        assert!((step.size[1] - high).abs() < 4e-4, "{number}: {step:?}");
    }
}

#[test]
fn a_seed_between_two_is_the_next_and_none_is_below_nothing() {
    let ranges = Ranges([[0.0, 1.0]; 5]);
    assert_eq!(ranges.of(0.5, 3), ranges.of(1.0, 3));
    assert_eq!(ranges.of(-1.0, 3), ranges.of(0.0, 3));
}

#[test]
fn a_step_sizes_then_turns_then_moves() {
    let step = Step {
        to: [1.0, 0.0],
        size: [2.0, 1.0],
        turn: 90.0,
    };
    let [x, y] = step.moves([1.0, 3.0]);
    assert!(
        (x + 2.0).abs() < 1e-12 && (y - 2.0).abs() < 1e-12,
        "{x} {y}"
    );
}
