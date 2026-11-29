//! Frames 4 and 5: an order and a sum, each running a trait method its
//! impl takes from the trait (`lt` behind `<`, `fold` behind `sum`).

use std::cmp::Ordering;

/// A depth.
pub struct Depth(pub u64);

impl PartialEq for Depth {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl PartialOrd for Depth {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.0.partial_cmp(&other.0)
    }
}

/// Frame 4: whether a depth comes before the next one.
pub fn nearer(frame: u64) -> u64 {
    let (near, far) = (Depth(frame), Depth(frame + 1));
    if near < far { 11 } else { 13 }
}

/// The numbers after `at` up to `end`.
pub struct Steps {
    /// The last number given.
    pub at: u64,
    /// The last number to give.
    pub end: u64,
}

impl Iterator for Steps {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        if self.at < self.end {
            self.at += 1;
            Some(self.at)
        } else {
            None
        }
    }
}

/// Frame 5: the numbers up to the frame's, summed.
pub fn summed(frame: u64) -> u64 {
    Steps { at: 0, end: frame }.sum()
}
