//! Selection (design §4 P4, Plan B Task 14): the frames a change can
//! affect, each with its reason.
//!
//! - [`names`]: from the names a change makes suspect to every item of the
//!   base that may behave otherwise;
//! - [`scopes`]: from changed imports to the modules where a call may now
//!   resolve otherwise;
//! - [`spans`]: from items to the coverage functions of their code;
//! - [`frames`]: from functions to the frames that ran them, and every
//!   frame's reason;
//! - [`compiled`]: what a change affects when the compiled code of both
//!   trees decides it (D106).
//!
//! `nakkash-eval select` writes the result as `nakkash.Selection.1`.

pub mod compiled;
pub mod frames;
pub mod names;
pub mod scopes;
pub mod spans;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{FidelityRun, FramePlan, PLAN, SampleRecord};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::{Deserialize, Serialize};

use self::frames::{FrameSelection, Policy};
use crate::change::{Cause, Change, Side, Verdict};
use crate::compiled::{Compiled, recipe};
use crate::cover::RUN;
use crate::cover::store::{Coverage, CoverageSource, FrameCoverage};
use crate::profile::table::{FnId, FunctionTable};
use crate::rules::{RepoPath, Rules};
use crate::source::cfg::Known;
use crate::source::{ItemKey, ItemKind, SourceIndex};
use crate::trees::{Tree, outside};

/// What a change affects, in the terms of the base's coverage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Affected {
    /// The run is plain.
    Plain(Vec<Cause>),
    /// Every frame.
    Global(Vec<Cause>),
    /// The frames that ran any of these functions; none when only the
    /// measure changed, or nothing.
    Functions(BTreeSet<FnId>),
}

/// The kinds of item whose lines enclose other items' lines, so spanning
/// them would take in code they do not hold themselves.
const HEADERS: &[ItemKind] = &[ItemKind::Impl, ItemKind::Trait];

impl Affected {
    /// What `verdict` affects in the base `index`, whose functions `table`
    /// names: the changed functions, every item the name closure reaches
    /// and every item in the scope of a changed import, as the coverage
    /// functions within their lines.
    pub fn of(verdict: &Verdict, index: &SourceIndex, table: &FunctionTable) -> Affected {
        let (fns, names, modules, imports) = match verdict {
            Verdict::Plain(causes) => return Affected::Plain(causes.clone()),
            Verdict::Global(causes) => return Affected::Global(causes.clone()),
            Verdict::Nothing => return Affected::Functions(BTreeSet::new()),
            Verdict::Code {
                fns,
                names,
                modules,
                imports,
                ..
            } => (fns, names, modules, imports),
        };
        let scope = match modules.is_empty() {
            true => BTreeSet::new(),
            false => scopes::close(modules, imports, index),
        };
        let in_scope = (index.items.iter().enumerate())
            .filter(|(_, item)| {
                scopes::contains(&scope, &item.key.path.krate, &item.key.path.module)
            })
            .map(|(at, _)| at);
        let by_key: HashMap<&ItemKey, usize> = (index.items.iter().enumerate())
            .map(|(at, item)| (&item.key, at))
            .collect();
        let reached = names::close(names, index);
        let items: BTreeSet<usize> = (fns.iter().filter_map(|key| by_key.get(key).copied()))
            .chain(reached.items.iter().copied())
            .chain(in_scope)
            .filter(|at| !HEADERS.contains(&index.items[*at].kind))
            .collect();
        let places: Vec<(&RepoPath, (u32, u32))> = (items.iter())
            .map(|at| (&index.items[*at].file, index.items[*at].lines))
            .chain((reached.unmodelled.iter()).map(|at| {
                let entry = &index.unmodelled[*at];
                (&entry.file, entry.lines)
            }))
            .collect();
        Affected::Functions(spans::functions(places, table))
    }
}

/// The form of a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SelectionSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.Selection.1")]
    V1,
}

/// The frames a change affects, each with its reason (`nakkash.Selection.1`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Selection {
    /// The selection's form.
    pub schema: SelectionSchema,
    /// The policy the reasons are under.
    pub policy: Policy,
    /// The change's verdict.
    pub verdict: Verdict,
    /// How many frames, and how many of them are drawn again.
    pub frames: usize,
    /// How many frames are drawn again under the run's policy.
    pub affected: usize,
    /// How many under the other policy.
    pub affected_other: usize,
    /// What the compiled code found, when it decided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compiled: Option<compiled::Explained>,
    /// Each sample's frames, by id.
    pub samples: BTreeMap<String, Vec<FrameSelection>>,
}

