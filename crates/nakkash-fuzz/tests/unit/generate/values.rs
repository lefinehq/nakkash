use nakkash_format::ValueType;
use nakkash_format::item::ItemKind;
use nakkash_format::property::{LAYER, PropertySpec};
use proptest::prelude::*;
use serde_json::{Value, json};

use super::{colour, draw, json, polygon, value};
use crate::generate::rng::Rng;
use crate::tree::ITEM_LISTS;

/// Every property of the layer registry and of every item kind, nested
/// kinds included.
fn specs() -> Vec<&'static PropertySpec> {
    fn kinds(list: &'static [ItemKind], out: &mut Vec<&'static PropertySpec>) {
        for kind in list {
            out.extend(kind.registry.rows);
            if let Some(inner) = kind.items()
                && !std::ptr::eq(inner, list)
            {
                kinds(inner, out);
            }
        }
    }
    let mut out: Vec<&'static PropertySpec> = LAYER.rows.iter().collect();
    for (_, list) in ITEM_LISTS {
        kinds(list, &mut out);
    }
    out
}

fn spec(name: &str) -> &'static PropertySpec {
    LAYER.rows.iter().find(|spec| spec.name == name).unwrap()
}

proptest! {
    #[test]
    fn every_number_lies_in_its_range(seed in any::<u64>()) {
        let mut rng = Rng::new(seed);
        for spec in specs().into_iter().filter(|s| s.ty == ValueType::Number) {
            let n = draw(&mut rng, spec);
            let (lo, hi) = spec.range.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
            prop_assert!(n.is_finite() && (lo..=hi).contains(&n), "{} drew {n}", spec.name);
        }
    }
}

#[test]
fn a_range_s_ends_are_drawn() {
    let mut rng = Rng::new(3);
    let drawn: Vec<f64> = (0..400).map(|_| draw(&mut rng, spec("opacity"))).collect();
    assert!(drawn.contains(&0.0) && drawn.contains(&1.0));
    assert!(drawn.iter().any(|n| *n > 0.05 && *n < 0.95));
}

#[test]
fn an_open_side_is_drawn_near_and_far_on_both_sides_of_the_rest() {
    let mut rng = Rng::new(5);
    let drawn: Vec<f64> = (0..400).map(|_| draw(&mut rng, spec("rotate"))).collect();
    assert!(drawn.iter().any(|n| n.abs() > 0.0 && n.abs() < 1.0));
    // A hundred at most from the rest, on either side.
    assert!(drawn.iter().any(|n| *n > 50.0));
    assert!(drawn.iter().any(|n| *n < -50.0));
    assert!(drawn.iter().all(|n| n.abs() <= 100.0));
}

#[test]
fn a_place_is_drawn_on_the_canvas() {
    let mut rng = Rng::new(9);
    for _ in 0..50 {
        let point = value(&mut rng, spec("position"), (100.0, 50.0));
        let [x, y] = [point[0].as_f64().unwrap(), point[1].as_f64().unwrap()];
        assert!(
            (0.0..=100.0).contains(&x) && (0.0..=50.0).contains(&y),
            "{point}"
        );
    }
}

#[test]
fn a_colour_is_six_hex_digits() {
    let mut rng = Rng::new(1);
    for _ in 0..50 {
        let Value::String(text) = colour(&mut rng) else {
            panic!()
        };
        assert_eq!(text.len(), 7);
        assert!(text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit()));
    }
}

#[test]
fn a_polygon_has_its_corners_and_closes() {
    let path = polygon(&mut Rng::new(2), (10.0, 10.0), 4);
    assert!(path.starts_with('M') && path.ends_with(" Z"), "{path}");
    assert_eq!(path.matches(" L").count(), 3, "{path}");
}

#[test]
fn whole_numbers_are_written_as_integers() {
    assert_eq!(json(3.0), json!(3));
    assert_eq!(json(-0.5), json!(-0.5));
    assert!(json(2.0).is_i64());
}
