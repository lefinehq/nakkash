//! The mosaic (`shaders/mosaic.wgsl`): each block's colour, from tables of
//! blocks the host works out as the CPU does, then every pixel painted
//! with its block's. An upright layer's blocks come as a block column for
//! each column of pixels and a block row for each row; a turned or skewed
//! layer's, whose blocks cross the grid's rows, as a block for each pixel.

use nakkash_raster::{BlockColor, Cells, Mosaic};

use crate::Gpu;
use crate::grid::Grid;
use crate::kernels::{Params, pixel_groups};
use crate::pool::Kind as BufferKind;
use crate::record::Batch;

/// The table the kernels read and where its parts start: which block each
/// pixel is in, then the box of pixels each block covers, then each
/// block's middle pixel when the blocks take their middles'.
struct Table {
    words: Vec<u32>,
    /// Whether the blocks come by column and row rather than by pixel.
    upright: bool,
    /// Where the block rows of the rows start, for an upright table.
    rows_at: u32,
    boxes_at: u32,
    centers_at: u32,
}

impl Table {
    fn new(cells: &Cells, color: BlockColor) -> Table {
        let upright = cells.upright();
        let (mut words, rows_at, boxes) = match upright {
            true => {
                let (columns, rows) = (cells.columns(), cells.rows());
                let [across, down] = cells.blocks();
                let boxes = boxes(&spans(&columns, across), &spans(&rows, down));
                let rows_at = columns.len() as u32;
                ([columns, rows].concat(), rows_at, boxes)
            }
            false => {
                let pixels = cells.pixels();
                let boxes = pixel_boxes(&pixels, cells.size()[0], cells.count());
                (pixels, 0, boxes)
            }
        };
        let boxes_at = words.len() as u32;
        words.extend(boxes.into_iter().flatten());
        let centers_at = words.len() as u32;
        if color == BlockColor::Center {
            words.extend(cells.center_pixels());
        }
        Table {
            words,
            upright,
            rows_at,
            boxes_at,
            centers_at,
        }
    }
}

/// For each of `n` blocks along one way, the first and the past-last line
/// of pixels in it, from `lines`, each line's block: a block's lines are
/// next to each other, as the blocks run in order along the line's axis
/// either way. A block no line falls in spans nothing, `[0, 0]`.
fn spans(lines: &[u32], n: u32) -> Vec<[u32; 2]> {
    let mut spans = vec![[u32::MAX, 0]; n as usize];
    for (at, &block) in lines.iter().enumerate() {
        if let Some([first, end]) = spans.get_mut(block as usize) {
            *first = (*first).min(at as u32);
            *end = (*end).max(at as u32 + 1);
        }
    }
    spans
        .into_iter()
        .map(|[first, end]| match first < end {
            true => [first, end],
            false => [0, 0],
        })
        .collect()
}

/// Each block's box of pixels, `[x0, y0, x1, y1]` with the ends past the
/// last, block row by block row, from the spans of the block columns and
/// rows of an upright grid.
fn boxes(columns: &[[u32; 2]], rows: &[[u32; 2]]) -> Vec<[u32; 4]> {
    rows.iter()
        .flat_map(|&[y0, y1]| columns.iter().map(move |&[x0, x1]| [x0, y0, x1, y1]))
        .collect()
}

/// Each of `count` blocks' box of pixels, as [`boxes`] gives them, from
/// `pixels`, the block of each pixel of a grid `width` wide; a block no
/// pixel is in has an empty box.
fn pixel_boxes(pixels: &[u32], width: u16, count: usize) -> Vec<[u32; 4]> {
    let mut boxes = vec![[u32::MAX, u32::MAX, 0, 0]; count];
    let width = usize::from(width).max(1);
    for (i, &block) in pixels.iter().enumerate() {
        if let Some([x0, y0, x1, y1]) = boxes.get_mut(block as usize) {
            let (x, y) = ((i % width) as u32, (i / width) as u32);
            *x0 = (*x0).min(x);
            *y0 = (*y0).min(y);
            *x1 = (*x1).max(x + 1);
            *y1 = (*y1).max(y + 1);
        }
    }
    boxes
        .into_iter()
        .map(|b| if b[0] < b[2] { b } else { [0; 4] })
        .collect()
}

impl Gpu {
    /// Records `mosaic` on `grid`, into a new buffer.
    pub(crate) fn mosaic(&self, batch: &mut Batch<'_>, grid: &mut Grid, mosaic: &Mosaic) {
        if grid.count() == 0 {
            return;
        }
        let cells = mosaic.cells(grid.width, grid.height);
        let table = Table::new(&cells, mosaic.color);
        let words = self.buffer(4 * table.words.len() as u64, BufferKind::Storage);
        batch.stage(words.buffer(), bytemuck::cast_slice(&table.words));
        let params = |count: u32| {
            let (groups, row) = pixel_groups(count);
            let params = Params::new()
                .u32(count)
                .u32(row)
                .u32(u32::from(grid.width))
                .u32(u32::from(grid.height))
                .u32(cells.blocks()[0])
                .u32(u32::from(table.upright))
                .u32(table.rows_at)
                .u32(table.boxes_at)
                .u32(table.centers_at);
            (groups, params)
        };
        let blocks = self.buffer(16 * cells.count() as u64, BufferKind::Storage);
        let entry = match mosaic.color {
            BlockColor::Mean => "means",
            BlockColor::Center => "centers",
        };
        let (groups, block_params) = params(cells.count() as u32);
        self.kernels.mosaic.dispatch(
            &self.device,
            batch.encoder(),
            entry,
            &block_params,
            blocks.buffer(),
            &[grid.buffer(), words.buffer(), &self.empty],
            groups,
        );
        let out = self.grid(grid.width, grid.height);
        let (groups, pixel_params) = params(grid.count());
        self.kernels.mosaic.dispatch(
            &self.device,
            batch.encoder(),
            "paint",
            &pixel_params,
            out.buffer(),
            &[grid.buffer(), words.buffer(), blocks.buffer()],
            groups,
        );
        grid.pixels = out.pixels;
    }
}

#[cfg(test)]
#[path = "../../tests/unit/effects/mosaic.rs"]
mod tests;
