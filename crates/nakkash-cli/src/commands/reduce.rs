//! `nakkash reduce`: the smallest scene that keeps a predicate true,
//! written as a case a test replays, and `nakkash reduce … localise`, what
//! in nakkash's own frame makes a region differ from a reference (D103).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use nakkash_engine::{Diagnostic, Kind, Result, Session};
use nakkash_fuzz::case::{self, Case, Schema, Status};
use nakkash_fuzz::exec::{Child, Limit, Limits, Runner};
use nakkash_fuzz::localise::{Localised, Region, localise};
use nakkash_fuzz::oracle::Oracle;
use nakkash_fuzz::predicate::{Compare, Spec, Witness};
use nakkash_fuzz::reduce::{Options, Reduced, reduce};

/// What a reduction keeps true, as the command line names it.
#[derive(Subcommand, Debug, Clone)]
pub enum PredicateArg {
    /// A probe panics, is stopped by a signal, or exits without an answer:
    /// kept by the panic's file and message, or the signal.
    Crash,
    /// The check finds RULE (`offscreen`), on LAYER when given, over one of
    /// the frames. For a
    /// finding the check gets wrong, give a witness the frames must keep
    /// showing at its first frame, or the reduction may reach a scene the
    /// finding is right about.
    Finding {
        /// The rule's short name, as the check prints it.
        rule: String,
        /// The layer's address, as the check prints it.
        #[arg(long)]
        layer: Option<String>,
        /// Witness: the layer shows nowhere (hiding it changes no pixel).
        #[arg(long, requires = "layer", conflicts_with = "apart")]
        unseen: bool,
        /// Witness: the layer and this one both show, and never on one
        /// pixel.
        #[arg(long, value_name = "LAYER", requires = "layer")]
        apart: Option<String>,
    },
    /// A metamorphic relation is violated on the frames (D103).
    Relation {
        /// The relation's name, as `nakkash fuzz calibrate` lists them.
        name: String,
    },
    /// The frames' digests differ between thread counts.
    Threads {
        /// The thread counts compared.
        #[arg(long, value_delimiter = ',', default_value = "1,2,14")]
        counts: Vec<usize>,
    },
    /// What two nakkash binaries print differs: their `render --digest` of
    /// the frames, or with `--check` their `check`. A regression bisected
    /// by scene.
    Builds {
        /// The binary that was right.
        old: PathBuf,
        /// The binary that differs.
        new: PathBuf,
        /// Compare their `check` instead of their frames.
        #[arg(long)]
        check: bool,
    },
    /// The first frame's region differs from a stored frame nakkash drew
    /// by more than MAX 8-bit levels in some channel. Not for reference
    /// renders: use `localise`.
    Region {
        /// The stored frame, a PNG file.
        stored: PathBuf,
        /// The region: left, top, width and height in px.
        #[arg(long, value_delimiter = ',', value_name = "X,Y,W,H", required = true)]
        rect: Vec<u32>,
        /// The largest channel difference allowed.
        #[arg(long, default_value = "0")]
        max: u8,
    },
    /// A probe that checks the scene and draws the frames is stopped by
    /// LIMIT, `time` or `memory`, as `--probe-seconds` and `--probe-mib`
    /// bound it: what a fuzz probe a limit stopped is reduced by. Give
    /// bounds below the ones it was stopped by, so each test ends soon.
    Limit {
        /// The limit that must stop the probe.
        limit: LimitArg,
        /// The budget each probe draws within, in MiB (`--mem-mib`).
        #[arg(long, value_name = "MIB")]
        budget_mib: Option<u64>,
    },
    /// Not a reduction: the smallest part of the scene that draws the
    /// first frame's region as the whole scene does, and how far the region
    /// is from the reference without each of its layers and items.
    Localise {
        /// The reference frame, a PNG file.
        reference: PathBuf,
        /// The region: left, top, width and height in px.
        #[arg(long, value_delimiter = ',', value_name = "X,Y,W,H", required = true)]
        rect: Vec<u32>,
    },
}

/// A probe's limit, as the command line names it.
#[derive(clap::ValueEnum, Debug, Clone, Copy)]
pub enum LimitArg {
    /// Its wall time.
    Time,
    /// Its resident memory.
    Memory,
}

impl From<LimitArg> for Limit {
    fn from(limit: LimitArg) -> Limit {
        match limit {
            LimitArg::Time => Limit::Time,
            LimitArg::Memory => Limit::Memory,
        }
    }
}

/// What `nakkash reduce` takes besides the scene and the predicate.
pub struct Args<'a> {
    /// The case folder to write.
    pub out: &'a Path,
    /// The frames the predicate looks at.
    pub frames: &'a [u32],
    /// The binary probes run in: this one when none.
    pub bin: Option<&'a Path>,
    /// Probes run in this process.
    pub in_process: bool,
    /// The bounds of each probe.
    pub limits: Limits,
    /// The threads each probe draws on.
    pub threads: usize,
    /// A line on what the case shows.
    pub note: Option<&'a str>,
}

