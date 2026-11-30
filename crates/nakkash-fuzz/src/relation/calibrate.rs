//! Calibration ([D103]): every relation judged on generated scenes before
//! it is trusted, so a rule's tolerance is measured, not guessed, and a
//! violation the arithmetic does not explain is a finding rather than a
//! reason to widen the rule.
//!
//! Scenes are drawn from seeds, each judged by every relation asked on its
//! first, middle and last frames, by `jobs` workers at once, each probe in
//! the runner given. What comes back per relation: how many scenes it was
//! tested on, how many it could not be made of, the seeds that violate it
//! with how far they were, and the farthest a kept one came, which is what
//! a tolerance is set from. A violating scene is written beside the run,
//! named by its relation and seed, with its frames, for `nakkash reduce`.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::ops::Range;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use nakkash_format::Document;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Relation;
use crate::compare::Distance;
use crate::exec::Runner;
use crate::generate::rng::Rng;
use crate::generate::{Config, Tally, scene};
use crate::oracle::Oracle;
use crate::predicate::{Candidate, Spec};

/// What a calibration judges, and how.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The seeds the scenes are drawn from.
    pub seeds: Range<u64>,
    /// How the scenes are drawn.
    pub config: Config,
    /// The relations judged.
    pub relations: Vec<&'static Relation>,
    /// How many scenes are judged at once.
    pub jobs: usize,
}

/// What a calibration found (`nakkash.Calibration.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    /// `nakkash.Calibration.1`.
    pub schema: String,
    /// The seeds the scenes were drawn from, first and past the last.
    pub seeds: [u64; 2],
    /// One row per relation, in the order asked.
    pub relations: Vec<Row>,
}

/// What one relation did over the scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Row {
    /// The relation's name.
    pub name: String,
    /// Its rule, as written in the table.
    pub rule: String,
    /// The scenes it was judged on.
    pub tested: u64,
    /// The scenes its test could not be made of, or not observed.
    pub unresolved: u64,
    /// The seeds that violated it, with how far they were when its test
    /// draws both sides.
    pub violated: Vec<Violation>,
    /// The farthest a scene that kept it came.
    pub farthest: Option<Distance>,
    /// Why each of the first few unresolved scenes was, for the record.
    pub why: Vec<String>,
}

/// One violation found while calibrating.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Violation {
    /// The seed of the scene.
    pub seed: u64,
    /// How far the sides were.
    pub distance: Option<Distance>,
}

/// How many reasons for unresolved scenes a row keeps.
const WHY: usize = 4;

/// Judges `settings.relations` on the scenes of `settings.seeds`, probing
/// through `runner`; `work` is a folder of the run's own.
pub fn calibrate(settings: &Settings, runner: &Runner, work: &Path) -> Calibration {
    let rows: Vec<Mutex<Row>> = settings
        .relations
        .iter()
        .map(|r| {
            Mutex::new(Row {
                name: r.name.to_owned(),
                rule: format!("{:?}", r.rule),
                ..Row::default()
            })
        })
        .collect();
    let next = AtomicU64::new(settings.seeds.start);
    std::thread::scope(|scope| {
        for _ in 0..settings.jobs.max(1) {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= settings.seeds.end {
                        break;
                    }
                    judge_seed(seed, settings, runner, work, &rows);
                }
            });
        }
    });
    Calibration {
        schema: "nakkash.Calibration.1".to_owned(),
        seeds: [settings.seeds.start, settings.seeds.end],
        relations: rows
            .into_iter()
            .map(|row| row.into_inner().unwrap_or_default())
            .collect(),
    }
}

/// Draws the scene of `seed` and judges every relation on it.
fn judge_seed(seed: u64, settings: &Settings, runner: &Runner, work: &Path, rows: &[Mutex<Row>]) {
    let drawn = scene(&mut Rng::new(seed), &settings.config, &mut Tally::default());
    let frames = frames(&drawn);
    for (relation, row) in settings.relations.iter().zip(rows) {
        let oracle = Oracle {
            spec: Spec::Relation {
                name: relation.name.to_owned(),
            },
            runner: runner.clone(),
            path: work.join("scene.json"),
            work: work.join(format!("seed-{seed}")),
        };
        let judged = oracle.judge(
            Candidate {
                scene: &drawn,
                frames: &frames,
            },
            relation,
        );
        let mut row = row
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        row.tested += 1;
        match judged {
            Ok(judged) if judged.kept => {
                row.farthest = match (row.farthest, judged.distance) {
                    (Some(far), Some(d)) => Some(far.worst_of(d)),
                    (far, d) => far.or(d),
                };
            }
            Ok(judged) => {
                row.violated.push(Violation {
                    seed,
                    distance: judged.distance,
                });
                keep(work, relation.name, seed, &drawn, &frames);
            }
            Err(verdict) => {
                row.unresolved += 1;
                if row.why.len() < WHY {
                    row.why.push(format!("seed {seed}: {verdict:?}"));
                }
            }
        }
    }
}

/// Writes a scene that violated `relation` beside the run, as
/// `<relation>-<seed>.json`, with its frames in `<relation>-<seed>.frames`,
/// for `nakkash reduce` to take; a failure to write is left to the row.
fn keep(work: &Path, relation: &str, seed: u64, scene: &Value, frames: &[u32]) {
    let base = work.join(format!("{relation}-{seed}"));
    let frames: Vec<String> = frames.iter().map(u32::to_string).collect();
    let _ = std::fs::write(base.with_extension("json"), scene.to_string());
    let _ = std::fs::write(base.with_extension("frames"), frames.join(","));
}

/// The first, middle and last frame of `scene`.
pub(crate) fn frames(scene: &Value) -> Vec<u32> {
    let last = Document::from_value(scene.clone())
        .ok()
        .map(|d| {
            let root = &d.scene().root;
            (root.duration.to_frames(root.fps).round() as u32).saturating_sub(1)
        })
        .unwrap_or(0);
    let mut frames = vec![0, last / 2, last];
    frames.dedup();
    frames
}

#[cfg(test)]
#[path = "../../tests/unit/relation/calibrate.rs"]
mod tests;
