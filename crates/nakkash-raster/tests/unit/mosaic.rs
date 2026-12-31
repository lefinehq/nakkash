//! Unit tests for `src/mosaic.rs`.

use vello_cpu::kurbo::{Affine, Rect};

use super::*;

/// The frame's own space: no box, nothing moved.
fn frame() -> Space {
    Space::default()
}

/// A space whose layer box is `bounds`, moved by `transform`.
fn boxed(bounds: Rect, transform: Affine) -> Space {
    Space {
        transform,
        bounds: Some(bounds),
        ..Space::default()
    }
}

/// `columns` by `rows` blocks of colour `color` (0 mean, 1 centre).
fn values(columns: f32, rows: f32, color: u8) -> [ParamValue; 4] {
    [
        ParamValue::Number(columns),
        ParamValue::Number(rows),
        ParamValue::Number(0.0),
        ParamValue::Choice(color),
    ]
}

/// A grid whose pixel `i` has red `i / count`, opaque.
fn ramp(width: u16, height: u16) -> Pixels {
    let count = f32::from(width) * f32::from(height);
    Pixels::made(width, height, |i| [i as f32 / count, 0.0, 0.0, 1.0])
}

fn close(got: Pixel, want: Pixel) {
    assert!(
        got.iter().zip(&want).all(|(g, w)| (g - w).abs() < 1e-6),
        "{got:?} is not {want:?}"
    );
}

#[test]
fn the_plan_rounds_the_counts_and_keeps_them_between_1_and_the_most() {
    let plan = mosaic_plan(&values(2.4, 0.0, 1), &frame());
    assert_eq!(plan.blocks, [2, 1]);
    assert_eq!(plan.color, BlockColor::Center);
    let plan = mosaic_plan(&values(9_999.0, 3.6, 0), &frame());
    assert_eq!(plan.blocks, [MOST_BLOCKS, 4]);
    assert_eq!(plan.color, BlockColor::Mean);
}

#[test]
fn each_block_of_means_is_the_mean_of_its_pixels() {
    // 4 by 2 pixels in 2 by 1 blocks: each block is 2 px wide, 2 tall.
    let mut pixels = ramp(4, 2);
    let before = pixels.clone();
    mosaic(&mut pixels, &values(2.0, 1.0, 0), &frame());
    let red = |i: usize| before.data()[i][0];
    let left = (red(0) + red(1) + red(4) + red(5)) / 4.0;
    let right = (red(2) + red(3) + red(6) + red(7)) / 4.0;
    for i in [0, 1, 4, 5] {
        close(pixels.data()[i], [left, 0.0, 0.0, 1.0]);
    }
    for i in [2, 3, 6, 7] {
        close(pixels.data()[i], [right, 0.0, 0.0, 1.0]);
    }
}

#[test]
fn a_mean_counts_transparent_pixels_so_a_half_covered_block_is_half_opaque() {
    let mut pixels = Pixels::transparent(2, 1);
    pixels.data_mut()[0] = [1.0, 1.0, 1.0, 1.0];
    mosaic(&mut pixels, &values(1.0, 1.0, 0), &frame());
    close(pixels.data()[0], [0.5, 0.5, 0.5, 0.5]);
    close(pixels.data()[1], [0.5, 0.5, 0.5, 0.5]);
}

#[test]
fn a_centre_block_takes_the_pixel_after_its_middle() {
    // 32 px in two blocks of 16: their middles are at 8 and 24 px, the
    // left edges of pixels 8 and 24.
    let mut pixels = ramp(32, 1);
    let before = pixels.clone();
    mosaic(&mut pixels, &values(2.0, 1.0, 1), &frame());
    for x in 0..16 {
        close(pixels.data()[x], before.data()[8]);
        close(pixels.data()[x + 16], before.data()[24]);
    }
}

#[test]
fn odd_blocks_split_the_box_by_where_each_pixel_centre_falls() {
    // 5 px in 2 blocks of 2.5 px: centres 0.5, 1.5 and 2.5 fall in the
    // first (2.5 is the second's start), 3.5 and 4.5 in the second.
    let cells = mosaic_plan(&values(2.0, 1.0, 0), &frame()).cells(5, 1);
    let blocks: Vec<_> = (0..5).map(|i| cells.block(i)).collect();
    assert_eq!(blocks, [Some(0), Some(0), Some(1), Some(1), Some(1)]);
    assert_eq!(cells.columns(), [0, 0, 1, 1, 1]);
}

