//! The fuzz loop ([D103]): scenes generated from the format's tables or
//! mutated from the corpus, each probed for a crash and judged by one
//! relation, kept when they reach code no case reached before, and every
//! violation handed to [`reduce`](crate::reduce) and filed.
//!
//! One case, numbered `n`:
//!
//! 1. Its scene is drawn afresh with the share `generate` asks, or while
//!    the corpus is empty, and otherwise mutated from a corpus scene (by
//!    the rarity of what it reached, guided; uniformly, unguided). A
//!    mutation that finds nothing to edit or that validation refuses is
//!    counted, and the scene is drawn afresh instead.
//! 2. It is probed once under the condition `n` names in turn
//!    ([`condition::CONDITIONS`]): checked, and its first, middle and last
//!    frames drawn. With a coverage build the probe runs there, its counters
//!    are merged by the profile tool and its features counted
//!    ([`features`]); guided, a case that reached a new feature is kept in
//!    the corpus; unguided, every answered case is offered to a reservoir.
//! 3. A probe that panicked or ended without an answer is a crash; one a
//!    limit stopped is a limit finding. Otherwise the case is judged by the
//!    relation `n` names in turn, under the same condition, by the binary
//!    without counters.
//! 4. A violation is counted by its signature; the first few of each are
//!    reduced with the predicate that saw them and filed ([`findings`]).
//!
//! Probes run in `jobs` workers at once. Nothing but the corpus's scene
//! files, the findings and the run's report is written: frames are
//! digested in the probe, and each worker's raw profile, written by the
//! coverage build at its exit, is read and removed before the next.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

pub mod condition;
pub mod corpus;
pub mod features;
pub mod findings;
pub mod watch;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_profile::merge::{Functions, merged};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::condition::{CONDITIONS, Condition};
use self::corpus::{Corpus, Picking};
use self::features::Features;
use self::findings::{Filed, Finding, Findings, Seen, Violated, table_findings};
use self::watch::{Stop, Watch};
use crate::exec::{Child, Run, Runner};
use crate::generate::mutate::mutate;
use crate::generate::rng::Rng;
use crate::generate::{Config, Tally, scene};
use crate::oracle::{Oracle, crashed, relation_verdict};
use crate::predicate::{Candidate, Spec, Verdict};
use crate::probe::{Ask, Request, RequestSchema};
use crate::reduce::{Options, reduce};
use crate::relation::Relation;
use crate::relation::calibrate::frames;

/// What a run does, and how far it goes.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The seed every case's draws start from, with its number.
    pub seed: u64,
    /// The longest it runs, in seconds.
    pub seconds: Option<f64>,
    /// The most cases it runs.
    pub cases: Option<u64>,
    /// How many cases run at once.
    pub jobs: usize,
    /// The threads a probe of the production conditions draws on.
    pub production: usize,
    /// How the scenes are drawn.
    pub config: Config,
    /// The share of cases drawn afresh once the corpus holds scenes.
    pub generate: f64,
    /// The relations cases are judged by, in turn.
    pub relations: Vec<&'static Relation>,
    /// Whether what a case reached decides what is kept and drawn; without
    /// a coverage build a run is unguided whatever this says.
    pub guided: bool,
    /// The most reductions of one signature.
    pub reductions: u32,
    /// The most scenes an unguided corpus holds.
    pub reservoir: usize,
    /// The most swap the machine may add before the run stops, in MiB.
    pub swap_mib: u64,
    /// How often the timeline is sampled, in seconds.
    pub sample_seconds: f64,
}

impl Default for Settings {
    /// Ten minutes of small scenes, two jobs of up to two threads each,
    /// every relation in turn, guided when it can be.
    fn default() -> Settings {
        Settings {
            seed: 0,
            seconds: Some(600.0),
            cases: None,
            jobs: 2,
            production: 2,
            config: Config::default(),
            generate: 0.25,
            relations: crate::relation::RELATIONS.iter().collect(),
            guided: true,
            reductions: 2,
            reservoir: 256,
            swap_mib: 64,
            sample_seconds: 60.0,
        }
    }
}

