//! Unit tests for `src/wiggle.rs`: a wiggly selector's choice of each part
//! over time, through a text layer's frames.

use crate::{ContentState, evaluate};
use nakkash_format::parse_document;
use nakkash_text::{FontSet, Typesetter};

/// Each glyph's opacity under an animator fading it to 0 by a wiggly
/// selector of `selector` keys, at second `t` of a 30 fps scene of `text`.
fn faded(text: &str, selector: &str, t: f64) -> Vec<f64> {
    let json = format!(
        r#"{{"nakkash":1,"dur":"10s","fps":30,"layers":[{{"id":"t","text":"{text}","animate":[{{"animator":[{{"wiggly":"char","mode":"add"{selector}}}],"opacity":0}}]}}]}}"#
    );
    let doc = parse_document(&json).unwrap();
    let graph = crate::compile(doc.scene(), &mut Typesetter::new(FontSet::builtin())).unwrap();
    let state = evaluate(&graph, t * 30.0);
    match &state.nodes[0].content {
        ContentState::Text { glyphs, .. } => glyphs.iter().map(|g| g.opacity).collect(),
        other => panic!("not text: {other:?}"),
    }
}

/// How much each glyph is chosen, read back from its fade to 0: opacity
/// `1 − amount` for an amount from 0 to 1.
fn chosen(text: &str, selector: &str, t: f64) -> Vec<f64> {
    faded(text, selector, t).iter().map(|o| 1.0 - o).collect()
}

#[test]
fn each_part_is_chosen_between_min_and_max() {
    let amounts = chosen("abcdefghijklmnop", r#","min":0.2,"max":0.6"#, 1.3);
    assert!(
        amounts
            .iter()
            .all(|a| (0.2 - 1e-9..=0.6 + 1e-9).contains(a)),
        "{amounts:?}"
    );
}

#[test]
fn without_wiggles_a_part_holds_its_choice() {
    let held = r#","min":0,"max":1,"wiggles":0,"correlation":0"#;
    assert_eq!(chosen("abcdefgh", held, 0.0), chosen("abcdefgh", held, 7.0));
    // Each part on its own lattice point: they differ from one another.
    let amounts = chosen("abcdefgh", held, 0.0);
    assert!(amounts.windows(2).all(|w| w[0] != w[1]), "{amounts:?}");
}

#[test]
fn with_wiggles_a_part_wanders_smoothly() {
    let selector = r#","min":0,"max":1,"wiggles":2"#;
    let at = |t: f64| chosen("ab", selector, t)[0];
    assert_ne!(at(0.0), at(1.0));
    // One frame on, at two wiggles a second, it moves only a little.
    assert!((at(1.0) - at(1.0 + 1.0 / 30.0)).abs() < 0.2);
}

#[test]
fn full_correlation_chooses_every_part_alike() {
    let amounts = chosen("abcdef", r#","min":0,"max":1,"correlation":1"#, 2.2);
    assert!(
        amounts.iter().all(|a| (a - amounts[0]).abs() < 1e-12),
        "{amounts:?}"
    );
}

#[test]
fn the_seed_and_the_phases_pick_other_wanderings() {
    let base = chosen("abcd", r#","min":0,"max":1"#, 0.5);
    for other in [
        r#","seed":3"#,
        r#","time-phase":90"#,
        r#","space-phase":90"#,
    ] {
        let selector = format!(r#","min":0,"max":1{other}"#);
        assert_ne!(chosen("abcd", &selector, 0.5), base, "{other}");
    }
    // The same keys give the same choice, render after render.
    assert_eq!(chosen("abcd", r#","min":0,"max":1"#, 0.5), base);
}

#[test]
fn a_space_phase_of_a_whole_turn_shifts_the_choice_by_one_part() {
    let still = r#","min":0,"max":1,"correlation":0"#;
    let moved = r#","min":0,"max":1,"correlation":0,"space-phase":360"#;
    let a = chosen("abcde", still, 0.75);
    let b = chosen("abcde", moved, 0.75);
    for k in 0..4 {
        assert!((a[k + 1] - b[k]).abs() < 1e-12, "part {k}");
    }
}
