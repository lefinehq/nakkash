//! A layer's pixels while its effects run: what the layer drew, as
//! premultiplied RGBA from 0 to 1 per channel, for effects that need to read
//! what was drawn rather than paint over it.

use vello_cpu::kurbo::{Affine, Point, Rect};
use vello_cpu::peniko::ImageAlphaType;
use vello_cpu::{PixelMetadata, Pixmap};

use crate::across::Cut;
use crate::blend::BlendMode;
use crate::memory;
use crate::par;

/// One pixel: premultiplied red, green, blue and alpha, each 0 to 1.
pub type Pixel = [f32; 4];

/// A box of whole pixels: its left, top, right and bottom.
pub(crate) type PixelBox = [usize; 4];

/// `share`, kept within 0 to 1, as the nearest of 256 levels, half a level
/// up: what `(share * 255.0).round() as u8` gives, nothing for what is no
/// number, without the call `round` is where the target has no instruction
/// for it. Taking the whole levels off leaves their fraction exactly.
pub(crate) fn level(share: f32) -> u8 {
    let levels = share.clamp(0.0, 1.0) * 255.0;
    let whole = levels as u8;
    whole + u8::from(levels - f32::from(whole) >= 0.5)
}

/// What a canvas takes of `pixel` ([`Pixels::lay`]): its opacity within 0
/// to 1 and its colours within its opacity, nothing of what is no number,
/// and no negative zero. Taking it twice is taking it once.
pub(crate) fn laid(pixel: Pixel) -> Pixel {
    let within = |c: f32, most: f32| match c > 0.0 {
        true => c.min(most),
        // Zero, below it, or no number.
        false => 0.0,
    };
    let [r, g, b, a] = pixel;
    let a = within(a, 1.0);
    [within(r, a), within(g, a), within(b, a), a]
}

/// The box that holds both `a` and `b`.
fn joined(a: PixelBox, b: PixelBox) -> PixelBox {
    let empty = |[x0, y0, x1, y1]: PixelBox| x0 >= x1 || y0 >= y1;
    match (empty(a), empty(b)) {
        (true, _) => b,
        (_, true) => a,
        _ => [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ],
    }
}

/// The box of the items of `data`, rows of `width`, that `drawn` holds
/// for; empty when it holds for none.
pub(crate) fn box_of<T: Sync>(
    data: &[T],
    width: usize,
    drawn: impl Fn(&T) -> bool + Sync,
) -> PixelBox {
    par::rows_reduce(
        data,
        width,
        |y, row| {
            let first = row.iter().position(&drawn)?;
            let last = row.iter().rposition(&drawn)?;
            Some([first, y, last + 1, y + 1])
        },
        |a, b| match (a, b) {
            (Some(a), Some(b)) => Some(joined(a, b)),
            (a, b) => a.or(b),
        },
    )
    .unwrap_or([0; 4])
}

/// A frame-sized grid of pixels, row by row from the top.
#[derive(Debug)]
pub struct Pixels {
    width: u16,
    height: u16,
    data: Vec<Pixel>,
    /// A box outside which every pixel is clear, each of its bits zero,
    /// where one is known: what is laid from here is laid only there
    /// ([`Pixels::lay`]). `None` once anything may have been written.
    within: Option<PixelBox>,
}

impl PartialEq for Pixels {
    /// Whether they hold the same pixels, whatever is known of where.
    fn eq(&self, other: &Pixels) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.data == other.data
    }
}

impl Clone for Pixels {
    /// A copy, made on every thread: effects copy whole frames to read
    /// while they write, and a copy made on one thread would be most of
    /// the time of a fast effect on many. Its grid may be a block the
    /// store kept, written whole by the copy ([`memory`]).
    fn clone(&self) -> Pixels {
        let data = memory::grid_from(&self.data, |_, pixel| *pixel);
        Pixels {
            width: self.width,
            height: self.height,
            data,
            within: self.within,
        }
    }
}

impl Drop for Pixels {
    /// Gives the grid back to the budget, and its block to the store or the
    /// system ([`memory`]).
    fn drop(&mut self) {
        memory::release(std::mem::take(&mut self.data));
    }
}

impl Pixels {
    /// Whether `other` holds the same bits: stricter than `==`, which
    /// takes the two zeros for one.
    pub(crate) fn same_bits(&self, other: &Pixels) -> bool {
        let bits = |p: &Pixel| p.map(f32::to_bits);
        (self.width, self.height) == (other.width, other.height)
            && (self.data.iter().map(bits)).eq(other.data.iter().map(bits))
    }

