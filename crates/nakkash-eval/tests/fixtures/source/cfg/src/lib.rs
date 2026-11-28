//! Test code is not in the binary.

#[cfg(test)]
mod tests;

#[cfg(test)]
mod inline_tests {
    fn helper() {}
}

#[cfg(all(test, unix))]
fn only_in_unix_tests() {}

#[test]
fn a_test() {}

#[cfg(any(test, feature = "extra"))]
fn in_tests_or_with_a_feature() {}

#[cfg(not(test))]
fn outside_tests() {}

#[cfg(target_os = "macos")]
fn on_one_platform() {}

#[cfg_attr(unix, inline)]
fn inlined_on_some_platforms() {}

#[cfg(debug_assertions)]
fn checked() {}

pub fn always() {}

pub struct Shape;

impl Shape {
    #[cfg(test)]
    fn test_helper(&self) {}

    pub fn side(&self) -> u32 {
        1
    }
}

mod quiet;
