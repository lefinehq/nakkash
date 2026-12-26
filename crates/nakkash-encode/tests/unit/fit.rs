//! Unit tests for `src/fit.rs`: every refusal leads to a file that is not
//! refused.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

const MACOS: Encoders = Encoders {
    aac: true,
    h264: H264::Here,
};
const LINUX: Encoders = Encoders {
    aac: false,
    h264: H264::Fetched,
};
const LINUX_FETCHED: Encoders = Encoders {
    aac: false,
    h264: H264::Here,
};
const ELSEWHERE: Encoders = Encoders {
    aac: false,
    h264: H264::Nowhere,
};

fn advice(container: Container, codec: Codec, sound: bool, encoders: Encoders) -> Option<String> {
    refusal(container, codec, sound, encoders).map(|d| d.expected.expect("advice").into_owned())
}

#[rstest]
#[case::macos(MACOS, None)]
#[case::linux(
    LINUX,
    Some(
        "`nakkash codecs fetch` once, then a `.mov` file, which holds the sound; or a `.wav` file for the sound alone"
    )
)]
#[case::linux_fetched(
    LINUX_FETCHED,
    Some("a `.mov` file, which holds the sound, or a `.wav` file for the sound alone")
)]
#[case::elsewhere(ELSEWHERE, Some("a `.wav` file for the sound alone"))]
fn sound_in_an_mp4_file(#[case] encoders: Encoders, #[case] expected: Option<&str>) {
    let got = advice(Container::Mp4, Codec::Av1, true, encoders);
    assert_eq!(got.as_deref(), expected);
    assert_eq!(advice(Container::Mp4, Codec::Av1, false, encoders), None);
}

#[rstest]
#[case::macos(MACOS, true, "a `.mp4` file for AV1")]
#[case::linux(
    LINUX,
    true,
    "`nakkash codecs fetch` once, then H.264: a `.mov` file holds it and the sound"
)]
#[case::linux_silent(
    LINUX,
    false,
    "a `.mp4` file for AV1, or `nakkash codecs fetch` once for H.264"
)]
#[case::linux_fetched(
    LINUX_FETCHED,
    true,
    "H.264, which a render takes without `--codec`: a `.mov` file holds it and the sound"
)]
#[case::linux_fetched_silent(LINUX_FETCHED, false, "a `.mp4` file for AV1")]
#[case::elsewhere(ELSEWHERE, true, "a `.wav` file for the sound alone")]
fn av1_in_a_quicktime_file(
    #[case] encoders: Encoders,
    #[case] sound: bool,
    #[case] expected: &str,
) {
    let got = advice(Container::Mov, Codec::Av1, sound, encoders);
    assert_eq!(got.as_deref(), Some(expected));
}

/// The two refusals once sent a reader from `.mp4` to `.mov` and back.
#[rstest]
fn no_advice_names_a_file_that_is_refused(
    #[values(MACOS, LINUX, LINUX_FETCHED, ELSEWHERE)] encoders: Encoders,
    #[values(true, false)] sound: bool,
    #[values(Container::Mp4, Container::Mov)] container: Container,
) {
    let Some(advice) = advice(container, Codec::Av1, sound, encoders) else {
        return;
    };
    // After the advice: H.264 is here if it said to fetch it, or to use it.
    let fetched = advice.contains(FETCH_COMMAND);
    let after = Encoders {
        h264: if fetched { H264::Here } else { encoders.h264 },
        ..encoders
    };
    for (name, file) in [(".mp4", Container::Mp4), (".mov", Container::Mov)] {
        if !advice.contains(name) {
            continue;
        }
        let codec = match (file, after.h264) {
            (Container::Mov, H264::Here) => Codec::H264,
            _ => Codec::Av1,
        };
        assert_eq!(refusal(file, codec, sound, after), None, "{advice}");
    }
}
