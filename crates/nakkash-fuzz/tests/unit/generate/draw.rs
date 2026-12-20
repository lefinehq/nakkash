use nakkash_format::key;
use serde_json::{Map, Value, json};

use super::{FAMILY, Place, curve_names, form};
use crate::generate::forms::{Form, LAYER, SCENE, Use};
use crate::generate::rng::Rng;

fn place<'a>(
    content: &'static str,
    layer: &'a Map<String, Value>,
    earlier: &'a [String],
) -> Place<'a> {
    Place {
        extent: (200.0, 100.0),
        frames: 30,
        earlier,
        comps: &[],
        content,
        layer,
        depth: 0,
    }
}

#[test]
fn every_drawn_row_draws_a_value_where_it_can() {
    let earlier = vec!["a".to_owned()];
    let text = json!({"text": "Two words\nthree"})
        .as_object()
        .unwrap()
        .clone();
    for row in LAYER.iter().chain(&SCENE) {
        let (Use::Draw(f, _) | Use::Content(f)) = row.use_ else {
            continue;
        };
        if matches!(f, Form::CompRef) {
            assert_eq!(
                form(
                    &mut Rng::new(0),
                    f,
                    row.key,
                    &place(key::TEXT, &text, &earlier)
                ),
                None
            );
            continue;
        }
        let drawn = (0..20).find_map(|seed| {
            form(
                &mut Rng::new(seed),
                f,
                row.key,
                &place(key::TEXT, &text, &earlier),
            )
        });
        assert!(drawn.is_some(), "`{}` drew nothing", row.key);
    }
}

#[test]
fn a_reference_needs_something_to_name() {
    let empty = Map::new();
    for f in [Form::Parent, Form::Matte, Form::CompRef] {
        assert_eq!(
            form(&mut Rng::new(1), f, "k", &place(key::RECT, &empty, &[])),
            None
        );
    }
}

#[test]
fn a_font_is_of_the_built_in_faces() {
    let empty = Map::new();
    for seed in 0..20 {
        let font = form(
            &mut Rng::new(seed),
            Form::Font,
            key::FONT,
            &place(key::TEXT, &empty, &[]),
        )
        .unwrap();
        assert!(font.as_str().unwrap().starts_with(FAMILY), "{font}");
    }
}

#[test]
fn an_exit_never_moves_parts_and_an_entrance_of_parts_moves_what_parts_can() {
    let empty = Map::new();
    let by = ["char", "char-no-space", "word", "line"];
    let mut parts = false;
    for seed in 0..200 {
        let exit = form(
            &mut Rng::new(seed),
            Form::Exit,
            key::OUT,
            &place(key::TEXT, &empty, &[]),
        )
        .unwrap();
        assert!(
            !exit.as_str().unwrap().split(' ').any(|w| by.contains(&w)),
            "{exit}"
        );
        let entrance = form(
            &mut Rng::new(seed),
            Form::Entrance,
            key::IN,
            &place(key::TEXT, &empty, &[]),
        )
        .unwrap();
        let layer = json!({"id": "t", "text": "Hi you", "in": entrance});
        let scene = json!({"nakkash": 1, "dur": "30f", "layers": [layer]});
        assert!(
            nakkash_format::Document::from_value(scene).is_ok(),
            "{entrance}"
        );
        parts |= entrance
            .as_str()
            .unwrap()
            .split(' ')
            .any(|w| by.contains(&w));
    }
    assert!(parts, "no entrance ran over parts");
}

#[test]
fn a_text_s_paragraph_styles_are_no_more_than_its_paragraphs() {
    let one = json!({"text": "One line"}).as_object().unwrap().clone();
    for seed in 0..30 {
        let styles = form(
            &mut Rng::new(seed),
            Form::Paragraphs,
            key::PARAGRAPHS,
            &place(key::TEXT, &one, &[]),
        )
        .unwrap();
        assert_eq!(styles.as_array().unwrap().len(), 1);
    }
}

#[test]
fn the_curves_are_the_named_ones_then_every_shape_of_every_family() {
    let names = curve_names();
    assert_eq!(names[0], nakkash_format::NAMED_CURVES[0].0);
    assert!(names.contains(&"out-expo".to_owned()));
}
