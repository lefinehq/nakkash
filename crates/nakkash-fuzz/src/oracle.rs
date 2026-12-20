//! The predicates of a case, tested by probes ([`Spec`] made a
//! [`Predicate`]).
//!
//! Each asks a probe, or several, what it needs and answers with the
//! signature a later test must see again:
//!
//! - `crash`: the probe's panic, by its file and its message with every
//!   run of digits written `#` (lines move as code changes; the bug does
//!   not), or the signal or exit code that ended it;
//! - `finding`: the rule, the layer when one is given, and the witness:
//!   what the frames show against the finding (the layer shows nowhere, or
//!   two layers never meet), for a finding the check gets wrong;
//! - `threads`: which thread counts drew alike, as groups (`1|2,14`);
//! - `builds`: that two binaries' digests differ, the lines only one of
//!   their checks prints (numbers hidden), or how their exits differ;
//! - `region`: that the region differs from the stored frame past `max`;
//! - `limit`: the limit that stopped the probe, as the fuzz loop signs it
//!   (`stopped by its memory limit`);
//! - `relation`: that a metamorphic relation is violated ([`crate::relation`]).
//!
//! A probe a limit stopped, when the predicate is not `limit` or names the
//! other limit, or that crashed when the predicate is not `crash`, leaves
//! the candidate unresolved.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::num::NonZero;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::exec::{Child, Limit, Run, Runner};
use crate::predicate::{Candidate, Compare, Predicate, Signature, Spec, Verdict, Witness};
use crate::probe::{Answer, Ask, Panic, Request, RequestSchema};

mod relation;

pub use relation::Judged;
pub(crate) use relation::verdict as relation_verdict;

/// A case's predicate, tested by probes.
#[derive(Debug, Clone)]
pub struct Oracle {
    /// The predicate.
    pub spec: Spec,
    /// Where probes run.
    pub runner: Runner,
    /// The scene file candidates are read as: their files and font lock
    /// are found beside it.
    pub path: PathBuf,
    /// A folder of this run's own, for the scene files a binary without
    /// `probe` reads (`builds`).
    pub work: PathBuf,
}

impl Predicate for Oracle {
    fn test(&mut self, candidate: Candidate<'_>) -> Verdict {
        match &self.spec {
            Spec::Crash => self.crash(candidate),
            Spec::Finding {
                rule,
                layer,
                witness,
            } => self.finding(candidate, rule, layer.as_deref(), witness.as_ref()),
            Spec::Relation { name } => self.relation(candidate, name),
            Spec::Threads { counts } => self.threads(candidate, counts),
            Spec::Builds { old, new, compare } => self.builds(candidate, old, new, *compare),
            Spec::Region { frame, rect, max } => self.region(candidate, frame, *rect, *max),
            Spec::Limit { limit, budget_mib } => self.limit(candidate, *limit, *budget_mib),
        }
    }
}

impl Oracle {
    /// A request for `asks` of `scene`.
    fn request(&self, scene: &Value, asks: Vec<Ask>) -> Request {
        Request {
            schema: RequestSchema::V1,
            scene: scene.clone(),
            path: self.path.clone(),
            asks,
        }
    }

    /// A probe of `asks`, through `runner`.
    fn ask(&self, runner: &Runner, scene: &Value, asks: Vec<Ask>) -> Run {
        runner.probe(&self.request(scene, asks))
    }

    /// Holds when the probe panics or ends without an answer.
    fn crash(&self, c: Candidate<'_>) -> Verdict {
        let asks = vec![
            Ask::Check,
            Ask::Digests {
                frames: c.frames.to_vec(),
            },
        ];
        crashed(&self.ask(&self.runner, c.scene, asks))
    }

    /// Holds when a probe that checks the scene and draws its frames, as
    /// the fuzz loop's do, is stopped by `limit`, drawing within
    /// `budget_mib` when given. Only a child is bounded, so a runner in this
    /// process leaves it unresolved.
    fn limit(&self, c: Candidate<'_>, limit: Limit, budget_mib: Option<u64>) -> Verdict {
        let Runner::Child(child) = &self.runner else {
            return Verdict::Unresolved("a limit bounds only a probe in a child".to_owned());
        };
        let runner = Runner::Child(Child {
            mem_mib: budget_mib.or(child.mem_mib),
            ..child.clone()
        });
        let asks = vec![
            Ask::Check,
            Ask::Digests {
                frames: c.frames.to_vec(),
            },
        ];
        stopped(&self.ask(&runner, c.scene, asks), limit)
    }

