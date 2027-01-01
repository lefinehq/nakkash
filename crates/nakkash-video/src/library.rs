//! H.264 through Cisco's OpenH264 library, loaded at run time from the path
//! the caller offers ([D225]): the library `nakkash codecs fetch` keeps for
//! the encoder ([D184]) decodes too. It reads a byte stream, so each sample's
//! length-prefixed NAL units are given to it with start codes, and a new
//! decoder is first given the parameter sets of `avcC`, one a call (given
//! more than one unit before a picture's slices, it refuses the call).
//!
//! The library holds pictures back and hands them out in the order they
//! show ([`Output::Shown`]); the clip gives each to the sample it is. It is
//! drained only at the end of the track: drained part-way, it runs out of
//! pictures a few samples later.
//!
//! [D184]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D184-h-264-on-linux-from-a-fetched-library.md
//! [D225]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D225-h-264-footage-decodes-through-the-fetched-library-off-macos.md

use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Result};
use openh264::OpenH264API;
use openh264::decoder::{DecodedYUV, Decoder as Library, DecoderConfig, Flush};
use openh264::formats::YUVSource;

use crate::avc;
use crate::colour::Colour;
use crate::ycbcr::{self, Planes};
use crate::{Decoder, Frame, Output, Picture};

/// One clip's decoder on the loaded library.
pub(crate) struct Avc {
    library: PathBuf,
    /// `None` after a reset, until the next sample.
    decoder: Option<Library>,
    /// The parameter sets, each as a byte stream.
    sets: Vec<Vec<u8>>,
    /// Bytes of the length before each NAL unit.
    length_size: usize,
    colour: Colour,
    /// The sample, as a byte stream; kept to reuse its allocation.
    stream: Vec<u8>,
}

impl Avc {
    /// A decoder on the library at `library` for the stream `record`
    /// configures, whose samples have NAL unit lengths of `length_size`
    /// bytes.
    ///
    /// # Errors
    /// An invalid-value diagnostic when `record` is cut short or the
    /// library does not load or set up a decoder.
    pub(crate) fn new(
        library: &Path,
        record: &[u8],
        length_size: usize,
        colour: Colour,
    ) -> Result<Avc> {
        let sets = avc::parameter_sets(record)?
            .into_iter()
            .map(|set| [&START[..], set].concat())
            .collect();
        let mut avc = Avc {
            library: library.to_path_buf(),
            decoder: None,
            sets,
            length_size,
            colour,
            stream: Vec::new(),
        };
        // Load it now, so a library that does not load fails the clip's
        // opening and not its first frame.
        avc.decoder()?;
        Ok(avc)
    }

    /// The decoder, made afresh with the parameter sets after a reset.
    fn decoder(&mut self) -> Result<&mut Library> {
        if self.decoder.is_none() {
            let path = nakkash_machine::library_path(&self.library);
            let api = OpenH264API::from_blob_path(&*path).map_err(|e| {
                Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "the H.264 library `{}` does not load: {e}",
                        self.library.display()
                    ),
                )
                .expected("the OpenH264 library `nakkash codecs fetch` keeps")
            })?;
            let mut decoder = Library::with_api_config(
                api,
                DecoderConfig::new().flush_after_decode(Flush::NoFlush),
            )
            .map_err(failed)?;
            for set in &self.sets {
                decoder.decode(set).map_err(failed)?;
            }
            self.decoder = Some(decoder);
        }
        Ok(self.decoder.as_mut().expect("made above"))
    }

    /// `sample` as a byte stream in `self.stream`.
    fn stream(&mut self, sample: &[u8]) -> Result<()> {
        self.stream.clear();
        let mut rest = sample;
        while !rest.is_empty() {
            let length = rest
                .get(..self.length_size)
                .ok_or_else(|| invalid("a NAL unit length cut short"))?
                .iter()
                .fold(0usize, |n, &b| n << 8 | usize::from(b));
            let unit = rest
                .get(self.length_size..self.length_size + length)
                .ok_or_else(|| invalid("a NAL unit past the end of its sample"))?;
            self.stream.extend_from_slice(&START);
            self.stream.extend_from_slice(unit);
            rest = &rest[self.length_size + length..];
        }
        Ok(())
    }
}

