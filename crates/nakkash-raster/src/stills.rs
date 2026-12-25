//! The still-picture formats a file is read from, as rows of one table:
//! how its files start and the function that reads one. Each reader gives
//! straight-alpha RGBA at 8 bits a channel, taken as sRGB; a kind of file
//! that would need more than that to look right (linear light, inks) is an
//! error that says so, never a picture in the wrong colours.

use std::io::Cursor;

use nakkash_format::{Diagnostic, Kind, Result};
use tiff::decoder::{Decoder as TiffDecoder, DecodingResult};
use tiff::tags::Tag;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::image::Image;

/// A file format pictures are read from.
pub(crate) struct Format {
    /// Its name, as errors write it.
    pub name: &'static str,
    /// Whether a file that starts with these bytes is one of it.
    starts: fn(&[u8]) -> bool,
    /// Reads a whole file of it as straight-alpha RGBA.
    decode: fn(&[u8]) -> Result<Image>,
}

/// The formats a picture is read from.
const FORMATS: &[Format] = &[
    Format {
        name: "PNG",
        starts: |bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        decode: Image::from_png,
    },
    Format {
        name: "JPEG",
        starts: |bytes| bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        decode: jpeg,
    },
    Format {
        name: "TIFF",
        // Little- and big-endian files.
        starts: |bytes| bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        decode: tiff,
    },
    Format {
        name: "WebP",
        starts: |bytes| bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        decode: webp,
    },
    Format {
        name: "BMP",
        // Two letters are little to go by; the size of the header that
        // follows is one of a few, under 256.
        starts: |bytes| {
            bytes.starts_with(b"BM") && matches!(bytes.get(14..18), Some([1..=255, 0, 0, 0]))
        },
        decode: |bytes| crate::bmp::decode(bytes).map_err(|why| error("BMP", why)),
    },
];

/// Reads a picture file's bytes (PNG, JPEG, TIFF, WebP or BMP) into
/// straight-alpha pixels, recognised by how they start: what
/// [`Picture::decode`](crate::Picture::decode) paints, for a caller that
/// reads the pixels themselves (a tracer). Alpha is kept where the file has
/// it. Colours are taken as sRGB. Of a file with several pictures it is the
/// first.
///
/// # Errors
/// An invalid-value diagnostic for bytes of no format the table knows, or
/// that its decoder rejects.
pub fn decode_image(bytes: &[u8]) -> Result<Image> {
    let format = FORMATS
        .iter()
        .find(|format| (format.starts)(bytes))
        .ok_or_else(|| {
            Diagnostic::new(Kind::Invalid, "a file of no picture format").expected(expected())
        })?;
    (format.decode)(bytes)
}

/// The formats, as an accepted form: `a PNG, JPEG or BMP file`.
fn expected() -> String {
    let names: Vec<&str> = FORMATS.iter().map(|format| format.name).collect();
    match names.split_last() {
        Some((last, [])) => format!("a {last} file"),
        Some((last, rest)) => format!("a {} or {last} file", rest.join(", ")),
        None => "a picture file".to_owned(),
    }
}

/// What went wrong reading a file of the format called `name`.
fn error(name: &str, why: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, format!("{name}: {why}")).expected(format!("a {name}"))
}

/// Samples of one, two, three or four channels a pixel (grey, grey and
/// alpha, RGB, RGBA) as RGBA, or `None` for another number of channels.
fn rgba(samples: Vec<u8>, channels: usize) -> Option<Vec<u8>> {
    Some(match channels {
        1 => samples.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        2 => samples
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        3 => samples
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        4 => samples,
        _ => return None,
    })
}

