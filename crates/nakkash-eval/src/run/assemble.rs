//! A ledger run's last steps (Review Focus 1, 6): the reuse list that
//! vouches for every frame, and the checks on the assembly that reads it.
//!
//! - **Reuse list** ([`reuse_list`], `RUN/reuse.json`,
//!   `nakkash.FidelityReuse.2`). Each prepared sample's frames come from
//!   the base record (those the selection calls unaffected, audit frames
//!   among them, each pinned to the record's bytes) or from the draws of
//!   the job that drew them (pinned to its `draws.json`). Every frame of
//!   the plan is vouched for exactly once, so the assembly has nothing to
//!   draw.
//! - **Checks** ([`check`]). The assembly's report must name the
//!   candidate's build; every frame must have been reused, never drawn (a
//!   drawn frame refuses the run: the reuse path did not vouch for it);
//!   each sample must have as many frames as the candidate's plan, and as
//!   the base record unless the whole sample was drawn; and the samples
//!   that failed must be exactly those the candidate could not prepare.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{
    Build, FidelityRun, FrameDraws, FrameSource, Hex128, Platform, Reuse, ReuseSchema,
    SampleRecord, SampleReuse, SampleRun, Source, SourceKind,
};
use nakkash_format::{Diagnostic, Kind, Place, Result};

use super::selection::{Prepared, Reason};

/// The reuse list, in the run's folder.
pub const REUSE: &str = "reuse.json";

/// One job's drawn frames: its folder and the frames it vouches for.
#[derive(Debug, Clone)]
pub struct DrawnJob {
    /// The sample.
    pub sample: String,
    /// The folder its `draws.json` is in.
    pub dir: PathBuf,
    /// The frames it drew that the list takes from it.
    pub frames: Vec<usize>,
}

/// An invalid diagnostic at `path`.
fn refused(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string()))
}

/// The reuse list of a ledger run for the candidate drawing on
/// `platform`: each prepared sample's unaffected frames from its base
/// record in `fidelity/<id>` (pinned by `pins`), every other frame from
/// the job of `drawn` that drew it.
///
/// # Errors
/// An I/O diagnostic when a job's draws cannot be read; an invalid one
/// when a frame of a plan is vouched for by no source or by two, or a
/// job's draws do not hold a frame the list takes from them.
pub fn reuse_list(
    platform: &Platform,
    fidelity: &Path,
    pins: &BTreeMap<String, Hex128>,
    records: &BTreeMap<String, SampleRecord>,
    plans: &BTreeMap<String, Prepared>,
    reasons: &BTreeMap<String, Vec<Reason>>,
    drawn: &[DrawnJob],
) -> Result<Reuse> {
    let mut samples = BTreeMap::new();
    for (id, prepared) in plans {
        let Prepared::Plan(plan) = prepared else {
            continue;
        };
        let mut sources = Vec::new();
        let mut vouched = vec![0usize; plan.frames.len()];
        let unaffected: Vec<usize> = (reasons.get(id).into_iter().flatten().enumerate())
            .filter(|(_, reason)| **reason == Reason::Unaffected)
            .map(|(index, _)| index)
            .collect();
        if !unaffected.is_empty() {
            let (Some(record), Some(pin)) = (records.get(id), pins.get(id)) else {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "{id}: frames are unaffected, but the base record holds no record of the sample"
                    ),
                ));
            };
            let frames = unaffected
                .iter()
                .filter_map(|&index| record.frames.get(index).map(|f| (index, f.identities())))
                .collect();
            unaffected.iter().for_each(|&i| vouched[i] += 1);
            sources.push(FrameSource {
                dir: fidelity.join(id),
                kind: SourceKind::Record,
                pin: *pin,
                frames,
            });
        }
        for job in drawn.iter().filter(|job| job.sample == *id) {
            let (draws, pin) = FrameDraws::read_pinned(&job.dir)?;
            let mut frames = BTreeMap::new();
            for &index in &job.frames {
                let frame = draws
                    .frames
                    .iter()
                    .find(|f| f.index == index)
                    .ok_or_else(|| refused(&job.dir, format!("the draws hold no frame {index}")))?;
                frames.insert(index, frame.identities);
                if let Some(count) = vouched.get_mut(index) {
                    *count += 1;
                }
            }
            sources.push(FrameSource {
                dir: job.dir.clone(),
                kind: SourceKind::Draws,
                pin,
                frames,
            });
        }
        if let Some(index) = vouched.iter().position(|&count| count != 1) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "{id}: frame {index} is vouched for by {} sources, not one",
                    vouched[index]
                ),
            ));
        }
        samples.insert(id.clone(), SampleReuse { sources });
    }
    Ok(Reuse {
        schema: ReuseSchema::V2,
        platform: platform.clone(),
        samples,
    })
}

