//! Unit tests for `src/effects/mosaic.rs`.

use nakkash_raster::kurbo::{Affine, Rect};
use nakkash_raster::{Effect, OUTSIDE, ParamValue, Plan, Space};

use super::*;

/// The plan of a mosaic of `columns` by `rows` blocks in `space`.
fn plan(columns: f32, rows: f32, space: &Space) -> Mosaic {
    let effect = Effect::new(
        "mosaic",
        &[
            ("columns", ParamValue::Number(columns)),
            ("rows", ParamValue::Number(rows)),
        ],
    )
    .expect("a mosaic");
    match effect.plan(space) {
        Some(Plan::Mosaic(mosaic)) => mosaic,
        other => panic!("a mosaic's plan, not {other:?}"),
    }
}

#[test]
fn spans_give_each_block_its_first_and_past_last_line() {
    assert_eq!(spans(&[0, 0, 1, 1, 1], 2), [[0, 2], [2, 5]]);
    // A flipped layer runs its blocks backwards.
    assert_eq!(spans(&[1, 1, 0, 0], 2), [[2, 4], [0, 2]]);
}

#[test]
fn a_block_no_line_falls_in_spans_nothing_and_outside_lines_are_left_out() {
    assert_eq!(
        spans(&[OUTSIDE, 0, 0, OUTSIDE], 3),
        [[1, 3], [0, 0], [0, 0]]
    );
}

#[test]
fn boxes_cross_the_column_spans_with_the_row_spans_row_by_row() {
    let boxes = boxes(&[[0, 2], [2, 5]], &[[0, 1], [1, 3]]);
    assert_eq!(
        boxes,
        [[0, 0, 2, 1], [2, 0, 5, 1], [0, 1, 2, 3], [2, 1, 5, 3]]
    );
}

#[test]
fn pixel_boxes_bound_each_block_s_pixels_and_leave_an_empty_one_empty() {
    // A 3 by 2 grid: block 0 on the diagonal, block 2 nowhere.
    let pixels = [0, 1, OUTSIDE, 1, 0, 1];
    let boxes = pixel_boxes(&pixels, 3, 3);
    assert_eq!(boxes, [[0, 0, 2, 2], [0, 0, 3, 2], [0, 0, 0, 0]]);
}

#[test]
fn an_upright_table_holds_blocks_by_column_and_row() {
    let cells = plan(2.0, 1.0, &Space::default()).cells(4, 2);
    let mean = Table::new(&cells, BlockColor::Mean);
    assert!(mean.upright);
    assert_eq!(mean.words, [0, 0, 1, 1, 0, 0, 0, 0, 2, 2, 2, 0, 4, 2]);
    assert_eq!([mean.rows_at, mean.boxes_at, mean.centers_at], [4, 6, 14]);
    // The middles only when the blocks take them.
    let center = Table::new(&cells, BlockColor::Center);
    assert_eq!(center.words[14..], [5, 7]);
}

#[test]
fn a_turned_table_holds_a_block_for_each_pixel() {
    // A quarter turn: the layer's two block columns are the grid's rows.
    let space = Space {
        transform: Affine::translate((2.0, 0.0)) * Affine::rotate(std::f64::consts::FRAC_PI_2),
        bounds: Some(Rect::new(0.0, 0.0, 2.0, 2.0)),
        ..Space::default()
    };
    let cells = plan(2.0, 1.0, &space).cells(2, 2);
    let table = Table::new(&cells, BlockColor::Mean);
    assert!(!table.upright);
    assert_eq!(table.words[..4], [0, 0, 1, 1]);
    assert_eq!(table.words[4..], [0, 0, 2, 1, 0, 1, 2, 2]);
}
