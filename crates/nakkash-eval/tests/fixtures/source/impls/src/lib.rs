use std::fmt;

pub struct Shape<T>(T);

impl<T> Shape<T> {
    pub fn new(inner: T) -> Self {
        Shape(inner)
    }
}

impl Shape<u8> {
    pub fn new_byte() -> Self {
        Shape(0)
    }
}

impl<T: fmt::Debug> fmt::Display for Shape<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl<'a> From<&'a str> for Shape<&'a str> {
    fn from(text: &'a str) -> Self {
        Shape(text)
    }
}

pub trait Area {
    const SIDES: u32;
    fn area(&self) -> u32;
    fn doubled(&self) -> u32 {
        self.area() * 2
    }
}

impl Area for &Shape<u8> {
    const SIDES: u32 = 4;
    fn area(&self) -> u32 {
        1
    }
}

impl dyn Area {
    fn erased(&self) {}
}
