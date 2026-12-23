//! The small texts elements hold: times, numbers, and the numbers that lead
//! to a parameter.

/// The furthest time taken as one, in seconds: some thirty years.
const LATEST: f64 = 1e9;

/// A number that is one.
pub(super) fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

/// A whole number.
pub(super) fn whole<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.trim().parse().ok()
}

/// A time in seconds: `value timescale flags epoch`, of which the first two
/// say when.
pub(super) fn time(text: &str) -> Option<f64> {
    let mut parts = text.split_whitespace().map(number);
    let (value, scale) = (parts.next()??, parts.next()??);
    // Never a third and a fourth that are left out: a lone number has no
    // unit to be read in.
    (scale > 0.0)
        .then(|| value / scale)
        .filter(|seconds| seconds.abs() <= LATEST)
}

/// The numbers that lead to a parameter, `./1/100/101`. The object itself,
/// which some files write as its own number, is none.
pub(super) fn channel(text: &str) -> Vec<u64> {
    let Some(path) = text.trim().strip_prefix("./") else {
        return Vec::new();
    };
    path.split('/').map_while(|id| id.parse().ok()).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/motn/value.rs"]
mod tests;