    /// `width` by `height` transparent pixels.
    pub fn transparent(width: u16, height: u16) -> Pixels {
        Pixels {
            width,
            height,
            data: memory::cleared(usize::from(width) * usize::from(height)),
            within: Some([0; 4]),
        }
    }

    /// Clear pixels but for those in the box `within`, each the one `make`
    /// gives for its index in the grid.
    pub(crate) fn boxed(
        width: u16,
        height: u16,
        within: PixelBox,
        make: impl Fn(usize) -> Pixel + Sync,
    ) -> Pixels {
        let [x0, y0, x1, y1] = within;
        let wide = usize::from(width);
        // Rows drawn on from edge to edge are written once, rather than
        // cleared and written over.
        let mut pixels = if x0 == 0 && x1 == wide {
            let drawn = y0 * wide..y1 * wide;
            Pixels::made(width, height, |i| match drawn.contains(&i) {
                true => make(i),
                false => [0.0; 4],
            })
        } else {
            let mut pixels = Pixels::transparent(width, height);
            let rows = &mut pixels.data[y0 * wide..y1 * wide];
            par::rows(
                rows,
                wide,
                || (),
                |y, row, ()| {
                    let first = (y0 + y) * wide + x0;
                    for (x, pixel) in row[x0..x1].iter_mut().enumerate() {
                        *pixel = make(first + x);
                    }
                },
            );
            pixels
        };
        pixels.within = Some(within);
        pixels
    }

    /// `width` by `height` pixels, each the one `make` gives for its index,
    /// row by row from the top, made on every thread: a grid made from
    /// another is made into a grid of its own, not into a copy of it.
    pub(crate) fn made(width: u16, height: u16, make: impl Fn(usize) -> Pixel + Sync) -> Pixels {
        let data = memory::grid(usize::from(width) * usize::from(height), make);
        Pixels {
            width,
            height,
            data,
            within: None,
        }
    }

    /// `width` by `height` pixels holding `data`, row by row from the top.
    ///
    /// # Panics
    /// When `data` does not hold `width` × `height` pixels.
    pub fn from_data(width: u16, height: u16, data: Vec<Pixel>) -> Pixels {
        assert_eq!(
            data.len(),
            usize::from(width) * usize::from(height),
            "pixels for every place of the grid"
        );
        memory::made(data.capacity());
        Pixels {
            width,
            height,
            data,
            within: None,
        }
    }

    /// The pixels of a drawn pixmap.
    pub(crate) fn from_pixmap(pixmap: &Pixmap) -> Pixels {
        let bytes = pixmap.data();
        let (width, height) = (pixmap.width(), pixmap.height());
        let wide = usize::from(width);
        let within = box_of(bytes, wide, |p| [p.r, p.g, p.b, p.a] != [0; 4]);
        Pixels::boxed(width, height, within, |i| {
            let p = bytes[i];
            [p.r, p.g, p.b, p.a].map(|c| f32::from(c) / 255.0)
        })
    }

    /// The pixels as a pixmap, each channel rounded to 8 bits and kept
    /// within its alpha, as premultiplied pixels must be.
    pub(crate) fn to_pixmap(&self) -> Pixmap {
        let data = self.bytes(|[r, g, b, a]| {
            let a = level(a);
            let channel = |c: f32| level(c).min(a);
            [channel(r), channel(g), channel(b), a]
        });
        Pixmap::from_parts(
            data,
            self.width,
            self.height,
            PixelMetadata::new(ImageAlphaType::AlphaPremultiplied, true),
        )
    }

    /// The pixels as straight (not premultiplied) RGBA at 8 bits a
    /// channel, row by row: an image's bytes. Each channel is kept within
    /// 0 to 1, and a colour within its alpha, before it is rounded.
    pub(crate) fn to_rgba8(&self) -> Vec<u8> {
        self.bytes(|[r, g, b, a]| {
            let a = a.clamp(0.0, 1.0);
            match level(a) {
                0 => [0; 4],
                alpha => [level(r / a), level(g / a), level(b / a), alpha],
            }
        })
    }