/// The build a case's first probe runs in to count what it reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    /// A child of the build with coverage counters.
    pub child: Child,
    /// The toolchain's tool folder holding the profile tool.
    pub tools: PathBuf,
}

/// Where a run's probes run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probes {
    /// The build without counters: relations and reductions.
    pub plain: Runner,
    /// The build with counters, when there is one.
    pub coverage: Option<Coverage>,
}

/// What a run cost and reached, as `--stats` prints it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    /// Cases run.
    pub cases: u64,
    /// Scenes drawn afresh.
    pub generated: u64,
    /// Scenes mutated from the corpus.
    pub mutated: u64,
    /// Mutations that found nothing to edit or were refused.
    pub mutants_refused: u64,
    /// Probes of a case's crash and coverage.
    pub probes: u64,
    /// Relation judgements.
    pub judged: u64,
    /// Judgements that could not be made.
    pub unresolved: u64,
    /// Probes that could not be run or did not answer in form.
    pub failed: u64,
    /// Probes a limit stopped.
    pub stopped: u64,
    /// Reductions run.
    pub reductions: u64,
    /// Candidates the reductions tested.
    pub reduction_tests: u64,
    /// Seconds the reductions took.
    pub reduction_seconds: f64,
    /// Seconds spent merging and reading profiles.
    pub merge_seconds: f64,
    /// Functions reached.
    pub functions: usize,
    /// Features reached.
    pub features: usize,
    /// Scenes in the corpus.
    pub corpus: usize,
    /// Distinct findings filed.
    pub findings: usize,
    /// Cases that violated something.
    pub violations: u64,
    /// Keys the generator drew and validated.
    pub keys: u64,
    /// Keys the validation refused.
    pub refused: u64,
    /// Seconds the run took.
    pub seconds: f64,
    /// Processor seconds, this process's and its children's.
    pub cpu_seconds: f64,
    /// The most memory this process or one child held, in MiB.
    pub peak_mib: f64,
    /// The swap the machine added over the run, in MiB, when it says.
    pub swap_mib: Option<f64>,
}

/// The run at one moment, for the rate of new functions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Seconds since the start.
    pub seconds: f64,
    /// Cases run.
    pub cases: u64,
    /// Functions reached.
    pub functions: usize,
    /// Features reached.
    pub features: usize,
    /// Scenes in the corpus.
    pub corpus: usize,
    /// Distinct findings.
    pub findings: usize,
}

/// What one relation's judgements came to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judgements {
    /// Cases judged by it.
    pub judged: u64,
    /// Cases its test could not be made of, or not observed.
    pub unresolved: u64,
    /// Cases that violated it.
    pub violated: u64,
}

/// What a run did (`nakkash.FuzzRun.1`), written as `run.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// `nakkash.FuzzRun.1`.
    pub schema: String,
    /// The seed.
    pub seed: u64,
    /// Whether it was guided by what cases reached.
    pub guided: bool,
    /// Whether it counted what cases reached.
    pub counted: bool,
    /// The relations judged, in turn.
    pub relations: Vec<String>,
    /// Why it stopped.
    pub stop: Stop,
    /// What it cost and reached.
    pub stats: Stats,
    /// The run sampled over time.
    pub timeline: Vec<Sample>,
    /// What each relation's judgements came to, by its name.
    pub judgements: BTreeMap<String, Judgements>,
    /// Every finding filed, in the order first seen.
    pub findings: Vec<Finding>,
    /// Every signature as seen, before reduction, with its cases.
    pub seen: BTreeMap<String, Seen>,
    /// The keys the validation refused of the generator's draws.
    pub tables: Vec<Finding>,
    /// The first few reasons probes failed or findings could not be filed.
    pub failures: Vec<String>,
}

/// The report's file, in the run's folder.
pub const REPORT: &str = "run.json";

/// How many failure reasons a report keeps.
const FAILURES: usize = 8;

/// What the workers share, under one lock.
struct State {
    /// What cases reached.
    features: Features,
    /// The scenes cases are mutated from.
    corpus: Corpus,
    /// What was found.
    findings: Findings,
    /// The counts.
    stats: Stats,
    /// The samples.
    timeline: Vec<Sample>,
    /// Each relation's judgements.
    judgements: BTreeMap<String, Judgements>,
    /// The generator's tallies.
    tally: Tally,
    /// The first failure reasons.
    failures: Vec<String>,
    /// Why the run stops, once it should.
    stop: Option<Stop>,
}

