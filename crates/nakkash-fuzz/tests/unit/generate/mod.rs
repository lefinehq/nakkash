use std::collections::HashSet;

use nakkash_format::{Document, key};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{Build, Config, Tally, fresh, scene};
use crate::generate::rng::Rng;
use crate::pointer::Pointer;

fn draw(seeds: std::ops::Range<u64>) -> (Vec<Value>, Tally) {
    let mut tally = Tally::default();
    let scenes = seeds
        .map(|seed| scene(&mut Rng::new(seed), &Config::default(), &mut tally))
        .collect();
    (scenes, tally)
}

#[test]
fn a_seed_names_one_scene() {
    let (a, _) = draw(0..5);
    let (b, _) = draw(0..5);
    assert_eq!(a, b);
    assert_ne!(a[0], a[1]);
}

#[test]
fn every_scene_is_one_the_format_reads_and_nearly_every_key_was_taken_first_time() {
    let (scenes, tally) = draw(0..300);
    for scene in &scenes {
        assert!(Document::from_value(scene.clone()).is_ok(), "{scene}");
    }
    assert_eq!(tally.scenes, 300);
    // The plan's target: 99 % of scenes drawn with nothing refused.
    assert!(tally.clean_share() >= 0.99, "{tally:#?}");
    assert!(tally.accepted() >= 0.999, "{tally:#?}");
}

#[test]
fn layers_are_as_many_as_asked_with_ids_of_their_own_naming_only_layers_before_them() {
    let config = Config {
        layers: (2, 4),
        ..Config::default()
    };
    let mut tally = Tally::default();
    for seed in 0..60 {
        let scene = scene(&mut Rng::new(seed), &config, &mut tally);
        let layers = scene[key::LAYERS].as_array().unwrap();
        assert!((1..=4).contains(&layers.len()), "{scene}");
        let mut seen = HashSet::new();
        for layer in layers {
            for refers in [key::PARENT] {
                if let Some(id) = layer[refers].as_str() {
                    assert!(seen.contains(id), "{refers} names {id}, not before it");
                }
            }
            assert!(seen.insert(layer[key::ID].as_str().unwrap().to_owned()));
        }
    }
}

#[test]
fn the_draws_cover_the_tables() {
    let (scenes, _) = draw(0..300);
    let text: String = scenes.iter().map(Value::to_string).collect();
    for needle in [
        "\"comps\"",
        "\"fx\"",
        "\"mask\"",
        "\"animate\"",
        "\"anim\"",
        "\"in\"",
        "\"matte\"",
        "\"camera\"",
        "\"3d\"",
        "\"shapes\"",
    ] {
        assert!(text.contains(needle), "no scene writes {needle}");
    }
}

#[test]
fn a_refused_key_is_taken_out_again_and_counted() {
    let mut tally = Tally::default();
    let start = json!({"nakkash": 1, "dur": "1s", "layers": [{"id": "a", "rect": "4x4"}]});
    let mut build = Build {
        scene: start.clone(),
        tally: &mut tally,
        clean: true,
    };
    let layer = Pointer::root().key(key::LAYERS).index(0);
    assert!(!build.set(&layer, "opacity", json!(7), "layer.opacity"));
    assert!(build.set(&layer, "opacity", json!(0.5), "layer.opacity"));
    assert!(!build.clean);
    let scene = build.scene;
    assert_eq!(scene["layers"][0]["opacity"], json!(0.5));
    assert_eq!(tally.keys, 2);
    assert_eq!(tally.refused["layer.opacity"].count, 1);
    assert!(
        tally.refused["layer.opacity"].message.contains("outside"),
        "{tally:?}"
    );
}

#[test]
fn a_fresh_id_is_the_first_free_one() {
    assert_eq!(fresh(&["l0".to_owned(), "l2".to_owned()], "l"), "l1");
    assert_eq!(fresh(&[], "w"), "w0");
}

#[test]
fn tallies_absorb_each_other_keeping_the_first_message() {
    use super::Refusal;
    let refusal = |count, message: &str| Refusal {
        count,
        message: message.to_owned(),
    };
    let mut one = Tally {
        scenes: 2,
        clean: 1,
        keys: 10,
        refused: [("layer.fx".to_owned(), refusal(1, "first"))].into(),
    };
    let two = Tally {
        scenes: 3,
        clean: 3,
        keys: 5,
        refused: [
            ("layer.fx".to_owned(), refusal(2, "second")),
            ("layer.at".to_owned(), refusal(1, "only")),
        ]
        .into(),
    };
    one.absorb(two);
    assert_eq!((one.scenes, one.clean, one.keys), (5, 4, 15));
    assert_eq!(one.refused["layer.fx"], refusal(3, "first"));
    assert_eq!(one.refused["layer.at"], refusal(1, "only"));
}
