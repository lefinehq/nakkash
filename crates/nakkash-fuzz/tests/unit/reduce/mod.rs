use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{Options, reduce};
use crate::predicate::{Candidate, Signature, Verdict};
use crate::tree::{Size, nodes};

/// A scene with more than any of the predicates below need.
fn film() -> Value {
    json!({
        "nakkash": 1, "size": "640x360", "fps": 30, "dur": "30f", "bg": "#101418",
        "labels": {"hit": "10f"},
        "comps": {
            "card": {"size": "200x100", "dur": "30f", "layers": [
                {"id": "plate", "rect": "200x100", "fill": "#2A3040", "fx": [{"drop-shadow": 12}]},
                {"id": "title", "text": "Hello there", "font": "Inter Variable 32 700", "fill": "#FFFFFF", "parent": "plate"}
            ]}
        },
        "layers": [
            {"id": "rig", "pivot": true, "position": [320, 180], "anim": {"rotate": [[0, 0], [29, 12.5]]}},
            {"id": "a", "comp": "card", "parent": "rig", "opacity": 0.85},
            {"id": "b", "shapes": [{"group": [{"ellipse": [40, 40]}, {"fill": "#E2583E"}], "position": [12.25, 7.75]}],
             "fx": [{"gaussian-blur": 6.5}, {"glow": 20, "threshold": 0.45}], "blend": "screen", "mblur": true},
            {"id": "c", "text": "Caption words", "fill": "#F1EEE7", "at": "center 300", "in": "fade-up"}
        ]
    })
}

/// Holds when some layer's effects hold a glow, with one signature.
fn has_glow(c: Candidate<'_>) -> Verdict {
    let text = c.scene.to_string();
    match text.contains("\"glow\"") {
        true => Verdict::Holds(Signature("glow".into())),
        false => Verdict::Fails,
    }
}

#[test]
fn reduces_to_what_the_predicate_needs() {
    let reduced = reduce(film(), vec![0, 10, 20], &mut has_glow, Options::default()).unwrap();
    // One layer, its glow and its content; nothing else of the scene.
    let layers = reduced.scene["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 1, "{}", reduced.scene);
    assert!(reduced.scene.get("comps").is_none(), "{}", reduced.scene);
    assert!(reduced.scene.get("labels").is_none(), "{}", reduced.scene);
    assert_eq!(reduced.frames, Vec::<u32>::new());
    assert_eq!(reduced.signature, Signature("glow".into()));
    let fx = layers[0]["fx"].as_array().unwrap();
    assert_eq!(fx.len(), 1);
    assert!(fx[0].get("glow").is_some());
    nakkash_format::Document::from_value(reduced.scene.clone()).unwrap();
}

#[test]
fn every_candidate_shown_is_a_scene() {
    let mut shown = 0;
    let mut predicate = |c: Candidate<'_>| {
        shown += 1;
        assert!(
            nakkash_format::Document::from_value(c.scene.clone()).is_ok(),
            "{}",
            c.scene
        );
        has_glow(c)
    };
    let reduced = reduce(film(), vec![0], &mut predicate, Options::default()).unwrap();
    assert_eq!(reduced.stats.tests + 1, shown);
}

#[test]
fn stats_say_what_it_did() {
    let reduced = reduce(film(), vec![0, 10, 20], &mut has_glow, Options::default()).unwrap();
    let stats = &reduced.stats;
    assert_eq!(stats.before, Some(Size::of(&film())));
    assert_eq!(stats.after, Some(Size::of(&reduced.scene)));
    assert!(stats.after.unwrap().nodes < stats.before.unwrap().nodes);
    assert_eq!(stats.frames, [3, 0]);
    assert!(stats.tests > 0 && stats.rounds >= 2);
    assert_eq!(stats.slipped, 0);
}

#[test]
fn frames_and_duration_shrink_to_the_frame_needed() {
    let mut needs_frame_7 = |c: Candidate<'_>| match c.frames.contains(&7) {
        true => Verdict::Holds(Signature("f7".into())),
        false => Verdict::Fails,
    };
    let reduced = reduce(
        film(),
        (0..30).collect(),
        &mut needs_frame_7,
        Options::default(),
    )
    .unwrap();
    assert_eq!(reduced.frames, vec![7]);
    assert_eq!(reduced.scene["dur"], json!("8f"));
}