impl State {
    /// Keeps `why` while fewer than [`FAILURES`] are kept.
    fn failed(&mut self, why: String) {
        if self.failures.len() < FAILURES {
            self.failures.push(why);
        }
    }

    /// The run now, `seconds` after its start.
    fn sample(&self, seconds: f64) -> Sample {
        Sample {
            seconds,
            cases: self.stats.cases,
            functions: self.features.functions(),
            features: self.features.reached(),
            corpus: self.corpus.len(),
            findings: self.findings.found().len(),
        }
    }
}

/// What every case of a run reads.
struct Context<'a> {
    /// The run's settings.
    settings: &'a Settings,
    /// Where probes run.
    probes: &'a Probes,
    /// Whether the run is guided.
    guided: bool,
    /// The run's folder of passing files.
    work: PathBuf,
    /// When it started.
    started: Instant,
    /// What the workers share.
    state: Mutex<State>,
}

/// A violation a case showed.
struct Violation<'a> {
    /// What it violated.
    violated: Violated,
    /// Its signature, as the probe saw it.
    signature: String,
    /// The predicate that holds it, when one does, and the relation it
    /// judges.
    predicate: Option<(Spec, Option<&'static Relation>)>,
    /// The case's scene.
    scene: &'a Value,
    /// Its frames.
    frames: &'a [u32],
    /// The condition it was seen under.
    condition: Condition,
}

/// Runs the loop `settings` asks, probing through `probes`, writing into
/// `out`: the corpus under `corpus/`, the findings under `findings/`, and
/// the report as `run.json`.
///
/// # Errors
/// An I/O diagnostic when a folder or the report cannot be written; an
/// invalid one when no relation is given.
pub fn run(settings: &Settings, probes: &Probes, out: &Path) -> Result<Report> {
    if settings.relations.is_empty() {
        return Err(
            Diagnostic::new(Kind::Invalid, "no relation to judge cases by")
                .expected("one relation at least"),
        );
    }
    let work = out.join("work");
    fs::create_dir_all(&work).map_err(|e| Diagnostic::io("create", &work, &e))?;
    let context = Context {
        settings,
        probes,
        guided: settings.guided && probes.coverage.is_some(),
        work: work.clone(),
        started: Instant::now(),
        state: Mutex::new(State {
            features: Features::default(),
            corpus: Corpus::new(out.join("corpus"), settings.reservoir)?,
            findings: Findings::new(out.join("findings"))?,
            stats: Stats::default(),
            timeline: Vec::new(),
            judgements: BTreeMap::new(),
            tally: Tally::default(),
            failures: Vec::new(),
            stop: None,
        }),
    };
    let watch = Watch::start(settings.swap_mib);
    let next = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for job in 0..settings.jobs.max(1) {
            let (context, next, watch) = (&context, &next, &watch);
            scope.spawn(move || {
                while let Some(n) = context.next_case(next, watch) {
                    context.case(n, job);
                }
            });
        }
    });
    let report = context.finish(&watch);
    let _ = fs::remove_dir_all(&work);
    let path = out.join(REPORT);
    let text = serde_json::to_string_pretty(&report)
        .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
    fs::write(&path, text + "\n").map_err(|e| Diagnostic::io("write", &path, &e))?;
    Ok(report)
}

/// The draws of case `n` of a run seeded `seed`: apart for every case.
fn case_seed(seed: u64, n: u64) -> u64 {
    seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ n.wrapping_add(1).wrapping_mul(0xBF58_476D_1CE4_E5B9)
}

