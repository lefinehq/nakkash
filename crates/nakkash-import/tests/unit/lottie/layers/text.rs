//! Unit tests for `src/lottie/layers/text.rs`.

use super::*;

#[test]
fn a_box_has_room_for_a_first_line_taller_than_the_leading() {
    // Lines of 118 px set 27.5 px apart, as a file may have them.
    assert!(tallest("CENTER ALIGNED", 1080.0, 118.0, 27.5) > 1.5 * 118.0);
}

#[test]
fn a_box_grows_with_the_lines_its_words_may_break_into() {
    let one = tallest("aa", 100.0, 20.0, 24.0);
    assert_eq!(tallest("aa\naa", 100.0, 20.0, 24.0) - one, 24.0);
    assert!(tallest(&"a".repeat(50), 100.0, 20.0, 24.0) > one + 8.0 * 24.0);
}
