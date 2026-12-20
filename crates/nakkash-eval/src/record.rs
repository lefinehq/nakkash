//! `nakkash-eval record`: a base record, made by sample, as many samples at
//! once as the slots allow, longest first.
//!
//! `nakkash-eval record --bin BIN --manifest M --out R --slots 7 --threads 2
//! --record-cap GIB`:
//!
//! 1. **The build.** `BIN` must know the code it was built from (R18): a
//!    run of it that measures no sample (`--only` naming none) reports its
//!    build, which must name a commit.
//! 2. **Samples.** One job per sample of the manifest, longest first by its
//!    reference frames (or by what its frames cost before, when `R` has a
//!    history): `BIN --threads 2 fidelity M --only <id> --record R/fidelity
//!    --record-cap GIB --report R/runs/<id>.json --work R/work`. Each
//!    sample's records take at most the cap. A sample whose report is
//!    written is not run again.
//! 3. **Report.** The samples' reports, each the build's and the
//!    platform's, are merged into `R/run.json` (`nakkash.FidelityRun.1`).
//!    No ledger is written: replays take theirs from plain runs.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nakkash_engine::Manifest;
use nakkash_engine::record::{FidelityRun, RunSchema, SampleRun};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::Serialize;

use crate::cover::{FIDELITY, RUN};
use crate::history::History;
use crate::jobs::{self, Job, Policy, no_finish};

/// The folder of the samples' reports, in the record's folder.
const RUNS: &str = "runs";

/// The work folder of the samples' runs, in the record's folder.
const WORK: &str = "work";

/// The probe's report, in the work folder.
const PROBE: &str = "build.json";

/// What `record` takes.
#[derive(Debug, Clone)]
pub struct RecordArgs {
    /// The `nakkash` binary.
    pub bin: PathBuf,
    /// The manifest of the samples.
    pub manifest: PathBuf,
    /// The record's folder.
    pub out: PathBuf,
    /// The most samples run at once.
    pub slots: usize,
    /// How many threads each sample draws on.
    pub threads: NonZero<usize>,
    /// The most threads the running samples may draw on together; the
    /// slots times the threads when none.
    pub threads_cap: Option<NonZero<usize>>,
    /// The most each sample's records may take, in GiB, as `--record-cap`
    /// takes it.
    pub record_cap: String,
    /// The most the running samples' predicted peaks may sum to, in GiB;
    /// three quarters of the machine's memory when none.
    pub mem_cap_gib: Option<NonZero<u64>>,
}

/// The most the running samples' predicted peaks may sum to, in MiB: what
/// `flag` says in GiB, else three quarters of the `machine`'s memory in
/// bytes, the rest left to the system.
///
/// # Errors
/// An invalid diagnostic when neither is known.
pub fn mem_cap_mib(flag: Option<NonZero<u64>>, machine: Option<u64>) -> Result<u64> {
    match (flag, machine) {
        (Some(gib), _) => Ok(gib.get().saturating_mul(1024)),
        (None, Some(bytes)) => Ok(bytes / nakkash_machine::MIB / 4 * 3),
        (None, None) => Err(Diagnostic::new(
            Kind::Invalid,
            "the machine's memory is not known, so the samples' memory cap is not either",
        )
        .expected("`--mem-cap-gib G`")),
    }
}

/// What a `record` run did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecordReport {
    /// The merged report.
    pub run: PathBuf,
    /// The samples measured.
    pub measured: usize,
    /// The samples that failed, which `run.json` names with their
    /// diagnostics.
    pub failed: usize,
    /// The samples this run ran; the others a run before it had.
    pub ran: usize,
}

/// An invalid diagnostic at `path`.
fn invalid(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string()))
}

/// The build `args.bin` reports ([`probe_bin`]), its report in the
/// record's work folder.
fn probe(args: &RecordArgs, manifest: &Manifest) -> Result<FidelityRun> {
    let report = args.out.join(WORK).join(PROBE);
    probe_bin(&args.bin, &args.manifest, manifest, &report)
}

/// The build `bin` reports, from a run of the manifest at `path` that
/// measures no sample (`--only` with an id `manifest` does not hold), its
/// report written at `report`.
///
/// # Errors
/// An I/O diagnostic when it cannot be run; an invalid one, at the binary,
/// when it writes no report or its build names no commit (R18).
pub(crate) fn probe_bin(
    bin: &Path,
    path: &Path,
    manifest: &Manifest,
    report: &Path,
) -> Result<FidelityRun> {
    let mut none = "nakkash-eval-probe".to_owned();
    while manifest.samples.iter().any(|s| s.id == none) {
        none.push('-');
    }
    let _ = fs::remove_file(report);
    let output = Command::new(bin)
        .arg("fidelity")
        .arg(path)
        .args(["--only", &none, "--report"])
        .arg(report)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Diagnostic::io("run", bin, &e))?;
    let run = FidelityRun::read(report).map_err(|e| {
        let said = String::from_utf8_lossy(&output.stderr);
        invalid(
            bin,
            format!("the binary reports no build ({}): {e}", said.trim()),
        )
        .expected("a `nakkash` binary that writes `fidelity --report`")
    })?;
    match run.build.identified() {
        true => Ok(run),
        false => Err(
            invalid(bin, "the binary does not know the commit it was built from")
                .expected("a binary built in a git checkout, so its records name their code (R18)"),
        ),
    }
}

