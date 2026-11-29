//! `nakkash-eval compare`: two runs, frame by frame, bit for bit.
//!
//! `nakkash-eval compare A B [--ledgers LA LB] [--across-builds]`. Each of
//! `A` and `B` is a run's report (`fidelity --report`, a
//! [`FidelityRun`]) or a record folder (`fidelity --record DIR`: a folder
//! per sample, each with its `record.json`), read through the engine's
//! readers and their checks.
//!
//! 1. **The build.** Both sides must come from one build: one commit, one
//!    set of changes and one profile, named by every sample. A build that
//!    does not know its commit matches none, not even another such build.
//!    `--across-builds` compares runs of two builds, as the plain-run gate
//!    does.
//! 2. **Samples.** Per sample: whether each side measured it, failed it or
//!    holds no record of it; the kind of its failure; its manifest entry;
//!    its frame count.
//! 3. **Frames.** Per frame, paired by place: its file and time, the
//!    identities of its lists, the three hashes of its pixels and masks,
//!    and every field of its errors, floats by their bits
//!    ([`f64::to_bits`]), never rounded.
//! 4. **Ledgers.** With `--ledgers`, the two ledgers byte for byte.
//!
//! What says how a run went rather than what it drew is not compared: draw
//! times, whether a frame was drawn or reused, the platform, the thread
//! count, a failure's message.
//!
//! Every value compared is named by a table of fields ([`FRAME`],
//! [`ERRORS`], [`ERROR_FIELDS`], [`SAMPLE`]), so a field is compared by
//! adding a row, never a branch. It counts every difference, keeps the
//! first 20, and says `RESULT: IDENTICAL` when there is none.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{
    Build, FidelityRun, FrameRecord, Hex128, RECORD, SampleRun, read_sample,
};
use nakkash_engine::{DiffError, FrameDiff};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::Serialize;

/// How many differences a comparison keeps and prints.
pub const KEPT: usize = 20;

/// What a refusal of two builds' runs expects.
pub const ONE_BUILD: &str =
    "runs of one build that knows its commit, or `--across-builds` to compare runs of two builds";

/// What a folder that is not a record folder expects.
const RECORDS: &str = "a run's report, or a record folder: a folder per sample, each holding the `record.json` of the sample it is named after";

/// What `compare` takes.
#[derive(Debug, Clone)]
pub struct CompareArgs {
    /// One run: a report or a record folder.
    pub a: PathBuf,
    /// The other run.
    pub b: PathBuf,
    /// Their two ledgers, compared byte for byte.
    pub ledgers: Option<[PathBuf; 2]>,
    /// Compare runs of two builds.
    pub across_builds: bool,
}

/// What a comparison found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompareReport {
    /// Whether nothing differs.
    pub identical: bool,
    /// The samples either side holds.
    pub samples: usize,
    /// The frames compared: those both sides measured, by place.
    pub frames: usize,
    /// How many differences there are.
    pub differences: usize,
    /// The first [`KEPT`] of them, in order: samples by id, then their
    /// frames, then the ledgers.
    pub first: Vec<Difference>,
}

/// One value that differs between the two runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Difference {
    /// The sample; none for the ledgers.
    pub sample: Option<String>,
    /// The frame's place among the sample's frames; none for a sample's own
    /// values and for the ledgers.
    pub frame: Option<usize>,
    /// The field, as the tables name it, such as `diff.content.mean`.
    pub field: String,
    /// The value in `A`.
    pub a: String,
    /// The value in `B`.
    pub b: String,
    /// Where two ledgers first differ.
    pub at: Option<Offset>,
}

/// A place in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Offset {
    /// The byte, from 0.
    pub byte: usize,
    /// Its line, from 1.
    pub line: usize,
}

/// One value compared, as it is held: floats by their bits.
#[derive(Debug, Clone, Copy)]
pub enum Value<'a> {
    /// A place or count.
    Index(usize),
    /// A pixel count.
    Count(u64),
    /// A name, such as a file's.
    Text(&'a str),
    /// A float, or none; equal only when their bits are.
    Float(Option<f64>),
    /// An identity or content hash, or none.
    Hash(Option<Hex128>),
    /// The kind of a failure.
    Kind(Kind),
}

