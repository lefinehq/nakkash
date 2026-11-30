//! Hierarchical delta debugging over a scene's tree ([Misherghi and Su,
//! 2006]): the smallest scene, and the fewest frames, that a predicate
//! still holds on with the signature it saw first.
//!
//! A reduction runs its passes in order, coarse to fine, and runs them all
//! again until a round changes nothing ([`Pass`]; [`Options::passes`] may
//! choose fewer):
//!
//! 1. **Frames**: [`ddmin`] over the frames the predicate looks at.
//! 2. **Duration**: the scene's `dur` cut to just past the last of them.
//! 3. **Flatten**: instances flattened into their lists ([`flatten`]).
//! 4. **Nodes**: level by level of the tree, `ddmin` over the level's
//!    nodes, each taken out with what it holds.
//! 5. **Fields**: `ddmin` over the keys an object may leave out.
//! 6. **Values**: `ddmin` over one step down each value's ladder
//!    ([`values`]); a step that is not taken is not offered again, and
//!    the next round offers the next one.
//! 7. **Canvas**: the scene's size halved.
//!
//! Every candidate is repaired ([`crate::refs`]), then read by the format;
//! one it refuses is never shown to the predicate and is counted. Each is
//! tested once: the verdict is cached by the hash of its JSON and frames.
//!
//! [Misherghi and Su, 2006]: https://doi.org/10.1145/1134285.1134307

pub mod edit;
pub mod flatten;
pub mod values;

use std::collections::{BTreeSet, HashMap};
use std::str::FromStr;
use std::time::Instant;

use nakkash_format::units::Size as CanvasSize;
use nakkash_format::{Diagnostic, Document, Kind, Result, key};
use nakkash_hash::ContentHasher;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::edit::{Edit, apply_except};
use crate::ddmin::{Outcome, ddmin};
use crate::pointer::Pointer;
use crate::predicate::{Candidate, Predicate, Signature, Verdict};
use crate::refs::repair;
use crate::tree::{self, Size, fields, nodes, nodes_at};

/// The passes of a round, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "kebab-case")]
pub enum Pass {
    /// The frames the predicate looks at.
    Frames,
    /// The scene's duration.
    Duration,
    /// Instances flattened into their lists.
    Flatten,
    /// The tree's nodes, level by level.
    Nodes,
    /// The keys objects may leave out.
    Fields,
    /// Values stepped down their ladders.
    Values,
    /// The canvas halved.
    Canvas,
}

/// Every pass, in the order a round runs them.
pub const ALL_PASSES: [Pass; 7] = [
    Pass::Frames,
    Pass::Duration,
    Pass::Flatten,
    Pass::Nodes,
    Pass::Fields,
    Pass::Values,
    Pass::Canvas,
];

/// The passes that take out or flatten parts of the scene and change
/// nothing else: what keeps a region of a frame where it is, for
/// localising.
pub const STRUCTURE_PASSES: [Pass; 2] = [Pass::Flatten, Pass::Nodes];

/// How a reduction runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The most rounds of every pass it runs.
    pub max_rounds: usize,
    /// The smallest side the canvas is halved to, in px.
    pub min_side: u32,
    /// The passes a round runs, in order.
    pub passes: &'static [Pass],
}

impl Default for Options {
    fn default() -> Options {
        Options {
            max_rounds: 12,
            min_side: 16,
            passes: &ALL_PASSES,
        }
    }
}

/// What a reduction did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    /// Candidates shown to the predicate.
    pub tests: usize,
    /// Candidates answered from the cache.
    pub cached: usize,
    /// Candidates the format refused, never shown to the predicate.
    pub refused: usize,
    /// Candidates on which the predicate held with another signature.
    pub slipped: usize,
    /// Candidates the predicate could not judge.
    pub unresolved: usize,
    /// Rounds run.
    pub rounds: usize,
    /// The scene's size before.
    pub before: Size,
    /// Its size after.
    pub after: Size,
    /// Frames before and after.
    pub frames: [usize; 2],
    /// Seconds the reduction took.
    pub seconds: f64,
}

/// A reduced case.
#[derive(Debug, Clone, PartialEq)]
pub struct Reduced {
    /// The smallest scene found.
    pub scene: Value,
    /// The fewest frames found.
    pub frames: Vec<u32>,
    /// What the predicate saw, on the input and on the result alike.
    pub signature: Signature,
    /// What the reduction did.
    pub stats: Stats,
}

