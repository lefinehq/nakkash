//! What a file can hold on this machine: which codec and whether sound go in
//! a container, and, where they do not, the one step that leads to a file
//! that works.

use nakkash_format::{Diagnostic, Kind, Result};

use crate::h264::{CodecLibraries, FETCH_COMMAND, h264_library_here};
use crate::video::{Codec, Container};

/// The encoders this machine has, as far as a container's choice needs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Encoders {
    /// AAC, which an MP4 file's sound takes.
    aac: bool,
    /// H.264.
    h264: H264,
}

/// Where H.264 comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum H264 {
    /// It is here.
    Here,
    /// [`FETCH_COMMAND`] brings it.
    Fetched,
    /// Nothing nakkash knows of encodes it on this platform.
    Nowhere,
}

impl Encoders {
    /// This machine's, with the codec libraries it keeps.
    fn here(libraries: &CodecLibraries) -> Self {
        let mac = cfg!(target_os = "macos");
        let h264 = match (mac || libraries.h264().is_some(), h264_library_here()) {
            (true, _) => H264::Here,
            (false, Some(_)) => H264::Fetched,
            (false, None) => H264::Nowhere,
        };
        Encoders { aac: mac, h264 }
    }
}

/// Checks that a `container` file made here can hold `codec`, and the
/// scene's sound when it has some, before a frame is drawn.
///
/// # Errors
/// A diagnostic whose advice ends in a file this machine can write.
pub fn check_fit(
    container: Container,
    codec: Codec,
    sound: bool,
    libraries: &CodecLibraries,
) -> Result<()> {
    match refusal(container, codec, sound, Encoders::here(libraries)) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

fn refusal(
    container: Container,
    codec: Codec,
    sound: bool,
    encoders: Encoders,
) -> Option<Diagnostic> {
    // Sound that no MP4 file made here can hold.
    let stranded = sound && !encoders.aac;
    if !container.holds(codec) {
        let expected = match (codec, stranded, encoders.h264) {
            (Codec::Av1, true, H264::Here) => {
                "H.264, which a render takes without `--codec`: a `.mov` file holds it and the sound"
                    .to_owned()
            }
            (Codec::Av1, true, H264::Fetched) => format!(
                "`{FETCH_COMMAND}` once, then H.264: a `.mov` file holds it and the sound"
            ),
            (Codec::Av1, true, H264::Nowhere) => SOUND_ALONE.to_owned(),
            (Codec::Av1, false, H264::Fetched) => {
                format!("a `.mp4` file for AV1, or `{FETCH_COMMAND}` once for H.264")
            }
            _ => {
                let fits: Vec<String> = <Container as strum::VariantNames>::VARIANTS
                    .iter()
                    .filter(|name| {
                        name.parse()
                            .is_ok_and(|other: Container| other.holds(codec))
                    })
                    .map(|name| format!("`.{name}`"))
                    .collect();
                format!("a {} file for {}", fits.join(" or "), codec.label())
            }
        };
        return Some(
            Diagnostic::new(
                Kind::Invalid,
                format!("{} in a `.{container}` file", codec.label()),
            )
            .expected(expected),
        );
    }
    if !stranded || container != Container::Mp4 {
        return None;
    }
    let expected = match encoders.h264 {
        H264::Here => format!("a `.mov` file, which holds the sound, or {SOUND_ALONE}"),
        H264::Fetched => format!(
            "`{FETCH_COMMAND}` once, then a `.mov` file, which holds the sound; or {SOUND_ALONE}"
        ),
        H264::Nowhere => SOUND_ALONE.to_owned(),
    };
    Some(
        Diagnostic::new(
            Kind::Invalid,
            "sound in an MP4 file: this system has no AAC encoder nakkash can use",
        )
        .expected(expected),
    )
}

/// What a scene's sound can always be written to.
const SOUND_ALONE: &str = "a `.wav` file for the sound alone";

#[cfg(test)]
#[path = "../tests/unit/fit.rs"]
mod tests;