#[test]
fn a_candidate_with_another_signature_is_not_taken() {
    // Holds on any scene, but names the layer count: only scenes with as
    // many layers as the input keep the signature.
    let mut counts = |c: Candidate<'_>| {
        let n = c.scene["layers"].as_array().map_or(0, Vec::len);
        Verdict::Holds(Signature(format!("{n} layers")))
    };
    let reduced = reduce(film(), vec![0], &mut counts, Options::default()).unwrap();
    assert_eq!(reduced.scene["layers"].as_array().unwrap().len(), 4);
    assert!(reduced.stats.slipped > 0);
}

#[test]
fn values_step_down_while_the_predicate_holds() {
    // Holds while the blur is at least 2: the blur steps to 2 by rounding?
    // No: its ladder is 0, 1, 7 (6.5 rounds up) and 6.5; 7 is the first
    // that holds and is simpler.
    let mut blur = |c: Candidate<'_>| {
        let found = c.scene["layers"].as_array().into_iter().flatten().any(|l| {
            l["fx"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|fx| fx["gaussian-blur"].as_f64().is_some_and(|b| b >= 2.0))
        });
        match found {
            true => Verdict::Holds(Signature("blur".into())),
            false => Verdict::Fails,
        }
    };
    let reduced = reduce(film(), vec![0], &mut blur, Options::default()).unwrap();
    let text = reduced.scene.to_string();
    assert!(text.contains("\"gaussian-blur\":7"), "{text}");
}

#[test]
fn the_canvas_halves_while_the_predicate_holds() {
    let mut wide = |c: Candidate<'_>| {
        let width = c.scene["size"]
            .as_str()
            .and_then(|s| s.split('x').next()?.parse::<u32>().ok());
        match width.is_some_and(|w| w >= 100) {
            true => Verdict::Holds(Signature("wide".into())),
            false => Verdict::Fails,
        }
    };
    let reduced = reduce(film(), vec![0], &mut wide, Options::default()).unwrap();
    assert_eq!(reduced.scene["size"], json!("160x90"));
}

#[test]
fn an_input_the_predicate_does_not_hold_on_is_refused() {
    let mut never = |_: Candidate<'_>| Verdict::Fails;
    let error = reduce(film(), vec![0], &mut never, Options::default()).unwrap_err();
    assert!(error.message.contains("does not hold"), "{}", error.message);
    let mut unsure = |_: Candidate<'_>| Verdict::Unresolved("past its time".into());
    let error = reduce(film(), vec![0], &mut unsure, Options::default()).unwrap_err();
    assert!(error.message.contains("past its time"), "{}", error.message);
}

#[test]
fn an_input_that_is_not_a_scene_is_refused() {
    let mut always = |_: Candidate<'_>| Verdict::Holds(Signature("x".into()));
    assert!(
        reduce(
            json!({"nakkash": 1, "layers": [{"id": "a"}]}),
            vec![],
            &mut always,
            Options::default()
        )
        .is_err()
    );
}

#[test]
fn a_predicate_that_always_holds_leaves_the_least_scene() {
    let mut always = |_: Candidate<'_>| Verdict::Holds(Signature("x".into()));
    let reduced = reduce(film(), vec![0, 1], &mut always, Options::default()).unwrap();
    assert_eq!(nodes(&reduced.scene), vec![]);
    assert_eq!(reduced.frames, Vec::<u32>::new());
}

#[test]
fn a_flattened_instance_lets_its_composition_go() {
    // Holds while some layer draws the words "Hello": inside the card.
    let hello = |c: Candidate<'_>| {
        let top = c.scene["layers"].as_array().into_iter().flatten();
        match top
            .clone()
            .any(|l| l["text"].as_str().is_some_and(|t| t.starts_with('H')))
        {
            true => Verdict::Holds(Signature("hello".into())),
            false => Verdict::Fails,
        }
    };
    let scene = {
        let mut s = film();
        s["layers"][1].as_object_mut().unwrap().remove("parent");
        s
    };
    // The predicate looks only at the top list: only flattening reaches it.
    let mut first = true;
    let mut gate = |c: Candidate<'_>| {
        if first {
            first = false;
            return Verdict::Holds(Signature("hello".into()));
        }
        hello(c)
    };
    let reduced = reduce(scene, vec![0], &mut gate, Options::default()).unwrap();
    assert!(reduced.scene.get("comps").is_none(), "{}", reduced.scene);
    assert_eq!(
        reduced.scene["layers"].as_array().unwrap().len(),
        1,
        "{}",
        reduced.scene
    );
    assert_eq!(reduced.scene["layers"][0]["text"], json!("H"));
}
