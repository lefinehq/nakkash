//! Unit tests for `src/lottie/layers/expression.rs`.

use pretty_assertions::assert_eq;

use super::*;

#[test]
fn an_expression_ends_with_the_variable_its_result_is_in() {
    assert_eq!(
        written("var $bm_rt;\n$bm_rt = loopOut();"),
        "var $bm_rt;\n$bm_rt = loopOut();\n;$bm_rt;"
    );
    assert_eq!(written("time * 2"), "time * 2");
}

#[test]
fn only_the_calls_it_makes_are_given() {
    let made = written("$bm_rt = $bm_sum(time, checksum(1));");
    assert!(
        made.starts_with("function $bm_sum(a,b){return a+b} $bm_rt"),
        "{made}"
    );
    assert!(written("function sum(a){return a} sum(1)").starts_with("function sum(a){return a}"));
}

#[test]
fn a_name_is_asked_for_as_the_import_has_it() {
    assert_eq!(
        written("thisComp.layer(thisLayer(2)(1)._name)._names + a._name"),
        "thisComp.layer(thisLayer(2)(1).name)._names + a.name"
    );
}
