//! Seeded randomness every platform and every render agrees on: the
//! SplitMix64 generator, for shuffles, and a hash of lattice points built
//! on its mixing step, for noise.

/// The SplitMix64 generator: a 64-bit state stepped by the golden ratio
/// and mixed, so each seed gives one stream of numbers everywhere.
#[derive(Debug, Clone)]
pub(crate) struct SplitMix64 {
    state: u64,
}

/// The step SplitMix64 adds to its state: 2^64 over the golden ratio.
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

impl SplitMix64 {
    /// The stream `seed` starts.
    pub(crate) fn new(seed: u64) -> SplitMix64 {
        SplitMix64 { state: seed }
    }

    /// The next number of the stream.
    pub(crate) fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GOLDEN);
        mix(self.state)
    }
}

/// SplitMix64's finaliser: every bit of `z` changes about half the bits of
/// the result.
pub(crate) fn mix(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A number from -1 to 1 for the point `(x, y)` of the lattice `lane` of
/// the noise `seed` picks: the same for the same four, unrelated for any
/// other.
pub(crate) fn lattice(seed: u64, lane: u64, x: i64, y: i64) -> f64 {
    // Each coordinate is mixed in turn, so (x, y) and (y, x) differ.
    #[expect(
        clippy::cast_sign_loss,
        reason = "the bits of a coordinate, not its value"
    )]
    let h = [lane, x as u64, y as u64]
        .into_iter()
        .fold(mix(seed.wrapping_add(GOLDEN)), |h, v| {
            mix(h ^ v.wrapping_add(GOLDEN))
        });
    // The top 53 bits, as many as a double holds exactly.
    #[expect(clippy::cast_precision_loss, reason = "53 bits fit a double exactly")]
    let unit = (h >> 11) as f64 / (1_u64 << 53) as f64;
    unit * 2.0 - 1.0
}

/// Smooth noise from -1 to 1 over the plane: [`lattice`] values at whole
/// points, blended between them by the quintic fade `6t⁵ − 15t⁴ + 10t³`,
/// whose slope and curvature are 0 at each point, so it wanders without
/// a kink.
pub(crate) fn noise(seed: u64, lane: u64, x: f64, y: f64) -> f64 {
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (x0, y0) = (x.floor(), y.floor());
    let (u, v) = (fade(x - x0), fade(y - y0));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "noise coordinates stay far inside i64"
    )]
    let (cell_x, cell_y) = (x0 as i64, y0 as i64);
    let at = |dx: i64, dy: i64| lattice(seed, lane, cell_x + dx, cell_y + dy);
    let bottom = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let top = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    bottom + (top - bottom) * v
}

#[cfg(test)]
#[path = "../tests/unit/random.rs"]
mod tests;
