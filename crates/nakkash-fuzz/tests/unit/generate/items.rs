use nakkash_format::item::{ItemKind, Reads, Role};
use nakkash_format::{Document, key};
use serde_json::{Map, Value, json};

use super::{DEPTH, ROLES, item, list, of};
use crate::generate::draw::Place;
use crate::generate::rng::Rng;
use crate::tree::ITEM_LISTS;

fn place<'a>(earlier: &'a [String], layer: &'a Map<String, Value>) -> Place<'a> {
    Place {
        extent: (120.0, 80.0),
        frames: 12,
        earlier,
        comps: &[],
        content: key::TEXT,
        layer,
        depth: 0,
    }
}

/// A scene of a layer `a`, then a layer `b` that holds `drawn` in its
/// `list`, of a content that takes the list.
fn scene(list: &str, drawn: Value) -> Value {
    let b = match list {
        "shapes" => json!({"id": "b", "shapes": [{"rect": [4, 4]}, drawn]}),
        "animate" => json!({"id": "b", "text": "Hello you", "animate": [drawn],
            "style": {"gradient": {"stops": ["#FF5A36", "#7A2BFF"]}}}),
        _ => json!({"id": "b", "rect": "40x20", list: [drawn]}),
    };
    json!({"nakkash": 1, "size": "120x80", "dur": "12f", "layers": [{"id": "a", "rect": "10x10"}, b]})
}

#[test]
fn every_kind_of_every_list_draws_items_the_format_reads() {
    let earlier = vec!["a".to_owned()];
    let empty = Map::new();
    for (list, kinds) in ITEM_LISTS {
        for kind in kinds.iter() {
            if kind.input.is_some_and(|input| input.reads == Reads::Sound) {
                continue;
            }
            for seed in 0..12 {
                let drawn = item(&mut Rng::new(seed), kind, &place(&earlier, &empty));
                let scene = scene(list, drawn);
                if let Err(e) = Document::from_value(scene.clone()) {
                    panic!("{list} {} (seed {seed}): {e}\n{scene}", kind.name);
                }
            }
        }
    }
}

#[test]
fn an_animator_moves_parts_in_depth_only_on_a_3d_layer() {
    use nakkash_format::item::ANIMATORS;
    let animator = &ANIMATORS[0];
    let depth = |drawn: &Value| {
        drawn.get("z").is_some()
            || drawn
                .get(key::ANIM)
                .is_some_and(|anim| anim.get("z").is_some())
    };
    let flat = Map::new();
    let mut three_d = Map::new();
    three_d.insert(key::THREE_D.to_owned(), json!(true));
    let (mut on_flat, mut on_3d) = (0, 0);
    for seed in 0..400 {
        on_flat += usize::from(depth(&item(
            &mut Rng::new(seed),
            animator,
            &place(&[], &flat),
        )));
        on_3d += usize::from(depth(&item(
            &mut Rng::new(seed),
            animator,
            &place(&[], &three_d),
        )));
    }
    // A flat layer has no depth to move them in (D114); a 3D layer does.
    assert_eq!(on_flat, 0);
    assert!(on_3d > 0);
}

#[test]
fn a_kind_that_reads_another_layer_names_one_and_waits_for_one() {
    let blur = ITEM_LISTS[1]
        .1
        .iter()
        .find(|k| k.name == "displacement-map")
        .unwrap();
    let earlier = vec!["a".to_owned()];
    let empty = Map::new();
    let drawn = item(&mut Rng::new(0), blur, &place(&earlier, &empty));
    assert_eq!(drawn[blur.input.unwrap().key], json!("a"));
    // With no layer before it, no kind that reads one is drawn.
    for seed in 0..40 {
        for drawn in of(&mut Rng::new(seed), ITEM_LISTS[1].1, &place(&[], &empty)) {
            let kind = ITEM_LISTS[1]
                .1
                .iter()
                .find(|k| drawn.get(k.name).is_some())
                .unwrap();
            assert!(kind.input.is_none(), "{}", kind.name);
        }
    }
}

#[test]
fn every_role_of_the_tables_has_its_place_in_a_list() {
    fn roles(kinds: &'static [ItemKind], out: &mut Vec<Role>) {
        for kind in kinds {
            out.push(kind.role);
            if let Some(inner) = kind.items().filter(|inner| !std::ptr::eq(*inner, kinds)) {
                roles(inner, out);
            }
        }
    }
    let mut all = Vec::new();
    for (_, kinds) in ITEM_LISTS {
        roles(kinds, &mut all);
    }
    for role in all {
        assert!(ROLES.iter().any(|(r, _, _)| *r == role), "{role:?}");
    }
}

#[test]
fn a_shape_list_reads_outlines_then_paints_and_groups_nest_no_deeper_than_their_limit() {
    let shapes = ITEM_LISTS[0].1;
    let role_of = |item: &Value| {
        shapes
            .iter()
            .find(|k| item.get(k.name).is_some())
            .unwrap()
            .role
    };
    let empty = Map::new();
    let depth = |items: &[Value]| -> usize {
        fn deepest(items: &[Value]) -> usize {
            items
                .iter()
                .filter_map(|i| i["group"].as_array())
                .map(|g| 1 + deepest(g))
                .max()
                .unwrap_or(0)
        }
        deepest(items)
    };
    for seed in 0..60 {
        let items = list(&mut Rng::new(seed), key::SHAPES, &place(&[], &empty)).unwrap();
        let ranks: Vec<usize> = items
            .iter()
            .map(|item| {
                ROLES
                    .iter()
                    .position(|(r, _, _)| *r == role_of(item))
                    .unwrap()
            })
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{items:?}");
        assert!(depth(&items) <= DEPTH, "{items:?}");
    }
}
