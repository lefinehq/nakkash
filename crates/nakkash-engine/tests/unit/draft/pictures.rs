//! A file on a timeline plays at one speed or not at all.

use rstest::rstest;

use super::*;

#[rstest]
#[case::one_frame(&[0.5], Some(1.0))]
#[case::plain(&[0.0, 0.1, 0.2, 0.3], Some(1.0))]
#[case::fast(&[1.0, 1.25, 1.5], Some(2.5))]
#[case::stops(&[0.3, 0.3, 0.3], None)]
#[case::turns_back(&[0.3, 0.2, 0.1], None)]
#[case::speeds_up(&[0.0, 0.1, 0.4, 0.9], None)]
fn a_run_has_a_speed_when_it_is_steady(#[case] seconds: &[f64], #[case] expected: Option<f64>) {
    let speed = speed(seconds, 10.0);
    match (speed, expected) {
        (Some(speed), Some(expected)) => assert!((speed - expected).abs() < 1e-9, "{speed}"),
        _ => assert_eq!(speed, expected),
    }
}

#[test]
fn an_address_is_a_plain_file_name() {
    assert_eq!(plain("card/über title:1"), "card_über_title_1");
}
