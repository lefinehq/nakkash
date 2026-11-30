//! Unit tests for `src/campaign/corpus.rs`: kept scenes are written as
//! files, rarity draws the rarer scene more often, and the reservoir holds
//! no more than its size.

use std::fs;

use nakkash_profile::text::Counted;
use serde_json::json;

use super::*;
use crate::support::scratch;

/// A scene told apart by its length, in frames.
fn scene(frames: u32) -> Value {
    json!({"nakkash": 1, "dur": format!("{frames}f"), "layers": []})
}

/// The features `names` reach, counted once more each.
fn reach(features: &mut Features, names: &[&str]) -> Vec<Feature> {
    let counted: Vec<Counted> = names
        .iter()
        .map(|n| Counted {
            name: (*n).to_owned(),
            hash: 0,
            counters: vec![1],
        })
        .collect();
    let reached = features.of(&counted, 0);
    features.add(&reached)
}

#[test]
fn a_kept_scene_is_written_as_a_scene_file() {
    let dir = scratch("corpus-keep");
    let mut corpus = Corpus::new(dir.join("corpus"), 4).unwrap();
    corpus.keep(scene(10), Vec::new()).unwrap();
    corpus.keep(scene(11), Vec::new()).unwrap();
    assert_eq!(corpus.len(), 2);
    let text = fs::read_to_string(dir.join("corpus/1.json")).unwrap();
    let read: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(read, scene(11));
}

#[test]
fn rarity_draws_the_scene_of_rarer_features_more_often() {
    let dir = scratch("corpus-rarity");
    let mut corpus = Corpus::new(dir, 4).unwrap();
    let mut features = Features::default();
    let common = reach(&mut features, &["common"]);
    corpus.keep(scene(10), common).unwrap();
    let rare = reach(&mut features, &["rare"]);
    corpus.keep(scene(11), rare).unwrap();
    // Many later cases reach the common function, none the rare one.
    for _ in 0..30 {
        reach(&mut features, &["common"]);
    }
    let mut rng = Rng::new(3);
    let rare_picks = (0..1000)
        .filter(|_| corpus.pick(&mut rng, &features, Picking::Rarity) == Some(1))
        .count();
    assert!(rare_picks > 900, "{rare_picks}");
    // Uniform draws both about as often.
    let uniform = (0..1000)
        .filter(|_| corpus.pick(&mut rng, &features, Picking::Uniform) == Some(1))
        .count();
    assert!((400..600).contains(&uniform), "{uniform}");
}

#[test]
fn an_empty_corpus_draws_nothing() {
    let corpus = Corpus::new(scratch("corpus-empty"), 4).unwrap();
    assert!(corpus.is_empty());
    let picked = corpus.pick(&mut Rng::new(1), &Features::default(), Picking::Rarity);
    assert_eq!(picked, None);
}

#[test]
fn the_reservoir_holds_no_more_than_its_size_and_keeps_late_scenes() {
    let dir = scratch("corpus-reservoir");
    let mut corpus = Corpus::new(dir.clone(), 3).unwrap();
    let mut rng = Rng::new(5);
    for width in 0..200 {
        corpus.offer(&mut rng, scene(width + 10)).unwrap();
    }
    assert_eq!(corpus.len(), 3);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    // Scenes offered late are held too, not only the first three.
    let widths: Vec<u32> = corpus
        .scenes()
        .iter()
        .map(|s| {
            s["dur"]
                .as_str()
                .unwrap()
                .trim_end_matches('f')
                .parse()
                .unwrap()
        })
        .collect();
    assert!(widths.iter().any(|&w| w > 13), "{widths:?}");
}

#[test]
fn a_scene_whose_mutants_a_limit_stopped_is_drawn_less() {
    let mut corpus = Corpus::new(scratch("corpus-stopped"), 4).unwrap();
    let mut features = Features::default();
    let one = reach(&mut features, &["one"]);
    corpus.keep(scene(10), one).unwrap();
    let two = reach(&mut features, &["two"]);
    corpus.keep(scene(11), two).unwrap();
    for _ in 0..9 {
        corpus.stopped(0);
    }
    // Equally rare, but the first is weighed a tenth: drawn about one time
    // in eleven.
    let mut rng = Rng::new(8);
    let first = (0..2000)
        .filter(|_| corpus.pick(&mut rng, &features, Picking::Rarity) == Some(0))
        .count();
    assert!((100..280).contains(&first), "{first}");
    // An index past the corpus is no one's.
    corpus.stopped(99);
}