    /// As [`Pixels::to_rgba8`], each channel offset before it is rounded
    /// by an ordered dither: a 4 by 4 Bayer matrix, from half a level down
    /// to half a level up, so a gradient too shallow for 8 bits breaks into
    /// a fine pattern, not steps. The same pixels always give the same
    /// bytes.
    pub(crate) fn to_rgba8_dithered(&self) -> Vec<u8> {
        const BAYER: [[f32; 4]; 4] = [
            [0.0, 8.0, 2.0, 10.0],
            [12.0, 4.0, 14.0, 6.0],
            [3.0, 11.0, 1.0, 9.0],
            [15.0, 7.0, 13.0, 5.0],
        ];
        let width = usize::from(self.width);
        let mut bytes = vec![0; self.data.len() * 4];
        let task = par::task();
        par::rows(
            &mut bytes,
            4 * task,
            || (),
            |run, out, ()| {
                let first = run * task;
                for (i, px) in out.chunks_exact_mut(4).enumerate() {
                    let at = first + i;
                    let offset = (BAYER[(at / width) % 4][(at % width) % 4] + 0.5) / 16.0 - 0.5;
                    let byte = |c: f32| {
                        (c.clamp(0.0, 1.0) * 255.0 + offset)
                            .round()
                            .clamp(0.0, 255.0) as u8
                    };
                    let [r, g, b, a] = self.data[at];
                    let a = a.clamp(0.0, 1.0);
                    let alpha = level(a);
                    px.copy_from_slice(&match alpha {
                        0 => [0; 4],
                        alpha => [byte(r / a), byte(g / a), byte(b / a), alpha],
                    });
                }
            },
        );
        bytes
    }

    /// The four bytes `byte` gives for each pixel, row by row.
    fn bytes(&self, byte: impl Fn(Pixel) -> [u8; 4] + Sync) -> Vec<u8> {
        let mut bytes = vec![0; self.data.len() * 4];
        let task = par::task();
        par::rows(
            &mut bytes,
            4 * task,
            || (),
            |run, out, ()| {
                let first = run * task;
                for (i, px) in out.chunks_exact_mut(4).enumerate() {
                    px.copy_from_slice(&byte(self.data[first + i]));
                }
            },
        );
        bytes
    }

    /// Lays `source`, the same size, on these pixels by `mode`, each of
    /// its pixels first scaled by the share `amount` gives for it, from 0
    /// to 1: how the float canvas composites a layer. As when the pixels
    /// become an 8-bit picture, each source pixel is kept within 0 to 1 and
    /// its colour within its alpha, but nothing is rounded. A stencil or
    /// silhouette ([`BlendMode::keeps_below`]) changes every pixel, also
    /// where the source or the amount leaves nothing.
    pub fn lay(&mut self, source: &Pixels, mode: BlendMode, amount: impl Fn(usize) -> f32 + Sync) {
        debug_assert_eq!(
            (self.width, self.height),
            (source.width, source.height),
            "laid pixels are the canvas's size"
        );
        debug_assert!(
            source.clear_beyond(),
            "nothing is written past the box pixels are known to draw in"
        );
        let all = [0, 0, usize::from(self.width), usize::from(self.height)];
        // Clear pixels leave what is below as it is, unless the mode changes
        // it there too: only the box the source may draw in is laid.
        let within = source.within.filter(|_| !mode.keeps_below());
        self.lay_box(source.data(), all, within.unwrap_or(all), mode, amount);
    }

    /// What a clear canvas holds once these are laid on it as they are,
    /// source-over: what it takes of each ([`laid`]), worked out in place.
    pub(crate) fn laid_on_nothing(mut self) -> Pixels {
        let wide = usize::from(self.width);
        let all = [0, 0, wide, usize::from(self.height)];
        let [x0, y0, x1, y1] = self.within.unwrap_or(all);
        let rows = &mut self.data[y0 * wide..y1 * wide];
        par::rows(
            rows,
            wide,
            || (),
            |_, row, ()| {
                for pixel in &mut row[x0..x1] {
                    *pixel = laid(*pixel);
                }
            },
        );
        self
    }

    /// [`Pixels::lay`] of a drawing kept cut to the box it draws in.
    pub(crate) fn lay_cut(
        &mut self,
        source: &Cut,
        mode: BlendMode,
        amount: impl Fn(usize) -> f32 + Sync,
    ) {
        if mode.keeps_below() {
            return self.lay(&source.whole(), mode, amount);
        }
        let within = source.within();
        self.lay_box(source.data(), within, within, mode, amount);
    }

