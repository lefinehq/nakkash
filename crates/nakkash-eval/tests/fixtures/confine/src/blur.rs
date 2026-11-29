//! Blurs.

/// A blur.
pub struct Blur {
    /// How far it spreads.
    pub radius: u32,
}

/// Before the region.
pub fn before(x: u32) -> u32 {
    x + 2
}

/// Sums a line in windows of `whole` pixels.
///
/// More words.
#[inline]
pub fn box_pass(line: &mut [u32], whole: usize) {
    // The window's sum.
    let mut sum = 0u32;
    for p in line.iter_mut() {
        sum += *p;
        *p = sum / (whole as u32 + 1);
    }
}

/// After the region.
pub fn after(x: u32) -> u32 {
    x + 1
}
