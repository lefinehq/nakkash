//! One frame job's finish step: what the instrumented binary drew is
//! checked against the base record, bit for bit, and its counters are
//! turned into the functions it ran.
//!
//! The job is `COV_BIN [--threads t] [--mem-mib m] frames R/fidelity/<id>
//! --frames i --record WORK/draws --record-cap 1 [--phases WORK/phases]`
//! with the profile written to `WORK/draw.profraw`. Then, in the thread
//! that waited on it:
//!
//! 1. `WORK/draws/draws.json` must name the record's sample, scene, replay
//!    and build, its platform but for the code generation (the counters'
//!    flags change it), and one frame whose identities and hashes are the
//!    record's: the instrumented build draws the same bits, and the frame
//!    drawn alone equals the frame drawn in sequence.
//! 2. The profiles are merged into text by the profile tool, read, and
//!    matched against the binary's function table.
//! 3. The result is written whole ([`JobResult`]), and the work folder,
//!    raw profiles and drawn frames, removed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nakkash_engine::record::{DrawnFrame, FrameDraws, Platform, SampleRecord, read_sample};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use nakkash_profile::text::{self, Counted};

use super::store::{JobResult, JobSchema, Phases};
use crate::profile::table::{Executed, FunctionTable};
use crate::rules::Condition;

/// The profile the instrumented binary writes at exit, in a job's work
/// folder.
pub const DRAW: &str = "draw.profraw";

/// The folder of a job's drawn frames, in its work folder.
pub const DRAWS: &str = "draws";

/// The folder of a job's phase split, in its work folder.
pub const PHASES: &str = "phases";

/// The profile of the work before the draws, in the phase folder.
const PREPARE: &str = "prepare.profraw";

/// The profile tool, in the tools folder.
const PROFDATA: &str = "llvm-profdata";

/// One frame drawn under one condition.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameJob {
    /// The sample's id.
    pub sample: String,
    /// The sample's record folder.
    pub record: PathBuf,
    /// The frame's index.
    pub index: usize,
    /// The condition it is drawn under.
    pub condition: Condition,
    /// The threads it draws on.
    pub threads: usize,
    /// The memory budget it draws within, in MiB, when the condition sets
    /// one.
    pub mem_mib: Option<u64>,
    /// The job's work folder.
    pub work: PathBuf,
    /// The job's result.
    pub output: PathBuf,
}

/// What every frame job's finish step shares.
#[derive(Debug)]
pub struct Finisher {
    /// The instrumented binary's function table.
    pub table: std::sync::Arc<FunctionTable>,
    /// The folder of the profile tools.
    pub tools: PathBuf,
    /// Whether the jobs split their counters at the lists.
    pub phases: bool,
}

/// Where `frame` of the sample `id` is named in diagnostics: `m001/f0003`.
pub fn frame_place(id: &str, index: usize) -> Place {
    Place::other(format!("{id}/f{index:04}"))
}

/// What a frame drew, as the record names it and as a draw names it.
fn hashes(frame: &DrawnFrame) -> String {
    let shown = frame
        .shown_mask
        .map_or("none".to_owned(), |h| h.to_string());
    format!(
        "ours {}, bare {}, pixels {}, coverage {}, shown mask {shown}",
        frame.identities.ours, frame.identities.bare, frame.ours_pixels, frame.coverage
    )
}

/// Whether `drawn`, frame `drawn.index` of the sample `id` drawn under
/// `condition`, is what `record` names, bit for bit.
///
/// # Errors
/// An invalid diagnostic at the frame when the record has no such frame
/// or names other identities or hashes for it.
pub fn check_frame(
    id: &str,
    record: &SampleRecord,
    drawn: &DrawnFrame,
    condition: Condition,
) -> Result<()> {
    let place = frame_place(id, drawn.index);
    let recorded = record.frames.get(drawn.index).ok_or_else(|| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the base record of {id} has no frame {}", drawn.index),
        )
        .at(place.clone())
    })?;
    let same = recorded.identities() == drawn.identities
        && recorded.ours_pixels == drawn.ours_pixels
        && recorded.coverage == drawn.coverage
        && recorded.shown_mask == drawn.shown_mask;
    match same {
        true => Ok(()),
        false => {
            let named = DrawnFrame {
                identities: recorded.identities(),
                ours_pixels: recorded.ours_pixels,
                coverage: recorded.coverage,
                shown_mask: recorded.shown_mask,
                ..drawn.clone()
            };
            Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "the instrumented build drew frame {} of {id} under {condition} as {}, and the base record as {}",
                    drawn.index,
                    hashes(drawn),
                    hashes(&named)
                ),
            )
            .at(place)
            .expected("the base record's identities and hashes, bit for bit; no coverage record is written"))
        }
    }
}

