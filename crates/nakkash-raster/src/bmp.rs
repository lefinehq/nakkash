//! Reads BMP pictures: a file header, a header that says the size, the bits
//! a pixel takes and how they are packed, then a palette or masks, then
//! rows, from the bottom up unless the height is negative, each padded to a
//! multiple of four bytes.
//!
//! A pixel is an index into the palette (1, 4 or 8 bits, stored whole or in
//! runs), three bytes, or a number that masks take the channels out of (16
//! or 32 bits). There is alpha only where a mask says which bits it is; the
//! fourth byte of other 32-bit files means nothing.

use crate::image::Image;

/// The most pixels a side the rasteriser can hold.
const MOST: usize = u16::MAX as usize;

/// How the pixels are packed.
#[derive(Clone, Copy, PartialEq)]
enum Packing {
    /// Row by row, every pixel written.
    Rows,
    /// Palette indices in runs.
    Runs,
}

/// Little-endian numbers of a file, by place; `None` past its end.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn slice(self, at: usize, length: usize) -> Option<&'a [u8]> {
        self.0.get(at..at.checked_add(length)?)
    }

    fn u16(self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.slice(at, 2)?.try_into().ok()?))
    }

    fn u32(self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.slice(at, 4)?.try_into().ok()?))
    }

    fn i32(self, at: usize) -> Option<i32> {
        self.u32(at).map(u32::cast_signed)
    }
}

/// The channel `mask` takes out of `value`, spread over 0 to 255.
fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let most = u64::from(mask >> mask.trailing_zeros());
    let part = u64::from((value & mask) >> mask.trailing_zeros());
    ((part * 255 + most / 2) / most) as u8
}

/// Reads a whole BMP file as straight-alpha RGBA, or says why it is none
/// that can be read.
pub(crate) fn decode(file: &[u8]) -> Result<Image, String> {
    let bytes = Bytes(file);
    let short = || "the file ends early".to_owned();
    let pixels_at = bytes.u32(10).ok_or_else(short)? as usize;
    let header = bytes.u32(14).ok_or_else(short)? as usize;
    // The first header has 16-bit sizes and three-byte palette colours.
    let first = header == 12;
    if !first && header < 40 {
        return Err(format!("a header of {header} bytes"));
    }
    let (width, height, bits, packing) = if first {
        (
            i32::from(bytes.u16(18).ok_or_else(short)?),
            i32::from(bytes.u16(20).ok_or_else(short)?),
            bytes.u16(24).ok_or_else(short)?,
            0,
        )
    } else {
        (
            bytes.i32(18).ok_or_else(short)?,
            bytes.i32(22).ok_or_else(short)?,
            bytes.u16(28).ok_or_else(short)?,
            bytes.u32(30).ok_or_else(short)?,
        )
    };
    let down = height < 0;
    let (Ok(width), rows) = (usize::try_from(width), height.unsigned_abs() as usize) else {
        return Err(format!("a width of {width}"));
    };
    if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&rows) {
        return Err(format!("{width}x{rows} pixels"));
    }
    let after = 14 + header;
    // Masks are in the header from its second version on, else after it.
    let mask = |nth: usize| bytes.u32(54 + 4 * nth).ok_or_else(short);
    let (packing, masks) = match (packing, bits) {
        (0, 1 | 4 | 8 | 24) => (Packing::Rows, [0; 4]),
        (0, 16) => (Packing::Rows, [0x7C00, 0x03E0, 0x001F, 0]),
        (0, 32) => (Packing::Rows, [0x00FF_0000, 0xFF00, 0xFF, 0]),
        (1, 8) | (2, 4) => (Packing::Runs, [0; 4]),
        (3 | 6, 16 | 32) => {
            let alpha = if header >= 56 || packing == 6 {
                mask(3)?
            } else {
                0
            };
            (Packing::Rows, [mask(0)?, mask(1)?, mask(2)?, alpha])
        }
        _ => return Err(format!("{bits} bits a pixel packed as {packing}")),
    };
    let palette = match bits {
        1 | 4 | 8 => palette(bytes, after, pixels_at, first, bits),
        _ => Vec::new(),
    };
    let colour = |index: u8| palette.get(usize::from(index)).copied();
    let mut out = match packing {
        Packing::Rows => {
            let row = (width * usize::from(bits)).div_ceil(32) * 4;
            // The last row's padding may be missing.
            let last = (width * usize::from(bits)).div_ceil(8);
            let size = row * (rows - 1) + last;
            let stored = bytes.slice(pixels_at, size).ok_or_else(short)?;
            let mut out = Vec::with_capacity(width * rows * 4);
            for row in stored.chunks(row) {
                match bits {
                    24 => out.extend(
                        row.chunks_exact(3)
                            .take(width)
                            .flat_map(|p| [p[2], p[1], p[0], 255]),
                    ),
                    16 | 32 => {
                        let bytes = usize::from(bits / 8);
                        out.extend(row.chunks_exact(bytes).take(width).flat_map(|p| {
                            let value = p.iter().rev().fold(0, |v, &b| v << 8 | u32::from(b));
                            let [r, g, b, a] = masks;
                            let alpha = if a == 0 { 255 } else { channel(value, a) };
                            [
                                channel(value, r),
                                channel(value, g),
                                channel(value, b),
                                alpha,
                            ]
                        }));
                    }
                    // Indices, from the high bits of each byte down.
                    _ => {
                        let bits = usize::from(bits);
                        for x in 0..width {
                            let shift = 8 - bits - x * bits % 8;
                            let index = row[x * bits / 8] >> shift & (0xFF >> (8 - bits)) as u8;
                            out.extend(colour(index).unwrap_or(BLACK));
                        }
                    }
                }
            }
            out
        }
        Packing::Runs => {
            let stored = file.get(pixels_at..).ok_or_else(short)?;
            // A run covers up to 255 pixels in two bytes, and an escape skips
            // as many rows: past that the picture has more than its file says.
            let area = width * rows;
            if area / (255 * 255) > stored.len() {
                return Err(short());
            }
            runs(stored, width, rows, bits == 4)
                .into_iter()
                .flat_map(|index| match index {
                    Some(index) => colour(index).unwrap_or(BLACK),
                    // Pixels the runs skip show nothing.
                    None => [0; 4],
                })
                .collect()
        }
    };
    if !down {
        // Rows are stored from the bottom.
        let row = width * 4;
        for y in 0..rows / 2 {
            let (top, bottom) = out.split_at_mut((rows - 1 - y) * row);
            top[y * row..][..row].swap_with_slice(&mut bottom[..row]);
        }
    }
    Image::new(width as u32, rows as u32, out).map_err(|e| e.message)
}

