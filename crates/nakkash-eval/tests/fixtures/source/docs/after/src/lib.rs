//! A crate, documented again.
//!
//! With a second paragraph.

/// A square shape.
#[doc = "Written as an attribute."]
pub struct Shape {
    pub side: u32,
}

/// The area, a line comment now.
pub fn area(shape: &Shape) -> u32 {
    fn square(x: u32) -> u32 {
        x * x
    }



    // Another plain comment.
    square(shape.side)
}

/// Shapes.
impl Shape {
    /** Doubles, in a block. */
    #[inline]
    pub fn doubled(&self) -> u32 {
        self.side * 2
    }
}
