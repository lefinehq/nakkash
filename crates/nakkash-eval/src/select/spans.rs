//! From items to the coverage functions of their code: every function of
//! the base's table whose file is the item's and whose lines lie within the
//! item's. That takes in closures and nested functions, and every
//! monomorphisation, which share their lines.

use std::collections::{BTreeMap, BTreeSet};

use crate::profile::table::{FnId, FunctionTable};
use crate::rules::RepoPath;

/// The functions of `table` by file: first line, last line and id, sorted.
pub struct Spans<'a> {
    /// Each file's functions.
    by_file: BTreeMap<&'a RepoPath, Vec<(u32, u32, FnId)>>,
}

impl<'a> Spans<'a> {
    /// The functions of `table`, by file.
    pub fn of(table: &'a FunctionTable) -> Spans<'a> {
        let mut by_file: BTreeMap<&RepoPath, Vec<(u32, u32, FnId)>> = BTreeMap::new();
        for (at, function) in table.functions().iter().enumerate() {
            let id = FnId(u32::try_from(at).unwrap_or(u32::MAX));
            by_file.entry(&function.file).or_default().push((
                function.first_line,
                function.last_line,
                id,
            ));
        }
        for functions in by_file.values_mut() {
            functions.sort_unstable();
        }
        Spans { by_file }
    }

    /// The functions in `file` within `lines`, first and last included.
    pub fn within(&self, file: &RepoPath, lines: (u32, u32)) -> impl Iterator<Item = FnId> + '_ {
        let functions = self.by_file.get(file).map_or(&[][..], Vec::as_slice);
        let start = functions.partition_point(|(first, ..)| *first < lines.0);
        functions[start..]
            .iter()
            .take_while(move |(first, ..)| *first <= lines.1)
            .filter(move |(_, last, _)| *last <= lines.1)
            .map(|(.., id)| *id)
    }
}

/// The functions of `table` within each of `places` (file and lines).
pub fn functions<'p>(
    places: impl IntoIterator<Item = (&'p RepoPath, (u32, u32))>,
    table: &FunctionTable,
) -> BTreeSet<FnId> {
    let spans = Spans::of(table);
    places
        .into_iter()
        .flat_map(|(file, lines)| spans.within(file, lines).collect::<Vec<_>>())
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/select/spans.rs"]
pub(crate) mod tests;
