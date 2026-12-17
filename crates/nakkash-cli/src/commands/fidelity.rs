//! `nakkash fidelity`: measure every sample of a local manifest, print one
//! line of numbers per sample, and compare them with a ledger. The score is
//! given over each frame's codec floor, then strictly (D69). A sample
//! measured over another background than its project's says so.
//!
//! With `--record DIR --record-cap GIB`, each sample's frames are recorded
//! under `DIR` (D94), within the cap, which must fit in the free space
//! first; with `--reuse FILE`, the frames a runner's list vouches for are
//! read from their records in place of drawing them, and the ledger is the
//! one drawing every frame writes, byte for byte.
//!
//! With `--report FILE`, the run also writes every frame's identities,
//! content hashes and unrounded errors, and whether it was drawn or read
//! from a record, and each failed sample's diagnostic
//! (`nakkash.FidelityRun.1`); the ledger and what the run prints do not
//! change.
//!
//! With `--prepare DIR`, each sample is prepared instead of measured: its
//! scene and replay, and the identities each frame will draw
//! (`nakkash.FramePlan.1`), written into `DIR/<id>/` with nothing drawn
//! and no reference frame opened; a sample that fails is written as
//! `failed.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

use nakkash_engine::record::{Build, FidelityRun, Platform, Quota, Reuse, RunSchema, SampleRun};
use nakkash_engine::{
    Change, Device, Diagnostic, GPU_TOLERANCE, GpuDrawn, Ledger, Manifest, Measure, MeasureOptions,
    Recording, Result, Rule, Sample, Scoreboard, Verdict, Window,
};

use crate::build_identity;

/// The most a run may write into its records, as `--record-cap` takes it:
/// a positive number of gibibytes, such as `8` or `0.5`, of at least one
/// byte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordCap {
    /// The cap in bytes, rounded down.
    bytes: u64,
}

impl RecordCap {
    /// The cap in bytes.
    pub fn bytes(self) -> u64 {
        self.bytes
    }
}

impl FromStr for RecordCap {
    type Err = String;

    fn from_str(text: &str) -> std::result::Result<RecordCap, String> {
        let not_a_size = || format!("`{text}` is not a positive number of gibibytes, such as `8`");
        let gib: f64 = text.parse().map_err(|_| not_a_size())?;
        if !(gib.is_finite() && gib > 0.0) {
            return Err(not_a_size());
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive size, rounded down to whole bytes and capped at the most a u64 holds"
        )]
        let bytes = (gib * f64::from(1u32 << 30)) as u64;
        match bytes {
            0 => Err(not_a_size()),
            bytes => Ok(RecordCap { bytes }),
        }
    }
}

/// What to measure and where to keep it.
pub struct Args<'a> {
    /// The manifest of local samples.
    pub manifest: &'a Path,
    /// The ledger to compare with, if any.
    pub ledger: Option<&'a Path>,
    /// Write the new numbers into the ledger.
    pub write: bool,
    /// Where each sample's scene and error images go.
    pub work: &'a Path,
    /// Write one error image per frame.
    pub images: bool,
    /// Only these samples, by id; all when empty.
    pub only: &'a [String],
    /// Where to record each sample's frames, and the most the records may
    /// take, if anywhere.
    pub record: Option<(&'a Path, RecordCap)>,
    /// The runner's list of frames to reuse, if any.
    pub reuse: Option<&'a Path>,
    /// Where to write the run's report, if anywhere.
    pub report: Option<&'a Path>,
    /// Draw the frames on a GPU (D183).
    pub gpu: bool,
}

/// Says on stderr, when `build` cannot name its code, that what it writes,
/// `writes` (records or plans), cannot be reused: none ever is, since
/// nothing says what made it.
fn unidentified(build: &Build, writes: &str) -> Option<String> {
    (!build.identified()).then(|| {
        format!("warning: this build does not know its commit (built without git, or outside its checkout), so the {writes} it writes cannot be reused")
    })
}

/// Says on stderr, when `platform` does not know its system or code
/// generation, that what is written on it, `writes` (records or plans),
/// cannot be reused: an unknown part matches nothing
/// ([`Platform::unlike`]).
fn unknown_platform(platform: &Platform, writes: &str) -> Option<String> {
    platform.unlike(platform).map(|why| {
        format!("warning: the {writes} this run writes cannot be reused, since this machine is not fully known: {why}")
    })
}

/// Says on stderr what [`unidentified`] and [`unknown_platform`] say of
/// `build` and this machine, for what the run writes, `writes`.
pub(crate) fn warn_unreusable(build: &Build, writes: &str) {
    let warnings = [
        unidentified(build, writes),
        unknown_platform(&Platform::current(), writes),
    ];
    warnings
        .into_iter()
        .flatten()
        .for_each(|w| eprintln!("{w}"));
}

