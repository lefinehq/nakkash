use rstest::rstest;

use super::*;

#[rstest]
#[case("302080 153600 1 0", Some(302_080.0 / 153_600.0))]
#[case("0 1 1 0", Some(0.0))]
#[case("-5120 153600 1 0", Some(-5120.0 / 153_600.0))]
#[case("30", None)]
#[case("1 0 1 0", None)]
#[case("99999999999999 1 1 0", None)]
#[case("a b", None)]
fn times_are_ratios(#[case] text: &str, #[case] seconds: Option<f64>) {
    assert_eq!(time(text), seconds);
}

#[rstest]
#[case("./1/100/101", vec![1, 100, 101])]
#[case("./3/1998675024/1", vec![3, 1_998_675_024, 1])]
#[case("10866", vec![])]
#[case("", vec![])]
fn numbers_lead_to_a_parameter(#[case] text: &str, #[case] ids: Vec<u64>) {
    assert_eq!(channel(text), ids);
}