/// Checks the assembly's report at `path` against the candidate's
/// `build`, its `plans`, the base `records` and the `reasons` each frame
/// was drawn or reused for.
///
/// # Errors
/// An invalid diagnostic at the report when it names another build, a
/// frame was drawn, a sample has another frame count than its plan (or
/// than its base record, unless every frame of it was drawn), or the
/// samples that failed are not those the candidate could not prepare.
pub fn check(
    path: &Path,
    report: &FidelityRun,
    build: &Build,
    plans: &BTreeMap<String, Prepared>,
    records: &BTreeMap<String, SampleRecord>,
    reasons: &BTreeMap<String, Vec<Reason>>,
) -> Result<()> {
    check_run(path, report, build, plans, records, reasons, false)
}

/// Checks a plain run's report at `path` as [`check`] does an assembly's,
/// but for its frames, which it drew itself.
///
/// # Errors
/// As [`check`], but for drawn frames.
pub fn check_plain(
    path: &Path,
    report: &FidelityRun,
    build: &Build,
    plans: &BTreeMap<String, Prepared>,
    reasons: &BTreeMap<String, Vec<Reason>>,
) -> Result<()> {
    check_run(path, report, build, plans, &BTreeMap::new(), reasons, true)
}

/// Checks the report of a fidelity run of the candidate at `path`; a run
/// that reuses frames must draw none unless `drew` says it draws them all.
fn check_run(
    path: &Path,
    report: &FidelityRun,
    build: &Build,
    plans: &BTreeMap<String, Prepared>,
    records: &BTreeMap<String, SampleRecord>,
    reasons: &BTreeMap<String, Vec<Reason>>,
    drew: bool,
) -> Result<()> {
    if report.build != *build {
        return Err(refused(
            path,
            "the assembly was run by another build than the candidate's",
        )
        .expected("the candidate binary's build"));
    }
    for (id, prepared) in plans {
        let run = report.samples.get(id);
        match (prepared, run) {
            (Prepared::Failed(_), Some(SampleRun::Failed { .. })) => {}
            (Prepared::Plan(plan), Some(SampleRun::Measured { frames, .. })) => {
                let drawn = frames.iter().find(|f| f.source == Source::Drawn && !drew);
                if let Some(drawn) = drawn {
                    return Err(refused(
                        path,
                        format!(
                            "{id}: the assembly drew frame {}, which the reuse list vouched for",
                            drawn.frame.index
                        ),
                    )
                    .expected("an assembly that draws nothing"));
                }
                if frames.len() != plan.frames.len() {
                    return Err(refused(
                        path,
                        format!(
                            "{id}: the assembly measured {} frames, and the candidate's plan has {}",
                            frames.len(),
                            plan.frames.len()
                        ),
                    )
                    .expected("as many frames per sample as a full run measures"));
                }
                let whole =
                    (reasons.get(id)).is_some_and(|r| r.iter().all(|r| *r != Reason::Unaffected));
                let base = records.get(id).map(|r| r.frames.len());
                if let Some(base) = base.filter(|&base| base != frames.len() && !whole) {
                    return Err(refused(
                        path,
                        format!(
                            "{id}: the assembly measured {} frames, and the base record has {base}",
                            frames.len()
                        ),
                    )
                    .expected(
                        "as many frames per sample as the base record, or the whole sample drawn",
                    ));
                }
            }
            (prepared, run) => {
                let planned = match prepared {
                    Prepared::Plan(_) => "prepared",
                    Prepared::Failed(_) => "not prepared",
                };
                let found = match run {
                    Some(SampleRun::Measured { .. }) => "measured",
                    Some(SampleRun::Failed { .. }) => "failed",
                    None => "absent",
                };
                return Err(refused(
                    path,
                    format!("{id}: the sample was {planned} by the candidate, and is {found} in the assembly"),
                )
                .expected("the samples the candidate could not prepare failing, and only those"));
            }
        }
    }
    if let Some(extra) = report.samples.keys().find(|id| !plans.contains_key(*id)) {
        return Err(refused(
            path,
            format!("{extra}: the assembly measured a sample the candidate did not prepare"),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/run/assemble.rs"]
mod tests;
