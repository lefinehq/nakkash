//! Frame 3's shapes: a trait method called directly and through a generic.

/// A square.
pub struct Square {
    /// Its side.
    pub side: u64,
}

/// What has an area.
pub trait Area {
    /// The area.
    fn area(&self) -> u64;
}

impl Area for Square {
    fn area(&self) -> u64 {
        self.side * self.side
    }
}

/// The area of anything with one.
fn total<T: Area>(shape: &T) -> u64 {
    shape.area()
}

/// Frame `frame`'s hash, with a side of `side`.
pub fn drawn(frame: u64, side: u64) -> u64 {
    let square = Square { side: side + 1 };
    square.area() * 7 + total(&square) + frame
}
