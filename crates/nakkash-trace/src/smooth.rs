//! Grain taken out before colours are counted: an edge-preserving
//! (bilateral) average in Lab, which smooths paper and fabric grain and
//! leaves an edge between two clearly different colours where it is.

use crate::colour::Lab;
use crate::grid::Grid;

/// How far the average reaches, in pixels each way.
const REACH: isize = 2;
/// The spatial spread of the average, in pixels.
const SPATIAL_SIGMA: f32 = 1.5;

/// Each opaque pixel replaced by the average of the opaque pixels around
/// it, each weighed by its distance and by how close its colour is: a
/// colour `strength` ΔE away weighs `e^(−1/2)` as much as an equal one. A
/// `strength` of 0 returns the colours as they are.
pub(crate) fn denoise(lab: &Grid<Lab>, opaque: &Grid<bool>, strength: f32) -> Grid<Lab> {
    if strength <= 0.0 {
        return lab.clone();
    }
    let range = -0.5 / (strength * strength);
    let side = (2 * REACH + 1) as usize;
    let spatial: Vec<f32> = (0..side * side)
        .map(|i| {
            let (dx, dy) = (
                (i % side) as f32 - REACH as f32,
                (i / side) as f32 - REACH as f32,
            );
            libm::expf(-(dx * dx + dy * dy) / (2.0 * SPATIAL_SIGMA * SPATIAL_SIGMA))
        })
        .collect();
    Grid::from_fn(lab.width, lab.height, |x, y| {
        let centre = lab.at(x, y);
        if !opaque.at(x, y) {
            return centre;
        }
        let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
        for dy in -REACH..=REACH {
            for dx in -REACH..=REACH {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if opaque.get(nx, ny) != Some(true) {
                    continue;
                }
                let colour = lab.at(nx as usize, ny as usize);
                let tap = ((dy + REACH) as usize) * side + (dx + REACH) as usize;
                let weight = spatial[tap] * libm::expf(range * centre.distance_squared(colour));
                sum[0] += weight * colour.l;
                sum[1] += weight * colour.a;
                sum[2] += weight * colour.b;
                total += weight;
            }
        }
        Lab {
            l: sum[0] / total,
            a: sum[1] / total,
            b: sum[2] / total,
        }
    })
}
