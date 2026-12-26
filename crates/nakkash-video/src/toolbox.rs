//! H.264 and H.265 through macOS's VideoToolbox, by way of `nakkash-videotoolbox`:
//! samples go to the system's decoder in decode order, and each picture it
//! hands back becomes RGBA, with the clip's colour, when it is asked for.

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_videotoolbox::{Biplanar, Error, Record, Samples};

use crate::avc;
use crate::colour::Colour;
use crate::ycbcr::{self, Planes};
use crate::{Decoder, Frame, Output, Picture, hevc};

/// One clip's decompression session.
pub(crate) struct System {
    decoder: nakkash_videotoolbox::Decoder,
    codec: Codec,
    colour: Colour,
}

/// What tells the codecs apart once a session is set up.
#[derive(Debug, Clone, Copy)]
enum Codec {
    /// H.264, with the bytes of the length before each NAL unit.
    Avc(usize),
    /// H.265, with what its configuration says.
    Hevc(hevc::Record),
}

impl Codec {
    fn name(self) -> &'static str {
        match self {
            Codec::Avc(_) => "H.264",
            Codec::Hevc(_) => "H.265",
        }
    }

    /// A session for the stream `record` configures, of `size`.
    fn session(
        self,
        record: &[u8],
        (width, height): (u32, u32),
    ) -> Result<nakkash_videotoolbox::Decoder> {
        let record = match self {
            Codec::Avc(_) => Record::Avc(record),
            Codec::Hevc(_) => Record::Hevc(record),
        };
        nakkash_videotoolbox::Decoder::new(record, width, height).map_err(|e| failed(self, &e))
    }
}

impl System {
    /// A session for the H.264 stream `record` configures, whose samples have
    /// NAL unit lengths of `length_size` bytes, of `size`.
    ///
    /// # Errors
    /// The system's failure, when it has no decoder for the stream.
    pub(crate) fn avc(
        record: &[u8],
        length_size: usize,
        size: (u32, u32),
        colour: Colour,
    ) -> Result<System> {
        System::new(record, Codec::Avc(length_size), size, colour)
    }

    /// A session for the H.265 stream `record` configures, which says
    /// `said`, of `size`.
    ///
    /// # Errors
    /// As [`System::avc`].
    pub(crate) fn hevc(
        record: &[u8],
        said: hevc::Record,
        size: (u32, u32),
        colour: Colour,
    ) -> Result<System> {
        System::new(record, Codec::Hevc(said), size, colour)
    }

    fn new(record: &[u8], codec: Codec, size: (u32, u32), colour: Colour) -> Result<System> {
        Ok(System {
            decoder: codec.session(record, size)?,
            codec,
            colour,
        })
    }
}

impl Decoder for System {
    /// The next sample after a reset is a sync one, which the decoder
    /// starts again from by itself.
    fn reset(&mut self) {}

    fn disposable(&self, sample: &[u8]) -> bool {
        match self.codec {
            Codec::Avc(length_size) => avc::disposable(sample, length_size),
            Codec::Hevc(record) => record.disposable(sample),
        }
    }

    fn decode(&mut self, sample: &[u8]) -> Result<Output> {
        let picture = self
            .decoder
            .decode(sample)
            .map_err(|e| failed(self.codec, &e))?
            .ok_or_else(|| {
                Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "{}: the system's decoder dropped a frame",
                        self.codec.name()
                    ),
                )
                .expected("a frame it decodes")
            })?;
        Ok(Output::Own(Box::new(Decoded {
            picture,
            codec: self.codec,
            colour: self.colour,
        })))
    }
}

/// A picture from the system's decoder, and the colour it is in.
struct Decoded {
    picture: nakkash_videotoolbox::Picture,
    codec: Codec,
    colour: Colour,
}

impl Picture for Decoded {
    fn frame(self: Box<Self>) -> Result<Frame> {
        let colour = self.colour;
        self.picture
            .read(|samples| match samples {
                Samples::Eight(planes) => ycbcr::to_frame(planes_of(planes, 8), colour),
                Samples::Ten(planes) => ycbcr::to_frame(planes_of(planes, 10), colour),
            })
            .map_err(|e| failed(self.codec, &e))
    }
}

fn planes_of<T>(planes: Biplanar<'_, T>, bits: u32) -> Planes<'_, T> {
    Planes {
        width: planes.width,
        height: planes.height,
        luma: planes.luma,
        luma_stride: planes.luma_stride,
        chroma: planes.chroma,
        chroma_stride: planes.chroma_stride,
        bits,
    }
}

fn failed(codec: Codec, e: &Error) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, format!("{}: {e}", codec.name()))
        .expected("a stream the system decodes")
}