/// Reduces `scene` and `frames` to the smallest scene and fewest frames on
/// which `predicate` holds with the signature it sees on them.
///
/// # Errors
/// The format's diagnostic when `scene` is not a scene; an invalid one
/// when the predicate does not hold on the input.
pub fn reduce(
    scene: Value,
    frames: Vec<u32>,
    predicate: &mut dyn Predicate,
    options: Options,
) -> Result<Reduced> {
    let started = Instant::now();
    Document::from_value(scene.clone())?;
    let signature = match predicate.test(Candidate {
        scene: &scene,
        frames: &frames,
    }) {
        Verdict::Holds(signature) => signature,
        Verdict::Fails => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the predicate does not hold on the input scene",
            )
            .expected("a scene and frames the predicate holds on"));
        }
        Verdict::Unresolved(why) => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("the predicate cannot judge the input scene: {why}"),
            )
            .expected("a scene and frames the predicate holds on"));
        }
    };
    let mut search = Search {
        predicate,
        signature,
        cache: HashMap::new(),
        stats: Stats {
            before: Size::of(&scene),
            frames: [frames.len(), 0],
            ..Stats::default()
        },
        scene,
        frames,
        declined: BTreeSet::new(),
        options,
    };
    search.run();
    let Search {
        scene,
        frames,
        signature,
        mut stats,
        ..
    } = search;
    stats.after = Size::of(&scene);
    stats.frames[1] = frames.len();
    stats.seconds = started.elapsed().as_secs_f64();
    Ok(Reduced {
        scene,
        frames,
        signature,
        stats,
    })
}

/// A reduction under way.
struct Search<'p> {
    /// What it keeps true.
    predicate: &'p mut dyn Predicate,
    /// What the predicate saw on the input.
    signature: Signature,
    /// Each candidate's outcome, by its hash.
    cache: HashMap<u128, Outcome>,
    /// What it did so far.
    stats: Stats,
    /// The smallest scene so far.
    scene: Value,
    /// The fewest frames so far.
    frames: Vec<u32>,
    /// Steps down values' ladders that were tried and not taken, by place
    /// and value.
    declined: BTreeSet<(Pointer, String)>,
    /// How it runs.
    options: Options,
}

