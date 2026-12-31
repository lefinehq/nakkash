//! Unit tests for `src/shadow.rs`: what casts shadows on a canvas at one
//! moment ([D488]).
//!
//! [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md

use super::*;
use crate::{Moment, Need, SceneGraph, evaluate, evaluate_node_at};

const LAMP: &str = r#"{"id":"lamp","light":"spot","position":[100,50],"z":-500,"shadow":0.5}"#;
const THINGS: &str = r##"{"id":"ball","sphere":20,"color":"#FFFFFF80","sweep-start":90},
    {"id":"card","rect":"40x30 r5","3d":true},
    {"id":"flat","rect":"40x30"},
    {"id":"gone","rect":"40x30","3d":true,"opacity":0},
    {"id":"solid","rect":"40x30","3d":true,"extrude":10},
    {"id":"words","text":"HI","font":"InterVariable 20","3d":true}"##;

fn graph(layers: &str) -> SceneGraph {
    let json = format!(r#"{{"nakkash":1,"size":"200x100","dur":"2s","layers":[{layers}]}}"#);
    crate::compile(
        nakkash_format::parse_document(&json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap()
}

#[test]
fn each_ball_and_flat_box_in_space_that_shows_casts_one() {
    let state = evaluate(&graph(&format!("{LAMP},{THINGS}")), 0.0);
    let forms: Vec<Form> = state.casters.iter().map(|caster| caster.form).collect();
    assert_eq!(
        forms,
        [
            Form::Sphere {
                radius: 20.0,
                sweep: [90.0, 360.0],
            },
            Form::Rect {
                size: [40.0, 30.0],
                corner: 5.0,
            },
        ]
    );
    assert!((state.casters[0].opacity - 128.0 / 255.0).abs() < 1e-9);
}

#[test]
fn nothing_casts_where_no_light_does() {
    let still = LAMP.replace(r#","shadow":0.5"#, "");
    assert!(
        evaluate(&graph(&format!("{still},{THINGS}")), 0.0)
            .casters
            .is_empty()
    );
}

#[test]
fn one_node_at_a_moment_has_what_casts_on_its_whole_canvas() {
    let graph = graph(&format!("{LAMP},{THINGS}"));
    let whole = evaluate(&graph, 3.0);
    let one = evaluate_node_at(&graph, None, Moment::at(3.0), 2, Need::Draw);
    assert_eq!(one.casters, whole.casters);
    assert_eq!(Caster::of(&one.node), Some(whole.casters[1]));
}