impl Value<'_> {
    /// Whether two values are the same: floats bit for bit, so `0.0` and
    /// `-0.0` differ, and so do two floats one unit apart in their last
    /// place.
    pub fn same(self, other: Value<'_>) -> bool {
        match (self, other) {
            (Value::Index(a), Value::Index(b)) => a == b,
            (Value::Count(a), Value::Count(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a.map(f64::to_bits) == b.map(f64::to_bits),
            (Value::Hash(a), Value::Hash(b)) => a == b,
            (Value::Kind(a), Value::Kind(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Index(n) => write!(f, "{n}"),
            Value::Count(n) => write!(f, "{n}"),
            Value::Text(text) => write!(f, "`{text}`"),
            Value::Float(Some(x)) => write!(f, "{x:?} (bits {:016x})", x.to_bits()),
            Value::Hash(Some(hash)) => write!(f, "{hash}"),
            Value::Float(None) | Value::Hash(None) => f.write_str("none"),
            Value::Kind(kind) => write!(f, "{kind:?}"),
        }
    }
}

/// A field of `T` the comparison reads: its name and how to read it.
pub struct Field<T: 'static> {
    /// Its name, as a difference names it.
    pub name: &'static str,
    /// Its value in a `T`.
    pub get: for<'a> fn(&'a T) -> Value<'a>,
}

/// A frame's fields, but for its errors' values ([`ERRORS`]).
pub const FRAME: &[Field<FrameRecord>] = &[
    Field {
        name: "index",
        get: |f| Value::Index(f.index),
    },
    Field {
        name: "file",
        get: |f| Value::Text(&f.file),
    },
    Field {
        name: "time",
        get: |f| Value::Float(Some(f.time)),
    },
    Field {
        name: "ours",
        get: |f| Value::Hash(Some(f.ours)),
    },
    Field {
        name: "bare",
        get: |f| Value::Hash(Some(f.bare)),
    },
    Field {
        name: "shown",
        get: |f| Value::Hash(f.shown),
    },
    Field {
        name: "ours_pixels",
        get: |f| Value::Hash(Some(f.ours_pixels)),
    },
    Field {
        name: "coverage",
        get: |f| Value::Hash(Some(f.coverage)),
    },
    Field {
        name: "shown_mask",
        get: |f| Value::Hash(f.shown_mask),
    },
    Field {
        name: "diff.file",
        get: |f| Value::Text(&f.diff.file),
    },
    Field {
        name: "diff.time",
        get: |f| Value::Float(Some(f.diff.time)),
    },
];

/// One of a frame's errors: the prefix of its fields' names, and where it
/// lies in the frame's errors.
pub struct ErrorOf {
    /// The prefix, such as `diff.content.`.
    pub prefix: &'static str,
    /// The error in a frame's errors.
    pub get: fn(&FrameDiff) -> &DiffError,
}

/// A frame's three errors, each compared by [`ERROR_FIELDS`].
pub const ERRORS: &[ErrorOf] = &[
    ErrorOf {
        prefix: "diff.content.",
        get: |d| &d.content,
    },
    ErrorOf {
        prefix: "diff.drawn.",
        get: |d| &d.drawn,
    },
    ErrorOf {
        prefix: "diff.union.",
        get: |d| &d.union,
    },
];

/// The fields of one error.
pub const ERROR_FIELDS: &[Field<DiffError>] = &[
    Field {
        name: "pixels",
        get: |e| Value::Count(e.pixels),
    },
    Field {
        name: "mean",
        get: |e| Value::Float(Some(e.mean)),
    },
    Field {
        name: "psnr",
        get: |e| Value::Float(e.psnr),
    },
    Field {
        name: "failing",
        get: |e| Value::Float(Some(e.failing)),
    },
];

/// A sample as one side holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Held {
    /// The side does not name it.
    Absent,
    /// A record folder holds a folder for it without a record: it failed,
    /// or never ran.
    Unrecorded,
    /// It failed with a diagnostic of this kind.
    Failed(Kind),
    /// It was measured.
    Measured {
        /// The content hash of its manifest entry.
        entry: Hex128,
        /// Its frames, in order.
        frames: Vec<FrameRecord>,
    },
}

