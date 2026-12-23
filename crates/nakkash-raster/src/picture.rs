//! Pictures: image files decoded once into premultiplied pixels that
//! [`ImageDraw`](crate::ImageDraw) leaves paint, shared by every frame that
//! draws them. The codecs and the rasteriser's pixel buffer stay private
//! ([D37]); a caller sees only [`Picture`].
//!
//! The formats are rows of one table, each recognised by how its files
//! start, never by a file name, so a renamed file still decodes and an
//! unknown one is told which formats there are.
//!
//! A picture drawn at under half its size is sampled from a copy halved
//! as often as it takes (a mipmap), so each pixel drawn averages the
//! pixels under it: bilinear sampling of the full picture would read only
//! the few nearest and skip the rest, and a large logo drawn small would
//! come out jagged and shimmering.
//!
//! Drawn small without a turn or a skew, a picture is instead resampled
//! straight onto the target's pixel grid ([D324]): each target pixel is the
//! tent-weighted mean of the full picture's pixels within one target pixel
//! of its centre, along each axis on its own. A halved copy's box widens
//! that footprint and blurs fine edges (a logo's lettering) that the
//! reference keeps sharp; the mipmap stays for turned and 3D draws.
//!
//! [D37]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D037-engines-stay-behind-our-own-types.md
//! [D324]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D324-pictures-drawn-small-resample-onto-the-pixel-grid.md

use std::fmt;
use std::sync::{Arc, OnceLock};

use nakkash_format::{Diagnostic, Kind, Result};
use vello_cpu::kurbo::Affine;
use vello_cpu::peniko::{ImageAlphaType, ImageQuality, ImageSampler};
use vello_cpu::{ImageSource, PixelMetadata, Pixmap};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::image::Image;

/// A file format pictures are read from.
struct Format {
    /// Its name, as errors write it.
    name: &'static str,
    /// The bytes every file of it starts with.
    signature: &'static [u8],
    /// Reads a whole file of it as straight-alpha RGBA.
    decode: fn(&[u8]) -> Result<Image>,
}

/// The formats a picture is read from, recognised by their signatures.
const FORMATS: &[Format] = &[
    Format {
        name: "PNG",
        signature: b"\x89PNG\r\n\x1a\n",
        decode: Image::from_png,
    },
    Format {
        name: "JPEG",
        signature: &[0xFF, 0xD8, 0xFF],
        decode: jpeg,
    },
];

/// Reads a PNG or JPEG file's bytes into straight-alpha pixels, recognised
/// by how they start: what [`Picture::decode`] paints, for a caller that
/// reads the pixels themselves (a tracer). PNG keeps its alpha; JPEG is
/// opaque. Colours are taken as sRGB.
///
/// # Errors
/// An invalid-value diagnostic for bytes of no format the table knows, or
/// that its decoder rejects.
pub fn decode_image(bytes: &[u8]) -> Result<Image> {
    let format = FORMATS
        .iter()
        .find(|format| bytes.starts_with(format.signature))
        .ok_or_else(|| {
            Diagnostic::new(Kind::Invalid, "a file of no picture format").expected(expected())
        })?;
    (format.decode)(bytes)
}

/// A decoded picture, ready to paint: premultiplied pixels behind a shared
/// handle, so cloning one, or putting it in many frames' display lists,
/// copies no pixels.
#[derive(Clone)]
pub struct Picture {
    levels: Arc<Levels>,
}

/// A picture's pixels at full size, and halved again and again for drawing
/// it small.
struct Levels {
    /// The pixels as decoded, premultiplied.
    full: Arc<Pixmap>,
    /// Each half the size of the one before, down to one pixel a side,
    /// made the first time the picture is drawn at under half its size.
    halves: OnceLock<Vec<Arc<Pixmap>>>,
    /// The hash of its pixels and size, made the first time a frame asks
    /// what it draws ([`Picture::content_id`]).
    id: OnceLock<crate::identity::Id>,
}

impl Picture {
    /// Reads a PNG or JPEG file's bytes, recognised by how they start.
    /// PNG keeps its alpha; JPEG is opaque. Colours are taken as sRGB.
    ///
    /// # Errors
    /// An invalid-value diagnostic for bytes of no format the table knows,
    /// or that its decoder rejects, and an out-of-range one for a picture
    /// above 65535 pixels a side.
    pub fn decode(bytes: &[u8]) -> Result<Picture> {
        Picture::from_image(&decode_image(bytes)?)
    }

