//! Unit tests for `src/fcpxml/value.rs`.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

#[rstest]
#[case::whole("5s", Some(5.0))]
#[case::rational("1001/30000s", Some(1001.0 / 30000.0))]
#[case::zero_over_something("0/1s", Some(0.0))]
#[case::negative("-3/2s", Some(-1.5))]
#[case::decimal("1.25s", Some(1.25))]
#[case::without_its_unit("7", Some(7.0))]
#[case::over_nothing("1/0s", None)]
#[case::words("{{offset}}/25s", None)]
#[case::endless("inf", None)]
#[case::past_any_film("9223372036854775807/1s", None)]
#[case::empty("", None)]
fn a_time_is_a_ratio_of_seconds(#[case] text: &str, #[case] seconds: Option<f64>) {
    assert_eq!(time(text), seconds);
}

#[test]
fn a_rate_is_exactly_what_the_length_of_a_frame_says() {
    assert_eq!(rate("1001/24000s"), Some(24_000.0 / 1001.0));
    assert_eq!(rate("100/2500s"), Some(25.0));
    assert_eq!(rate("0s"), None);
    assert_eq!(rate("-1/25s"), None);
}

#[test]
fn a_level_reads_with_and_without_its_unit() {
    assert_eq!(decibels("-6.5dB"), Some(-6.5));
    assert_eq!(decibels("3"), Some(3.0));
    assert_eq!(decibels("-inf dB"), Some(f64::NEG_INFINITY));
    assert_eq!(decibels("loud"), None);
}

#[test]
fn a_colour_may_leave_out_its_alpha() {
    let alpha = |text: &str| color(text).map(|color| [color.r, color.a]);
    assert_eq!(alpha("0.5 0 1"), Some([0.5, 1.0]));
    assert_eq!(alpha("0.5 0 1 0.25"), Some([0.5, 0.25]));
    assert_eq!(alpha("0.5 0"), None);
}

#[rstest]
#[case::escaped("file:///shoot/a%20b%C3%A9.mov", "/shoot/a bé.mov")]
#[case::on_a_machine("file://localhost/shoot/a.mov", "/shoot/a.mov")]
#[case::without_slashes("file:/a.mov", "/a.mov")]
#[case::beside_the_project("./media/a%20b.mov", "./media/a%20b.mov")]
#[case::an_escape_cut_short("file:///100%", "/100%")]
#[case::no_escape("file:///50%zz", "/50%zz")]
fn a_file_is_where_its_address_says(#[case] address: &str, #[case] stored: &str) {
    assert_eq!(path(address), stored);
}

#[rstest]
#[case::by_its_lines("FFVideoFormat1080p2997", Some(([1920, 1080], 30_000.0 / 1001.0)))]
#[case::by_both_sides("FFVideoFormat3840x2160p24", Some(([3840, 2160], 24.0)))]
#[case::interlaced("FFVideoFormat1080i50", Some(([1920, 1080], 25.0)))]
#[case::of_an_older_kind("FFVideoFormatDV720x480i5994_16x9", Some(([720, 480], 30_000.0 / 1001.0)))]
#[case::of_a_still("FFVideoFormatRateUndefined", None)]
#[case::of_another("SomeFormat1080p30", None)]
fn a_format_may_be_told_by_its_name(#[case] name: &str, #[case] format: Option<([u32; 2], f64)>) {
    assert_eq!(named_format(name), format);
}
