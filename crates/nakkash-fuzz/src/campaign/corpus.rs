//! The scenes cases are mutated from ([D103]), kept as scene files only,
//! one per entry, under the run's `corpus/` folder.
//!
//! Guided, a scene enters when its case reached a feature no case reached
//! before, and is drawn with a weight for how rare those features still
//! are, so a scene that opened a path few cases take is mutated more; the
//! weight is divided by one more than the mutants of it a limit stopped,
//! so a scene near one that never finishes does not spend the run's time
//! on limits it has already found.
//! Unguided, the baseline guidance is measured against, every scene a
//! probe answered is offered to a reservoir of fixed size and drawn
//! uniformly: the same generation and mutation, with no feedback.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::fs;
use std::path::PathBuf;

use nakkash_format::{Diagnostic, Result};
use serde_json::Value;

use super::features::{Feature, Features};
use crate::case::write_scene;
use crate::generate::rng::Rng;

/// How an entry is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picking {
    /// By the rarity of the features it was kept for.
    Rarity,
    /// Uniformly.
    Uniform,
}

/// The corpus.
#[derive(Debug, Clone)]
pub struct Corpus {
    /// Its scenes.
    scenes: Vec<Value>,
    /// The features each was kept for; none, unguided.
    novel: Vec<Vec<Feature>>,
    /// How many mutants of each a limit stopped.
    stopped: Vec<u32>,
    /// The folder its scene files are written to.
    dir: PathBuf,
    /// The most scenes a reservoir holds.
    capacity: usize,
    /// How many scenes were offered to the reservoir.
    offered: u64,
}

impl Corpus {
    /// An empty corpus writing its scenes into `dir`, its reservoir
    /// holding at most `capacity`.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder cannot be made.
    pub fn new(dir: PathBuf, capacity: usize) -> Result<Corpus> {
        fs::create_dir_all(&dir).map_err(|e| Diagnostic::io("create", &dir, &e))?;
        Ok(Corpus {
            scenes: Vec::new(),
            novel: Vec::new(),
            stopped: Vec::new(),
            dir,
            capacity: capacity.max(1),
            offered: 0,
        })
    }

    /// Its scenes.
    pub fn scenes(&self) -> &[Value] {
        &self.scenes
    }

    /// How many scenes it holds.
    pub fn len(&self) -> usize {
        self.scenes.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.scenes.is_empty()
    }

    /// Keeps `scene`, kept for the features `novel`.
    ///
    /// # Errors
    /// An I/O diagnostic when its file cannot be written.
    pub fn keep(&mut self, scene: Value, novel: Vec<Feature>) -> Result<()> {
        let at = self.scenes.len();
        self.write(at, &scene)?;
        self.scenes.push(scene);
        self.novel.push(novel);
        self.stopped.push(0);
        Ok(())
    }

    /// Offers `scene` to the reservoir: kept while it is not full, then in
    /// place of a scene drawn at random with the chance that keeps every
    /// scene offered equally likely to be held.
    ///
    /// # Errors
    /// An I/O diagnostic when its file cannot be written.
    pub fn offer(&mut self, rng: &mut Rng, scene: Value) -> Result<()> {
        self.offered += 1;
        if self.scenes.len() < self.capacity {
            return self.keep(scene, Vec::new());
        }
        let at = usize::try_from(rng.next_u64() % self.offered).unwrap_or(usize::MAX);
        match self.scenes.get_mut(at) {
            Some(held) => {
                *held = scene;
                self.write(at, &self.scenes[at])
            }
            None => Ok(()),
        }
    }

    /// The index of a scene drawn as `picking` says, none when it is empty.
    pub fn pick(&self, rng: &mut Rng, features: &Features, picking: Picking) -> Option<usize> {
        if self.scenes.is_empty() {
            return None;
        }
        let weights: Vec<f64> = match picking {
            Picking::Uniform => return Some(rng.below(self.scenes.len())),
            Picking::Rarity => (self.novel.iter().zip(&self.stopped))
                .map(|(novel, &stopped)| {
                    features.rarity(novel) / f64::from(stopped.saturating_add(1))
                })
                .collect(),
        };
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return Some(rng.below(self.scenes.len()));
        }
        let mut left = rng.unit() * total;
        let last = weights.len() - 1;
        Some(
            weights
                .iter()
                .position(|w| {
                    left -= w;
                    left < 0.0
                })
                .unwrap_or(last),
        )
    }

    /// Counts a mutant of the scene at `at` that a limit stopped.
    pub fn stopped(&mut self, at: usize) {
        if let Some(stopped) = self.stopped.get_mut(at) {
            *stopped = stopped.saturating_add(1);
        }
    }

    /// Writes the scene at `at` to its file.
    fn write(&self, at: usize, scene: &Value) -> Result<()> {
        write_scene(&self.dir.join(format!("{at}.json")), scene)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/campaign/corpus.rs"]
mod tests;
