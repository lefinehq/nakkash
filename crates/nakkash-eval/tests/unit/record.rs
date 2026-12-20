//! Unit tests for `src/record.rs`, with a stub `nakkash` that writes the
//! reports of fixture samples: samples run longest first and merge into
//! one report, and a binary that does not know its build is refused.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use nakkash_engine::record::{Build, Hex128, Platform, SampleRun};
use rstest::rstest;

use super::*;
use crate::support::scratch;

/// The stub's build: identified or not.
fn build(identified: bool) -> Build {
    Build {
        commit: identified.then(|| "c0ffee".to_owned()),
        tree: None,
        profile: "release".to_owned(),
    }
}

/// A report of `samples` by `build`.
fn report(build: &Build, samples: &[(&str, SampleRun)]) -> FidelityRun {
    FidelityRun {
        schema: RunSchema::V1,
        platform: Platform {
            target: "aarch64-macos".to_owned(),
            simd: "neon".to_owned(),
            system: Some("macOS 26.3".to_owned()),
            codegen: Some(Hex128(1)),
        },
        build: build.clone(),
        threads: 2,
        samples: samples
            .iter()
            .map(|(id, s)| ((*id).to_owned(), s.clone()))
            .collect(),
    }
}

/// A manifest of samples `s1`, `s2`, `s3` with 1, 3 and 2 reference
/// frames, a stub binary of `build` writing their reports (`s3` failed),
/// and the record's arguments.
fn fixture(name: &str, build: &Build) -> RecordArgs {
    let dir = scratch(name);
    fs::create_dir_all(dir.join("stub")).unwrap();
    let mut entries = Vec::new();
    for (id, frames) in [("s1", 1), ("s2", 3), ("s3", 2)] {
        let reference = dir.join("refs").join(id);
        fs::create_dir_all(&reference).unwrap();
        for frame in 1..=frames {
            fs::write(reference.join(format!("f{frame:04}.png")), "").unwrap();
        }
        entries.push(serde_json::json!({ "id": id, "project": "p.aep", "reference": format!("refs/{id}"), "fps": 25 }));
        let sample = match id {
            "s3" => SampleRun::Failed {
                kind: Kind::Io,
                message: "no project".to_owned(),
            },
            _ => SampleRun::Measured {
                entry: Hex128(5),
                frames: Vec::new(),
            },
        };
        let path = dir.join("stub").join(format!("{id}.json"));
        report(build, &[(id, sample)]).write(&path).unwrap();
    }
    report(build, &[])
        .write(&dir.join("stub/probe.json"))
        .unwrap();
    let manifest = dir.join("manifest.json");
    fs::write(
        &manifest,
        serde_json::json!({ "samples": entries }).to_string(),
    )
    .unwrap();
    let stub = dir.join("stub").display().to_string();
    let bin = dir.join("stub/nakkash");
    fs::write(
        &bin,
        format!(
            r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in
    --only) only=$2; shift 2;;
    --report) report=$2; shift 2;;
    --threads|--record|--record-cap|--work) shift 2;;
    *) shift;;
  esac
done
mkdir -p "$(dirname "$report")"
if [ -e "{stub}/$only.json" ]; then
  echo "$only" >> "{stub}/ran.log"
  cp "{stub}/$only.json" "$report"
  [ "$only" = s3 ] && exit 1
else
  cp "{stub}/probe.json" "$report"
fi
exit 0
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    RecordArgs {
        bin,
        manifest,
        out: dir.join("R"),
        slots: 1,
        threads: NonZero::new(2).unwrap(),
        threads_cap: None,
        record_cap: "1".to_owned(),
        mem_cap_gib: NonZero::new(64),
    }
}

/// The samples the stub ran, in order.
fn ran(args: &RecordArgs) -> Vec<String> {
    let log = args.bin.with_file_name("ran.log");
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn samples_run_longest_first_and_merge_into_one_report() {
    let args = fixture("record-merge", &build(true));
    let report = record(&args).unwrap();
    assert_eq!(ran(&args), ["s2", "s3", "s1"]);
    assert_eq!(
        report,
        RecordReport {
            run: args.out.join("run.json"),
            measured: 2,
            failed: 1,
            ran: 3,
        }
    );
    let merged = FidelityRun::read(&args.out.join("run.json")).unwrap();
    assert_eq!(merged.build, build(true));
    assert_eq!(
        merged.samples.keys().collect::<Vec<_>>(),
        ["s1", "s2", "s3"]
    );
    assert!(matches!(merged.samples["s3"], SampleRun::Failed { .. }));
    // No ledger: the record's folder holds the report, the runs and work.
    assert!(!args.out.join("ledger.json").exists());
    // Run again, nothing is run: every sample's report is there.
    assert_eq!(record(&args).unwrap().ran, 0);
    assert_eq!(ran(&args).len(), 3);
}

#[test]
fn an_unidentified_build_is_refused() {
    let args = fixture("record-unidentified", &build(false));
    let error = record(&args).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(args.bin.display().to_string()));
    assert_eq!(
        error.expected.as_deref(),
        Some("a binary built in a git checkout, so its records name their code (R18)")
    );
    assert!(ran(&args).is_empty());
    assert!(!args.out.join("run.json").exists());
}

/// A report of another build than the binary's, or one that does not
/// name its sample, is refused at the report.
#[rstest]
#[case::other_build(true)]
#[case::other_sample(false)]
fn a_report_that_is_not_the_samples_is_refused(#[case] other_build: bool) {
    let args = fixture(&format!("record-other-{other_build}"), &build(true));
    let stub = args.bin.with_file_name("s1.json");
    let wrong = match other_build {
        true => report(
            &Build {
                commit: Some("d00d".to_owned()),
                ..build(true)
            },
            &[(
                "s1",
                SampleRun::Measured {
                    entry: Hex128(5),
                    frames: Vec::new(),
                },
            )],
        ),
        false => report(&build(true), &[]),
    };
    wrong.write(&stub).unwrap();
    let error = record(&args).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.path_text(),
        Some(args.out.join("runs/s1.json").display().to_string())
    );
}

/// Each error text `record` refuses with, pinned once.
/// The samples' memory cap is the flag's, else three quarters of the
/// machine's memory, never unbounded.
#[rstest]
#[case::flag(NonZero::new(8), Some(64 << 30), Ok(8192))]
#[case::machine(None, Some(64 << 30), Ok(49_152))]
#[case::unknown(None, None, Err(Kind::Invalid))]
fn the_memory_cap_is_bounded(
    #[case] flag: Option<NonZero<u64>>,
    #[case] machine: Option<u64>,
    #[case] cap: std::result::Result<u64, Kind>,
) {
    assert_eq!(mem_cap_mib(flag, machine).map_err(|e| e.kind), cap);
}

#[test]
fn record_error_messages() {
    let redacted = |args: &RecordArgs, error: Diagnostic| {
        error
            .to_string()
            .replace(&args.out.parent().unwrap().display().to_string(), "<dir>")
    };
    let args = fixture("record-messages", &build(false));
    let unidentified = redacted(&args, record(&args).unwrap_err());
    let args = fixture("record-messages-other", &build(true));
    report(&build(true), &[])
        .write(&args.bin.with_file_name("s1.json"))
        .unwrap();
    let unnamed = redacted(&args, record(&args).unwrap_err());
    let no_cap = mem_cap_mib(None, None).unwrap_err().to_string();
    insta::assert_snapshot!([unidentified, unnamed, no_cap].join("\n"));
}
