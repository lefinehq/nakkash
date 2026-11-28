/// Uses a closure and a nested function.
pub fn outer(x: u32) -> u32 {
    let add = |y: u32| x + y + OFFSET;
    fn nested(z: u32) -> u32 {
        z * LIMIT
    }
    struct Local;
    impl Local {
        fn local_method(&self) {}
    }
    add(nested(1))
}

const LIMIT: u32 = 3;

const OFFSET: u32 = 1;
