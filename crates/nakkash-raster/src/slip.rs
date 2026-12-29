//! `row-slip`: the rows of the layer's box slid sideways, each by whole px,
//! as a television that lost its hold shows them ([D464]). What leaves the
//! box at one side comes in at the other, and all of it may roll down and
//! come in at the top.
//!
//! The row whose lower edge is `y` px down a box `h` high goes `across +
//! skew * (y / h - 0.5)` px to the right, all rows go `drop` px down, and
//! the row that is then there goes `amplitude * sin(2π (waves * y / h -
//! phase))` px further, each of the two rounded up.
//!
//! [D464]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D464-rows-slip-as-a-television-shows-them.md

use vello_cpu::kurbo::Point;

use crate::colour::number;
use crate::distort::distortion_box;
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// `row-slip`, from its values: `across`, `drop`, `skew`, `amplitude`,
/// `waves`, `phase`.
pub(crate) fn row_slip(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let [across, drop, skew, amplitude, waves, phase] =
        std::array::from_fn(|at| f64::from(number(values, at)));
    if [across, drop, skew, amplitude].iter().all(|px| *px == 0.0) {
        return;
    }
    let width = usize::from(pixels.width());
    let area = distortion_box(space, pixels.width(), pixels.height());
    if area.width() <= 0.0 || area.height() <= 0.0 {
        return;
    }
    let back = space.transform.inverse();
    // A hair more than a whole px is that px.
    let whole = |px: f64| (px - 1e-6).ceil();
    let far = |row: f64| (row.floor() + 1.0) / area.height();
    let slanted = |row: f64| whole(across + skew * (far(row) - 0.5));
    let waved =
        |row: f64| whole(amplitude * (std::f64::consts::TAU * (waves * far(row) - phase)).sin());
    let drop = drop.round();
    let source = pixels.clone();
    par::rows(
        pixels.data_mut(),
        width,
        || (),
        |row, line, ()| {
            for (column, pixel) in line.iter_mut().enumerate() {
                let p = back * Point::new(column as f64 + 0.5, row as f64 + 0.5);
                if !area.contains(p) {
                    continue;
                }
                let (x, y) = (p.x - area.x0, p.y - area.y0);
                let x = x - waved(y);
                // It rolls down with its rows slanted.
                let y = (y - drop).rem_euclid(area.height());
                let from = Point::new(
                    area.x0 + (x - slanted(y)).rem_euclid(area.width()),
                    area.y0 + y,
                );
                let from = space.transform * from;
                *pixel = source.sample(from.x, from.y);
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/slip.rs"]
mod tests;
