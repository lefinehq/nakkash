//! The mosaic: blocks of means and of middles, on upright, flipped and
//! turned layers, blocks that split pixels and blocks larger than the grid.

use super::*;

/// A mosaic of `columns` by `rows` blocks, each its mean or its middle.
fn mosaic(columns: f32, rows: f32, center: bool) -> Effect {
    Effect::new(
        "mosaic",
        &[
            ("columns", ParamValue::Number(columns)),
            ("rows", ParamValue::Number(rows)),
            ("color", ParamValue::Choice(u8::from(center))),
        ],
    )
    .expect("a mosaic")
}

#[test]
fn mosaics_match() {
    let pixels = pattern(181, 117, 90);
    let spaces = [
        ("plain", space(Affine::IDENTITY)),
        (
            "flipped",
            space(Affine::translate((180.0, 0.0)) * Affine::scale_non_uniform(-0.45, 0.39)),
        ),
        (
            "turned",
            space(Affine::translate((40.0, -20.0)) * Affine::rotate(0.3) * Affine::scale(0.4)),
        ),
        ("frame", Space::default()),
    ];
    for (columns, rows) in [(1.0, 1.0), (7.0, 5.0), (120.0, 64.0), (400.0, 300.0)] {
        for (name, space) in &spaces {
            for center in [false, true] {
                let row = if center { "mosaic" } else { "mosaic-mean" };
                effect_matches(
                    row,
                    &format!("{columns}x{rows} {name}"),
                    &mosaic(columns, rows, center),
                    &pixels,
                    space,
                );
            }
        }
    }
}

#[test]
fn mosaics_match_on_a_large_grid() {
    let pixels = pattern(1_920, 1_080, 91);
    let frame = Space::default();
    effect_matches(
        "mosaic",
        "1080p",
        &mosaic(120.0, 64.0, true),
        &pixels,
        &frame,
    );
    effect_matches(
        "mosaic-mean",
        "1080p",
        &mosaic(120.0, 64.0, false),
        &pixels,
        &frame,
    );
}