    /// Holds when the check finds `rule`, on `layer` when one is given,
    /// over one of the case's frames, and the frames show what `witness`
    /// says at the first of them it holds over.
    fn finding(
        &self,
        c: Candidate<'_>,
        rule: &str,
        layer: Option<&str>,
        witness: Option<&Witness>,
    ) -> Verdict {
        let answers = match self.answers(&self.runner, c.scene, vec![Ask::Check]) {
            Ok(answers) => answers,
            Err(verdict) => return verdict,
        };
        // The finding must hold over one of the case's frames, the first
        // such frame being where a witness looks.
        let found = answers.iter().find_map(|answer| match answer {
            Answer::Check { findings } => findings.iter().find_map(|f| {
                let at = c
                    .frames
                    .iter()
                    .find(|&&frame| (f.frames[0]..=f.frames[1]).contains(&frame))?;
                (f.rule == rule && layer.is_none_or(|l| f.layer == l)).then(|| (f.clone(), *at))
            }),
            _ => None,
        });
        let Some((finding, frame)) = found else {
            return Verdict::Fails;
        };
        let words = std::iter::once(format!("finding {rule}")).chain(layer.map(str::to_owned));
        let Some(witness) = witness else {
            return Verdict::Holds(Signature(words.collect::<Vec<_>>().join(" ")));
        };
        let others: Vec<String> = match witness {
            Witness::Unseen => vec![],
            Witness::Apart { other } => vec![other.clone()],
        };
        let layers: Vec<String> = std::iter::once(finding.layer.clone())
            .chain(others)
            .collect();
        let ask = Ask::Ink {
            frame,
            layers,
            traded: false,
        };
        let shown = match self.answers(&self.runner, c.scene, vec![ask]).as_deref() {
            Ok([Answer::Ink { pixels, shared }]) => match witness {
                Witness::Unseen => pixels.first() == Some(&0),
                Witness::Apart { .. } => pixels.iter().all(|&p| p > 0) && *shared == 0,
            },
            Ok(_) => false,
            Err(verdict) => return verdict.clone(),
        };
        let witnessed = match witness {
            Witness::Unseen => "unseen".to_owned(),
            Witness::Apart { other } => format!("apart from {other}"),
        };
        match shown {
            true => Verdict::Holds(Signature(
                words.chain([witnessed]).collect::<Vec<_>>().join(" "),
            )),
            false => Verdict::Fails,
        }
    }

