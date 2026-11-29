//! Unit tests for `src/plan/order.rs`: exposure sums the buckets of the
//! changed functions a frame ran, and priority is exposure, raised by past
//! catches, per second.

use super::*;

#[test]
fn exposure_sums_the_buckets_of_changed_functions_run() {
    let executed = Executed(vec![(FnId(1), 3), (FnId(2), 10), (FnId(5), 1)]);
    let changed: BTreeSet<FnId> = [FnId(2), FnId(5), FnId(9)].into();
    assert_eq!(exposure(&executed, &changed), 11.0);
    assert_eq!(exposure(&executed, &BTreeSet::new()), 0.0);
}

#[test]
fn priority_is_exposure_per_second_raised_by_catches() {
    assert_eq!(priority(10.0, 0, 2.0), 5.0);
    assert_eq!(priority(10.0, 1, 2.0), 10.0);
    assert!(priority(1.0, 0, 0.0).is_finite());
}