    /// A picture of `image`'s pixels.
    ///
    /// # Errors
    /// An out-of-range diagnostic for an image above 65535 pixels a side,
    /// which the rasteriser cannot hold, or with no pixels at all.
    pub fn from_image(image: &Image) -> Result<Picture> {
        let side = |pixels: u32| u16::try_from(pixels).ok().filter(|&side| side > 0);
        let (Some(width), Some(height)) = (side(image.width()), side(image.height())) else {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("a {}x{} picture", image.width(), image.height()),
            )
            .expected("1 to 65535 pixels a side"));
        };
        let pixels = Pixmap::from_parts(
            image.pixels().to_vec(),
            width,
            height,
            PixelMetadata::new(ImageAlphaType::Alpha, true),
        );
        Ok(Picture {
            levels: Arc::new(Levels {
                full: Arc::new(pixels),
                halves: OnceLock::new(),
                id: OnceLock::new(),
            }),
        })
    }

    /// What the picture draws, by a hash of its size and pixels: two
    /// pictures of the same pixels have the same identity wherever they
    /// came from, and it is worked out once per picture.
    pub(crate) fn content_id(&self) -> crate::identity::Id {
        *self.levels.id.get_or_init(|| {
            let full = &self.levels.full;
            let mut h = crate::identity::Hasher::new("picture");
            h.u32(u32::from(full.width()));
            h.u32(u32::from(full.height()));
            h.bytes(full.data_as_u8_slice());
            h.id()
        })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        u32::from(self.levels.full.width())
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        u32::from(self.levels.full.height())
    }

    /// The paint that draws it where one of its pixels spans `step` pixels
    /// of the target along its longer side, with that paint's size. Under
    /// half size it samples the largest halved copy whose pixels still span
    /// at least one target pixel, so bilinear sampling skips none of them.
    /// Edge pixels repeat past the sides.
    pub(crate) fn paint(&self, step: f64) -> (vello_cpu::Image, u32, u32) {
        let level = match step {
            step if step > 0.0 && step < 0.5 => (1.0 / step).log2().floor() as usize,
            _ => 0,
        };
        let pixels = match level {
            0 => &self.levels.full,
            level => {
                let halves = self.levels.halves.get_or_init(|| halves(&self.levels.full));
                halves
                    .get(level - 1)
                    .or(halves.last())
                    .unwrap_or(&self.levels.full)
            }
        };
        let paint = vello_cpu::Image {
            image: ImageSource::Pixmap(Arc::clone(pixels)),
            sampler: ImageSampler::new().with_quality(ImageQuality::Medium),
        };
        (paint, u32::from(pixels.width()), u32::from(pixels.height()))
    }

    /// The picture resampled onto the target's pixel grid where `placed`
    /// maps its pixels (one unit a pixel) onto a `target` of that many
    /// pixels: `None` unless `placed` only scales, flips and moves it and
    /// draws it under full size along at least one axis. Each target pixel
    /// is the tent-weighted mean of the picture's pixels within one target
    /// pixel of its centre (or one picture pixel, where it is drawn larger),
    /// so it reads every pixel under it and no more; past the picture's
    /// sides is transparent. Only the target pixels in `target` are made.
    pub(crate) fn on_grid(&self, placed: Affine, target: (u32, u32)) -> Option<OnGrid> {
        let [a, b, c, d, e, f] = placed.as_coeffs();
        let turned = b.abs() > 1e-9 * a.abs() || c.abs() > 1e-9 * d.abs();
        if turned || !(a * d).is_normal() || a.abs().min(d.abs()) >= 1.0 {
            return None;
        }
        let full = &self.levels.full;
        let (width, height) = (usize::from(full.width()), usize::from(full.height()));
        let columns = Taps::along(width, a, e, target.0)?;
        let rows = Taps::along(height, d, f, target.1)?;
        let (across, down) = (columns.len(), rows.len());
        // The picture's rows any target row reads, filtered across first.
        let (first, last) = rows.reads()?;
        let data = full.data();
        let mut wide = vec![0.0f32; (last - first) * across * 4];
        crate::par::rows(
            &mut wide,
            across * 4,
            || (),
            |y, out, ()| {
                let row = &data[(first + y) * width..][..width];
                for (x, pixel) in out.chunks_exact_mut(4).enumerate() {
                    let (start, weights) = columns.at(x);
                    let mut sum = [0.0f32; 4];
                    for (p, w) in row[start..].iter().zip(weights) {
                        sum[0] += w * f32::from(p.r);
                        sum[1] += w * f32::from(p.g);
                        sum[2] += w * f32::from(p.b);
                        sum[3] += w * f32::from(p.a);
                    }
                    pixel.copy_from_slice(&sum);
                }
            },
        );
        let mut bytes = vec![0u8; down * across * 4];
        crate::par::rows(
            &mut bytes,
            across * 4,
            || (),
            |y, out, ()| {
                let (start, weights) = rows.at(y);
                for (x, pixel) in out.chunks_exact_mut(4).enumerate() {
                    let mut sum = [0.0f32; 4];
                    for (r, w) in weights.iter().enumerate() {
                        let from = &wide[((start + r - first) * across + x) * 4..][..4];
                        for (s, v) in sum.iter_mut().zip(from) {
                            *s += w * v;
                        }
                    }
                    // Rounded, colour kept within alpha as premultiplied needs.
                    let alpha = sum[3].round().clamp(0.0, 255.0);
                    for (to, s) in pixel.iter_mut().zip(sum) {
                        *to = s.round().clamp(0.0, alpha) as u8;
                    }
                }
            },
        );
        let pixels = Pixmap::from_parts(
            bytes,
            u16::try_from(across).ok()?,
            u16::try_from(down).ok()?,
            PixelMetadata::new(ImageAlphaType::AlphaPremultiplied, true),
        );
        Some(OnGrid {
            paint: vello_cpu::Image {
                image: ImageSource::Pixmap(Arc::new(pixels)),
                sampler: ImageSampler::new().with_quality(ImageQuality::Low),
            },
            x: columns.from,
            y: rows.from,
            width: across as u32,
            height: down as u32,
        })
    }
}

