use nakkash_format::item::MASKS;
use nakkash_format::key;
use nakkash_format::property::LAYER;
use serde_json::{Map, Value, json};

use super::{anim, curve};
use crate::generate::draw::{Place, curve_names};
use crate::generate::rng::Rng;

fn place<'a>(content: &'static str, layer: &'a Map<String, Value>) -> Place<'a> {
    Place {
        extent: (100.0, 100.0),
        frames: 20,
        earlier: &[],
        comps: &[],
        content,
        layer,
        depth: 0,
    }
}

#[test]
fn keys_run_forward_in_time_within_the_frames() {
    let empty = Map::new();
    for seed in 0..50 {
        let tracks = anim(&mut Rng::new(seed), &LAYER, &place(key::RECT, &empty)).unwrap();
        assert!((1..=3).contains(&tracks.len()));
        for keys in tracks.values() {
            let frames: Vec<i64> = keys
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k[0].as_i64().unwrap())
                .collect();
            assert!(frames.windows(2).all(|w| w[0] < w[1]), "{frames:?}");
            assert!(frames.iter().all(|f| (0..=20).contains(f)));
        }
    }
}

#[test]
fn a_flat_layer_s_tracks_keep_to_what_it_may_animate() {
    let empty = Map::new();
    let deep = json!({"3d": true}).as_object().unwrap().clone();
    let mut depth_drawn = false;
    for seed in 0..200 {
        let flat = anim(&mut Rng::new(seed), &LAYER, &place(key::RECT, &empty)).unwrap();
        for name in flat.keys() {
            assert!(
                !["z", "orient", "zoom", "remap", "volume"].contains(&name.as_str()),
                "{name}"
            );
        }
        let tracks = anim(&mut Rng::new(seed), &LAYER, &place(key::RECT, &deep)).unwrap();
        depth_drawn |= tracks.contains_key("z") || tracks.contains_key("orient");
    }
    assert!(depth_drawn, "a 3D layer's depth is never animated");
}

#[test]
fn the_keys_of_a_path_track_share_their_corners() {
    let empty = Map::new();
    for seed in 0..80 {
        let Some(tracks) = anim(
            &mut Rng::new(seed),
            MASKS[0].registry,
            &place(key::RECT, &empty),
        ) else {
            continue;
        };
        if let Some(keys) = tracks.get("path") {
            let corners: Vec<usize> = keys
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k[1].as_str().unwrap().matches(" L").count())
                .collect();
            assert!(corners.windows(2).all(|w| w[0] == w[1]), "{corners:?}");
        }
    }
}

#[test]
fn a_curve_is_one_the_format_names() {
    let names = curve_names();
    assert_eq!(
        names.len(),
        nakkash_format::NAMED_CURVES.len()
            + nakkash_format::SHAPES.len() * nakkash_format::FAMILIES.len()
    );
    for name in &names {
        let scene = json!({"nakkash": 1, "dur": "10f", "layers": [
            {"id": "a", "rect": "4x4", "anim": {"opacity": [[0, 0, name], [9, 1]]}}
        ]});
        assert!(
            nakkash_format::Document::from_value(scene).is_ok(),
            "{name}"
        );
    }
    assert!(names.contains(&curve(&mut Rng::new(4))));
}