    /// Holds when the frames' digests differ between thread counts.
    fn threads(&self, c: Candidate<'_>, counts: &[usize]) -> Verdict {
        // A child's own thread count caps the counts, so a run on a shared
        // machine holds to its share: 1, 2 and 14 at a cap of 4 are 1, 2, 4.
        let cap = match &self.runner {
            Runner::Child(child) => child.threads,
            Runner::InProcess => None,
        };
        let mut capped: Vec<usize> = Vec::new();
        for count in counts.iter().map(|&n| cap.map_or(n, |cap| n.min(cap))) {
            if !capped.contains(&count) {
                capped.push(count);
            }
        }
        let mut drawn: Vec<(usize, Vec<Answer>)> = Vec::new();
        for &count in &capped {
            let runner = match &self.runner {
                Runner::Child(child) => Runner::Child(Child {
                    threads: Some(count),
                    ..child.clone()
                }),
                Runner::InProcess => {
                    nakkash_engine::limit_threads(
                        NonZero::new(count).unwrap_or(NonZero::<usize>::MIN),
                    );
                    Runner::InProcess
                }
            };
            match self.answers(
                &runner,
                c.scene,
                vec![Ask::Digests {
                    frames: c.frames.to_vec(),
                }],
            ) {
                Ok(answers) => drawn.push((count, answers)),
                Err(verdict) => return verdict,
            }
        }
        // Thread counts grouped by what they drew, in the order first drawn.
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, (count, answers)) in drawn.iter().enumerate() {
            let first = drawn
                .iter()
                .position(|(_, other)| other == answers)
                .unwrap_or(i);
            groups.entry(first).or_default().push(*count);
        }
        match groups.len() {
            0 | 1 => Verdict::Fails,
            _ => Verdict::Holds(Signature(format!(
                "threads {}",
                groups
                    .values()
                    .map(|g| g.iter().map(usize::to_string).collect::<Vec<_>>().join(","))
                    .collect::<Vec<_>>()
                    .join("|")
            ))),
        }
    }

    /// Holds when what two binaries print of the candidate differs: their
    /// `render --digest` of the frames, or their `check`.
    fn builds(&self, c: Candidate<'_>, old: &PathBuf, new: &PathBuf, compare: Compare) -> Verdict {
        let scene = match self.mirrored(c.scene) {
            Ok(scene) => scene,
            Err(e) => return Verdict::Unresolved(format!("{}: {e}", self.work.display())),
        };
        let args: Vec<OsString> = match (compare, c.frames.first(), c.frames.last()) {
            (Compare::Check, _, _) => vec!["check".into(), scene.into_os_string()],
            (Compare::Digests, Some(first), Some(last)) => vec![
                "render".into(),
                scene.into_os_string(),
                "--frames".into(),
                format!("{first}-{last}").into(),
                "--digest".into(),
            ],
            (Compare::Digests, _, _) => return Verdict::Fails,
        };
        // Each binary runs as this oracle's children do, or with the
        // default bounds when probes run here.
        let like = match &self.runner {
            Runner::Child(child) => child.clone(),
            Runner::InProcess => Child::of(old),
        };
        let mut exits = Vec::new();
        for bin in [old, new] {
            let child = Child {
                bin: bin.clone(),
                ..like.clone()
            };
            let args: Vec<OsString> = child
                .globals()
                .into_iter()
                .chain(args.iter().cloned())
                .collect();
            match child.run(&args, &[]) {
                Ok(exit) => match exit.status {
                    Ok(status) => exits.push((status.code(), exit.stdout)),
                    Err(limit) => {
                        return Verdict::Unresolved(format!("stopped by its {limit} limit"));
                    }
                },
                Err(why) => return Verdict::Unresolved(why),
            }
        }
        match (&exits[0], &exits[1], compare) {
            ((a, _), (b, _), _) if a != b => {
                Verdict::Holds(Signature(format!("builds {compare} exit {a:?}/{b:?}")))
            }
            ((_, a), (_, b), Compare::Check) if a != b => {
                Verdict::Holds(Signature(format!("builds check {}", line_difference(a, b))))
            }
            ((_, a), (_, b), Compare::Digests) if a != b => {
                Verdict::Holds(Signature("builds digests differ".into()))
            }
            _ => Verdict::Fails,
        }
    }

    /// Writes `scene` where a binary reading it from disk finds what the
    /// scene file finds beside it: as the scene file's name, in a mirror of
    /// its folder made of links to every other entry there (its font lock,
    /// pictures, footage), in the work folder. Returns its path.
    fn mirrored(&self, scene: &Value) -> std::io::Result<PathBuf> {
        let mirror = self.work.join("mirror");
        let name = self
            .path
            .file_name()
            .map_or_else(|| "scene.json".into(), ToOwned::to_owned);
        if !mirror.is_dir() {
            std::fs::create_dir_all(&mirror)?;
            let folder = self
                .path
                .parent()
                .map_or_else(|| PathBuf::from("."), ToOwned::to_owned);
            for entry in std::fs::read_dir(&folder)? {
                let entry = entry?;
                if entry.file_name() != name {
                    link(&entry.path(), &mirror.join(entry.file_name()))?;
                }
            }
        }
        let at = mirror.join(name);
        std::fs::write(&at, scene.to_string())?;
        Ok(at)
    }

    /// Holds when the first frame's region is farther than `max` from the
    /// stored frame.
    fn region(&self, c: Candidate<'_>, stored: &Path, rect: [u32; 4], max: u8) -> Verdict {
        let Some(&frame) = c.frames.first() else {
            return Verdict::Fails;
        };
        let ask = Ask::Error {
            frame,
            rect,
            reference: stored.to_path_buf(),
        };
        match self.answers(&self.runner, c.scene, vec![ask]).as_deref() {
            Ok([Answer::Error { largest, .. }]) if *largest > max => {
                Verdict::Holds(Signature("region".into()))
            }
            Ok(_) => Verdict::Fails,
            Err(verdict) => verdict.clone(),
        }
    }

    /// The answers of a probe that answered every ask without a panic; the
    /// verdict otherwise.
    fn answers(
        &self,
        runner: &Runner,
        scene: &Value,
        asks: Vec<Ask>,
    ) -> Result<Vec<Answer>, Verdict> {
        match self.ask(runner, scene, asks) {
            Run::Observed(observed) => {
                match (observed.panic, observed.answers.iter().find_map(failed)) {
                    (Some(panic), _) => Err(Verdict::Unresolved(format!(
                        "the probe panicked: {}",
                        panic.message
                    ))),
                    (None, Some(message)) => Err(Verdict::Unresolved(message.to_owned())),
                    (None, None) => Ok(observed.answers),
                }
            }
            Run::Crashed { code, signal, .. } => Err(Verdict::Unresolved(format!(
                "the probe ended with code {code:?}, signal {signal:?}"
            ))),
            Run::Stopped(limit) => {
                Err(Verdict::Unresolved(format!("stopped by its {limit} limit")))
            }
            Run::Failed(why) => Err(Verdict::Unresolved(why)),
        }
    }
}

