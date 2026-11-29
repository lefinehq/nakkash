//! The fixture crate of the region tests.
mod blur;
mod twin;

pub use blur::{Blur, box_pass};

/// Scales.
pub const SCALE: u32 = 3;

/// A const fn, which runs while compiling.
pub const fn tripled(x: u32) -> u32 {
    x * SCALE
}

/// Only on Linux.
#[cfg(target_os = "linux")]
pub fn linux_only() -> u32 {
    1
}

/// Reads through a pointer.
pub fn raw(p: *const u32) -> u32 {
    unsafe { *p }
}

macro_rules! twice {
    ($x:expr) => {
        $x * 2
    };
}

/// Twice `x`.
pub fn doubled(x: u32) -> u32 {
    twice!(x)
}

#[cfg(test)]
mod tests {
    pub fn reference() -> u32 {
        0
    }
}