impl Search<'_> {
    /// Rounds of every pass until one changes nothing.
    fn run(&mut self) {
        while self.stats.rounds < self.options.max_rounds {
            self.stats.rounds += 1;
            let passes = self.options.passes;
            let changed: Vec<bool> = passes.iter().map(|pass| self.pass(*pass)).collect();
            if !changed.contains(&true) {
                break;
            }
        }
    }

    /// Runs one pass; whether it changed the scene or the frames.
    fn pass(&mut self, pass: Pass) -> bool {
        match pass {
            Pass::Frames => self.frames_pass(),
            Pass::Duration => self.duration(),
            Pass::Flatten => {
                let edits = Document::from_value(self.scene.clone())
                    .map(|doc| flatten::flattenings(&self.scene, &doc))
                    .unwrap_or_default();
                self.minimise(&edits)
            }
            Pass::Nodes => {
                let depth = nodes(&self.scene).iter().map(|n| n.level).max();
                let levels = depth.map_or(0, |d| d + 1);
                (0..levels)
                    .map(|level| {
                        let edits: Vec<Edit> = nodes_at(&self.scene, level)
                            .into_iter()
                            .map(|n| Edit::Remove(n.at))
                            .collect();
                        self.minimise(&edits)
                    })
                    .fold(false, |a, b| a | b)
            }
            Pass::Fields => {
                let edits: Vec<Edit> = fields(&self.scene)
                    .into_iter()
                    .map(|f| Edit::Remove(f.at))
                    .collect();
                self.minimise(&edits)
            }
            Pass::Values => self.values(),
            Pass::Canvas => self.canvas(),
        }
    }

    /// `ddmin` over the frames.
    fn frames_pass(&mut self) -> bool {
        let scene = self.scene.clone();
        let all = self.frames.clone();
        let kept = ddmin(&all, &mut |subset| self.judge(&scene, subset));
        let changed = kept.len() < all.len();
        self.frames = kept;
        changed
    }

    /// The scene's `dur` cut to one frame past the last frame looked at.
    fn duration(&mut self) -> bool {
        let frames = self.frames.last().map_or(1, |last| last + 1);
        let cut = Value::from(format!("{frames}f"));
        let at = Pointer::root().key(key::DUR);
        match at.get(&self.scene) {
            Some(dur) if dur != &cut => self.minimise(&[Edit::Replace(at, cut)]),
            _ => false,
        }
    }

    /// One step down each value's ladder, those not declined before;
    /// whether it offered any.
    fn values(&mut self) -> bool {
        let edits: Vec<Edit> = tree::values(&self.scene)
            .into_iter()
            .filter_map(|field| {
                let value = field.at.get(&self.scene)?;
                let name = match field.at.0.last() {
                    Some(crate::pointer::Step::Key(name)) => name.as_str(),
                    _ => "",
                };
                let step = values::ladder(name, value).into_iter().find(|step| {
                    !self
                        .declined
                        .contains(&(field.at.clone(), step.to_string()))
                })?;
                Some(Edit::Replace(field.at, step))
            })
            .collect();
        let kept = self.minimise_kept(&edits);
        for i in &kept {
            if let Edit::Replace(at, step) = &edits[*i] {
                self.declined.insert((at.clone(), step.to_string()));
            }
        }
        // A step declined leaves the next one on its ladder for the next
        // round, so the pass has work left while it offered any.
        !edits.is_empty()
    }

    /// The canvas halved, while each side stays at least the smallest.
    fn canvas(&mut self) -> bool {
        let at = Pointer::root().key(key::SIZE);
        let Some(size) = at
            .get(&self.scene)
            .and_then(Value::as_str)
            .and_then(|s| CanvasSize::from_str(s).ok())
        else {
            return false;
        };
        let (w, h) = (size.width / 2, size.height / 2);
        if w < self.options.min_side || h < self.options.min_side {
            return false;
        }
        self.minimise(&[Edit::Replace(at, Value::from(format!("{w}x{h}")))])
    }

    /// `ddmin` over `edits`, keeping as few of them unmade as the
    /// predicate allows; whether the scene changed.
    fn minimise(&mut self, edits: &[Edit]) -> bool {
        self.minimise_kept(edits).len() < edits.len()
    }

    /// `ddmin` over `edits`: the indices of those left unmade. The scene
    /// becomes the one with every other edit made.
    fn minimise_kept(&mut self, edits: &[Edit]) -> BTreeSet<usize> {
        if edits.is_empty() {
            return BTreeSet::new();
        }
        let base = self.scene.clone();
        let frames = self.frames.clone();
        let indices: Vec<usize> = (0..edits.len()).collect();
        let kept: BTreeSet<usize> = ddmin(&indices, &mut |subset| {
            let kept: BTreeSet<usize> = subset.iter().copied().collect();
            let candidate = apply_except(&base, edits, &kept);
            self.judge(&candidate, &frames)
        })
        .into_iter()
        .collect();
        if kept.len() < edits.len() {
            self.scene = apply_except(&base, edits, &kept);
        }
        kept
    }

    /// Whether the predicate holds on `scene` and `frames` with the
    /// input's signature: from the cache, else refused when the format
    /// refuses it, else tested.
    fn judge(&mut self, scene: &Value, frames: &[u32]) -> Outcome {
        let mut scene = scene.clone();
        repair(&mut scene);
        let text = scene.to_string();
        let mut hasher = ContentHasher::new("nakkash.fuzz.candidate.1");
        hasher.bytes(text.as_bytes());
        frames.iter().for_each(|f| {
            hasher.u32(*f);
        });
        let hash = hasher.finish();
        if let Some(outcome) = self.cache.get(&hash) {
            self.stats.cached += 1;
            return *outcome;
        }
        let outcome = match Document::from_value(scene.clone()) {
            Err(refusal) => {
                self.stats.refused += 1;
                tracing::debug!(target: "nakkash_fuzz::refused", %refusal, "a candidate the format refuses");
                Outcome::Unresolved
            }
            Ok(_) => {
                self.stats.tests += 1;
                match self.predicate.test(Candidate {
                    scene: &scene,
                    frames,
                }) {
                    Verdict::Holds(seen) if seen == self.signature => Outcome::Holds,
                    Verdict::Holds(_) => {
                        self.stats.slipped += 1;
                        Outcome::Fails
                    }
                    Verdict::Fails => Outcome::Fails,
                    Verdict::Unresolved(_) => {
                        self.stats.unresolved += 1;
                        Outcome::Unresolved
                    }
                }
            }
        };
        self.cache.insert(hash, outcome);
        outcome
    }
}

#[cfg(test)]
#[path = "../../tests/unit/reduce/mod.rs"]
mod tests;
