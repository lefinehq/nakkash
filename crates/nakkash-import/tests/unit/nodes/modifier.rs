//! Unit tests for `src/nodes/modifier.rs`.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

const NAMES: [&str; 7] = ["Linear", "Quad", "Cubic", "Quart", "Quint", "Sine", "Expo"];

#[rstest]
#[case::straight("Linear", "Quad", "Quad", 0.25)]
#[case::no_ease("Easing", "Linear", "Linear", 0.25)]
#[case::enters("Easing", "Quad", "Linear", 0.0625)]
#[case::leaves("Easing", "Linear", "Quad", 0.4375)]
#[case::each_has_half("Easing", "Cubic", "Quad", 0.0625)]
fn a_shape_is_a_quarter_of_its_way_at(
    #[case] curve: &str,
    #[case] enters: &str,
    #[case] leaves: &str,
    #[case] expected: f64,
) {
    let shape = Shape::named(curve, enters, leaves).expect("a shape");
    assert!((shape.at(0.25) - expected).abs() < 1e-12, "{shape:?}");
}

#[rstest]
#[case("Custom", "Linear", "that follows a curve of its own")]
#[case("Easing", "Bouncy", "that eases by `Bouncy`")]
fn what_is_not_known_is_refused(#[case] curve: &str, #[case] ease: &str, #[case] why: &str) {
    assert_eq!(Shape::named(curve, "Linear", ease), Err(Refusal::new(why)));
}

#[rstest]
#[case(0.0, 8.0)]
#[case(1.0, 4.0)]
#[case(2.0, 12.0)]
#[case(3.0, 3.0)]
fn an_operation_is_known_by_its_number(#[case] number: f64, #[case] expected: f64) {
    let operation = Operation::numbered(number).expect("an operation");
    assert_eq!(operation.of([6.0, 2.0]), expected);
}

#[test]
fn an_operation_of_another_number_is_refused() {
    let why = Operation::numbered(9.0).expect_err("no operation");
    assert_eq!(why, Refusal::new("with the operation numbered 9"));
}

proptest! {
    #[test]
    fn a_shape_goes_from_0_to_1_and_never_back(
        enters in proptest::sample::select(&NAMES[..]),
        leaves in proptest::sample::select(&NAMES[..]),
        part in 0.0..1.0_f64,
        more in 0.0..1.0_f64,
    ) {
        let shape = Shape::named("Easing", enters, leaves).expect("a shape");
        prop_assert!(shape.at(0.0).abs() < 1e-9 && (shape.at(1.0) - 1.0).abs() < 1e-9);
        let later = part + (1.0 - part) * more;
        prop_assert!(shape.at(part) <= shape.at(later) + 1e-9);
    }
}