impl Held {
    /// What the side did with the sample.
    fn state(&self) -> &'static str {
        match self {
            Held::Absent => "absent",
            Held::Unrecorded => "no record",
            Held::Failed(_) => "failed",
            Held::Measured { .. } => "measured",
        }
    }
}

/// A field of a sample as a side holds it: its name, and its value when
/// the sample has it.
pub struct SampleField {
    /// Its name, as a difference names it.
    pub name: &'static str,
    /// Its value; none when the sample has no such field, as a failure
    /// has no frames.
    pub get: for<'a> fn(&'a Held) -> Option<Value<'a>>,
}

/// A sample's own fields; each is compared when both sides have it.
pub const SAMPLE: &[SampleField] = &[
    SampleField {
        name: "state",
        get: |s| Some(Value::Text(s.state())),
    },
    SampleField {
        name: "failure kind",
        get: |s| match s {
            Held::Failed(kind) => Some(Value::Kind(*kind)),
            _ => None,
        },
    },
    SampleField {
        name: "entry",
        get: |s| match s {
            Held::Measured { entry, .. } => Some(Value::Hash(Some(*entry))),
            _ => None,
        },
    },
    SampleField {
        name: "frames",
        get: |s| match s {
            Held::Measured { frames, .. } => Some(Value::Index(frames.len())),
            _ => None,
        },
    },
];

/// One run as read: the builds it names, and its samples by id.
#[derive(Debug, Clone)]
pub struct Side {
    /// What it was read from.
    pub path: PathBuf,
    /// Every build its samples name, each once, in the order first named.
    pub builds: Vec<Build>,
    /// Its samples.
    pub samples: BTreeMap<String, Held>,
}

impl Side {
    /// Reads the run at `path`: a record folder when it is a folder, else a
    /// run's report.
    ///
    /// # Errors
    /// As [`FidelityRun::read`] and [`read_sample`]; an invalid diagnostic,
    /// at the folder, for a folder that holds no record, or a sample folder
    /// whose record is of another sample.
    pub fn read(path: &Path) -> Result<Side> {
        match path.is_dir() {
            true => Side::records(path),
            false => Side::report(path),
        }
    }

    /// The run's report at `path`.
    fn report(path: &Path) -> Result<Side> {
        let run = FidelityRun::read(path)?;
        let held = |sample: SampleRun| match sample {
            SampleRun::Measured { entry, frames } => Held::Measured {
                entry,
                frames: frames.into_iter().map(|run| run.frame).collect(),
            },
            SampleRun::Failed { kind, .. } => Held::Failed(kind),
        };
        Ok(Side {
            path: path.to_owned(),
            builds: vec![run.build],
            samples: (run.samples.into_iter())
                .map(|(id, sample)| (id, held(sample)))
                .collect(),
        })
    }

