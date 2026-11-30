//! What a case reached ([D103]): the functions its probe ran, and each of
//! them with the condition it ran under. A case that reaches a feature no
//! case reached before is kept in the corpus; a feature few cases reach is
//! rare, and the corpus is drawn from by rarity.
//!
//! Functions are known by their symbols, interned to ids in the order they
//! are first reached; only functions that ran are interned. Counters and
//! edges are not features: their indices are not stable across builds,
//! and functions with their conditions already separate the corpus.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::collections::HashMap;

use nakkash_profile::text::Counted;

use super::condition::CONDITIONS;

/// The features of one function: itself, then itself under each condition.
pub const SLOTS: usize = 1 + CONDITIONS.len();

/// One feature: a function, alone or under a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Feature {
    /// The function's id.
    pub function: u32,
    /// 0 for the function alone, `1 + i` for it under `CONDITIONS[i]`.
    pub slot: u8,
}

impl Feature {
    /// Its index in a table of `SLOTS` entries per function.
    fn index(self) -> usize {
        self.function as usize * SLOTS + usize::from(self.slot)
    }
}

/// Every feature reached so far, and by how many cases.
#[derive(Debug, Clone, Default)]
pub struct Features {
    /// Each function's id, by its symbol.
    ids: HashMap<String, u32>,
    /// How many cases reached each feature, `SLOTS` entries per function.
    hits: Vec<u64>,
    /// How many features were reached at least once.
    reached: usize,
}

impl Features {
    /// The features a probe under `CONDITIONS[condition]` reached: each
    /// function of `counted` that ran, alone and under the condition, its
    /// symbol interned if new.
    pub fn of(&mut self, counted: &[Counted], condition: usize) -> Vec<Feature> {
        let slot = u8::try_from(1 + condition.min(CONDITIONS.len() - 1)).unwrap_or(1);
        let mut out = Vec::new();
        for function in counted.iter().filter(|c| c.ran()) {
            let id = self.intern(&function.name);
            out.push(Feature {
                function: id,
                slot: 0,
            });
            out.push(Feature { function: id, slot });
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Counts one more case reaching each of `features`, and returns those
    /// no case reached before.
    pub fn add(&mut self, features: &[Feature]) -> Vec<Feature> {
        let mut novel = Vec::new();
        for &feature in features {
            let Some(hits) = self.hits.get_mut(feature.index()) else {
                continue;
            };
            if *hits == 0 {
                self.reached += 1;
                novel.push(feature);
            }
            *hits += 1;
        }
        novel
    }

    /// How rare `features` are together: the sum, over them, of one over
    /// the cases that reached each. A feature reached once weighs 1.
    pub fn rarity(&self, features: &[Feature]) -> f64 {
        features
            .iter()
            .filter_map(|f| self.hits.get(f.index()))
            .filter(|&&hits| hits > 0)
            .map(|&hits| 1.0 / hits as f64)
            .sum()
    }

    /// How many functions ran in some case.
    pub fn functions(&self) -> usize {
        self.hits.iter().step_by(SLOTS).filter(|&&h| h > 0).count()
    }

    /// How many features some case reached.
    pub fn reached(&self) -> usize {
        self.reached
    }

    /// The id of `name`, given the next one when it is new.
    fn intern(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = u32::try_from(self.ids.len()).unwrap_or(u32::MAX);
        self.ids.insert(name.to_owned(), id);
        self.hits.resize(self.hits.len() + SLOTS, 0);
        id
    }
}

#[cfg(test)]
#[path = "../../tests/unit/campaign/features.rs"]
mod tests;