/// What an index past the palette shows.
const BLACK: [u8; 4] = [0, 0, 0, 255];

/// The palette's colours: as many as the header says, or as the pixels'
/// `bits` can name, or as fit before the pixels.
fn palette(bytes: Bytes<'_>, at: usize, end: usize, first: bool, bits: u16) -> Vec<[u8; 4]> {
    let all = 1usize << bits;
    let size = if first { 3 } else { 4 };
    let said = match first {
        true => 0,
        false => bytes.u32(46).unwrap_or(0) as usize,
    };
    let colours = if said == 0 { all } else { said.min(all) };
    (0..colours)
        .map(|nth| at + nth * size)
        .take_while(|&at| at + size <= end)
        .map_while(|at| bytes.slice(at, 3))
        .map(|c| [c[2], c[1], c[0], 255])
        .collect()
}

/// The indices of a picture stored in runs, in the order its rows are
/// stored: `None` for those the runs skip. A run past the end of its row, or
/// a file that stops early, leaves the rest as it is.
fn runs(stored: &[u8], width: usize, rows: usize, nibbles: bool) -> Vec<Option<u8>> {
    let mut out = vec![None; width * rows];
    let (mut x, mut y) = (0, 0);
    let mut put = |x: &mut usize, y: usize, index: u8| {
        if *x < width && y < rows {
            out[y * width + *x] = Some(index);
        }
        *x += 1;
    };
    // The `nth` index of bytes that hold two each, or one.
    let index = |bytes: &[u8], nth: usize| match nibbles {
        true => bytes[nth / 2] >> (if nth.is_multiple_of(2) { 4 } else { 0 }) & 0xF,
        false => bytes[nth],
    };
    let mut rest = stored;
    while let [count, value, after @ ..] = rest {
        rest = after;
        match (*count, *value) {
            (0, 0) => (x, y) = (0, y + 1),
            (0, 1) => break,
            (0, 2) => {
                let [right, up, after @ ..] = rest else { break };
                (x, y) = (x + usize::from(*right), y + usize::from(*up));
                rest = after;
            }
            // Indices as they are, padded to two bytes.
            (0, literal) => {
                let literal = usize::from(literal);
                let size = if nibbles {
                    literal.div_ceil(2)
                } else {
                    literal
                };
                let Some(bytes) = rest.get(..size) else { break };
                for nth in 0..literal {
                    put(&mut x, y, index(bytes, nth));
                }
                rest = rest.get(size.next_multiple_of(2)..).unwrap_or(&[]);
            }
            // One byte again and again: two indices in turn, or one.
            (count, value) => {
                for nth in 0..usize::from(count) {
                    put(
                        &mut x,
                        y,
                        index(&[value, value], if nibbles { nth % 2 } else { 0 }),
                    );
                }
            }
        }
        if y >= rows {
            break;
        }
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/bmp.rs"]
mod tests;