    /// The record folder at `root`: each folder in it a sample, named by
    /// its id.
    fn records(root: &Path) -> Result<Side> {
        let refuse = |at: &Path, message: String| {
            Diagnostic::new(Kind::Invalid, message)
                .at(Place::other(at.display().to_string()))
                .expected(RECORDS)
        };
        let entries = fs::read_dir(root).map_err(|e| Diagnostic::io("read", root, &e))?;
        let mut folders = BTreeMap::new();
        for entry in entries {
            let entry = entry.map_err(|e| Diagnostic::io("read", root, &e))?;
            let path = entry.path();
            if path.is_dir() {
                let id = entry.file_name().into_string().map_err(|name| {
                    refuse(&path, format!("the folder name {name:?} is not text"))
                })?;
                folders.insert(id, path);
            }
        }
        let mut builds: Vec<Build> = Vec::new();
        let mut samples = BTreeMap::new();
        for (id, folder) in folders {
            let held = match folder.join(RECORD).is_file() {
                false => Held::Unrecorded,
                true => {
                    let record = read_sample(&folder)?;
                    if record.sample != id {
                        let message = format!("the record is of the sample {}", record.sample);
                        return Err(refuse(&folder, message));
                    }
                    if !builds.contains(&record.build) {
                        builds.push(record.build);
                    }
                    Held::Measured {
                        entry: record.entry,
                        frames: record.frames,
                    }
                }
            };
            samples.insert(id, held);
        }
        match builds.is_empty() {
            true => Err(refuse(root, "no folder in it holds a record".to_owned())),
            false => Ok(Side {
                path: root.to_owned(),
                builds,
                samples,
            }),
        }
    }
}

/// How a build is named in a refusal.
fn describe(build: &Build) -> String {
    let commit = build.commit.as_deref().unwrap_or("unknown");
    let changes = (build.tree).map_or("no changes".to_owned(), |tree| format!("changes {tree}"));
    format!("commit {commit}, {changes}, profile {}", build.profile)
}

/// Checks that `a` and `b` come from one build that knows its commit.
///
/// # Errors
/// An invalid diagnostic at the side of the first build, `a`'s then
/// `b`'s, that does not know its commit or is not `a`'s first.
pub fn one_build(a: &Side, b: &Side) -> Result<()> {
    let named = [a, b]
        .into_iter()
        .flat_map(|side| side.builds.iter().map(move |build| (side, build)));
    let Some(first) = a.builds.first() else {
        return Ok(());
    };
    for (side, build) in named {
        let message = match (build.identified(), build == first) {
            (false, _) => {
                "the run was made by a build that does not know its commit, which matches none"
                    .to_owned()
            }
            (true, false) => format!(
                "the run was made by another build ({}) than {}'s ({})",
                describe(build),
                a.path.display(),
                describe(first)
            ),
            (true, true) => continue,
        };
        return Err(Diagnostic::new(Kind::Invalid, message)
            .at(Place::other(side.path.display().to_string()))
            .expected(ONE_BUILD));
    }
    Ok(())
}

/// A field's name, made only when a difference is kept: its prefix and
/// its own name.
#[derive(Debug, Clone, Copy)]
struct Name(&'static str, &'static str);

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.0, self.1)
    }
}

/// A sample a side does not name.
static ABSENT: Held = Held::Absent;

/// The sample `id` as `side` holds it.
fn held<'s>(side: &'s Side, id: &str) -> &'s Held {
    side.samples.get(id).unwrap_or(&ABSENT)
}

/// The differences found so far: all counted, the first [`KEPT`] kept.
#[derive(Debug, Default)]
struct Found {
    /// How many.
    count: usize,
    /// The first of them.
    first: Vec<Difference>,
}

impl Found {
    /// Counts `difference`, keeping it when fewer than [`KEPT`] are kept;
    /// it is made only when kept.
    fn add(&mut self, difference: impl FnOnce() -> Difference) {
        self.count += 1;
        if self.first.len() < KEPT {
            self.first.push(difference());
        }
    }

    /// Compares `a` with `b`, the values of `field`.
    fn value(
        &mut self,
        sample: &str,
        frame: Option<usize>,
        field: Name,
        a: Value<'_>,
        b: Value<'_>,
    ) {
        if !a.same(b) {
            self.add(|| Difference {
                sample: Some(sample.to_owned()),
                frame,
                field: field.to_string(),
                a: a.to_string(),
                b: b.to_string(),
                at: None,
            });
        }
    }

    /// Compares two frames at `place` of `sample`, field by field.
    fn frame(&mut self, sample: &str, place: usize, a: &FrameRecord, b: &FrameRecord) {
        let frame = Some(place);
        for field in FRAME {
            let name = Name("", field.name);
            self.value(sample, frame, name, (field.get)(a), (field.get)(b));
        }
        for error in ERRORS {
            let (ea, eb) = ((error.get)(&a.diff), (error.get)(&b.diff));
            for field in ERROR_FIELDS {
                let name = Name(error.prefix, field.name);
                self.value(sample, frame, name, (field.get)(ea), (field.get)(eb));
            }
        }
    }