    /// Lays the part `within` of `source`, whose pixels fill the box `held`
    /// of this grid, on these pixels, as [`Pixels::lay`] says.
    fn lay_box(
        &mut self,
        source: &[Pixel],
        held: PixelBox,
        within: PixelBox,
        mode: BlendMode,
        amount: impl Fn(usize) -> f32 + Sync,
    ) {
        let everywhere = mode.keeps_below();
        let wide = usize::from(self.width);
        self.within = self.within.map(|own| joined(own, within));
        let [x0, y0, x1, y1] = within;
        let lay = |i: usize, below: &mut Pixel, &[r, g, b, a]: &Pixel| {
            // A level that is not a number covers nothing: such a pixel is
            // left out, never laid (and never a panic in the clamps below).
            let a = if a.is_nan() { 0.0 } else { a.clamp(0.0, 1.0) };
            let k = amount(i).clamp(0.0, 1.0);
            let k = if k.is_nan() { 0.0 } else { k };
            if (a <= 0.0 || k <= 0.0) && !everywhere {
                return;
            }
            let within = |c: f32| if c.is_nan() { 0.0 } else { c.clamp(0.0, a) * k };
            *below = mode.lay(*below, [within(r), within(g), within(b), a * k]);
        };
        let rows = &mut self.data[y0 * wide..y1 * wide];
        par::rows(
            rows,
            wide,
            || (),
            |y, row, ()| {
                let first = (y0 + y) * wide + x0;
                let start = (y0 + y - held[1]) * (held[2] - held[0]) + x0 - held[0];
                let from = &source[start..start + (x1 - x0)];
                for (x, (below, pixel)) in row[x0..x1].iter_mut().zip(from).enumerate() {
                    lay(first + x, below, pixel);
                }
            },
        );
    }

    /// Whether every pixel outside the box these are known to draw in is
    /// clear, as it must be.
    fn clear_beyond(&self) -> bool {
        let Some([x0, y0, x1, y1]) = self.within else {
            return true;
        };
        let wide = usize::from(self.width);
        self.data.iter().enumerate().all(|(i, p)| {
            p.map(f32::to_bits) == [0; 4]
                || (x0..x1).contains(&(i % wide)) && (y0..y1).contains(&(i / wide))
        })
    }

    /// Its width in pixels.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Its height in pixels.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Every pixel, row by row from the top.
    pub fn data(&self) -> &[Pixel] {
        &self.data
    }

    /// Every pixel, to change in place.
    pub fn data_mut(&mut self) -> &mut [Pixel] {
        self.within = None;
        &mut self.data
    }

    /// The pixel at `x`, `y`, or transparent outside the grid.
    pub fn get(&self, x: i64, y: i64) -> Pixel {
        match (u16::try_from(x), u16::try_from(y)) {
            (Ok(x), Ok(y)) if x < self.width && y < self.height => {
                self.data[usize::from(y) * usize::from(self.width) + usize::from(x)]
            }
            _ => [0.0; 4],
        }
    }

    /// The colour at the point `x`, `y`, where pixel centres sit at half
    /// steps, blended from the four nearest pixels; transparent beyond the
    /// edges.
    pub fn sample(&self, x: f64, y: f64) -> Pixel {
        let (x, y) = (x - 0.5, y - 0.5);
        if self.width == 0
            || self.height == 0
            || !(x >= -1.0 && x < f64::from(self.width))
            || !(y >= -1.0 && y < f64::from(self.height))
        {
            return [0.0; 4];
        }
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let mix = |a: Pixel, b: Pixel, t: f32| -> Pixel {
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
        };
        let top = mix(self.get(x0, y0), self.get(x0 + 1, y0), fx);
        let bottom = mix(self.get(x0, y0 + 1), self.get(x0 + 1, y0 + 1), fx);
        mix(top, bottom, fy)
    }

    /// [`Pixels::sample`] with the edge pixels repeated beyond the grid:
    /// the point held to the grid's outermost pixel centres first. A grid
    /// of no pixels is transparent everywhere.
    pub fn sample_repeating(&self, x: f64, y: f64) -> Pixel {
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        if width == 0.0 || height == 0.0 {
            return [0.0; 4];
        }
        self.sample(x.clamp(0.5, width - 0.5), y.clamp(0.5, height - 0.5))
    }