#[test]
fn the_blocks_divide_the_layer_box_and_pixels_outside_it_keep_their_colour() {
    // A box from 2 to 6 px across a grid 8 wide: two 2 px blocks.
    let space = boxed(Rect::new(2.0, 0.0, 6.0, 1.0), Affine::IDENTITY);
    let mut pixels = ramp(8, 1);
    let before = pixels.clone();
    mosaic(&mut pixels, &values(2.0, 1.0, 1), &space);
    for x in [0, 1, 6, 7] {
        close(pixels.data()[x], before.data()[x]);
    }
    for x in [2, 3] {
        close(pixels.data()[x], before.data()[3]);
    }
    for x in [4, 5] {
        close(pixels.data()[x], before.data()[5]);
    }
    let cells = mosaic_plan(&values(2.0, 1.0, 1), &space).cells(8, 1);
    assert_eq!(
        cells.columns(),
        [OUTSIDE, OUTSIDE, 0, 0, 1, 1, OUTSIDE, OUTSIDE]
    );
}

#[test]
fn the_blocks_move_and_scale_with_the_layer() {
    // A 4 px box drawn at twice its size from 2 px: 8 px of the grid in
    // two blocks of 4.
    let space = boxed(
        Rect::new(0.0, 0.0, 4.0, 1.0),
        Affine::translate((2.0, 0.0)) * Affine::scale_non_uniform(2.0, 1.0),
    );
    let cells = mosaic_plan(&values(2.0, 1.0, 1), &space).cells(12, 1);
    assert!(cells.upright());
    let want = [OUTSIDE, OUTSIDE, 0, 0, 0, 0, 1, 1, 1, 1, OUTSIDE, OUTSIDE];
    assert_eq!(cells.columns(), want);
    // Middles at 1 and 3 of the layer: 4 and 8 px of the grid.
    assert_eq!(cells.center_pixels(), [4, 8]);
}

#[test]
fn turned_blocks_are_found_point_by_point() {
    // A quarter turn about the grid's origin, the box moved into view: a
    // block column of the layer is a row of the grid.
    let space = boxed(
        Rect::new(0.0, 0.0, 4.0, 4.0),
        Affine::translate((4.0, 0.0)) * Affine::rotate(std::f64::consts::FRAC_PI_2),
    );
    let cells = mosaic_plan(&values(2.0, 1.0, 0), &space).cells(4, 4);
    assert!(!cells.upright());
    for y in 0..4 {
        let want = Some(u32::from(y >= 2));
        for x in 0..4 {
            assert_eq!(cells.block(y * 4 + x), want, "pixel {x},{y}");
        }
    }
}

#[test]
fn rows_and_columns_agree_with_each_pixel_on_an_upright_grid() {
    let space = boxed(
        Rect::new(-3.0, 1.0, 37.0, 23.0),
        Affine::translate((1.25, -0.5)) * Affine::scale_non_uniform(0.9, 1.3),
    );
    let cells = mosaic_plan(&values(7.0, 5.0, 0), &space).cells(40, 30);
    let (columns, rows) = (cells.columns(), cells.rows());
    for (y, &row) in rows.iter().enumerate() {
        for (x, &column) in columns.iter().enumerate() {
            let want = match (column, row) {
                (OUTSIDE, _) | (_, OUTSIDE) => None,
                (c, r) => Some(r * 7 + c),
            };
            assert_eq!(cells.block(y * 40 + x), want, "pixel {x},{y}");
        }
    }
}

#[test]
fn a_centre_off_the_grid_leaves_its_block_transparent() {
    // A 4 px box from -4 px: its one block's middle is at -2 px.
    let space = boxed(Rect::new(-4.0, 0.0, 0.0, 1.0), Affine::IDENTITY);
    let cells = mosaic_plan(&values(1.0, 1.0, 1), &space).cells(2, 1);
    assert_eq!(cells.center_pixel(0), None);
    assert_eq!(cells.center_pixels(), [OUTSIDE]);
}

#[test]
fn one_block_of_means_is_the_whole_grid_s_mean() {
    let mut pixels = ramp(6, 4);
    let mean = pixels.data().iter().map(|p| f64::from(p[0])).sum::<f64>() / 24.0;
    mosaic(&mut pixels, &values(1.0, 1.0, 0), &frame());
    for pixel in pixels.data() {
        close(*pixel, [mean as f32, 0.0, 0.0, 1.0]);
    }
}
