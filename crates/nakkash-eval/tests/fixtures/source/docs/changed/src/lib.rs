//! A crate.

/// A shape.
pub struct Shape {
    /// Its side.
    pub side: u32,
}

/** The area. */
pub fn area(shape: &Shape) -> u32 {
    /// A nested helper.
    fn square(x: u32) -> u32 {
        x * x + 1
    }
    // A plain comment.
    square(shape.side)
}

impl Shape {
    /// Doubles.
    #[inline]
    pub fn doubled(&self) -> u32 {
        self.side * 2
    }
}
