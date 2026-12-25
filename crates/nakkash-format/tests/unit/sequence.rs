use rstest::rstest;

use super::*;

#[rstest]
#[case::padded("a/b_[0008-0011].png", &["a/b_0008.png", "a/b_0011.png"], 4)]
#[case::unpadded("b[8-11].JPG", &["b8.JPG", "b11.JPG"], 4)]
#[case::no_name("a/[00-00].webp", &["a/00.webp", "a/00.webp"], 1)]
#[case::a_bracket_before("a [x]_[1-2].tif", &["a [x]_1.tif", "a [x]_2.tif"], 2)]
#[case::stored_elsewhere(r"C:\a\b_[0-51].jpg", &[r"C:\a\b_0.jpg", r"C:\a\b_51.jpg"], 52)]
fn a_range_names_its_files(#[case] path: &str, #[case] ends: &[&str; 2], #[case] frames: u64) {
    let sequence = Sequence::parse(path).expect("a sequence");
    assert_eq!(sequence.to_string(), path);
    assert_eq!(sequence.frames(), frames);
    assert_eq!(sequence.file(0), ends[0]);
    assert_eq!(sequence.file(frames as u32 - 1), ends[1]);
}

#[rstest]
#[case::one_file("a_0001.png")]
#[case::a_clip("a_[1-2].mov")]
#[case::no_extension("a_[1-2]")]
#[case::backwards("a_[2-1].png")]
#[case::narrower("a_[001-02].png")]
#[case::signs("a_[+1-2].png")]
#[case::too_long("a_[1-99999999999].png")]
#[case::no_digits("a_[-].png")]
#[case::in_the_folder("a_[1-2]/b.png")]
#[case::unclosed("a_[1-2.png")]
fn what_is_no_range_of_pictures_is_one_file(#[case] path: &str) {
    assert_eq!(Sequence::parse(path), None);
}

#[test]
fn a_time_shows_the_frame_it_falls_in() {
    let sequence = Sequence::parse("a_[05-07].png").unwrap();
    let at = |seconds| sequence.shown_at(seconds, 30.0);
    assert_eq!(at(-0.01), None);
    assert_eq!(at(0.0), Some(0));
    assert_eq!(at(0.0333), Some(0));
    assert_eq!(at(1.0 / 30.0), Some(1));
    assert_eq!(at(0.0999), Some(2));
    assert_eq!(at(0.1), None);
    // The whole range of numbers does not overflow.
    let widest = Sequence::parse("a_[0-4294967295].png").unwrap();
    assert_eq!(widest.frames(), 1 << 32);
    assert_eq!(widest.file(u32::MAX), "a_4294967295.png");
}