/// Reduces `scene` as `predicate` says and writes the case.
pub fn run(scene: &Path, predicate: &PredicateArg, args: &Args<'_>) -> Result<ExitCode> {
    let session = Session::open(scene)?;
    let written = session.document().raw().clone();
    let path = scene
        .canonicalize()
        .map_err(|e| Diagnostic::io("open", scene, &e))?;
    let runner = runner(args)?;
    match predicate {
        PredicateArg::Localise { reference, rect } => {
            let region = Region {
                frame: first(args.frames)?,
                rect: rect4(rect)?,
                reference: reference.clone(),
            };
            let (localised, cone) = localise(written, &path, &runner, &region)?;
            write_localised(args.out, &localised, &cone)?;
            print_localised(&localised);
        }
        other => {
            let mut oracle = Oracle {
                spec: spec(other)?,
                runner,
                path,
                work: args.out.join("work"),
            };
            let reduced = reduce(
                written,
                args.frames.to_vec(),
                &mut oracle,
                Options::default(),
            )?;
            let case = Case {
                schema: Schema::V1,
                status: Status::Open,
                predicate: oracle.spec.clone(),
                frames: reduced.frames.clone(),
                signature: reduced.signature.clone(),
                note: args.note.unwrap_or_default().to_owned(),
                reduction: Some(reduced.stats.clone()),
            };
            case::write(args.out, &case, &reduced.scene)?;
            // The scene files `builds` wrote are this run's alone.
            let _ = fs::remove_dir_all(args.out.join("work"));
            print_reduced(&reduced);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Where probes run.
fn runner(args: &Args<'_>) -> Result<Runner> {
    if args.in_process {
        return Ok(Runner::InProcess);
    }
    let bin = match args.bin {
        Some(bin) => bin.to_path_buf(),
        None => std::env::current_exe()
            .map_err(|e| Diagnostic::new(Kind::Io, format!("this binary's path: {e}")))?,
    };
    Ok(Runner::Child(Child {
        limits: args.limits,
        threads: Some(args.threads),
        ..Child::of(bin)
    }))
}

/// The predicate a command line names.
fn spec(predicate: &PredicateArg) -> Result<Spec> {
    Ok(match predicate {
        PredicateArg::Crash => Spec::Crash,
        PredicateArg::Finding {
            rule,
            layer,
            unseen,
            apart,
        } => Spec::Finding {
            rule: rule.clone(),
            layer: layer.clone(),
            witness: match (unseen, apart) {
                (true, _) => Some(Witness::Unseen),
                (false, Some(other)) => Some(Witness::Apart {
                    other: other.clone(),
                }),
                (false, None) => None,
            },
        },
        PredicateArg::Relation { name } => Spec::Relation { name: name.clone() },
        PredicateArg::Threads { counts } => Spec::Threads {
            counts: counts.clone(),
        },
        PredicateArg::Builds { old, new, check } => Spec::Builds {
            old: old.clone(),
            new: new.clone(),
            compare: match check {
                true => Compare::Check,
                false => Compare::Digests,
            },
        },
        PredicateArg::Limit { limit, budget_mib } => Spec::Limit {
            limit: (*limit).into(),
            budget_mib: *budget_mib,
        },
        PredicateArg::Region { stored, rect, max } => Spec::Region {
            frame: stored.clone(),
            rect: rect4(rect)?,
            max: *max,
        },
        PredicateArg::Localise { .. } => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "localising keeps no predicate",
            ));
        }
    })
}

/// A region of exactly four numbers.
fn rect4(rect: &[u32]) -> Result<[u32; 4]> {
    rect.try_into().map_err(|_| {
        Diagnostic::new(
            Kind::Invalid,
            format!("{} numbers for a region", rect.len()),
        )
        .at("--rect")
        .expected("four: left, top, width and height, as `10,20,64,32`")
    })
}

/// The first of the frames, where a predicate looks at one.
fn first(frames: &[u32]) -> Result<u32> {
    frames.first().copied().ok_or_else(|| {
        Diagnostic::new(Kind::Missing, "no frame to look at")
            .at("--frames")
            .expected("a frame, as `--frames 12`")
    })
}

/// Prints what a reduction made.
fn print_reduced(reduced: &Reduced) {
    let stats = &reduced.stats;
    let (before, after) = (stats.before, stats.after);
    println!(
        "reduced {} nodes to {}, {} keys to {}, {} bytes to {}, {} frames to {}",
        before.nodes,
        after.nodes,
        before.fields,
        after.fields,
        before.bytes,
        after.bytes,
        stats.frames[0],
        stats.frames[1]
    );
    println!(
        "in {} tests ({} cached, {} refused, {} slipped, {} unresolved), {} rounds, {:.1} s",
        stats.tests,
        stats.cached,
        stats.refused,
        stats.slipped,
        stats.unresolved,
        stats.rounds,
        stats.seconds
    );
    println!("signature: {}", reduced.signature);
}

/// Writes a localisation and its cone into `out`.
fn write_localised(out: &Path, localised: &Localised, cone: &serde_json::Value) -> Result<()> {
    fs::create_dir_all(out).map_err(|e| Diagnostic::invalid_file(out, e.to_string()))?;
    case::write_scene(&out.join(case::SCENE), cone)?;
    let path = out.join("localised.json");
    let text = serde_json::to_string_pretty(localised)
        .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
    fs::write(&path, format!("{text}\n"))
        .map_err(|e| Diagnostic::invalid_file(&path, e.to_string()))
}

/// Prints a localisation: the whole region's distance, then each node's.
fn print_localised(localised: &Localised) {
    let [x, y, w, h] = localised.rect;
    println!(
        "frame {} region {x},{y} {w}x{h}: mean {:.2}, largest {} from the reference; the cone holds {} nodes in {} tests",
        localised.frame,
        localised.whole.mean,
        localised.whole.largest,
        localised.cone.after.nodes,
        localised.cone.tests
    );
    println!("{:>8}  {:>8}  {:<16}  at", "lowers", "without", "kind");
    for node in &localised.nodes {
        println!(
            "{:>8.2}  {:>8.2}  {:<16}  {}",
            node.lowers, node.without.mean, node.kind, node.at
        );
    }
    for limit in &localised.limits {
        println!("limit: {limit}");
    }
}