/// Reads a JPEG file as opaque RGBA, whatever its own colour model (grey,
/// YCbCr, CMYK or YCCK).
fn jpeg(bytes: &[u8]) -> Result<Image> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let pixels = decoder.decode().map_err(|e| error("JPEG", e))?;
    let info = decoder
        .info()
        .ok_or_else(|| error("JPEG", "no frame header"))?;
    if decoder.output_colorspace() != Some(ColorSpace::RGBA) {
        return Err(error(
            "JPEG",
            format!("decoded as {:?}, not RGBA", decoder.output_colorspace()),
        ));
    }
    Image::new(u32::from(info.width), u32::from(info.height), pixels)
}

/// Reads a WebP file, lossy or lossless; the first frame of an animated one.
fn webp(bytes: &[u8]) -> Result<Image> {
    let failed = |e: image_webp::DecodingError| error("WebP", e);
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(failed)?;
    let (width, height) = decoder.dimensions();
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| error("WebP", "too large to decode"))?;
    let mut pixels = vec![0; size];
    decoder.read_image(&mut pixels).map_err(failed)?;
    let channels = if decoder.has_alpha() { 4 } else { 3 };
    let pixels = rgba(pixels, channels).unwrap_or_default();
    Image::new(width, height, pixels)
}

/// Reads the first picture of a TIFF file: grey or RGB, with or without
/// alpha, at 8 or 16 bits a sample, its channels interleaved or a plane
/// each. Samples in linear light (floats), inks and palettes are an error.
fn tiff(bytes: &[u8]) -> Result<Image> {
    let failed = |e: tiff::TiffError| error("TIFF", e);
    let mut decoder = TiffDecoder::new(Cursor::new(bytes)).map_err(failed)?;
    let (width, height) = decoder.dimensions().map_err(failed)?;
    let colours = decoder.colortype().map_err(failed)?;
    let mut samples = DecodingResult::U8(Vec::new());
    let layout = decoder.read_image_to_buffer(&mut samples).map_err(failed)?;
    let samples = match samples {
        DecodingResult::U8(samples) if colours.bit_depth() == 8 => samples,
        // To the nearest of 256 levels.
        DecodingResult::U16(samples) if colours.bit_depth() == 16 => samples
            .into_iter()
            .map(|v| ((u32::from(v) * 255 + 32_767) / 65_535) as u8)
            .collect(),
        _ => {
            return Err(error(
                "TIFF",
                format!("samples of {} bits", colours.bit_depth()),
            ));
        }
    };
    let channels = usize::from(colours.num_samples());
    let area = width as usize * height as usize;
    // Which of the channels past the colours is alpha, and whether the
    // colours are already multiplied by it (1) or not (2).
    let extra = decoder
        .find_tag_unsigned_vec::<u16>(Tag::ExtraSamples)
        .map_err(failed)?
        .and_then(|kinds| kinds.first().copied());
    let grey = matches!(
        colours,
        tiff::ColorType::Gray(_) | tiff::ColorType::Multiband { num_samples: 2, .. }
    );
    let coloured = matches!(colours, tiff::ColorType::RGB(_) | tiff::ColorType::RGBA(_));
    if !(grey || coloured) || samples.len() != area * channels {
        return Err(error("TIFF", format!("pixels of {colours:?}")));
    }
    let samples = match layout.planes {
        0 | 1 => samples,
        _ => (0..area)
            .flat_map(|at| (0..channels).map(move |channel| (at, channel)))
            .map(|(at, channel)| samples[channel * area + at])
            .collect(),
    };
    let mut pixels =
        rgba(samples, channels).ok_or_else(|| error("TIFF", format!("pixels of {colours:?}")))?;
    if matches!(channels, 2 | 4) {
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            match extra {
                Some(1) if alpha > 0 => {
                    for colour in &mut pixel[..3] {
                        *colour = ((u32::from(*colour) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
                Some(1 | 2) => {}
                // A channel the file does not call alpha is not.
                _ => pixel[3] = 255,
            }
        }
    }
    Image::new(width, height, pixels)
}

#[cfg(test)]
#[path = "../tests/unit/stills.rs"]
mod tests;