impl Selection {
    /// The selection of `samples` under `policy` for `verdict`.
    pub fn new(verdict: Verdict, policy: Policy, samples: frames::Frames) -> Selection {
        let all = || samples.values().flatten();
        Selection {
            schema: SelectionSchema::V1,
            policy,
            frames: all().count(),
            affected: all().filter(|frame| frame.reason.affected()).count(),
            affected_other: all().filter(|frame| frame.other.affected()).count(),
            verdict,
            compiled: None,
            samples,
        }
    }
}

/// What `nakkash-eval select` reads.
#[derive(Debug, Clone)]
pub struct SelectArgs {
    /// The base record's folder (`R`), as `record` made it.
    pub record: PathBuf,
    /// Its coverage record's folder; `R/coverage` when not given.
    pub coverage: Option<PathBuf>,
    /// The base tree: a clean checkout at the record's commit.
    pub base: PathBuf,
    /// The candidate tree.
    pub candidate: PathBuf,
    /// The candidate's prepared samples (`fidelity --prepare`): a folder
    /// per sample, each named by its id.
    pub plans: PathBuf,
    /// Which functions count as run by a frame.
    pub policy: Policy,
    /// The base's and the candidate's compiled files (`nakkash-eval
    /// compile`): when given, the compiled code decides what the source
    /// model would read as names, scopes or a global rule (D106).
    pub compiled: Option<CompiledPair>,
}

/// The base's and the candidate's compiled files.
#[derive(Debug, Clone)]
pub struct CompiledPair {
    /// The base tree's.
    pub base: PathBuf,
    /// The candidate tree's.
    pub candidate: PathBuf,
}

impl CompiledPair {
    /// Both files, each checked to be its tree's.
    ///
    /// # Errors
    /// As [`crate::compiled::Compiled::read`] and
    /// [`crate::compiled::Compiled::of_tree`].
    pub fn read(&self, base: &Tree, candidate: &Tree) -> Result<(Compiled, Compiled)> {
        let b = Compiled::read(&self.base)?;
        b.of_tree(base)?;
        let c = Compiled::read(&self.candidate)?;
        c.of_tree(candidate)?;
        Ok((b, c))
    }
}

/// The selection for the candidate tree against the base record.
///
/// # Errors
/// An invalid diagnostic when a tree is not what the record names, the
/// evaluator lies inside one, the coverage record is another base's or
/// platform's, or a plan is another sample's or of another build than the
/// candidate tree; as the readers of records, plans, coverage and trees.
pub fn select(args: &SelectArgs) -> Result<Selection> {
    let run = FidelityRun::read(&args.record.join(RUN))?;
    let base = Tree::base(&args.base, &run.build)?;
    let candidate = Tree::candidate(&args.candidate)?;
    let exe = std::env::current_exe().map_err(|e| {
        Diagnostic::new(Kind::Io, format!("cannot find the evaluator's binary: {e}"))
    })?;
    outside(&exe, &[&base, &candidate])?;
    let dir = (args.coverage.clone()).unwrap_or_else(|| args.record.join("coverage"));
    let coverage = coverage_of(&dir, &run)?;
    let rules = Rules::compiled()?;
    let (b, c) = (Side::of(base.root())?, Side::of(candidate.root())?);
    let change = Change::of(&b, &c, &rules, Known::of(&run.platform))?;
    let (affected, explained) = affected_by(
        &change.verdict,
        &b.index,
        &coverage.table,
        coverage.source,
        &rules,
        (args.compiled.as_ref()).map(|pair| (pair, &base, &candidate)),
    )?;
    let records: BTreeMap<String, SampleRecord> = (crate::cover::samples(&args.record, &run)?)
        .into_iter()
        .map(|sample| (sample.id, sample.record))
        .collect();
    let mut covered: BTreeMap<String, Vec<FrameCoverage>> = BTreeMap::new();
    for id in coverage.samples.keys() {
        covered.insert(id.clone(), coverage.frames(&dir, id)?);
    }
    let plans = plans(&args.plans, &candidate)?;
    let frames = frames::select(&records, &covered, &plans, &affected, args.policy);
    let mut selection = Selection::new(change.verdict, args.policy, frames);
    selection.compiled = explained;
    Ok(selection)
}

