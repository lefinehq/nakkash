//! A place in a scene's JSON: the keys and indices from the top, and what
//! a reduction does there (remove it, or put another value in its place).
//!
//! Pointers order as their steps do, an index by its number, so a list of
//! removals applied from the greatest pointer down never moves a place it
//! has not reached yet: removing the fifth layer of a list leaves the
//! second where it was.

use std::fmt;

use serde_json::Value;

/// One step down a JSON value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    /// A key of an object.
    Key(String),
    /// An index of an array.
    Index(usize),
}

/// A place in a JSON value, from its top.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pointer(pub Vec<Step>);

impl Pointer {
    /// The top of the value.
    pub fn root() -> Pointer {
        Pointer(Vec::new())
    }

    /// This place, one key further down.
    pub fn key(&self, key: &str) -> Pointer {
        self.with(Step::Key(key.to_owned()))
    }

    /// This place, one index further down.
    pub fn index(&self, index: usize) -> Pointer {
        self.with(Step::Index(index))
    }

    /// This place, one step further down.
    pub fn with(&self, step: Step) -> Pointer {
        let mut steps = self.0.clone();
        steps.push(step);
        Pointer(steps)
    }

    /// The place this one is in, and its last step; none for the top.
    pub fn split_last(&self) -> Option<(Pointer, &Step)> {
        self.0
            .split_last()
            .map(|(last, rest)| (Pointer(rest.to_vec()), last))
    }

    /// Whether `other` is this place or lies under it.
    pub fn contains(&self, other: &Pointer) -> bool {
        other.0.starts_with(&self.0)
    }

    /// The value at this place in `value`.
    pub fn get<'v>(&self, value: &'v Value) -> Option<&'v Value> {
        self.0.iter().try_fold(value, |at, step| match step {
            Step::Key(key) => at.get(key),
            Step::Index(index) => at.get(index),
        })
    }

    /// The value at this place in `value`, to change.
    pub fn get_mut<'v>(&self, value: &'v mut Value) -> Option<&'v mut Value> {
        self.0.iter().try_fold(value, |at, step| match step {
            Step::Key(key) => at.get_mut(key),
            Step::Index(index) => at.get_mut(index),
        })
    }

    /// Takes what is at this place out of `value`, keeping the order of
    /// what is left; `None` when nothing is there, or at the top.
    pub fn remove(&self, value: &mut Value) -> Option<Value> {
        let (parent, last) = self.split_last()?;
        match (parent.get_mut(value)?, last) {
            (Value::Object(map), Step::Key(key)) => map.shift_remove(key),
            (Value::Array(items), Step::Index(index)) if *index < items.len() => {
                Some(items.remove(*index))
            }
            _ => None,
        }
    }

    /// Puts `new` at this place in `value`, returning what was there;
    /// `None`, changing nothing, when the place does not exist.
    pub fn replace(&self, value: &mut Value, new: Value) -> Option<Value> {
        self.get_mut(value).map(|slot| std::mem::replace(slot, new))
    }
}

impl fmt::Display for Pointer {
    /// The pointer as RFC 6901 writes it: `/layers/2/fx/0`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|step| match step {
            Step::Key(key) => write!(f, "/{}", key.replace('~', "~0").replace('/', "~1")),
            Step::Index(index) => write!(f, "/{index}"),
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/pointer.rs"]
mod tests;