/// A picture resampled onto the target's pixel grid
/// ([`Picture::on_grid`]): a paint whose pixels are the target's, its
/// top-left pixel at `(x, y)`, `width` by `height` pixels.
pub(crate) struct OnGrid {
    /// The pixels, sampled nearest, to draw one to one.
    pub(crate) paint: vello_cpu::Image,
    /// The target column of its first pixel.
    pub(crate) x: i64,
    /// The target row of its first pixel.
    pub(crate) y: i64,
    /// Its width in target pixels.
    pub(crate) width: u32,
    /// Its height in target pixels.
    pub(crate) height: u32,
}

/// Which picture pixels each target pixel along one axis reads, and how
/// much of each: target pixel `from + i` reads `weights[spans[i]]` from
/// picture pixel `starts[i]` on.
struct Taps {
    /// The first target pixel.
    from: i64,
    /// Each target pixel's first picture pixel.
    starts: Vec<usize>,
    /// Each target pixel's range in `weights`.
    spans: Vec<std::ops::Range<usize>>,
    /// The weights, in order, each target pixel's summing to the share of
    /// its tent that falls on the picture.
    weights: Vec<f32>,
}

impl Taps {
    /// The taps along an axis where picture coordinate `u` (`0..size`)
    /// lands at target coordinate `offset + scale * u`, for the target
    /// pixels it reaches within `0..target`; `None` when it reaches none.
    fn along(size: usize, scale: f64, offset: f64, target: u32) -> Option<Taps> {
        let ends = [offset, offset + scale * size as f64];
        let low = (ends[0].min(ends[1]).floor() as i64 - 1).max(0);
        let high = (ends[0].max(ends[1]).ceil() as i64 + 1).min(i64::from(target));
        if low >= high {
            return None;
        }
        // The tent's half-width in picture pixels: one target pixel, or
        // one picture pixel where those are the larger.
        let radius = (1.0 / scale.abs()).max(1.0);
        let mut taps = Taps {
            from: low,
            starts: Vec::new(),
            spans: Vec::new(),
            weights: Vec::new(),
        };
        for pixel in low..high {
            let centre = (pixel as f64 + 0.5 - offset) / scale;
            let weight = |j: i64| (1.0 - ((j as f64 + 0.5 - centre) / radius).abs()).max(0.0);
            let reach =
                (centre - radius - 0.5).ceil() as i64..=(centre + radius - 0.5).floor() as i64;
            let total: f64 = reach.clone().map(weight).sum();
            let inside = *reach.start().max(&0)..=*reach.end().min(&(size as i64 - 1));
            let start = taps.weights.len();
            let reads = total > 0.0 && inside.start() <= inside.end();
            if reads {
                taps.weights
                    .extend(inside.clone().map(|j| (weight(j) / total) as f32));
            }
            taps.starts
                .push(if reads { *inside.start() as usize } else { 0 });
            taps.spans.push(start..taps.weights.len());
        }
        Some(taps)
    }

