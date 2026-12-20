//! Unit tests for `src/select/spans.rs`: an item's functions are the
//! table's functions in its file within its lines, closures and every
//! monomorphisation included.

use super::*;
use crate::source::tests::repo;

/// A table of `functions` (name, file, first and last line).
pub(crate) fn table(functions: &[(&str, &str, u32, u32)]) -> FunctionTable {
    let functions: Vec<serde_json::Value> = (functions.iter())
        .map(|(name, file, first, last)| {
            serde_json::json!({"name": name, "file": file, "first_line": first, "last_line": last})
        })
        .collect();
    let value = serde_json::json!({"functions": functions, "counted": {"count": 1, "hash": "00000000000000000000000000000001"}});
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_closure_in_a_changed_fn_is_affected() {
    let table = table(&[
        ("outer", "src/a.rs", 10, 20),
        ("outer::{closure}", "src/a.rs", 12, 14),
        ("outer::<u8>", "src/a.rs", 10, 20),
        ("before", "src/a.rs", 2, 8),
        ("after", "src/a.rs", 21, 30),
        ("elsewhere", "src/b.rs", 10, 20),
    ]);
    let found = functions([(&repo("src/a.rs"), (9, 20))], &table);
    assert_eq!(found, BTreeSet::from([FnId(0), FnId(1), FnId(2)]));
    // A function that starts within but ends past the item is another's.
    assert_eq!(
        functions([(&repo("src/a.rs"), (11, 25))], &table),
        BTreeSet::from([FnId(1)])
    );
}