    /// The pixels moved by `transform`, in pixels of the grid: the pixel at
    /// a point is the one `transform` brings there, sampled bilinearly. A
    /// move that shrinks the pixels averages that many samples across each
    /// pixel ([`footprint`]), as the original filters a shrunken layer over
    /// the area each pixel covers: one sample would read every second or
    /// third pixel, and a thin line would come out wider or narrower by
    /// where it falls between them (m635, [D245]).
    ///
    /// [D245]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D245-a-shrinking-move-averages-the-area-each-pixel-covers.md
    pub fn transformed(&self, transform: Affine) -> Pixels {
        let back = transform.inverse();
        let mut out = Pixels::transparent(self.width, self.height);
        // A move that flattens the pixels to a line or a point has no
        // finite way back: nothing of them is left to see.
        if !back.as_coeffs().iter().all(|c| c.is_finite()) {
            return out;
        }
        let width = usize::from(self.width);
        // Only the pixels whose four samples can reach what is drawn are
        // worked out ([D93]): a sample of four pixels of `+0.0` mixes to
        // `+0.0` at any finite share, which is what the others already hold.
        //
        // [D93]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D093-glow-and-blurs-do-less-of-the-same-work.md
        let Some([x0, y0, x1, y1]) = self.reached(transform) else {
            return out;
        };
        let across = footprint(back);
        par::rows(
            out.data_mut(),
            width,
            || (),
            |y, row, ()| {
                if y < y0 || y > y1 {
                    return;
                }
                for (x, pixel) in row.iter_mut().enumerate().take(x1 + 1).skip(x0) {
                    *pixel = self.sample_across(back, across, x as f64, y as f64);
                }
            },
        );
        out
    }

