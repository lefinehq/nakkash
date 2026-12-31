//! H.264 (`avc1`, `avc3`), decoded by the operating system's decoder where
//! there is one ([D60]): VideoToolbox on macOS, in `toolbox`. The colour of
//! the decoded samples comes from the clip, read here on every platform, so
//! a backend only hands back planes; one loaded at run time for the other
//! platforms slots in beside the system's in `backend`.
//!
//! [D60]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D060-h-264-footage-decodes-through-the-system-decoder.md

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use nakkash_format::{Diagnostic, Kind, Result};

use crate::Decoder;
use crate::avc::Record;
use crate::colour::Colour;
use crate::container::Track;

/// The OpenH264 library offered for decoding where the system has no
/// decoder ([D225]).
///
/// [D225]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D225-h-264-footage-decodes-through-the-fetched-library-off-macos.md
static LIBRARY: OnceLock<PathBuf> = OnceLock::new();

/// Offers the OpenH264 library at `path`, one of the builds `nakkash codecs
/// fetch` keeps, for decoding H.264 where the operating system has no
/// decoder: off macOS. The first offer in a process stands; macOS keeps its
/// own decoder.
pub fn offer_h264_library(path: &Path) {
    // A second offer is the same store's library again.
    let _ = LIBRARY.set(path.to_path_buf());
}

/// Whether H.264 decodes on this platform: through the system's decoder on
/// macOS, through an offered library elsewhere.
pub(crate) fn here() -> bool {
    cfg!(target_os = "macos") || LIBRARY.get().is_some()
}

/// A decoder for the H.264 `track`.
///
/// # Errors
/// An invalid-value diagnostic when the track has no usable `avcC`, its
/// colour cannot be converted, or there is no decoder for it here; the
/// decoder's own failure to set up for it.
pub(crate) fn decoder(track: &Track) -> Result<Box<dyn Decoder>> {
    let (record, length_size, colour) = configuration(track)?;
    backend(track, record, length_size, colour)
}

/// A decoder for the H.264 `track` on the library at `library`, whatever
/// the platform.
///
/// # Errors
/// As [`decoder`], and the library's failure to load.
#[cfg(test)]
pub(crate) fn through_library(track: &Track, library: &Path) -> Result<Box<dyn Decoder>> {
    let (record, length_size, colour) = configuration(track)?;
    crate::library::Avc::new(library, record, length_size, colour)
        .map(|d| Box::new(d) as Box<dyn Decoder>)
}

/// The H.264 `track`'s `avcC`, its NAL unit length size and its colour.
fn configuration(track: &Track) -> Result<(&[u8], usize, Colour)> {
    let record = track
        .extensions
        .iter()
        .find(|(kind, _)| kind == b"avcC")
        .map(|(_, body)| body.as_slice())
        .ok_or_else(|| {
            Diagnostic::new(Kind::Invalid, "H.264 without its configuration (`avcC`)")
                .expected("an H.264 stream with its parameter sets in `avcC`")
        })?;
    let parsed = Record::parse(record)?;
    let colour = Colour::of(track, parsed.sps.signal, parsed.sps.chroma_site)?;
    Ok((record, parsed.length_size, colour))
}

#[cfg(target_os = "macos")]
fn backend(
    track: &Track,
    record: &[u8],
    length_size: usize,
    colour: Colour,
) -> Result<Box<dyn Decoder>> {
    crate::toolbox::System::avc(record, length_size, (track.width, track.height), colour)
        .map(|d| Box::new(d) as Box<dyn Decoder>)
}

#[cfg(not(target_os = "macos"))]
fn backend(
    track: &Track,
    record: &[u8],
    length_size: usize,
    colour: Colour,
) -> Result<Box<dyn Decoder>> {
    let library = LIBRARY
        .get()
        .ok_or_else(|| unsupported_here(&crate::codec_name(track.codec)))?;
    crate::library::Avc::new(library, record, length_size, colour)
        .map(|d| Box::new(d) as Box<dyn Decoder>)
}

/// Why a clip in `codec`, which has a decoder on another platform or with
/// the fetched library, does not decode here.
pub(crate) fn unsupported_here(codec: &str) -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        format!(
            "video in {codec}, which nakkash decodes through the operating system's \
             decoder on macOS and through Cisco's OpenH264 library elsewhere, and \
             the codec store does not keep the library"
        ),
    )
    .expected("the library, which `nakkash codecs fetch` keeps")
}