/// Measures the samples, prints their numbers, what moved since the
/// ledger and the score, and writes the ledger and the report when asked.
/// Exits 1 when a sample cannot be measured, or when a number got worse
/// and the ledger is not being rewritten to accept it.
///
/// # Errors
/// As [`Manifest::read`], [`Ledger::read`], [`Reuse::read`] and
/// [`Quota::within`]: a cap that does not fit in the free space is an I/O
/// error before anything is written; and as [`FidelityRun::ready`], before
/// anything is measured, and [`FidelityRun::write`].
pub fn run(args: &Args<'_>) -> Result<ExitCode> {
    let manifest = Manifest::read(args.manifest)?;
    let before = match args.ledger {
        Some(path) => Ledger::read(path)?,
        None => Ledger::default(),
    };
    // A report is written last: a path it cannot be written at fails first.
    if let Some(path) = args.report {
        FidelityRun::ready(path)?;
    }
    let mut after = before.clone();
    let mut failed = false;
    // The cap is held to the free space before anything is written.
    let record = match args.record {
        Some((dir, cap)) => {
            let quota = Arc::new(Quota::within(dir, cap.bytes())?);
            let build = build_identity::current();
            warn_unreusable(&build, "records");
            Some(Recording {
                dir: dir.to_path_buf(),
                build,
                quota,
            })
        }
        None => None,
    };
    let options = MeasureOptions {
        images: args.images,
        record,
        reuse: args.reuse.map(Reuse::read).transpose()?.map(Arc::new),
        report: args.report.is_some(),
        gpu: args.gpu,
    };
    let mut reported = BTreeMap::new();
    let mut devices = Devices::default();
    for sample in &manifest.samples {
        if !args.only.is_empty() && !args.only.contains(&sample.id) {
            continue;
        }
        let began = Instant::now();
        match nakkash_engine::measure(sample, args.work, &options) {
            Ok(measured) => {
                print_measure(&sample.id, &measured.measure);
                if let Some(device) = &measured.device {
                    let drawn = measured.measure.gpu.unwrap_or(GpuDrawn {
                        frames: 0,
                        redrawn: 0,
                    });
                    print_device(device, drawn, began.elapsed().as_secs_f64());
                    devices.add(device, drawn);
                }
                after.samples.insert(sample.id.clone(), measured.measure);
                reported.extend(measured.run.map(|run| (sample.id.clone(), run)));
            }
            Err(error) => {
                println!("{}: not measured: {error}", sample.id);
                reported.insert(sample.id.clone(), SampleRun::failed(&error));
                failed = true;
            }
        }
    }
    let changes = nakkash_engine::compare(&before, &after);
    // A GPU run is held to the CPU ledger within one 8-bit level, either
    // way (D183), not to every last digit.
    let off = nakkash_engine::beyond(&before, &after, GPU_TOLERANCE);
    let worse = match args.gpu {
        true => !off.is_empty(),
        false => changes.iter().any(|c| c.better == Some(false)),
    };
    if args.ledger.is_some() {
        print_changes(&changes);
        print_backgrounds(&before, &after);
        if args.gpu {
            print_off(&off);
        }
    }
    if args.gpu {
        devices.print();
    }
    let chosen: Vec<&Sample> = manifest
        .samples
        .iter()
        .filter(|s| args.only.is_empty() || args.only.contains(&s.id))
        .collect();
    let floored = chosen
        .iter()
        .filter(|s| s.excluded.is_none())
        .filter(|s| {
            after
                .samples
                .get(&s.id)
                .is_some_and(|m| m.all.floor.is_some())
        })
        .count();
    print_score(
        &Scoreboard::new(chosen.iter().copied(), &after, Rule::Floor),
        &Scoreboard::new(chosen.iter().copied(), &after, Rule::Strict),
        floored,
    );
    let over: Vec<String> = chosen
        .iter()
        .filter_map(|s| {
            Some(format!(
                "{} {}",
                s.id,
                after.samples.get(&s.id)?.bg.as_ref()?
            ))
        })
        .collect();
    if !over.is_empty() {
        println!(
            "  measured over another background than the project's ({}): {}",
            over.len(),
            over.join(", ")
        );
    }
    if let (Some(path), true) = (args.ledger, args.write) {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))?;
        }
        fs::write(path, after.to_json()).map_err(|e| Diagnostic::io("write", path, &e))?;
        println!("wrote {}", path.display());
    }
    // Last, and silent: the report adds a file, never a printed line.
    if let Some(path) = args.report {
        let run = FidelityRun {
            schema: RunSchema::V1,
            platform: Platform::current(),
            build: build_identity::current(),
            threads: nakkash_engine::threads(),
            samples: reported,
        };
        run.write(path)?;
    }
    Ok(match failed || (worse && !args.write) {
        true => ExitCode::from(1),
        false => ExitCode::SUCCESS,
    })
}