    /// The pixel at column `x`, row `y` of a move whose way back is `back`:
    /// the mean of `across` samples ([`footprint`]) spread evenly over the
    /// pixel's square, each blended bilinearly ([`Pixels::sample`]). One
    /// sample a side reads the pixel's centre alone.
    fn sample_across(&self, back: Affine, across: [u32; 2], x: f64, y: f64) -> Pixel {
        let [nx, ny] = across;
        if nx == 1 && ny == 1 {
            let from = back * Point::new(x + 0.5, y + 0.5);
            return self.sample(from.x, from.y);
        }
        let mut sum = [0.0f32; 4];
        for j in 0..ny {
            let dy = (f64::from(j) + 0.5) / f64::from(ny);
            for i in 0..nx {
                let dx = (f64::from(i) + 0.5) / f64::from(nx);
                let from = back * Point::new(x + dx, y + dy);
                let p = self.sample(from.x, from.y);
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
        }
        let share = 1.0 / (nx * ny) as f32;
        sum.map(|c| c * share)
    }

    /// [`Pixels::transformed`] as it was before it worked out only the
    /// pixels that can reach what is drawn: its reference ([D90], rule 7).
    ///
    /// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
    #[cfg(test)]
    pub(crate) fn transformed_reference(&self, transform: Affine) -> Pixels {
        let back = transform.inverse();
        let mut out = Pixels::transparent(self.width, self.height);
        if !back.as_coeffs().iter().all(|c| c.is_finite()) {
            return out;
        }
        let width = usize::from(self.width);
        let across = footprint(back);
        par::each(out.data_mut(), |i, pixel| {
            let (x, y) = ((i % width) as f64, (i / width) as f64);
            *pixel = self.sample_across(back, across, x, y);
        });
        out
    }

    /// The box, first and last column and row, of pixels that are not
    /// `+0.0` in every channel, or `None` when there are none; worked out
    /// over runs of rows on every thread, the same however they are split.
    pub(crate) fn drawn_box(&self) -> Option<[usize; 4]> {
        self.box_matching(|p| p.iter().any(|c| c.to_bits() != 0))
    }

    /// The tight bounding box in grid pixels of pixels with positive alpha,
    /// or `None` when every pixel is transparent.
    pub(crate) fn ink_bounds(&self) -> Option<Rect> {
        let [x0, y0, x1, y1] = self.box_matching(|p| p[3] > 0.0)?;
        Some(Rect::new(
            x0 as f64,
            y0 as f64,
            (x1 + 1) as f64,
            (y1 + 1) as f64,
        ))
    }

    /// The inclusive grid-coordinate box `[x0, y0, x1, y1]` of pixels
    /// satisfying `keep`, worked out deterministically across rows.
    fn box_matching(&self, keep: impl Fn(&Pixel) -> bool + Sync) -> Option<[usize; 4]> {
        let width = usize::from(self.width);
        if width == 0 {
            return None;
        }
        par::rows_reduce(
            &self.data,
            width,
            |y, row| {
                let x0 = row.iter().position(&keep)?;
                let x1 = row.iter().rposition(&keep)?;
                Some([x0, y, x1, y])
            },
            |a, b| match (a, b) {
                (Some(a), Some(b)) => Some([
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]),
                (a, None) => a,
                (None, b) => b,
            },
        )
    }

    /// Of these pixels moved by `transform`, the box of the grid's pixels
    /// whose four samples ([`Pixels::sample`]) may read a pixel that is not
    /// `+0.0`: the image of what is drawn, grown by a pixel for the samples
    /// either side and by two more against rounding; the whole grid where
    /// the move turns or skews, or is too large or small to bound so, and
    /// `None` when nothing is drawn.
    fn reached(&self, transform: Affine) -> Option<[usize; 4]> {
        let [bx0, by0, bx1, by1] = self.drawn_box()?;
        let (width, height) = (usize::from(self.width), usize::from(self.height));
        let whole = Some([0, 0, width - 1, height - 1]);
        let [a, b, c, d, ..] = transform.as_coeffs();
        let bounded = |s: f64| (1e-6..=1e6).contains(&s.abs());
        if b != 0.0 || c != 0.0 || !bounded(a) || !bounded(d) {
            return whole;
        }
        // A point reads pixels x0 and x0 + 1 with x0 = ⌊x − ½⌋: it reads the
        // box when x lies in [bx0 − ½, bx1 + 1½).
        let reach = vello_cpu::kurbo::Rect::new(
            bx0 as f64 - 0.5,
            by0 as f64 - 0.5,
            bx1 as f64 + 1.5,
            by1 as f64 + 1.5,
        );
        let landed = transform.transform_rect_bbox(reach);
        if ![landed.x0, landed.y0, landed.x1, landed.y1]
            .iter()
            .all(|v| v.is_finite())
        {
            return whole;
        }
        // Pixel x is the point x + ½.
        let first = |v: f64, n: usize| ((v - 0.5).floor() - 2.0).clamp(0.0, n as f64) as usize;
        let last = |v: f64, n: usize| ((v - 0.5).ceil() + 2.0).clamp(-1.0, (n - 1) as f64);
        let (x0, y0) = (first(landed.x0, width), first(landed.y0, height));
        let (x1, y1) = (last(landed.x1, width), last(landed.y1, height));
        if x1 < 0.0
            || y1 < 0.0
            || x0 >= width
            || y0 >= height
            || (x1 as usize) < x0
            || (y1 as usize) < y0
        {
            // It lands off the grid: every sample reads nothing.
            return None;
        }
        Some([x0, y0, x1 as usize, y1 as usize])
    }

    /// Each pixel moved from this one towards `other`'s by the share
    /// `amount` gives for it, from 0 (this one) to 1 (`other`'s).
    pub fn mix(&mut self, other: &Pixels, amount: impl Fn(usize) -> f32 + Sync) {
        self.within = None;
        par::each_with(&mut self.data, &other.data, |i, pixel, to| {
            let t = amount(i).clamp(0.0, 1.0);
            for c in 0..4 {
                pixel[c] += (to[c] - pixel[c]) * t;
            }
        });
    }
}

/// How many samples a side [`Pixels::transformed`] averages over each pixel
/// of a move whose way back is `back`: on each axis of the output, as many
/// as the source pixels one output pixel spans, rounded up, from 1 for a
/// move that does not shrink to 16 at most. A move that only turns or
/// slides spans one pixel and keeps its single sample.
pub fn footprint(back: Affine) -> [u32; 2] {
    let [a, b, c, d, ..] = back.as_coeffs();
    // A step of one output pixel along x moves `(a, b)` in the source.
    let count = |span: f64| {
        if !span.is_finite() {
            return 1;
        }
        // A span a hair over a whole number from rounding is that number.
        (span - 1e-6).ceil().clamp(1.0, 16.0) as u32
    };
    [count(a.hypot(b)), count(c.hypot(d))]
}

#[cfg(test)]
#[path = "../tests/unit/pixels.rs"]
mod tests;