    /// Compares the sample `id` as `a` and `b` hold it, then its frames;
    /// returns how many frames were compared.
    fn sample(&mut self, id: &str, a: &Held, b: &Held) -> usize {
        for field in SAMPLE {
            if let (Some(va), Some(vb)) = ((field.get)(a), (field.get)(b)) {
                self.value(id, None, Name("", field.name), va, vb);
            }
        }
        match (a, b) {
            (Held::Measured { frames: fa, .. }, Held::Measured { frames: fb, .. }) => {
                for (place, (one, other)) in fa.iter().zip(fb).enumerate() {
                    self.frame(id, place, one, other);
                }
                fa.len().min(fb.len())
            }
            _ => 0,
        }
    }

    /// Compares the ledgers at `la` and `lb` byte for byte.
    fn ledgers(&mut self, la: &Path, lb: &Path) -> Result<()> {
        let a = fs::read(la).map_err(|e| Diagnostic::io("read", la, &e))?;
        let b = fs::read(lb).map_err(|e| Diagnostic::io("read", lb, &e))?;
        let byte = (a.iter().zip(&b))
            .position(|(x, y)| x != y)
            .or_else(|| (a.len() != b.len()).then(|| a.len().min(b.len())));
        if let Some(byte) = byte {
            let line = 1 + a[..byte].iter().filter(|&&c| c == b'\n').count();
            self.add(|| Difference {
                sample: None,
                frame: None,
                field: "ledger".to_owned(),
                a: format!("{} ({} bytes)", la.display(), a.len()),
                b: format!("{} ({} bytes)", lb.display(), b.len()),
                at: Some(Offset { byte, line }),
            });
        }
        Ok(())
    }
}

/// Compares the runs `args.a` and `args.b`, and their ledgers when given.
///
/// # Errors
/// As [`Side::read`]; as [`one_build`] unless `args.across_builds`; an I/O
/// diagnostic when a ledger cannot be read.
pub fn compare(args: &CompareArgs) -> Result<CompareReport> {
    let a = Side::read(&args.a)?;
    let b = Side::read(&args.b)?;
    if !args.across_builds {
        one_build(&a, &b)?;
    }
    let ids: BTreeSet<&String> = a.samples.keys().chain(b.samples.keys()).collect();
    let mut found = Found::default();
    let mut frames = 0;
    for id in &ids {
        frames += found.sample(id, held(&a, id), held(&b, id));
    }
    if let Some([la, lb]) = &args.ledgers {
        found.ledgers(la, lb)?;
    }
    Ok(CompareReport {
        identical: found.count == 0,
        samples: ids.len(),
        frames,
        differences: found.count,
        first: found.first,
    })
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(sample) = &self.sample {
            write!(f, "{sample} ")?;
        }
        if let Some(frame) = self.frame {
            write!(f, "frame {frame} ")?;
        }
        write!(f, "{}", self.field)?;
        if let Some(Offset { byte, line }) = self.at {
            write!(f, " from byte {byte} (line {line})")?;
        }
        write!(f, ": A {}, B {}", self.a, self.b)
    }
}

impl CompareReport {
    /// What a comparison prints: the differences it kept, how many it did
    /// not, and the result.
    pub fn text(&self) -> String {
        let mut lines: Vec<String> = self.first.iter().map(ToString::to_string).collect();
        if self.differences > self.first.len() {
            lines.push(format!("and {} more", self.differences - self.first.len()));
        }
        lines.push(match self.identical {
            true => "RESULT: IDENTICAL".to_owned(),
            false => format!("RESULT: DIFFERENT, {} differences", self.differences),
        });
        lines.join("\n")
    }
}

#[cfg(test)]
#[path = "../tests/unit/compare.rs"]
mod tests;
