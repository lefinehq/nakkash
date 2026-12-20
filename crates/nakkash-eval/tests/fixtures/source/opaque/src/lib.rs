thread_local! {
    static COUNT: u32 = 0;
}

unsafe extern "C" {
    fn abs(x: i32) -> i32;
}

mod generated;

#[path = "../../elsewhere.rs"]
mod away;

pub struct Shape;

impl Shape {
    some_macro!();
}
