//! What a change affects judged by the compiled code (D106): the source
//! model still decides what makes a run plain, what only the measure is,
//! and what lies outside the code (the toolchain, the files git ignores,
//! files no rule classifies); everything else it would have read as names,
//! scopes or a global rule is decided by comparing the base's and the
//! candidate's compiled code ([`crate::compiled`]).
//!
//! The functions the comparison reaches lose those of the measure's items
//! (`[[metric]]`), whose changes redraw nothing (ruling T7-b): an atom of a
//! measure's function reached from a change elsewhere is reached through
//! that change's own atoms too.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;

use super::{Affected, spans};
use crate::change::{Cause, Verdict, names_item};
use crate::compiled::diff::{self, Difference};
use crate::compiled::{Atom, Compiled, Table};
use crate::compiled::{flags, names};
use crate::cover::store::CoverageSource;
use crate::profile::table::{FnId, FunctionTable};
use crate::rules::Rules;
use crate::source::SourceIndex;

/// The most changed atoms an explanation names.
const NAMED: usize = 40;

/// What the comparison found, as a selection reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Explained {
    /// Whether the source model's verdict alone decided, the compiled code
    /// unread: a plain run, or a global finding outside the code.
    pub decided_by_source: bool,
    /// Why the builds differ as a whole.
    pub causes: Vec<String>,
    /// How many atoms of the base changed.
    pub changed: usize,
    /// The first changed atoms' names.
    pub changed_names: Vec<String>,
    /// The roots the change reaches.
    pub roots: Vec<String>,
    /// How many functions of the coverage the change reaches, the
    /// measure's left out.
    pub functions: usize,
}

/// Why the compiled code redraws every frame.
fn cause(reason: String) -> Cause {
    Cause::Compiled { reason }
}

/// What `verdict`, the source model's, affects once the compiled code of
/// `base` and `candidate` decides what it can: the base's `index` and its
/// coverage's `table`, judged by `rules` and the comparison's `compiled`
/// table. A flag coverage (`source`, D109) names the flag builds' atoms
/// that hold flags by their [`flags::bare`] names; counters name source
/// functions by [`names::function`].
#[allow(
    clippy::too_many_arguments,
    reason = "each input is the selection's own"
)]
pub fn affected(
    verdict: &Verdict,
    base: &Compiled,
    candidate: &Compiled,
    index: &SourceIndex,
    table: &FunctionTable,
    source: CoverageSource,
    rules: &Rules,
    compiled: &Table,
) -> (Affected, Explained) {
    let by_source = Explained {
        decided_by_source: true,
        ..Explained::default()
    };
    match verdict {
        Verdict::Plain(causes) => return (Affected::Plain(causes.clone()), by_source),
        Verdict::Global(causes) => {
            let unseen: Vec<Cause> = (causes.iter())
                .filter(|cause| !compiled.sees(cause))
                .cloned()
                .collect();
            if !unseen.is_empty() {
                return (Affected::Global(unseen), by_source);
            }
        }
        Verdict::Code { .. } | Verdict::Nothing => {}
    }
    let Difference { causes, changed } = diff::difference(base, candidate);
    let mut explained = Explained {
        causes: causes.clone(),
        changed: changed.len(),
        changed_names: (changed.iter())
            .take(NAMED)
            .map(|at| {
                base.atoms[*at as usize]
                    .names
                    .first()
                    .map_or_else(String::new, |n| names::function(n))
            })
            .collect(),
        ..Explained::default()
    };
    if !causes.is_empty() {
        return (
            Affected::Global(causes.into_iter().map(cause).collect()),
            explained,
        );
    }
    let by_name = functions_by_name(table);
    let named = |atom: &Atom| -> Option<Vec<FnId>> {
        let found: Vec<FnId> = match source {
            CoverageSource::Counters => (atom.names.iter())
                .filter_map(|name| by_name.get(&names::function(name)))
                .flatten()
                .copied()
                .collect(),
            CoverageSource::Flags => (atom.names.iter())
                .filter_map(|name| table.id(flags::bare(name)))
                .collect(),
        };
        (!found.is_empty()).then_some(found)
    };
    let reach = diff::reach(base, &changed, named, &compiled.entries);
    explained.roots = reach.roots.clone();
    if let Some(root) = reach.roots.first() {
        let reason = format!("a change reaches {root}, where the program starts");
        return (Affected::Global(vec![cause(reason)]), explained);
    }
    let metric = metric_functions(index, table, rules);
    let functions: BTreeSet<FnId> = reach.functions.difference(&metric).copied().collect();
    explained.functions = functions.len();
    (Affected::Functions(functions), explained)
}

/// The coverage's functions by the name they share with the compiled
/// code's atoms.
fn functions_by_name(table: &FunctionTable) -> HashMap<String, Vec<FnId>> {
    let mut by_name: HashMap<String, Vec<FnId>> = HashMap::new();
    for (at, function) in table.functions().iter().enumerate() {
        by_name
            .entry(names::function(&function.name))
            .or_default()
            .push(FnId(at as u32));
    }
    by_name
}

/// The coverage's functions within the measure's items of `index`.
fn metric_functions(index: &SourceIndex, table: &FunctionTable, rules: &Rules) -> BTreeSet<FnId> {
    let places = (index.items.iter())
        .filter(|item| (rules.metric.iter()).any(|metric| names_item(&metric.item, &item.key.path)))
        .map(|item| (&item.file, item.lines));
    spans::functions(places, table)
}

#[cfg(test)]
#[path = "../../tests/unit/select/compiled.rs"]
mod tests;