/// Prepares the samples of the manifest at `manifest`, those of `only`
/// when it names any, into `dir`, one line each. Exits 1 when a sample
/// fails, which is written as failed.
///
/// # Errors
/// As [`Manifest::read`].
pub fn prepare(manifest: &Path, dir: &Path, only: &[String]) -> Result<ExitCode> {
    let manifest = Manifest::read(manifest)?;
    let build = build_identity::current();
    warn_unreusable(&build, "plans");
    let mut failed = false;
    let chosen = (manifest.samples.iter()).filter(|s| only.is_empty() || only.contains(&s.id));
    for sample in chosen {
        match nakkash_engine::prepare(sample, dir, &build) {
            Ok(plan) => println!("{}: prepared {} frames", sample.id, plan.frames.len()),
            Err(error) => {
                println!("{}: not prepared: {error}", sample.id);
                failed = true;
            }
        }
    }
    Ok(match failed {
        true => ExitCode::from(1),
        false => ExitCode::SUCCESS,
    })
}

/// What the GPUs of a run drew and held, over its samples.
#[derive(Default)]
struct Devices {
    /// Samples drawn on a GPU.
    samples: usize,
    /// Frames the GPUs drew and kept.
    frames: usize,
    /// Frames drawn again on the CPU after a device error.
    redrawn: usize,
    /// The most one sample's GPU held at once, in bytes.
    peak: u64,
    /// Errors the devices reported.
    faults: u64,
}

impl Devices {
    /// Counts one sample's GPU.
    fn add(&mut self, device: &Device, drawn: GpuDrawn) {
        self.samples += 1;
        self.frames += drawn.frames;
        self.redrawn += drawn.redrawn;
        self.peak = self.peak.max(device.peak_bytes);
        self.faults += device.faults;
    }

    /// The run's line.
    fn print(&self) {
        println!(
            "  gpu: {} frames of {} samples drawn on the GPU, {} drawn again on the CPU after {} device errors; the most one sample held {:.2} GiB",
            self.frames,
            self.samples,
            self.redrawn,
            self.faults,
            gib(self.peak)
        );
    }
}