/// What each sample is predicted to cost: its frames' core-seconds in the
/// record's history, else its reference frames.
fn costs(manifest: &Manifest, out: &Path) -> BTreeMap<String, f64> {
    let history = History::read(out).ok();
    let before = |id: &str| {
        let sample = history.as_ref()?.samples.get(id)?;
        let frames = sample.frame_core_s.values().next()?;
        Some(frames.iter().sum::<f64>())
    };
    let frames = |reference: &Path| {
        fs::read_dir(reference).map_or(0, |entries| {
            let png = |e: &fs::DirEntry| e.path().extension().is_some_and(|x| x == "png");
            entries
                .filter_map(std::result::Result::ok)
                .filter(png)
                .count()
        })
    };
    (manifest.samples.iter())
        .map(|s| {
            (
                s.id.clone(),
                before(&s.id).unwrap_or_else(|| frames(&s.reference) as f64),
            )
        })
        .collect()
}

/// Makes the base record of the manifest's samples in `args.out`.
///
/// # Errors
/// An invalid diagnostic, at the binary, when it reports no build or a
/// build without a commit (R18); an I/O one when a sample's run writes no
/// report; an invalid one, at the report, when it is of another build,
/// platform or thread count than the binary's, or does not name its
/// sample; as the job runner and the readers.
pub fn record(args: &RecordArgs) -> Result<RecordReport> {
    let manifest = Manifest::read(&args.manifest)?;
    let probed = probe(args, &manifest)?;
    let costs = costs(&manifest, &args.out);
    let threads = args.threads.get();
    let peak_mib = nakkash_machine::default_budget(threads) / nakkash_machine::MIB;
    let jobs: Vec<Job> = (manifest.samples.iter())
        .map(|sample| {
            let output = args.out.join(RUNS).join(format!("{}.json", sample.id));
            let argv: Vec<OsString> = vec![
                args.bin.clone().into(),
                "--threads".into(),
                threads.to_string().into(),
                "fidelity".into(),
                args.manifest.clone().into(),
                "--only".into(),
                sample.id.clone().into(),
                "--record".into(),
                args.out.join(FIDELITY).into(),
                "--record-cap".into(),
                args.record_cap.clone().into(),
                "--report".into(),
                output.clone().into(),
                "--work".into(),
                args.out.join(WORK).into(),
            ];
            Job {
                id: sample.id.clone(),
                argv,
                env: Vec::new(),
                cost: costs.get(&sample.id).copied().unwrap_or(0.0),
                threads,
                peak_mib,
                log: args.out.join(RUNS).join(format!("{}.log", sample.id)),
                output,
                limits: jobs::Limits::default(),
                dir: None,
                unset: Vec::new(),
            }
        })
        .collect();
    let policy = Policy {
        slots: args.slots,
        threads_cap: args.threads_cap,
        mem_cap_mib: mem_cap_mib(args.mem_cap_gib, nakkash_machine::memory())?,
        floor_mib: 1024,
        // A sample that fails exits 1 with its report written: the others
        // still run.
        fail_fast: false,
        halt: false,
        start: jobs::Start::LongestFirst,
    };
    let outputs: Vec<(String, PathBuf)> = jobs
        .iter()
        .map(|j| (j.id.clone(), j.output.clone()))
        .collect();
    let outcomes = jobs::run(
        jobs,
        &policy,
        |job| Ok(FidelityRun::read(&job.output).is_ok()),
        &no_finish(),
    )?;
    let mut merged = FidelityRun {
        schema: RunSchema::V1,
        platform: probed.platform.clone(),
        build: probed.build.clone(),
        threads,
        samples: BTreeMap::new(),
    };
    for (id, output) in outputs {
        let report = FidelityRun::read(&output).map_err(|e| {
            Diagnostic::new(
                Kind::Io,
                format!("the run of the sample {id} wrote no report: {e}"),
            )
            .expected(format!(
                "a report; see the run's log beside `{}`",
                output.display()
            ))
        })?;
        if report.build != probed.build || report.threads != threads {
            return Err(invalid(
                &output,
                format!("the report of {id} is of another build or thread count than the binary's"),
            ));
        }
        if let Some(why) = probed.platform.unlike(&report.platform) {
            return Err(invalid(
                &output,
                format!("the report of {id} was drawn on another platform: {why}"),
            ));
        }
        let sample = report.samples.into_iter().find(|(sample, _)| *sample == id);
        let Some((id, sample)) = sample else {
            return Err(invalid(
                &output,
                format!("the report does not name the sample {id}"),
            ));
        };
        merged.samples.insert(id, sample);
    }
    let path = args.out.join(RUN);
    merged.write(&path)?;
    let failed = (merged.samples.values())
        .filter(|s| matches!(s, SampleRun::Failed { .. }))
        .count();
    Ok(RecordReport {
        run: path,
        measured: merged.samples.len() - failed,
        failed,
        ran: outcomes.len(),
    })
}

#[cfg(test)]
#[path = "../tests/unit/record.rs"]
mod tests;
