//! Unit tests for `src/units.rs`.

use super::*;
use crate::Kind;

#[test]
fn time_parses_frames_and_seconds() {
    assert_eq!("12f".parse::<Time>().unwrap(), Time::Frames(12.0));
    assert_eq!("0.4s".parse::<Time>().unwrap(), Time::Seconds(0.4));
    assert_eq!("5s".parse::<Time>().unwrap().to_frames(30.0), 150.0);
    assert_eq!("12f".parse::<Time>().unwrap().to_frames(60.0), 12.0);
}
#[test]
fn time_rejects_bad_input_with_expected_form() {
    let e = "12".parse::<Time>().unwrap_err();
    assert_eq!(
        (e.kind, e.expected.as_deref()),
        (Kind::Syntax, Some(TIME_EXPECTED))
    );
    assert!("-3f".parse::<Time>().is_err());
    assert!("f".parse::<Time>().is_err());
}
#[test]
fn color_parses_three_six_and_eight_digits() {
    assert_eq!(
        "#FFF".parse::<Color>().unwrap(),
        Color {
            r: 255,
            g: 255,
            b: 255,
            a: 255
        }
    );
    assert_eq!(
        "#0B0D12".parse::<Color>().unwrap(),
        Color {
            r: 11,
            g: 13,
            b: 18,
            a: 255
        }
    );
    assert_eq!("#00000033".parse::<Color>().unwrap().a, 0x33);
    let e = "red".parse::<Color>().unwrap_err();
    assert_eq!(
        (e.kind, e.expected.as_deref()),
        (Kind::Syntax, Some(COLOR_EXPECTED))
    );
    assert!("#GGG".parse::<Color>().is_err());
}
#[test]
fn size_parses_presets_and_explicit_pixels() {
    assert_eq!(
        "1080p".parse::<Size>().unwrap(),
        Size {
            width: 1920,
            height: 1080
        }
    );
    assert_eq!(
        "720p".parse::<Size>().unwrap(),
        Size {
            width: 1280,
            height: 720
        }
    );
    assert_eq!(
        "4k".parse::<Size>().unwrap(),
        Size {
            width: 3840,
            height: 2160
        }
    );
    assert_eq!(
        "square".parse::<Size>().unwrap(),
        Size {
            width: 1080,
            height: 1080
        }
    );
    assert_eq!(
        "vertical".parse::<Size>().unwrap(),
        Size {
            width: 1080,
            height: 1920
        }
    );
    assert_eq!(
        "640x360".parse::<Size>().unwrap(),
        Size {
            width: 640,
            height: 360
        }
    );
    assert!("0x360".parse::<Size>().is_err());
    assert_eq!("big".parse::<Size>().unwrap_err().kind, Kind::UnknownName);
}
#[test]
fn time_rejects_non_finite_and_malformed_numbers() {
    for bad in ["", "nanf", "inff", "infs", "1.2.3s", "1 s", "12F", "s"] {
        assert!(bad.parse::<Time>().is_err(), "{bad:?} should be rejected");
    }
    assert_eq!("0f".parse::<Time>().unwrap(), Time::Frames(0.0));
}
#[test]
fn color_three_digits_double_each_digit() {
    assert_eq!(
        "#F80".parse::<Color>().unwrap(),
        Color {
            r: 255,
            g: 136,
            b: 0,
            a: 255
        }
    );
    assert_eq!(
        "#abc".parse::<Color>().unwrap(),
        "#AABBCC".parse::<Color>().unwrap()
    );
}
#[test]
fn color_rejects_wrong_lengths_missing_hash_and_non_ascii() {
    for bad in [
        "", "#", "#12", "#1234", "#12345", "#1234567", "FFF", "#ééé", "#+12",
    ] {
        assert!(bad.parse::<Color>().is_err(), "{bad:?} should be rejected");
    }
}
#[test]
fn size_rejects_malformed_explicit_sizes() {
    for bad in [
        "", "640x", "x360", "640x0", "-1x5", "1.5x2", "640X360", "1x2x3",
    ] {
        assert!(bad.parse::<Size>().is_err(), "{bad:?} should be rejected");
    }
}

/// The reason the size grammar gives for `text`; `None` for an unknown name.
fn problem(text: &str) -> Option<SizeProblem<'_>> {
    let mut reason = None;
    let _ = parse_all(text, size, |given| {
        reason = given;
        Diagnostic::syntax("")
    });
    reason
}

#[test]
fn unknown_size_lists_every_named_size_in_order() {
    let e = "8k".parse::<Size>().unwrap_err();
    assert!(problem("8k").is_none());
    assert_eq!(
        e,
        Diagnostic::unknown("size", "8k", table::names(SIZES)).or_expected(EXPLICIT_FORM)
    );
    for (name, size) in SIZES {
        assert_eq!(name.parse::<Size>().unwrap(), *size);
    }
}

#[test]
fn malformed_explicit_size_gives_the_explicit_form() {
    for bad in ["640x", "640x0", "+640x0", "640x+"] {
        let e = bad.parse::<Size>().unwrap_err();
        assert_eq!(
            (e.kind, e.expected.as_deref()),
            (Kind::Syntax, Some(EXPLICIT_EXPECTED)),
            "{bad}"
        );
        assert!(matches!(problem(bad), Some(SizeProblem::Explicit)), "{bad}");
    }
}

#[test]
fn text_after_a_valid_explicit_size_is_named_apart() {
    for (bad, after) in [
        ("640x360 ", " "),
        ("640x360px", "px"),
        ("+640x360 ", " "),
        ("1x2x3", "x3"),
    ] {
        let e = bad.parse::<Size>().unwrap_err();
        assert_eq!(
            (e.kind, e.expected.as_deref()),
            (Kind::Syntax, Some(EXPLICIT_EXPECTED)),
            "{bad}"
        );
        assert!(
            matches!(problem(bad), Some(SizeProblem::Trailing(rest)) if rest == after),
            "{bad}"
        );
    }
}

/// Property tests: the parsers must reject bad text with an error, never panic.
mod never_panics {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn time_color_size_any_string(s in ".*") {
        let _ = s.parse::<Time>();
        let _ = s.parse::<Color>();
        let _ = s.parse::<Size>();
        }

        #[test]
        fn time_color_size_short_printable_ascii(s in "[ -~]{0,40}") {
        let _ = s.parse::<Time>();
        let _ = s.parse::<Color>();
        let _ = s.parse::<Size>();
        }
    }
}
#[test]
fn a_time_in_seconds_within_a_millionth_of_a_frame_is_that_frame() {
    // Frame 15 at 29.97 is 0.5005005…s; six decimals write it past the
    // frame, at a rate itself written to six decimals.
    assert_eq!(Time::Seconds(0.500501).to_frames(29.970001), 15.0);
    assert_eq!(Time::Seconds(1.0 / 30.0).to_frames(30.0), 1.0);
    assert_eq!(Time::Seconds(0.033333).to_frames(30.0), 1.0);
    // A time meant between frames stays there.
    assert_eq!(Time::Seconds(0.5).to_frames(29.97), 0.5 * 29.97);
    assert_eq!(Time::Seconds(0.0167).to_frames(30.0), 0.0167 * 30.0);
    assert_eq!(
        Time::Seconds(0.50051).to_frames(29.970001),
        0.50051 * 29.970001
    );
}