impl Context<'_> {
    /// The shared state, locked.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number of the next case, or none when the run should stop: its
    /// time or cases are spent, or the machine is pressed.
    fn next_case(&self, next: &AtomicU64, watch: &Watch) -> Option<u64> {
        if self.state().stop.is_some() {
            return None;
        }
        let elapsed = self.started.elapsed().as_secs_f64();
        let out_of_time = (self.settings.seconds).is_some_and(|limit| elapsed >= limit);
        let stop = match out_of_time {
            true => Some(Stop::Time),
            false => watch.check(),
        };
        let n = match stop {
            Some(_) => None,
            None => Some(next.fetch_add(1, Ordering::Relaxed)),
        };
        let stop = match n {
            Some(n) if self.settings.cases.is_some_and(|cases| n >= cases) => Some(Stop::Cases),
            _ => stop,
        };
        match stop {
            Some(stop) => {
                self.state().stop.get_or_insert(stop);
                None
            }
            None => n,
        }
    }

    /// Runs case `n` in worker `job`.
    fn case(&self, n: u64, job: usize) {
        let mut rng = Rng::new(case_seed(self.settings.seed, n));
        let turn = usize::try_from(n).unwrap_or(usize::MAX);
        let condition_index = turn % CONDITIONS.len();
        let condition = CONDITIONS[condition_index];
        let relations = &self.settings.relations;
        let relation = relations[(turn / CONDITIONS.len()) % relations.len()];
        let mut tally = Tally::default();
        let (scene, parent) = self.draw(&mut rng, &mut tally);
        let frames = frames(&scene);
        let profile = self.work.join(format!("job-{job}.profraw"));
        let run = self.probe(&scene, &frames, condition, &profile);
        let counted = self.counted(&profile);
        {
            let mut state = self.state();
            state.tally.absorb(tally);
            state.stats.cases += 1;
            state.stats.probes += 1;
            let answered = matches!(run, Run::Observed(_));
            self.keep(
                &mut state,
                &mut rng,
                &scene,
                counted,
                condition_index,
                answered,
            );
            let seconds = self.started.elapsed().as_secs_f64();
            let last = state.timeline.last().map_or(0.0, |s| s.seconds);
            if state.timeline.is_empty() || seconds - last >= self.settings.sample_seconds {
                let sample = state.sample(seconds);
                state.timeline.push(sample);
            }
        }
        let violation = |violated, signature, predicate| Violation {
            violated,
            signature,
            predicate,
            scene: &scene,
            frames: &frames,
            condition,
        };
        match (crashed(&run), &run) {
            (Verdict::Holds(signature), _) => {
                self.violated(
                    n,
                    violation(Violated::Crash, signature.0, Some((Spec::Crash, None))),
                );
            }
            (Verdict::Unresolved(why), Run::Stopped(_)) => {
                let mut state = self.state();
                state.stats.stopped += 1;
                if let (true, Some(parent)) = (self.guided, parent) {
                    state.corpus.stopped(parent);
                }
                drop(state);
                self.violated(n, violation(Violated::Limit, why, None));
            }
            (Verdict::Unresolved(why), _) => {
                let mut state = self.state();
                state.stats.failed += 1;
                state.failed(format!("case {n}: {why}"));
            }
            (Verdict::Fails, _) => self.judge(
                n,
                relation,
                violation(Violated::Relation, String::new(), None),
            ),
        }
    }

    /// A scene drawn afresh, or mutated from the corpus with the index of
    /// the scene it was mutated from.
    fn draw(&self, rng: &mut Rng, tally: &mut Tally) -> (Value, Option<usize>) {
        let config = &self.settings.config;
        if !rng.chance(self.settings.generate) {
            let mut state = self.state();
            let picking = match self.guided {
                true => Picking::Rarity,
                false => Picking::Uniform,
            };
            if let Some(at) = state.corpus.pick(rng, &state.features, picking) {
                let base = &state.corpus.scenes()[at];
                let mutant = mutate(rng, base, state.corpus.scenes(), config, tally);
                match mutant {
                    Some((_, mutant)) => {
                        state.stats.mutated += 1;
                        return (mutant, Some(at));
                    }
                    None => state.stats.mutants_refused += 1,
                }
            }
            state.stats.generated += 1;
        } else {
            self.state().stats.generated += 1;
        }
        (scene(rng, config, tally), None)
    }

    /// Probes `scene` for a crash under `condition`: in the coverage build,
    /// writing its counters to `profile`, when there is one.
    fn probe(&self, scene: &Value, frames: &[u32], condition: Condition, profile: &Path) -> Run {
        let request = Request {
            schema: RequestSchema::V1,
            scene: scene.clone(),
            path: self.work.join("scene.json"),
            asks: vec![
                Ask::Check,
                Ask::Digests {
                    frames: frames.to_vec(),
                },
            ],
        };
        let runner = match &self.probes.coverage {
            Some(coverage) => {
                // The runtime adds to a file it finds; a profile left by a
                // probe whose counters were not read goes first.
                let _ = fs::remove_file(profile);
                let mut child = condition.child(&coverage.child, self.settings.production);
                child
                    .env
                    .push(("LLVM_PROFILE_FILE".into(), profile.as_os_str().to_owned()));
                Runner::Child(child)
            }
            None => self.plain(condition),
        };
        runner.probe(&request)
    }

    /// The counters of the functions that ran, as the coverage build wrote
    /// them to `profile`, read and the file removed; none without a
    /// coverage build or a profile.
    fn counted(&self, profile: &Path) -> Option<Vec<nakkash_profile::text::Counted>> {
        let coverage = self.probes.coverage.as_ref()?;
        if !profile.is_file() {
            return None;
        }
        let started = Instant::now();
        let counted = merged(&coverage.tools, profile, Functions::Ran);
        let _ = fs::remove_file(profile);
        let mut state = self.state();
        state.stats.merge_seconds += started.elapsed().as_secs_f64();
        match counted {
            Ok(counted) => Some(counted),
            Err(e) => {
                state.failed(format!("profile: {e}"));
                None
            }
        }
    }

    /// Counts what the case reached, and keeps its scene: guided, when it
    /// reached something new; unguided, offered to the reservoir when its
    /// probe answered.
    fn keep(
        &self,
        state: &mut State,
        rng: &mut Rng,
        scene: &Value,
        counted: Option<Vec<nakkash_profile::text::Counted>>,
        condition: usize,
        answered: bool,
    ) {
        let novel = counted.map(|counted| {
            let reached = state.features.of(&counted, condition);
            state.features.add(&reached)
        });
        let kept = match (self.guided, novel) {
            (true, Some(novel)) if !novel.is_empty() => state.corpus.keep(scene.clone(), novel),
            (false, _) if answered => state.corpus.offer(rng, scene.clone()),
            _ => Ok(()),
        };
        if let Err(e) = kept {
            state.failed(format!("corpus: {e}"));
        }
    }

    /// Judges the case by `relation` under the violation's condition.
    fn judge(&self, n: u64, relation: &'static Relation, mut violation: Violation<'_>) {
        let oracle = self.oracle(
            Spec::Relation {
                name: relation.name.to_owned(),
            },
            violation.condition,
            n,
        );
        let candidate = Candidate {
            scene: violation.scene,
            frames: violation.frames,
        };
        let judged = oracle.judge(candidate, relation);
        let mut state = self.state();
        state.stats.judged += 1;
        let verdict = relation_verdict(relation.name, judged);
        let counts = state
            .judgements
            .entry(relation.name.to_owned())
            .or_default();
        counts.judged += 1;
        counts.violated += u64::from(matches!(verdict, Verdict::Holds(_)));
        counts.unresolved += u64::from(matches!(verdict, Verdict::Unresolved(_)));
        match verdict {
            Verdict::Holds(signature) => {
                drop(state);
                violation.signature = signature.0;
                violation.predicate = Some((oracle.spec, Some(relation)));
                self.violated(n, violation);
            }
            Verdict::Fails => {}
            Verdict::Unresolved(_) => state.stats.unresolved += 1,
        }
    }

    /// Counts a violation of case `n`, and reduces and files it while its
    /// signature has reductions left.
    fn violated(&self, n: u64, violation: Violation<'_>) {
        let reduce_it = {
            let mut state = self.state();
            state.stats.violations += 1;
            state
                .findings
                .saw(&violation.signature, self.settings.reductions)
        };
        if !reduce_it {
            return;
        }
        let filed = match &violation.predicate {
            Some((spec, relation)) => self.reduce(n, spec.clone(), *relation, &violation),
            None => {
                let filed = Filed::Unreduced {
                    signature: &violation.signature,
                    scene: violation.scene,
                    note: format!(
                        "no predicate holds it; seen under {} on frames {:?}",
                        violation.condition, violation.frames
                    ),
                };
                self.state()
                    .findings
                    .file(violation.violated, n, filed)
                    .map(drop)
            }
        };
        if let Err(e) = filed {
            self.state().failed(format!("case {n}: filing: {e}"));
        }
    }

    /// Reduces the violation of case `n` with `spec` (judging `relation`
    /// directly when it is one) and files what is left.
    fn reduce(
        &self,
        n: u64,
        spec: Spec,
        relation: Option<&'static Relation>,
        violation: &Violation<'_>,
    ) -> Result<()> {
        let mut oracle = self.oracle(spec.clone(), violation.condition, n);
        let reduced = match relation {
            Some(relation) => {
                let mut predicate =
                    |c: Candidate<'_>| relation_verdict(relation.name, oracle.judge(c, relation));
                reduce(
                    violation.scene.clone(),
                    violation.frames.to_vec(),
                    &mut predicate,
                    Options::default(),
                )
            }
            None => reduce(
                violation.scene.clone(),
                violation.frames.to_vec(),
                &mut oracle,
                Options::default(),
            ),
        };
        let mut state = self.state();
        match reduced {
            Ok(reduced) => {
                state.stats.reductions += 1;
                state.stats.reduction_tests += reduced.stats.tests as u64;
                state.stats.reduction_seconds += reduced.stats.seconds;
                state.findings.file(
                    violation.violated,
                    n,
                    Filed::Reduced {
                        spec,
                        reduced: &reduced,
                    },
                )?;
            }
            Err(e) => {
                let filed = Filed::Unreduced {
                    signature: &violation.signature,
                    scene: violation.scene,
                    note: format!("not reduced: {e}"),
                };
                state.findings.file(violation.violated, n, filed)?;
            }
        }
        Ok(())
    }

    /// The build without counters, started under `condition`.
    fn plain(&self, condition: Condition) -> Runner {
        match &self.probes.plain {
            Runner::InProcess => Runner::InProcess,
            Runner::Child(child) => Runner::Child(condition.child(child, self.settings.production)),
        }
    }

    /// An oracle of `spec` for case `n`, probing under `condition`.
    fn oracle(&self, spec: Spec, condition: Condition, n: u64) -> Oracle {
        Oracle {
            spec,
            runner: self.plain(condition),
            path: self.work.join("scene.json"),
            work: self.work.join(format!("case-{n}")),
        }
    }

    /// The report, once every worker has stopped.
    fn finish(&self, watch: &Watch) -> Report {
        let mut state = self.state();
        let seconds = self.started.elapsed().as_secs_f64();
        let sample = state.sample(seconds);
        state.timeline.push(sample);
        let own = nakkash_machine::usage();
        let children = nakkash_machine::children_usage();
        let mib = |bytes: u64| bytes as f64 / f64::from(1u32 << 20);
        let stats = Stats {
            functions: state.features.functions(),
            features: state.features.reached(),
            corpus: state.corpus.len(),
            findings: state.findings.found().len(),
            keys: state.tally.keys,
            refused: state.tally.refused.values().map(|r| r.count).sum(),
            seconds,
            cpu_seconds: (own.user + own.system + children.user + children.system).as_secs_f64(),
            peak_mib: mib(own.peak_resident.max(children.peak_resident)),
            swap_mib: watch.grown().map(mib),
            ..state.stats.clone()
        };
        let mut findings: Vec<Finding> = state.findings.found().values().cloned().collect();
        findings.sort_by_key(|f| f.first);
        Report {
            schema: "nakkash.FuzzRun.1".to_owned(),
            seed: self.settings.seed,
            guided: self.guided,
            counted: self.probes.coverage.is_some(),
            relations: self
                .settings
                .relations
                .iter()
                .map(|r| r.name.to_owned())
                .collect(),
            stop: state.stop.unwrap_or(Stop::Cases),
            stats,
            timeline: state.timeline.clone(),
            judgements: state.judgements.clone(),
            findings,
            seen: state.findings.seen().clone(),
            tables: table_findings(&state.tally),
            failures: state.failures.clone(),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/campaign/mod.rs"]
mod tests;
