//! Unit tests for `src/campaign/condition.rs`: the conditions are the
//! evaluator's, named as it names them, and start a child as they say.

use super::*;

#[test]
fn the_conditions_are_named_as_the_evaluator_names_them() {
    let names: Vec<String> = CONDITIONS.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        ["one/default", "production/default", "production/512"]
    );
}

#[test]
fn a_condition_starts_a_child_with_its_threads_and_budget() {
    let template = Child {
        threads: Some(9),
        mem_mib: Some(7),
        ..Child::of("nakkash")
    };
    let [one, many, tight] = CONDITIONS.map(|c| c.child(&template, 2));
    assert_eq!((one.threads, one.mem_mib), (Some(1), None));
    assert_eq!((many.threads, many.mem_mib), (Some(2), None));
    assert_eq!((tight.threads, tight.mem_mib), (Some(2), Some(TIGHT_MIB)));
    // Everything else is the template's.
    assert_eq!(tight.bin, template.bin);
    assert_eq!(tight.limits, template.limits);
}

#[test]
fn a_production_count_of_zero_is_one_thread() {
    assert_eq!(CONDITIONS[1].thread_count(0), 1);
    assert_eq!(CONDITIONS[0].thread_count(8), 1);
}
