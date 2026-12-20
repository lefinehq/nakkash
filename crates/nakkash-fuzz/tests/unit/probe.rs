use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{Answer, Ask, Observed, ObservedSchema, Request, RequestSchema, digest, observe};
use crate::support::scratch;

/// A red square on a grey canvas, and a title far past its right edge.
fn scene() -> Value {
    json!({"nakkash": 1, "size": "64x32", "fps": 10, "dur": "3f", "bg": "#808080", "layers": [
        {"id": "sq", "rect": "8x8", "fill": "#FF0000", "position": [8, 8], "anchor": [0, 0]},
        {"id": "title", "text": "Far away words", "font": "Inter Variable 12 400", "fill": "#000000", "position": [400, 10]}
    ]})
}

fn request(asks: Vec<Ask>) -> Request {
    Request {
        schema: RequestSchema::V1,
        scene: scene(),
        path: scratch("probe-base").join("scene.json"),
        asks,
    }
}

#[test]
fn reports_the_checks_findings() {
    let observed = observe(&request(vec![Ask::Check]));
    let Answer::Check { findings } = &observed.answers[0] else {
        panic!("{observed:?}")
    };
    let offscreen: Vec<(&str, &str)> = findings
        .iter()
        .map(|f| (f.rule.as_str(), f.layer.as_str()))
        .filter(|(r, _)| *r == "offscreen")
        .collect();
    assert_eq!(offscreen, vec![("offscreen", "title")]);
    assert_eq!(observed.panic, None);
}

#[test]
fn digests_are_what_render_digest_prints() {
    let observed = observe(&request(vec![Ask::Digests { frames: vec![0, 2] }]));
    let Answer::Digests { digests } = &observed.answers[0] else {
        panic!("{observed:?}")
    };
    assert_eq!(digests.len(), 2);
    let session = nakkash_engine::Session::open_text("scene.json", scene().to_string()).unwrap();
    let image = session.render(0.0).unwrap();
    assert_eq!(digests[0], digest(image.pixels()));
    assert!(digests[0].starts_with("sha256:") && digests[0].len() == 7 + 64);
}

#[test]
fn a_region_is_cut_to_the_frame() {
    let inside = observe(&request(vec![Ask::Region {
        frame: 0,
        rect: [8, 8, 8, 8],
    }]));
    let past = observe(&request(vec![Ask::Region {
        frame: 0,
        rect: [8, 8, 8, 8],
    }]));
    assert_eq!(inside, past);
    let red: Vec<u8> = [255, 0, 0, 255].repeat(64);
    assert_eq!(
        inside.answers,
        vec![Answer::Region {
            digest: digest(&red)
        }]
    );
    let cut = observe(&request(vec![Ask::Region {
        frame: 0,
        rect: [60, 30, 100, 100],
    }]));
    let grey: Vec<u8> = [128, 128, 128, 255].repeat(4 * 2);
    assert_eq!(
        cut.answers,
        vec![Answer::Region {
            digest: digest(&grey)
        }]
    );
}

#[test]
fn the_distance_from_a_stored_frame() {
    let dir = scratch("probe-error");
    let session = nakkash_engine::Session::open_text("scene.json", scene().to_string()).unwrap();
    let image = session.render(0.0).unwrap();
    std::fs::write(dir.join("same.png"), image.to_png().unwrap()).unwrap();
    let mut pixels = image.pixels().to_vec();
    // One channel of one pixel of the square, 40 levels off.
    let at = (8 * 64 + 8) * 4 + 1;
    pixels[at] = 40;
    let changed = nakkash_engine::Image::new(64, 32, pixels).unwrap();
    std::fs::write(dir.join("off.png"), changed.to_png().unwrap()).unwrap();
    let ask = |file: &str| Ask::Error {
        frame: 0,
        rect: [8, 8, 8, 8],
        reference: dir.join(file),
    };
    let observed = observe(&request(vec![ask("same.png"), ask("off.png")]));
    assert_eq!(
        observed.answers,
        vec![
            Answer::Error {
                mean: 0.0,
                largest: 0,
                channels: 256
            },
            Answer::Error {
                mean: 40.0 / 256.0,
                largest: 40,
                channels: 256
            },
        ]
    );
}

#[test]
fn a_scene_that_does_not_open_fails_every_ask() {
    let mut req = request(vec![Ask::Check, Ask::Digests { frames: vec![0] }]);
    req.scene = json!({"nakkash": 1, "dur": "1f", "layers": [{"id": "a"}]});
    let observed = observe(&req);
    assert_eq!(observed.answers.len(), 2);
    assert!(
        observed
            .answers
            .iter()
            .all(|a| matches!(a, Answer::Failed { .. })),
        "{observed:?}"
    );
}

#[test]
fn requests_and_answers_name_their_schemas() {
    let req = request(vec![Ask::Check]);
    let text = serde_json::to_value(&req).unwrap();
    assert_eq!(text["schema"], json!("nakkash.Probe.1"));
    assert_eq!(text["asks"], json!(["check"]));
    let observed = Observed {
        schema: ObservedSchema::V1,
        answers: vec![],
        panic: None,
    };
    assert_eq!(
        serde_json::to_value(&observed).unwrap(),
        json!({"schema": "nakkash.Observed.1", "answers": []})
    );
    assert!(
        serde_json::from_value::<Request>(
            json!({"schema": "nakkash.Probe.2", "scene": {}, "path": "scene.json", "asks": []})
        )
        .is_err()
    );
}

/// A grey square covered by a white bar on a grey canvas: hidden, the
/// square changes nothing, yet the two meet where the bar covers it.
fn covered(traded: bool) -> Answer {
    let mut req = request(vec![Ask::Ink {
        frame: 0,
        layers: vec!["under".into(), "over".into()],
        traded,
    }]);
    req.scene = json!({"nakkash": 1, "size": "64x32", "fps": 10, "dur": "1f", "bg": "#808080", "layers": [
        {"id": "under", "rect": "8x8", "fill": "#808080", "position": [20, 8], "anchor": [0, 0]},
        {"id": "over", "rect": "32x4", "fill": "#FFFFFF", "position": [8, 10], "anchor": [0, 0]}
    ]});
    observe(&req).answers.remove(0)
}

#[test]
fn a_layer_another_covers_shows_no_ink_in_its_own_order() {
    let Answer::Ink { pixels, shared } = covered(false) else {
        panic!()
    };
    assert_eq!((pixels[0], shared), (0, 0));
}

#[test]
fn traded_the_layers_meet_where_either_order_draws_them_both() {
    let Answer::Ink { pixels, shared } = covered(true) else {
        panic!()
    };
    // Traded, the square cuts an 8x4 grey hole into the bar: hiding either
    // changes those pixels in one order or the other.
    assert_eq!(shared, 8 * 4);
    assert_eq!(pixels, vec![8 * 4, 32 * 4]);
}

#[test]
fn an_ink_ask_writes_traded_only_when_set() {
    let ask = |traded| Ask::Ink {
        frame: 0,
        layers: vec!["a".into()],
        traded,
    };
    let written = serde_json::to_value(ask(false)).unwrap();
    assert_eq!(written, json!({"ink": {"frame": 0, "layers": ["a"]}}));
    assert_eq!(serde_json::from_value::<Ask>(written).unwrap(), ask(false));
    let traded = serde_json::to_value(ask(true)).unwrap();
    assert_eq!(traded["ink"]["traded"], json!(true));
}