    /// How many target pixels.
    fn len(&self) -> usize {
        self.starts.len()
    }

    /// Target pixel `i`'s first picture pixel and weights.
    fn at(&self, i: usize) -> (usize, &[f32]) {
        (self.starts[i], &self.weights[self.spans[i].clone()])
    }

    /// The picture pixels any target pixel reads, as `first..last`;
    /// `None` when none reads any.
    fn reads(&self) -> Option<(usize, usize)> {
        (0..self.len())
            .filter(|&i| !self.spans[i].is_empty())
            .map(|i| (self.starts[i], self.starts[i] + self.spans[i].len()))
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    }
}

/// `full` halved again and again, down to one pixel a side.
fn halves(full: &Pixmap) -> Vec<Arc<Pixmap>> {
    let mut halves: Vec<Arc<Pixmap>> = Vec::new();
    while let Some(next) = half(halves.last().map_or(full, |last| last)) {
        halves.push(Arc::new(next));
    }
    halves
}

/// `pixels` at half its size, each pixel the mean of the two by two it
/// covers (premultiplied, so transparent pixels add no colour); a side of
/// one pixel stays one, and an odd side's last pixel is shared. `None` for
/// a single pixel.
fn half(pixels: &Pixmap) -> Option<Pixmap> {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 1 && height == 1 {
        return None;
    }
    let (half_width, half_height) = ((width / 2).max(1), (height / 2).max(1));
    let data = pixels.data();
    let at = |x: u16, y: u16| {
        data[usize::from(y.min(height - 1)) * usize::from(width) + usize::from(x.min(width - 1))]
    };
    let mut bytes = Vec::with_capacity(usize::from(half_width) * usize::from(half_height) * 4);
    for y in 0..half_height {
        for x in 0..half_width {
            let four = [
                at(2 * x, 2 * y),
                at(2 * x + 1, 2 * y),
                at(2 * x, 2 * y + 1),
                at(2 * x + 1, 2 * y + 1),
            ];
            let mean = |channel: fn(&vello_cpu::color::PremulRgba8) -> u8| {
                let sum: u16 = four.iter().map(|p| u16::from(channel(p))).sum();
                ((sum + 2) / 4) as u8
            };
            bytes.extend([mean(|p| p.r), mean(|p| p.g), mean(|p| p.b), mean(|p| p.a)]);
        }
    }
    Some(Pixmap::from_parts(
        bytes,
        half_width,
        half_height,
        PixelMetadata::new(
            ImageAlphaType::AlphaPremultiplied,
            pixels.may_have_transparency(),
        ),
    ))
}

/// Two pictures are equal when they hold the same pixels.
impl PartialEq for Picture {
    fn eq(&self, other: &Picture) -> bool {
        let (a, b) = (&self.levels.full, &other.levels.full);
        Arc::ptr_eq(a, b)
            || (a.width() == b.width() && a.height() == b.height() && a.data() == b.data())
    }
}

/// Its size, not its pixels.
impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({}x{})", self.width(), self.height())
    }
}

/// The formats a picture is read from, as an accepted form: `a PNG or JPEG file`.
fn expected() -> String {
    let names: Vec<&str> = FORMATS.iter().map(|format| format.name).collect();
    match names.split_last() {
        Some((last, [])) => format!("a {last} file"),
        Some((last, rest)) => format!("a {} or {last} file", rest.join(", ")),
        None => "a picture file".to_owned(),
    }
}

/// Reads a JPEG file as opaque RGBA, whatever its own colour model (grey,
/// YCbCr, CMYK or YCCK).
fn jpeg(bytes: &[u8]) -> Result<Image> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let error = |message: String| Diagnostic::new(Kind::Invalid, message).expected("a JPEG");
    let pixels = decoder.decode().map_err(|e| error(format!("JPEG: {e}")))?;
    let info = decoder
        .info()
        .ok_or_else(|| error("JPEG: no frame header".to_owned()))?;
    if decoder.output_colorspace() != Some(ColorSpace::RGBA) {
        return Err(error(format!(
            "JPEG: decoded as {:?}, not RGBA",
            decoder.output_colorspace()
        )));
    }
    Image::new(u32::from(info.width), u32::from(info.height), pixels)
}

#[cfg(test)]
#[path = "../tests/unit/picture.rs"]
mod tests;
