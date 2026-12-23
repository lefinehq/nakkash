use super::*;
use rstest::rstest;

#[rstest]
#[case::one("7", vec![FrameSpan { first: 7, last: 7 }])]
#[case::a_range("0-24", vec![FrameSpan { first: 0, last: 24 }])]
#[case::spaces_around_the_ends("3 - 5", vec![FrameSpan { first: 3, last: 5 }])]
#[case::a_range_of_one("4-4", vec![FrameSpan { first: 4, last: 4 }])]
#[case::sparse_list(
    "0,24,48",
    vec![
        FrameSpan { first: 0, last: 0 },
        FrameSpan { first: 24, last: 24 },
        FrameSpan { first: 48, last: 48 },
    ]
)]
#[case::mixed_ranges_and_frames(
    "0-2, 10, 20 - 22",
    vec![
        FrameSpan { first: 0, last: 2 },
        FrameSpan { first: 10, last: 10 },
        FrameSpan { first: 20, last: 22 },
    ]
)]
fn frames_parse(#[case] text: &str, #[case] expected: Vec<FrameSpan>) {
    assert_eq!(text.parse::<Frames>(), Ok(Frames { spans: expected }));
}

#[rstest]
#[case::backwards("5-3", "`5-3` ends before it starts")]
#[case::not_a_number("x", "`x` is not a frame number; expected `N` or `A-B`")]
#[case::negative("-2", "`` is not a frame number; expected `N` or `A-B`")]
#[case::open_end("2-", "`` is not a frame number; expected `N` or `A-B`")]
#[case::trailing_comma(
    "0,24,",
    "`0,24,` has an empty entry; expected `N`, `A-B`, or a comma-separated list"
)]
fn bad_frames_are_rejected(#[case] text: &str, #[case] message: &str) {
    assert_eq!(text.parse::<Frames>(), Err(message.to_owned()));
}

#[test]
fn resolve_deduplicates_and_checks_bounds() {
    let parsed: Frames = "0-2,2,5,0".parse().unwrap();
    assert_eq!(parsed.resolve(10).unwrap(), vec![0, 1, 2, 5]);
    assert!(parsed.contiguous().is_none());
    assert!(parsed.resolve(5).is_err());

    let single: Frames = "2-4".parse().unwrap();
    assert_eq!(single.contiguous(), Some(2..5));
    assert_eq!(Frames::one(u32::MAX).contiguous(), Some(u32::MAX..u32::MAX));
}

#[test]
fn files_are_numbered_to_five_digits() {
    assert_eq!(file_name(42), "frame-00042.png");
    assert_eq!(file_name(123_456), "frame-123456.png");
}
