//! Frame 6: a method of a trait imported only for its methods (`as _`),
//! which another module's trait of the same name has too.

/// A cheap blend.
pub mod fast {
    /// What blends.
    pub trait Blend {
        /// The blend.
        fn mix(&self) -> u64;
    }

    impl Blend for u64 {
        fn mix(&self) -> u64 {
            self.wrapping_mul(3) + 1
        }
    }
}

/// An exact blend.
pub mod exact {
    /// What blends.
    #[allow(dead_code)]
    pub trait Blend {
        /// The blend.
        fn mix(&self) -> u64;
    }

    impl Blend for u64 {
        fn mix(&self) -> u64 {
            self.wrapping_mul(5) + 2
        }
    }
}

use crate::blend::fast::Blend as _;

/// Frame 6's hash.
pub fn blended(frame: u64) -> u64 {
    frame.mix()
}
