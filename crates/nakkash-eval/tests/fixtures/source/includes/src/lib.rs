pub const TABLE: &str = include_str!("data/table.txt");

pub static BLOB: &[u8] = include_bytes!("../assets/blob.bin");

include!("generated.rs");

pub fn computed() -> &'static str {
    include_str!(concat!("data", "/table.txt"))
}

pub fn nested() -> Vec<&'static [u8]> {
    vec![include_bytes!("data/table.txt")]
}

pub fn outside() -> &'static str {
    include_str!("../../outside.txt")
}

#[doc = include_str!("../README.md")]
pub fn documented() {}

pub fn formatted(width: usize) -> String {
    format!("{WIDTH:>width$}")
}

const WIDTH: u32 = 3;