/// The lines only one of two outputs prints, `-` before the old's and `+`
/// before the new's, each with its numbers hidden ([`hide_numbers`]), in
/// order and joined by ` | `: what a reduction of two checks keeps, so it
/// follows the difference it was given and not any other.
pub fn line_difference(old: &[u8], new: &[u8]) -> String {
    let lines = |bytes: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(bytes)
            .lines()
            .map(hide_numbers)
            .collect()
    };
    let (old, new) = (lines(old), lines(new));
    let only = |these: &[String], those: &[String], mark: char| -> Vec<String> {
        these
            .iter()
            .filter(|line| !those.contains(line))
            .map(|line| format!("{mark}{line}"))
            .collect()
    };
    let mut differ = only(&old, &new, '-');
    differ.extend(only(&new, &old, '+'));
    differ.join(" | ")
}

/// A link at `at` to `target`, so a scene read in the mirror finds it.
fn link(target: &std::path::Path, at: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, at);
    #[cfg(not(unix))]
    return std::fs::copy(target, at).map(|_| ());
}

/// The message of an answer that failed.
fn failed(answer: &Answer) -> Option<&str> {
    match answer {
        Answer::Failed { message } => Some(message),
        _ => None,
    }
}

/// What a probe that checked a scene and drew its frames says of a crash:
/// it holds, signed by the panic, the signal or the exit code, when the
/// probe panicked or ended without an answer; it fails when the probe
/// answered without a panic; it is unresolved when a limit stopped the
/// probe or it could not be run. The `crash` predicate, and how the fuzz
/// loop reads every probe it runs.
pub fn crashed(run: &Run) -> Verdict {
    match run {
        Run::Observed(observed) => observed.panic.as_ref().map_or(Verdict::Fails, |panic| {
            Verdict::Holds(panic_signature(panic))
        }),
        Run::Crashed {
            signal: Some(signal),
            ..
        } => Verdict::Holds(Signature(format!("signal {signal}"))),
        Run::Crashed { code, .. } => Verdict::Holds(Signature(format!(
            "exit {}",
            code.map_or("none".to_owned(), |c| c.to_string())
        ))),
        Run::Stopped(limit) => Verdict::Unresolved(format!("stopped by its {limit} limit")),
        Run::Failed(why) => Verdict::Unresolved(why.clone()),
    }
}

/// What a probe says of `limit`: it holds, signed as the fuzz loop signs
/// a limit (`stopped by its memory limit`), when that limit stopped the
/// probe; it fails when the probe answered or crashed, another bug; it is
/// unresolved when the other limit stopped it or it could not be run.
pub fn stopped(run: &Run, limit: Limit) -> Verdict {
    match run {
        Run::Stopped(by) if *by == limit => {
            Verdict::Holds(Signature(format!("stopped by its {limit} limit")))
        }
        Run::Stopped(by) => Verdict::Unresolved(format!("stopped by its {by} limit")),
        Run::Observed(_) | Run::Crashed { .. } => Verdict::Fails,
        Run::Failed(why) => Verdict::Unresolved(why.clone()),
    }
}

/// A panic's signature: its file from its crate's folder on
/// ([`crate_file`]), and its message with every run of digits written `#`.
pub fn panic_signature(panic: &Panic) -> Signature {
    Signature(format!(
        "panic {}: {}",
        crate_file(&panic.file),
        hide_numbers(&panic.message)
    ))
}

/// A source file as named from its crate's folder on: the folder holding
/// the last `src` of the path, and what follows it. What the path says of
/// the machine (a home folder, cargo's registry and its hash, a checkout
/// or the toolchain's hash) is left out, so a panic is signed alike on
/// every machine and build: `vello_common-0.4.0/src/util.rs`,
/// `nakkash-raster/src/fill.rs`, `core/src/option.rs`. A path with no
/// `src` folder is kept as it is.
pub fn crate_file(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    match parts.iter().rposition(|p| *p == "src") {
        Some(at) if at > 0 => parts[at - 1..].join("/"),
        _ => file.to_owned(),
    }
}

/// `text` with every run of ASCII digits written as one `#`.
pub fn hide_numbers(text: &str) -> String {
    text.chars()
        .fold(String::with_capacity(text.len()), |mut out, c| {
            match (c.is_ascii_digit(), out.ends_with('#')) {
                (true, true) => {}
                (true, false) => out.push('#'),
                (false, _) => out.push(c),
            }
            out
        })
}

#[cfg(test)]
#[path = "../tests/unit/oracle.rs"]
mod tests;