/// `bytes` in GiB.
#[expect(clippy::cast_precision_loss, reason = "a size printed to two decimals")]
fn gib(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

/// A sample's GPU: where it drew, what it held, and the sample's time.
fn print_device(device: &Device, drawn: GpuDrawn, seconds: f64) {
    println!(
        "  gpu {}: {} frames, {} drawn again on the CPU; held at most {:.2} GiB; {seconds:.1} s",
        device.adapter,
        drawn.frames,
        drawn.redrawn,
        gib(device.peak_bytes)
    );
    if let Some(first) = &device.first_fault {
        println!("  gpu: {} device errors, the first: {first}", device.faults);
    }
}

/// The content errors a GPU run measured more than [`GPU_TOLERANCE`] from
/// the ledger's.
fn print_off(off: &[Change]) {
    if off.is_empty() {
        return;
    }
    println!("off the ledger by more than one 8-bit level (D183):");
    for change in off {
        println!(
            "  {} {}: {} -> {}",
            change.sample,
            change.metric,
            change.before.map_or("none".into(), |v| format!("{v:.6}")),
            change.after.map_or("none".into(), |v| format!("{v:.6}")),
        );
    }
}

/// One sample's numbers, on a few lines.
fn print_measure(id: &str, measure: &Measure) {
    let unsupported: usize = measure.unsupported.values().sum();
    let kinds: Vec<String> = measure
        .unsupported
        .iter()
        .map(|(what, count)| format!("{what} {count}"))
        .collect();
    let worst = measure
        .text_worst
        .map_or("a whole line".into(), |px| format!("{px:.2} px"));
    println!("{id}");
    println!("  unsupported {unsupported}: {}", kinds.join(", "));
    println!(
        "  text {} of {} within the stored layout, worst {worst}",
        measure.texts_within, measure.texts
    );
    if let Some(bg) = &measure.bg {
        println!("  measured over the background {bg}, not the project's");
    }
    println!("  {}", window("all frames", &measure.all));
    if let Some(settled) = &measure.settled {
        println!("  {}", window(&format!("from {}s", settled.from), settled));
    }
}

/// A window's errors, the content's first; with a codec floor, the frames
/// passing over it, then strictly.
fn window(name: &str, w: &Window) -> String {
    let empty = match w.frames_empty {
        Some(empty) if empty > 0 => format!(" ({empty} empty)"),
        _ => String::new(),
    };
    let passing = match (w.passing(Rule::Floor), w.frames_passing, w.floor) {
        (Some(n), Some(strict), Some(floor)) => {
            let error = w
                .error_floor
                .map_or(String::new(), |error| format!(" and {error:.4}"));
            format!(
                ", {n} of {} frames pass over a floor of {:.2}%{error}{empty}, {strict} strictly",
                w.frames,
                floor * 100.0
            )
        }
        (Some(n), _, _) => format!(", {n} of {} frames pass{empty}", w.frames),
        (None, _, _) => String::new(),
    };
    format!(
        "{name} ({}): content {:.4}, {:.2}% failing{passing}; where drawn {:.4}, {:.2}% failing; over all drawn {:.4}, {:.2}% failing",
        w.frames,
        w.content_error.unwrap_or_default(),
        w.content_failing.unwrap_or_default() * 100.0,
        w.drawn_error,
        w.drawn_failing * 100.0,
        w.union_error,
        w.union_failing * 100.0
    )
}

/// What moved since the ledger, worse first.
fn print_changes(changes: &[Change]) {
    if changes.is_empty() {
        return println!("no change from the ledger");
    }
    let mut by_kind: BTreeMap<u8, Vec<&Change>> = BTreeMap::new();
    for change in changes {
        let rank = match change.better {
            Some(false) => 0,
            Some(true) => 1,
            None => 2,
        };
        by_kind.entry(rank).or_default().push(change);
    }
    for (rank, list) in by_kind {
        let title = ["worse", "better", "new or gone"][usize::from(rank)];
        println!("{title}:");
        for c in list {
            let num = |v: Option<f64>| v.map_or("-".into(), |v| format!("{v:.4}"));
            println!(
                "  {} {}: {} -> {}",
                c.sample,
                c.metric,
                num(c.before),
                num(c.after)
            );
        }
    }
}

/// The samples measured over another background than the ledger's: their
/// numbers moved with it, not with how nakkash draws.
fn print_backgrounds(before: &Ledger, after: &Ledger) {
    let name = |bg: Option<&String>| bg.map_or("the project's".to_owned(), String::clone);
    for (id, measure) in &after.samples {
        let Some(was) = before.samples.get(id) else {
            continue;
        };
        if was.bg != measure.bg {
            println!(
                "background: {id} measured over {}, before over {}",
                name(measure.bg.as_ref()),
                name(was.bg.as_ref())
            );
        }
    }
}

/// The score: how many samples pass over their codec floors, then how many
/// pass strictly, and the failing ones nearest to passing over their
/// floors, those with nothing named unsupported and those one gap away.
/// `floored` scored samples give a floor.
fn print_score(board: &Scoreboard, strict: &Scoreboard, floored: usize) {
    let passes = board.ids(|v| *v == Verdict::Passes);
    let settles = board.ids(|v| *v == Verdict::Settles);
    let excluded = board.ids(|v| matches!(v, Verdict::Excluded(_)));
    let unscored = board.ids(|v| *v == Verdict::Unscored);
    println!(
        "score: {} of {} pass every frame, {} more once settled, {} of {} frames pass, over the codec floor ({floored} with a floor, {} excluded, {} not yet scored)",
        passes.len(),
        board.scored(),
        settles.len(),
        board.frames_passing,
        board.frames,
        excluded.len(),
        unscored.len()
    );
    println!(
        "strict: {} of {} pass every frame, {} more once settled, {} of {} frames pass",
        strict.ids(|v| *v == Verdict::Passes).len(),
        strict.scored(),
        strict.ids(|v| *v == Verdict::Settles).len(),
        strict.frames_passing,
        strict.frames
    );
    let list = |title: &str, ids: &[&str]| {
        if !ids.is_empty() {
            println!("  {title} ({}): {}", ids.len(), ids.join(" "));
        }
    };
    list("pass", &passes);
    list("pass once settled", &settles);
    list(
        "fail with nothing unsupported",
        &board.ids(|v| *v == Verdict::Unexplained),
    );
    let single = board.single_gaps();
    let one: usize = single.iter().map(|(_, ids)| ids.len()).sum();
    if one > 0 {
        println!("  fail with one gap ({one}):");
        for (gap, ids) in &single {
            println!("    {gap} ({}): {}", ids.len(), ids.join(" "));
        }
    }
    let more = board.ids(|v| matches!(v, Verdict::Blocked(gaps) if gaps.len() > 1));
    if !more.is_empty() {
        println!("  fail with more gaps: {}", more.len());
    }
    for (id, verdict) in &board.samples {
        if let Verdict::Excluded(reason) = verdict {
            println!("  excluded {id}: {reason}");
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/commands/fidelity.rs"]
mod tests;
