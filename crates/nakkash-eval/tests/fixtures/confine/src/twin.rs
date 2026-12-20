//! Items a region cannot be.

/// Two impls of one type, each with a `get`.
pub struct Pair<T>(pub T);

impl Pair<u8> {
    /// The byte.
    pub fn get(&self) -> u8 {
        self.0
    }
}

impl Pair<u16> {
    /// The pair's value.
    pub fn get(&self) -> u16 {
        self.0
    }
}

/// Spreads.
pub struct Spread(pub u32);

impl Spread {
    /// Spreads `x`.
    pub fn spread(&self, x: u32) -> u32 {
        x * self.0
    }

    /// The next one.
    pub fn next(&self) -> u32 {
        self.0 + 1
    }
}

/// Shares its last line with a comment.
pub fn shared() -> u32 {
    1
} // and a comment

/// Holds a nested item.
pub fn nesting() -> u32 {
    fn inner() -> u32 {
        2
    }
    inner()
}
