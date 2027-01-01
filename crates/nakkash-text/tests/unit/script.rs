//! Unit tests for `src/script.rs`.

use super::*;
use proptest::prelude::*;
use rstest::rstest;

#[rstest]
#[case::latin("Twenty letters here.", 1.0)]
#[case::turkish("Yirmi harf var şöyle", 1.0)]
#[case::arabic("مرحبا", 0.25)]
#[case::chinese("你好世界你好世界呀", 1.0)]
#[case::japanese_kanji_among_kana("日本です", 1.0)]
#[case::korean("안녕하세요여러분안녕하", 11.0 / 12.0)]
#[case::thai_without_its_marks("ที่นี่", 2.0 / 17.0)]
#[case::both("你好 ok", 2.0 / 9.0 + 3.0 / 20.0)]
#[case::line_breaks_take_no_time("ab\ncd", 0.2)]
#[case::nothing("", 0.0)]
fn words_take_as_long_to_read_as_their_script(#[case] text: &str, #[case] seconds: f64) {
    assert!(
        (reading_time(text) - seconds).abs() < 1e-9,
        "{}",
        reading_time(text)
    );
}

#[test]
fn a_text_is_read_at_the_speed_of_its_script() {
    assert_eq!(
        ["", "Hello", "你好", "こんにちは"].map(|text| reading_speed(text).round()),
        [20.0, 20.0, 9.0, 4.0]
    );
}

#[rstest]
#[case::latin("Hello there", 23.1)]
#[case::no_text("", 23.1)]
#[case::chinese("你好世界", 16.0)]
#[case::japanese("こんにちは", 13.0)]
fn a_line_read_at_a_glance_is_as_wide_as_its_script_allows(#[case] text: &str, #[case] ems: f64) {
    assert!(
        (glance_width(text) - ems).abs() < 1e-9,
        "{}",
        glance_width(text)
    );
}

#[rstest]
#[case::latin("one two  three", &["one ", "two  ", "three"])]
#[case::a_hyphen_stays("well-known fact", &["well-known ", "fact"])]
#[case::chinese_and_its_marks("你好，世界。", &["你", "好，", "世", "界。"])]
#[case::an_opening_mark_keeps_to_what_follows("他说「好」", &["他", "说", "「好」"])]
#[case::latin_within("用Nakkash做", &["用", "Nakkash", "做"])]
#[case::korean_at_its_spaces("안녕 여러분", &["안녕 ", "여러분"])]
#[case::thai_between_words("สวัสดีชาวโลก", &["สวัสดี", "ชาว", "โลก"])]
#[case::nothing("", &[])]
fn a_line_may_end_between_pieces(#[case] text: &str, #[case] expected: &[&str]) {
    assert_eq!(pieces(text), expected);
}

proptest! {
    #[test]
    fn pieces_together_are_the_text(text in "\\PC*") {
        prop_assert_eq!(pieces(&text).concat(), text);
    }
}