/// The byte stream's start code.
const START: [u8; 4] = [0, 0, 0, 1];

impl Decoder for Avc {
    /// The next sample after a reset is a sync one; a new decoder starts
    /// from it with nothing of the pictures before.
    fn reset(&mut self) {
        self.decoder = None;
    }

    fn disposable(&self, sample: &[u8]) -> bool {
        avc::disposable(sample, self.length_size)
    }

    /// The library starts only from an instantaneous decoding refresh: a
    /// sync sample that is only a recovery point, as an open group of
    /// pictures begins, it refuses with every sample after it.
    fn starts(&self, sample: &[u8]) -> bool {
        avc::instant(sample, self.length_size)
    }

    fn decode(&mut self, sample: &[u8]) -> Result<Output> {
        self.decoder()?;
        self.stream(sample)?;
        let colour = self.colour;
        let decoder = self.decoder.as_mut().expect("made above");
        let picture = decoder.decode(&self.stream).map_err(failed)?;
        Ok(Output::Shown(
            picture
                .map(|yuv| Decoded::of(&yuv, colour))
                .into_iter()
                .collect(),
        ))
    }

    fn drain(&mut self) -> Result<Vec<Box<dyn Picture>>> {
        let colour = self.colour;
        let Some(decoder) = self.decoder.as_mut() else {
            return Ok(Vec::new());
        };
        Ok(decoder
            .flush_remaining()
            .map_err(failed)?
            .iter()
            .map(|yuv| Decoded::of(yuv, colour))
            .collect())
    }
}

/// A picture's planes, copied out of the library: luma, and chroma as Cb,
/// Cr pairs as [`Planes`] reads them.
struct Planar {
    width: usize,
    height: usize,
    luma: Vec<u8>,
    chroma: Vec<u8>,
}

impl Planar {
    /// The picture `yuv`, out of the library's buffers.
    fn of(yuv: &DecodedYUV<'_>) -> Planar {
        let (width, height) = yuv.dimensions();
        let (luma_stride, cb_stride, cr_stride) = yuv.strides();
        let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
        let mut luma = Vec::with_capacity(width * height);
        for row in yuv.y().chunks(luma_stride).take(height) {
            luma.extend_from_slice(&row[..width]);
        }
        let mut chroma = Vec::with_capacity(chroma_width * chroma_height * 2);
        for (cb, cr) in yuv
            .u()
            .chunks(cb_stride)
            .zip(yuv.v().chunks(cr_stride))
            .take(chroma_height)
        {
            chroma.extend(
                cb[..chroma_width]
                    .iter()
                    .zip(&cr[..chroma_width])
                    .flat_map(|(&b, &r)| [b, r]),
            );
        }
        Planar {
            width,
            height,
            luma,
            chroma,
        }
    }
}

/// A picture from the library, and the colour it is in.
struct Decoded {
    planes: Planar,
    colour: Colour,
}

impl Decoded {
    /// The picture `yuv` in `colour`, out of the library's buffers.
    fn of(yuv: &DecodedYUV<'_>, colour: Colour) -> Box<dyn Picture> {
        Box::new(Decoded {
            planes: Planar::of(yuv),
            colour,
        })
    }
}

impl Picture for Decoded {
    fn frame(self: Box<Self>) -> Result<Frame> {
        let p = &self.planes;
        Ok(ycbcr::to_frame(
            Planes {
                width: p.width,
                height: p.height,
                luma: &p.luma,
                luma_stride: p.width,
                chroma: &p.chroma,
                chroma_stride: p.width.div_ceil(2) * 2,
                bits: 8,
            },
            self.colour,
        ))
    }
}

fn invalid(what: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, format!("H.264: {}", what.into()))
        .expected("a stream the OpenH264 library decodes")
}

fn failed(e: openh264::Error) -> Diagnostic {
    invalid(format!("the library: {e}"))
}

#[cfg(test)]
#[path = "../tests/unit/library.rs"]
mod tests;