/// Whether `draws`, frame `index` of the sample `id`, were drawn from the
/// sample `record` names, by its build, on its platform but for the code
/// generation.
fn check_draws<'d>(
    id: &str,
    record: &SampleRecord,
    draws: &'d FrameDraws,
    index: usize,
) -> Result<&'d DrawnFrame> {
    let place = frame_place(id, index);
    let refuse = |message: String| {
        Diagnostic::new(Kind::Invalid, message)
            .at(place.clone())
            .expected(
                "frames drawn by the instrumented build of the base record's tree, from its record",
            )
    };
    if draws.sample != record.sample || draws.scene != record.scene || draws.replay != record.replay
    {
        return Err(refuse(format!(
            "the frame was drawn from another sample, scene or replay than the base record of {id}"
        )));
    }
    // The same code, built with the same profile: the counters' flags are
    // the one difference a coverage build may have.
    if draws.build != record.build {
        return Err(refuse(format!(
            "the instrumented binary was built from other code, or with another profile, than the base record of {id}"
        )));
    }
    let counted = Platform {
        codegen: record.platform.codegen,
        ..draws.platform.clone()
    };
    if let Some(why) = record.platform.unlike(&counted) {
        return Err(refuse(format!(
            "the frame was drawn on another platform than the base record of {id}: {why}"
        )));
    }
    match draws.frames.as_slice() {
        [frame] if frame.index == index => Ok(frame),
        _ => Err(refuse(format!(
            "the draws hold other frames than frame {index}"
        ))),
    }
}

/// The profile at `path`, merged into text by the profile tool in
/// `tools` and read.
///
/// # Errors
/// An I/O diagnostic when the tool cannot run or fails; a syntax one when
/// its text does not read.
pub fn merged(tools: &Path, path: &Path) -> Result<Vec<Counted>> {
    let tool = tools.join(PROFDATA);
    let output = Command::new(&tool)
        .args(["merge", "--text", "-o", "-"])
        .arg(path)
        .output()
        .map_err(|e| Diagnostic::io("run", &tool, &e))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(Diagnostic::new(
            Kind::Io,
            format!("cannot merge `{}`: {}", path.display(), said.trim()),
        ));
    }
    let text = String::from_utf8(output.stdout).map_err(|_| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the merged profile of `{}` is not text", path.display()),
        )
    })?;
    text::parse(&text).map_err(|e| e.under(Place::other(path.display().to_string())))
}

/// The functions of the tree the profile at `path`, of the frame `job`'s
/// `phase`, says ran.
///
/// # Errors
/// As [`merged`] and [`FunctionTable::executed`]; an invalid diagnostic at
/// the frame when no function of the tree ran: a profile not written
/// whole.
fn executed(finisher: &Finisher, job: &FrameJob, path: &Path, phase: &str) -> Result<Executed> {
    let counted = merged(&finisher.tools, path)?;
    let place = frame_place(&job.sample, job.index);
    let ran = finisher
        .table
        .executed(&counted)
        .map_err(|e| e.at(place.clone()))?;
    match ran.0.is_empty() {
        false => Ok(ran),
        true => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "the profile of frame {} of {} counts no function of the tree {phase}",
                job.index, job.sample
            ),
        )
        .at(place)
        .expected("a profile the frame's process wrote whole at its exit")),
    }
}

/// The finish step of `job`: checks what it drew, reads its functions,
/// writes its result and removes its work folder.
///
/// # Errors
/// An invalid diagnostic at the frame when its draws are not the base
/// record's; as the profile tool and the readers.
pub fn finish(finisher: &Finisher, job: &FrameJob) -> Result<()> {
    let record = read_sample(&job.record)?;
    let draws = FrameDraws::read(&job.work.join(DRAWS))?;
    let frame = check_draws(&job.sample, &record, &draws, job.index)?;
    check_frame(&job.sample, &record, frame, job.condition)?;
    if draws.cost.threads != job.threads || job.mem_mib.is_some_and(|mib| mib != draws.cost.mem_mib)
    {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "frame {} of {} was drawn on {} threads within {} MiB, not as its condition {} asks",
                job.index, job.sample, draws.cost.threads, draws.cost.mem_mib, job.condition
            ),
        )
        .at(frame_place(&job.sample, job.index))
        .expected("a frame drawn with its condition's threads and memory budget"));
    }
    let draw = executed(finisher, job, &job.work.join(DRAW), "while drawing")?;
    let prepare = match finisher.phases {
        true => executed(
            finisher,
            job,
            &job.work.join(PHASES).join(PREPARE),
            "before drawing",
        )?,
        false => Executed::default(),
    };
    let result = JobResult {
        schema: JobSchema::V1,
        sample: job.sample.clone(),
        condition: job.condition,
        threads: job.threads,
        mem_mib: job.mem_mib,
        phases_split: finisher.phases,
        frame: frame.clone(),
        phases: Phases { prepare, draw },
        cost: draws.cost,
    };
    result.write(&job.output)?;
    fs::remove_dir_all(&job.work).map_err(|e| Diagnostic::io("remove", &job.work, &e))
}