/// What `verdict` affects in the base `index`, whose coverage's functions
/// `table` names, judged by `rules`: by the source model alone, or, given
/// the trees' compiled files, as the compiled code decides
/// ([`compiled::affected`]), with what it found.
///
/// # Errors
/// As [`CompiledPair::read`] and [`crate::compiled::Table::compiled`].
pub fn affected_by(
    verdict: &Verdict,
    index: &SourceIndex,
    table: &FunctionTable,
    source: CoverageSource,
    rules: &Rules,
    compiled: Option<(&CompiledPair, &Tree, &Tree)>,
) -> Result<(Affected, Option<compiled::Explained>)> {
    let Some((pair, base, candidate)) = compiled else {
        return match source {
            CoverageSource::Counters => Ok((Affected::of(verdict, index, table), None)),
            CoverageSource::Flags => Err(Diagnostic::new(
                Kind::Invalid,
                "a flag coverage names the flag build's atoms, not source functions",
            )
            .expected("the base's and the candidate's flag builds (`--compiled`, D109)")),
        };
    };
    let (base_code, candidate_code) = pair.read(base, candidate)?;
    flag_builds(source, &pair.base, &base_code, &candidate_code)?;
    let (affected, explained) = compiled::affected(
        verdict,
        &base_code,
        &candidate_code,
        index,
        table,
        source,
        rules,
        &crate::compiled::Table::compiled()?,
    );
    Ok((affected, Some(explained)))
}

/// Refuses compiled files of the other build than `source` reads: a flag
/// coverage (D109) is matched against flag builds only, as its names are
/// theirs, and counters against the recipe's plain builds.
///
/// # Errors
/// An invalid diagnostic at `place` naming the build it expected.
pub(crate) fn flag_builds(
    source: CoverageSource,
    place: &Path,
    base: &Compiled,
    candidate: &Compiled,
) -> Result<()> {
    let flagged = recipe::recipe_hash(recipe::Build::Flags);
    let is_flags = |code: &Compiled| code.recipe == flagged;
    let wanted = source == CoverageSource::Flags;
    match is_flags(base) == wanted && is_flags(candidate) == wanted {
        true => Ok(()),
        false => Err(Diagnostic::new(
            Kind::Invalid,
            "the compiled files are not the builds the coverage was taken with",
        )
        .at(Place::other(place.display().to_string()))
        .expected(match wanted {
            true => "flag builds (`compile --flags`) for a flag coverage",
            false => "the recipe's builds (`compile`) for counters",
        })),
    }
}

/// The coverage record in `dir`, which must have been taken of `run`'s
/// build, on its platform.
///
/// # Errors
/// An invalid diagnostic at `dir` when it was taken of another build or
/// on another platform; as [`Coverage::read`].
pub(crate) fn coverage_of(dir: &Path, run: &FidelityRun) -> Result<Coverage> {
    let coverage = Coverage::read(dir)?;
    let refuse = |message: &str| {
        Diagnostic::new(Kind::Invalid, message.to_owned())
            .at(Place::other(dir.display().to_string()))
            .expected("the coverage record taken of this base record, on its platform")
    };
    if coverage.base != run.build {
        return Err(refuse("the coverage record was taken of another build"));
    }
    if coverage.platform.unlike(&run.platform).is_some() {
        return Err(refuse("the coverage record was taken on another platform"));
    }
    Ok(coverage)
}

/// The plans in `dir`: each subfolder holding a `plan.json` of the sample
/// it is named after, prepared by a build of `candidate`. A subfolder
/// without one is a sample that was not prepared.
///
/// # Errors
/// An I/O diagnostic when `dir` cannot be listed; an invalid one at a
/// folder whose plan names another sample or was prepared by a build of
/// another tree; as [`FramePlan::read`].
pub(crate) fn plans(dir: &Path, candidate: &Tree) -> Result<BTreeMap<String, FramePlan>> {
    let entries = fs::read_dir(dir).map_err(|e| Diagnostic::io("list", dir, &e))?;
    let mut plans = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|e| Diagnostic::io("list", dir, &e))?;
        let folder = entry.path();
        if !folder.join(PLAN).is_file() {
            continue;
        }
        let plan = FramePlan::read(&folder)?;
        let named = entry.file_name().to_str().map(str::to_owned);
        if named.as_deref() != Some(plan.sample.as_str()) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("the plan is of the sample {}", plan.sample),
            )
            .at(Place::other(folder.display().to_string()))
            .expected("a folder per sample, named by its id"));
        }
        if candidate.binary_matches(&plan.build).is_err() {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the plan was prepared by a build of another tree than the candidate",
            )
            .at(Place::other(folder.display().to_string()))
            .expected("plans prepared by a build of the candidate tree, as it is now"));
        }
        plans.insert(plan.sample.clone(), plan);
    }
    Ok(plans)
}

#[cfg(test)]
#[path = "../../tests/unit/select/mod.rs"]
pub(crate) mod tests;
