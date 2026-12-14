//! Unit tests for `src/light.rs`: the lights of a canvas at one moment
//! ([D159]), placed as cameras are.
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use crate::{FrameState, Moment, Need, SceneGraph, evaluate, evaluate_node_at};
use glam::DVec3;

fn graph(layers: &str) -> SceneGraph {
    let json = format!(r#"{{"nakkash":1,"size":"200x100","dur":"2s","layers":[{layers}]}}"#);
    crate::compile(
        nakkash_format::parse_document(&json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap()
}

fn lights(layers: &str, frame: f64) -> FrameState {
    evaluate(&graph(layers), frame)
}

fn close(a: DVec3, b: DVec3) {
    assert!((a - b).length() < 1e-9, "{a} is not {b}");
}

#[test]
fn a_light_aimed_at_a_target_shines_towards_it() {
    let state = lights(
        r##"{"id":"key","light":"directional","color":"#FF8000","intensity":0.5,
             "position":[0,0],"z":-100,"target":[100,0],"target-z":0}"##,
        0.0,
    );
    let [light] = state.lights.as_slice() else {
        panic!("one light: {:?}", state.lights);
    };
    assert_eq!(light.kind.name, "directional");
    assert_eq!(light.color, [1.0, 128.0 / 255.0, 0.0]);
    assert_eq!(light.intensity, 0.5);
    close(light.position, DVec3::new(0.0, 0.0, -100.0));
    close(light.direction, DVec3::new(100.0, 0.0, 100.0).normalize());
}

#[test]
fn a_light_that_does_not_aim_shines_along_its_own_depth_axis_and_moves_with_its_parent() {
    let state = lights(
        r#"{"id":"rig","pivot":true,"3d":true,"position":[50,20],"rotate-y":90},
           {"id":"lamp","light":"spot","parent":"rig","position":[10,0],"cone":40}"#,
        0.0,
    );
    let [light] = state.lights.as_slice() else {
        panic!("one light");
    };
    // Turned a quarter about Y, the parent's Z axis points along +X and
    // its X axis along -Z.
    close(light.direction, DVec3::new(1.0, 0.0, 0.0));
    close(light.position, DVec3::new(50.0, 20.0, -10.0));
    assert_eq!(
        (light.radius, light.cone, light.cone_feather),
        (500.0, 40.0, 0.0)
    );
}

#[test]
fn hidden_lights_lights_outside_their_span_and_lights_hidden_from_the_camera_shine_on_nothing() {
    let layers = r#"{"id":"cam","camera":true},
        {"id":"a","light":"ambient","hidden":true},
        {"id":"b","light":"ambient","span":"1s-2s"},
        {"id":"c","light":"ambient","hidden-from":["cam"]},
        {"id":"d","light":"point","intensity":0.25}"#;
    let names = |frame: f64| -> Vec<f64> {
        lights(layers, frame)
            .lights
            .iter()
            .map(|l| l.intensity)
            .collect()
    };
    assert_eq!(names(0.0), [0.25]);
    assert_eq!(names(40.0), [1.0, 0.25]);
}

#[test]
fn a_canvas_without_lights_has_none() {
    let state = lights(r#"{"id":"slab","rect":"10x10","3d":true}"#, 0.0);
    assert!(state.lights.is_empty());
}

#[test]
fn a_moment_holds_the_lights_its_canvas_holds_then() {
    let graph = graph(
        r#"{"id":"slab","rect":"10x10","3d":true},
           {"id":"sun","light":"directional","anim":{"rotate-y":[[0,0],["2s",90]]}}"#,
    );
    for frame in [0.0, 12.5, 30.0] {
        let whole = evaluate(&graph, frame);
        let moment = evaluate_node_at(&graph, None, Moment::at(frame), 0, Need::Draw);
        assert_eq!(moment.lights, whole.lights, "at {frame}");
    }
}
