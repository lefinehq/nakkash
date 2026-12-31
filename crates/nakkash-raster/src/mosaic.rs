//! `mosaic`: the layer's box cut into a grid of equal blocks, `columns`
//! across and `rows` down, each filled with one colour: the mean of the
//! pixels in it, or the colour at its centre.
//!
//! The blocks lie in the layer's own coordinates, so they move, turn and
//! scale with the layer. A pixel belongs to the block its centre falls in;
//! a block's mean is over every pixel of the grid that belongs to it,
//! transparent ones too, so a block half covered comes out half as opaque.
//! With a `block`, each is a square of that side instead, from the box's
//! top left corner, and the last ones are cut by its edges ([D460]).
//! Pixels outside the box keep what they hold.
//!
//! [D460]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D460-a-prism-and-blocks-of-a-size.md

use vello_cpu::kurbo::{Affine, Point, Rect};

use crate::ToLayer;
use crate::colour::{choice, number};
use crate::distort::distortion_box;
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::{Pixel, Pixels};

/// How a block's colour is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockColor {
    /// The mean of the block's pixels, premultiplied.
    Mean,
    /// The pixel under the block's centre: hard colours that keep the
    /// image's own levels.
    Center,
}

/// `mosaic`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mosaic {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// From the layer's own coordinates to pixels of the grid.
    pub transform: Affine,
    /// The layer's box; `None` for the frame's, as the layer sees it.
    pub bounds: Option<Rect>,
    /// How many blocks across and down, each at least 1, where they have no
    /// side of their own.
    pub blocks: [u32; 2],
    /// The side of each block in the layer's px, from the box's top left
    /// corner; 0 for blocks that divide the box.
    pub block: f64,
    /// How each block's colour is chosen.
    pub color: BlockColor,
}

/// The blocks of a [`Mosaic`] on one grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cells {
    /// From pixels of the grid to the layer's own coordinates.
    back: ToLayer,
    /// From the layer's own coordinates to pixels of the grid.
    to: Affine,
    /// The box the blocks divide, in the layer's own coordinates.
    area: Rect,
    /// Where the layer's box ends, which the last blocks may reach past.
    ends: [f64; 2],
    /// How many blocks across and down.
    blocks: [u32; 2],
    /// The grid's width and height.
    size: [u16; 2],
}

/// The largest number of blocks either way: the effect's own slider stops
/// there.
pub const MOST_BLOCKS: u32 = 4000;

/// `mosaic`'s plan from its values: `columns`, `rows`, `block`, then `color`.
pub(crate) fn mosaic_plan(values: &[ParamValue], space: &Space) -> Mosaic {
    let count = |i| (number(values, i).round().clamp(1.0, MOST_BLOCKS as f32)) as u32;
    Mosaic {
        back: space.to_layer(),
        transform: space.transform,
        bounds: space.layer_box(),
        blocks: [count(0), count(1)],
        block: f64::from(number(values, 2)).max(0.0),
        color: match choice(values, 3) {
            0 => BlockColor::Mean,
            _ => BlockColor::Center,
        },
    }
}

impl Mosaic {
    /// Its blocks on a grid of `width` by `height` pixels.
    pub fn cells(&self, width: u16, height: u16) -> Cells {
        let space = Space {
            transform: self.transform,
            bounds: self.bounds,
            ..Space::default()
        };
        let whole = distortion_box(&space, width, height);
        let sides = [whole.width(), whole.height()];
        // Blocks of a side of their own, as many as cover the box.
        let blocks = match self.block > 0.0 {
            true => sides.map(|side| {
                (side / self.block)
                    .ceil()
                    .clamp(1.0, f64::from(MOST_BLOCKS)) as u32
            }),
            false => self.blocks,
        };
        let area = match self.block > 0.0 {
            true => Rect::from_origin_size(
                whole.origin(),
                <(f64, f64)>::from(blocks.map(|n| f64::from(n) * self.block)),
            ),
            false => whole,
        };
        Cells {
            back: self.back,
            to: self.transform,
            area,
            ends: [whole.x1, whole.y1],
            blocks,
            size: [width, height],
        }
    }
}

impl Cells {
    /// How many blocks there are.
    pub fn count(&self) -> usize {
        self.blocks[0] as usize * self.blocks[1] as usize
    }

    /// How many blocks across and down.
    pub fn blocks(&self) -> [u32; 2] {
        self.blocks
    }

    /// The grid's width and height.
    pub fn size(&self) -> [u16; 2] {
        self.size
    }

    /// The block of every pixel of the grid ([`Cells::block`]), row by
    /// row: [`OUTSIDE`] for one outside the box.
    pub fn pixels(&self) -> Vec<u32> {
        let mut blocks = Vec::new();
        let count = usize::from(self.size[0]) * usize::from(self.size[1]);
        par::fill(&mut blocks, count, |i| self.block(i).unwrap_or(OUTSIDE));
        blocks
    }

    /// Whether the blocks' edges run along the grid's rows and columns, so
    /// a pixel's block column depends on its column alone and its block row
    /// on its row alone ([`Cells::columns`], [`Cells::rows`]).
    pub fn upright(&self) -> bool {
        self.back.upright()
    }

