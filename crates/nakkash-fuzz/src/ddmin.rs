//! Delta debugging ([Zeller and Hildebrandt, 2002]): the smallest part of a
//! list of changes that a test still passes on, found by testing halves,
//! quarters and so on, and their complements.
//!
//! The list is whatever a reduction pass may leave out: the layers of a
//! level of the scene's tree, the keys of its objects, the values it may
//! simplify. [`ddmin`] returns a subset that is *1-minimal*: the test
//! passes on it, and fails on it with any one element taken out. It never
//! tests the whole list (the caller knows it passes) and tests the empty
//! list first, as nothing at all is the cheapest answer.
//!
//! The test answers [`Outcome::Unresolved`] for a subset it cannot judge,
//! such as a candidate the format refuses; delta debugging treats it as a
//! failure, and the caller counts it.
//!
//! [Zeller and Hildebrandt, 2002]: https://doi.org/10.1109/32.988498

/// What a test says of a subset of the changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The predicate holds on the subset: it is kept.
    Holds,
    /// The predicate does not hold on it.
    Fails,
    /// The subset could not be judged, such as a candidate that is not a
    /// scene; treated as a failure.
    Unresolved,
}

/// The smallest subset of `items`, in their order, on which `test` holds,
/// 1-minimal: removing any one element of it makes `test` fail or
/// unresolved. `test` is assumed to hold on all of `items` and is never
/// called with them.
///
/// The search splits the list into `n` chunks (2 at first) and tries each
/// chunk, then each chunk's complement. A chunk that holds becomes the list
/// with `n` back to 2; a complement that holds becomes the list with one
/// chunk fewer; when neither holds, the chunks are split in two, until they
/// are single elements and none can go.
pub fn ddmin<T: Clone>(items: &[T], test: &mut dyn FnMut(&[T]) -> Outcome) -> Vec<T> {
    if items.is_empty() || test(&[]) == Outcome::Holds {
        return Vec::new();
    }
    let mut current = items.to_vec();
    let mut n = 2_usize;
    while current.len() >= 2 {
        let chunks = split(current.len(), n);
        if let Some(chunk) = chunks
            .iter()
            .find(|range| test(&current[(*range).clone()]) == Outcome::Holds)
        {
            current = current[chunk.clone()].to_vec();
            n = 2;
            continue;
        }
        // With two chunks, each complement is the other chunk, tried above.
        let complement = (n > 2)
            .then(|| {
                chunks.iter().find_map(|range| {
                    let rest: Vec<T> = current[..range.start]
                        .iter()
                        .chain(&current[range.end..])
                        .cloned()
                        .collect();
                    (test(&rest) == Outcome::Holds).then_some(rest)
                })
            })
            .flatten();
        match complement {
            Some(rest) => {
                current = rest;
                n = (n - 1).max(2);
            }
            None if n < current.len() => n = (2 * n).min(current.len()),
            None => break,
        }
    }
    current
}

/// `len` positions cut into `n` contiguous chunks whose lengths differ by
/// at most one, the longer first.
pub fn split(len: usize, n: usize) -> Vec<std::ops::Range<usize>> {
    let n = n.clamp(1, len.max(1));
    let (size, extra) = (len / n, len % n);
    (0..n)
        .scan(0, |start, i| {
            let end = *start + size + usize::from(i < extra);
            let range = *start..end;
            *start = end;
            Some(range)
        })
        .filter(|range| !range.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/ddmin.rs"]
mod tests;
