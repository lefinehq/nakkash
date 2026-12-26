//! VP6 (`VP6F`) and VP6 with alpha (`VP6A`), as FLV files carry them
//! ([D313]), through the VP6 decoder of NihAV, vendored under MIT.
//!
//! A sample is an FLV video tag's data after its first byte: a byte of how
//! many px the coded size is cropped by on the right (high four bits) and
//! at the bottom (low four), then the frame. With alpha, three bytes give
//! where the alpha frame starts. Frames are coded bottom row first, as
//! Flash draws them; the decoder turns them up. Their Y′CbCr is BT.601 in
//! limited range, sited between the luma samples.
//!
//! [D313]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D313-vp6-footage-in-flv-files-decodes-through-nihav.md

use nakkash_format::{Diagnostic, Kind, Result};
use nihav_core::codecs::{DecoderError, NADecoderSupport};
use nihav_core::formats::YUV420_FORMAT;
use nihav_core::frame::{NABufferType, NAVideoBufferRef, NAVideoInfo};
use nihav_duck::codecs::vp6::{VP6BR, VP56Decoder, VP56Parser};
use nihav_duck::codecs::vpcommon::{BoolCoder, VP_YUVA420_FORMAT};

use crate::colour::{Colour, Matrix, Site};
use crate::container::Track;
use crate::ycbcr::{self, Planes};
use crate::{Decoder, Frame, Output, Picture};

/// The coded frame of `sample` and the px its size is cropped by, right
/// and bottom.
fn split(sample: &[u8]) -> Option<(&[u8], usize, usize)> {
    let (&adjust, frame) = sample.split_first()?;
    Some((frame, usize::from(adjust >> 4), usize::from(adjust & 0x0f)))
}

/// The size a key frame `sample` shows at, `None` when it has none.
pub(crate) fn size(sample: &[u8], alpha: bool) -> Option<(u32, u32)> {
    let (frame, right, bottom) = split(sample)?;
    let frame = frame.get(if alpha { 3 } else { 0 }..)?;
    // The coder reads its first four bytes whatever their number.
    if frame.len() < 4 {
        return None;
    }
    let mut coder = BoolCoder::new(frame).ok()?;
    let header = VP6BR::new().parse_header(&mut coder).ok()?;
    if !header.is_intra || header.disp_w == 0 || header.disp_h == 0 {
        return None;
    }
    let width = usize::from(header.disp_w) * 16;
    let height = usize::from(header.disp_h) * 16;
    Some((
        u32::try_from(width.checked_sub(right)?).ok()?,
        u32::try_from(height.checked_sub(bottom)?).ok()?,
    ))
}

/// A VP6 decoder for a track; frames refer to the ones before them.
pub(crate) struct Vp6 {
    alpha: bool,
    width: usize,
    height: usize,
    decoder: VP56Decoder,
    support: NADecoderSupport,
    parser: VP6BR,
}

/// The decoder for `track`, in VP6 with alpha when `alpha`.
pub(crate) fn decoder(track: &Track, alpha: bool) -> Result<Box<dyn Decoder>> {
    let (width, height) = (track.width as usize, track.height as usize);
    let mut vp6 = Vp6 {
        alpha,
        width,
        height,
        decoder: VP56Decoder::new(6, alpha, true),
        support: NADecoderSupport::new(),
        parser: VP6BR::new(),
    };
    vp6.start()?;
    Ok(Box::new(vp6))
}

impl Vp6 {
    /// Sets the decoder up for frames of the track's size.
    fn start(&mut self) -> Result<()> {
        let format = match self.alpha {
            true => VP_YUVA420_FORMAT,
            false => YUV420_FORMAT,
        };
        let coded = |px: usize| px.div_ceil(16) * 16;
        let info = NAVideoInfo::new(coded(self.width), coded(self.height), true, format);
        self.decoder = VP56Decoder::new(6, self.alpha, true);
        self.support = NADecoderSupport::new();
        self.parser = VP6BR::new();
        self.decoder
            .init(&mut self.support, info)
            .map_err(|e| failed(e, "setting up"))
    }
}

impl Decoder for Vp6 {
    fn reset(&mut self) {
        self.decoder.flush();
    }

    fn decode(&mut self, sample: &[u8]) -> Result<Output> {
        let (frame, _, _) =
            split(sample).ok_or_else(|| failed(DecoderError::ShortData, "reading"))?;
        let (buffer, _) = self
            .decoder
            .decode_frame(&mut self.support, frame, &mut self.parser)
            .map_err(|e| failed(e, "decoding"))?;
        let NABufferType::Video(buffer) = buffer else {
            return Err(failed(DecoderError::Bug, "decoding"));
        };
        Ok(Output::Own(Box::new(Vp6Picture::of(
            &buffer,
            self.width,
            self.height,
            self.alpha,
        )?)))
    }
}

/// One decoded frame's planes, copied out of the decoder's buffer, which
/// it keeps to predict the frames after: luma, chroma as Cb, Cr pairs, and
/// alpha when it has one.
struct Vp6Picture {
    width: usize,
    height: usize,
    luma: Vec<u8>,
    chroma: Vec<u8>,
    alpha: Option<Vec<u8>>,
}

impl Vp6Picture {
    /// The planes of `buffer` cropped to `width` by `height`.
    fn of(
        buffer: &NAVideoBufferRef<u8>,
        width: usize,
        height: usize,
        alpha: bool,
    ) -> Result<Vp6Picture> {
        let data = buffer.get_data();
        let (planes_w, planes_h) = buffer.get_dimensions(0);
        if planes_w < width || planes_h < height {
            return Err(failed(DecoderError::InvalidData, "reading"));
        }
        let plane = |index: usize, w: usize, h: usize| {
            let (at, stride) = (buffer.get_offset(index), buffer.get_stride(index));
            (0..h)
                .flat_map(|row| &data[at + row * stride..][..w])
                .copied()
                .collect::<Vec<u8>>()
        };
        let (chroma_w, chroma_h) = (width.div_ceil(2), height.div_ceil(2));
        let (u, v) = (plane(1, chroma_w, chroma_h), plane(2, chroma_w, chroma_h));
        let chroma = u.iter().zip(&v).flat_map(|(&cb, &cr)| [cb, cr]).collect();
        Ok(Vp6Picture {
            width,
            height,
            luma: plane(0, width, height),
            chroma,
            alpha: alpha.then(|| plane(3, width, height)),
        })
    }
}

impl Picture for Vp6Picture {
    fn frame(self: Box<Self>) -> Result<Frame> {
        let (width, height) = (self.width, self.height);
        let mut frame = ycbcr::to_frame(
            Planes {
                width,
                height,
                luma: &self.luma,
                luma_stride: width,
                chroma: &self.chroma,
                chroma_stride: width.div_ceil(2) * 2,
                bits: 8,
            },
            Colour {
                matrix: Matrix::Bt601,
                full_range: false,
                site: Site { x: 1, y: 1 },
                hdr: None,
            },
        );
        if let Some(alpha) = &self.alpha {
            for (px, &a) in frame.pixels.chunks_exact_mut(4).zip(alpha) {
                px[3] = a;
            }
        }
        Ok(frame)
    }
}

fn failed(error: DecoderError, doing: &str) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, format!("VP6: {error:?} {doing} a frame"))
        .expected("a VP6 frame as FLV files carry it")
}
