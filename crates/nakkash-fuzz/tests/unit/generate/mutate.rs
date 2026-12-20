use std::collections::HashSet;

use nakkash_format::{Document, key};
use serde_json::json;
use strum::IntoEnumIterator;

use super::{Mutation, Space, mutate, wrap};
use crate::generate::rng::Rng;
use crate::generate::{Config, Tally, scene};

#[test]
fn every_mutation_edits_some_scene_and_every_mutant_is_one_the_format_reads() {
    let config = Config::default();
    let mut tally = Tally::default();
    let corpus: Vec<_> = (0..40)
        .map(|seed| scene(&mut Rng::new(seed), &config, &mut tally))
        .collect();
    let mut seen = HashSet::new();
    let mut rng = Rng::new(11);
    for round in 0..1500 {
        let parent = &corpus[round % corpus.len()];
        if let Some((mutation, mutant)) = mutate(&mut rng, parent, &corpus, &config, &mut tally) {
            assert!(
                Document::from_value(mutant.clone()).is_ok(),
                "{mutation}: {mutant}"
            );
            seen.insert(mutation);
        }
    }
    let missing: Vec<Mutation> = Mutation::iter().filter(|m| !seen.contains(m)).collect();
    assert!(missing.is_empty(), "never applied: {missing:?}");
    let refused: u64 = tally
        .refused
        .iter()
        .filter(|(k, _)| k.starts_with("mutate."))
        .map(|(_, r)| r.count)
        .sum();
    // Mutants refused for a cycle of parents, mattes or inputs, about 1 %.
    assert!(refused < 45, "{:#?}", tally.refused);
}

#[test]
fn a_wrapped_layer_moves_into_a_composition_its_place_shows() {
    let mut scene = json!({"nakkash": 1, "size": "40x20", "dur": "10f", "layers": [
        {"id": "a", "rect": "4x4", "fill": "#FF0000"}
    ]});
    let space = Space::of(&scene).unwrap();
    wrap(&mut Rng::new(0), &mut scene, &space).unwrap();
    assert_eq!(scene[key::LAYERS][0], json!({"id": "a", "comp": "w0"}));
    assert_eq!(scene["comps"]["w0"]["layers"][0]["fill"], json!("#FF0000"));
    assert_eq!(scene["comps"]["w0"]["size"], json!("40x20"));
    assert!(Document::from_value(scene).is_ok());
}
