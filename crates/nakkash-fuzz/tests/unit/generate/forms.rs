use nakkash_format::text::STYLE_KEYS;
use nakkash_format::{
    COMP_KEYS, COMP_REQUIRED, CONTENT_KEYS, LAYER_KEYS, ONLY_ON, SCENE_KEYS, SCENE_REQUIRED,
};
use pretty_assertions::assert_eq;

use super::{COMP, Form, LAYER, Row, SCENE, STYLE, Use, row};
use crate::tree::ITEM_LISTS;

fn keys(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.key).collect()
}

#[test]
fn each_table_has_one_row_per_key_of_the_format_in_its_order() {
    assert_eq!(keys(&SCENE), SCENE_KEYS);
    assert_eq!(keys(&COMP), COMP_KEYS);
    assert_eq!(keys(&LAYER), LAYER_KEYS);
    let styles: Vec<&str> = STYLE_KEYS.iter().map(|key| key.name).collect();
    assert_eq!(keys(&STYLE), styles);
}

#[test]
fn every_content_is_drawn_or_left_out_with_its_reason_and_nothing_else_is_a_content() {
    for content in CONTENT_KEYS {
        let row = row(&LAYER, content).unwrap();
        match row.use_ {
            Use::Content(_) => {}
            Use::Left(why) => assert!(!why.is_empty(), "{content}"),
            Use::Draw(..) => panic!("`{content}` is a content but drawn as an optional key"),
        }
    }
    for row in &LAYER {
        if matches!(row.use_, Use::Content(_)) {
            assert!(
                CONTENT_KEYS.contains(&row.key),
                "`{}` is drawn as a content",
                row.key
            );
        }
    }
}

#[test]
fn a_required_key_is_always_drawn() {
    for (table, required) in [
        (&SCENE[..], &SCENE_REQUIRED[..]),
        (&COMP[..], &COMP_REQUIRED[..]),
    ] {
        for key in required {
            assert!(
                matches!(row(table, key).unwrap().use_, Use::Draw(..)),
                "`{key}` is required but not drawn"
            );
        }
    }
}

#[test]
fn the_keys_that_hold_items_are_the_tree_s_item_lists() {
    let items: Vec<&str> = LAYER
        .iter()
        .filter(|row| {
            matches!(
                row.use_,
                Use::Draw(Form::Items, _) | Use::Content(Form::Items)
            )
        })
        .map(|row| row.key)
        .collect();
    let lists: Vec<&str> = ITEM_LISTS.iter().map(|(key, _)| *key).collect();
    let mut sorted = lists.clone();
    sorted.sort_unstable();
    let mut drawn = items.clone();
    drawn.sort_unstable();
    assert_eq!(drawn, sorted);
}

#[test]
fn a_reason_is_given_for_every_key_left_out_and_chances_are_chances() {
    for row in SCENE.iter().chain(&COMP).chain(&LAYER).chain(&STYLE) {
        match row.use_ {
            Use::Left(why) => assert!(why.len() > 10, "`{}`", row.key),
            Use::Draw(_, chance) => assert!((0.0..=1.0).contains(&chance), "`{}`", row.key),
            Use::Content(_) => {}
        }
    }
}

#[test]
fn constraints_name_keys_and_contents_of_the_format() {
    for row in &LAYER {
        for key in row.needs.iter().chain(row.apart) {
            let property = nakkash_format::property::Prop::named(key).is_some();
            assert!(
                LAYER_KEYS.contains(key) || property,
                "`{}` names `{key}`",
                row.key
            );
        }
        for content in row.not_on {
            assert!(
                CONTENT_KEYS.contains(content),
                "`{}` names `{content}`",
                row.key
            );
        }
    }
    // A constraint ONLY_ON already makes is not made again.
    for only in ONLY_ON {
        assert!(
            row(&LAYER, only.key).unwrap().not_on.is_empty(),
            "{}",
            only.key
        );
    }
}

#[test]
fn every_choice_has_names() {
    for row in LAYER.iter().chain(&STYLE) {
        if let Use::Draw(Form::Choice(names), _) = row.use_ {
            assert!(!names().is_empty(), "`{}`", row.key);
        }
    }
    assert!(!super::matte_modes().is_empty());
}