    /// The block, along `axis` (0 across, 1 down), that `v`, a coordinate
    /// of the layer along it, falls in; `None` outside the box or for no
    /// number.
    fn along(&self, v: f64, axis: usize) -> Option<u32> {
        let (start, length) = match axis {
            0 => (self.area.x0, self.area.width()),
            _ => (self.area.y0, self.area.height()),
        };
        let n = f64::from(self.blocks[axis]);
        let k = ((v - start) / length * n).floor();
        (k >= 0.0 && k < n && v < self.ends[axis]).then_some(k as u32)
    }

    /// The block pixel `i` of the grid belongs to, as an index row by row;
    /// `None` when its centre is outside the box.
    pub fn block(&self, i: usize) -> Option<u32> {
        let width = usize::from(self.size[0]);
        let at = self.back.pixel(i % width, i / width);
        let (column, row) = (self.along(at.x, 0)?, self.along(at.y, 1)?);
        Some(row * self.blocks[0] + column)
    }

    /// For an upright grid, the block column of each column of pixels:
    /// [`OUTSIDE`] for one outside the box. The same as [`Cells::block`]
    /// works out for each pixel, as `back` adds nothing across.
    pub fn columns(&self) -> Vec<u32> {
        (0..self.size[0])
            .map(|x| self.line_block(Point::new(f64::from(x) + 0.5, 0.5), 0))
            .collect()
    }

    /// For an upright grid, the block row of each row of pixels, as
    /// [`Cells::columns`] gives the columns'.
    pub fn rows(&self) -> Vec<u32> {
        (0..self.size[1])
            .map(|y| self.line_block(Point::new(0.5, f64::from(y) + 0.5), 1))
            .collect()
    }

    /// Axis `axis` of the block `centre`, a pixel's centre, maps into.
    fn line_block(&self, centre: Point, axis: usize) -> u32 {
        let at = self.back.point(centre);
        let v = [at.x, at.y][axis];
        self.along(v, axis).unwrap_or(OUTSIDE)
    }

    /// The pixel of the grid under the centre of block `block`, as an
    /// index row by row; `None` when the centre lands off the grid.
    ///
    /// A centre on the edge between two pixels takes the one after it, as
    /// a whole-pixel block's middle does: block 0 of 16 px reads pixel 8.
    /// Points within a millionth of a pixel of an edge count as on it, so
    /// a map's rounding never picks the pixel before.
    pub fn center_pixel(&self, block: u32) -> Option<usize> {
        let [columns, rows] = self.blocks;
        let (column, row) = (block % columns, block / columns);
        let Rect { x0, y0, .. } = self.area;
        let middle = Point::new(
            x0 + (f64::from(column) + 0.5) * self.area.width() / f64::from(columns),
            y0 + (f64::from(row) + 0.5) * self.area.height() / f64::from(rows),
        );
        let at = self.to * middle;
        let [x, y] = [at.x, at.y].map(|v| (v + 1e-6).floor());
        let [width, height] = self.size.map(f64::from);
        (x >= 0.0 && x < width && y >= 0.0 && y < height)
            .then(|| y as usize * usize::from(self.size[0]) + x as usize)
    }

    /// Every block's pixel under its centre ([`Cells::center_pixel`]):
    /// [`OUTSIDE`] for a centre off the grid.
    pub fn center_pixels(&self) -> Vec<u32> {
        (0..self.count() as u32)
            .map(|b| self.center_pixel(b).map_or(OUTSIDE, |i| i as u32))
            .collect()
    }
}

/// A column, row or pixel outside the box, in the tables of [`Cells`].
pub const OUTSIDE: u32 = u32::MAX;

/// `mosaic`: see [`Mosaic`].
pub(crate) fn mosaic(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = mosaic_plan(values, space);
    let cells = plan.cells(pixels.width(), pixels.height());
    let blocks = cells.pixels();
    let colours = match plan.color {
        BlockColor::Mean => means(pixels.data(), &blocks, cells.count()),
        BlockColor::Center => (0..cells.count() as u32)
            .map(|b| cells.center_pixel(b).map_or([0.0; 4], |i| pixels.data()[i]))
            .collect(),
    };
    par::each(pixels.data_mut(), |i, pixel| {
        if let Some(colour) = colours.get(blocks[i] as usize) {
            *pixel = *colour;
        }
    });
}

/// The mean of the pixels of each of `count` blocks, `blocks` naming each
/// pixel's; a block no pixel falls in is transparent.
fn means(data: &[Pixel], blocks: &[u32], count: usize) -> Vec<Pixel> {
    let mut sums = vec![([0.0f64; 4], 0u32); count];
    for (pixel, &block) in data.iter().zip(blocks) {
        if let Some((sum, n)) = sums.get_mut(block as usize) {
            for (s, c) in sum.iter_mut().zip(pixel) {
                *s += f64::from(*c);
            }
            *n += 1;
        }
    }
    sums.into_iter()
        .map(|(sum, n)| match n {
            0 => [0.0; 4],
            n => sum.map(|s| (s / f64::from(n)) as f32),
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/mosaic.rs"]
mod tests;
