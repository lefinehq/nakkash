use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{Pointer, Step};

fn scene() -> Value {
    json!({"b": 1, "layers": [{"id": "a"}, {"id": "b", "fx": [{"glow": 3}]}, {"id": "c"}], "a/~": 2})
}

#[test]
fn gets_by_keys_and_indices() {
    let p = Pointer::root().key("layers").index(1).key("fx").index(0);
    assert_eq!(p.get(&scene()), Some(&json!({"glow": 3})));
    assert_eq!(Pointer::root().key("layers").index(9).get(&scene()), None);
    assert_eq!(Pointer::root().index(0).get(&scene()), None);
}

#[test]
fn removes_keeping_the_order_of_the_rest() {
    let mut value = scene();
    assert_eq!(Pointer::root().key("b").remove(&mut value), Some(json!(1)));
    let keys: Vec<&String> = value.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["layers", "a/~"]);
    assert_eq!(
        Pointer::root().key("layers").index(0).remove(&mut value),
        Some(json!({"id": "a"}))
    );
    assert_eq!(
        value["layers"],
        json!([{"id": "b", "fx": [{"glow": 3}]}, {"id": "c"}])
    );
}

#[test]
fn removing_what_is_not_there_changes_nothing() {
    let mut value = scene();
    assert_eq!(
        Pointer::root().key("layers").index(3).remove(&mut value),
        None
    );
    assert_eq!(Pointer::root().key("nope").remove(&mut value), None);
    assert_eq!(Pointer::root().remove(&mut value), None);
    assert_eq!(value, scene());
}

#[test]
fn removals_from_the_greatest_pointer_down_keep_their_places() {
    let mut value = scene();
    let mut pointers = [
        Pointer::root().key("layers").index(0),
        Pointer::root().key("layers").index(2),
    ];
    pointers.sort();
    for p in pointers.iter().rev() {
        p.remove(&mut value);
    }
    assert_eq!(value["layers"], json!([{"id": "b", "fx": [{"glow": 3}]}]));
}

#[test]
fn replaces_in_place() {
    let mut value = scene();
    let p = Pointer::root().key("layers").index(2).key("id");
    assert_eq!(p.replace(&mut value, json!("z")), Some(json!("c")));
    assert_eq!(value["layers"][2]["id"], json!("z"));
    assert_eq!(
        Pointer::root()
            .key("x")
            .key("y")
            .replace(&mut value, json!(0)),
        None
    );
}

#[test]
fn containment_and_display() {
    let layer = Pointer::root().key("layers").index(1);
    let fx = layer.key("fx").index(0);
    assert!(layer.contains(&fx));
    assert!(!fx.contains(&layer));
    assert_eq!(fx.to_string(), "/layers/1/fx/0");
    assert_eq!(Pointer::root().key("a/~").to_string(), "/a~1~0");
    assert_eq!(
        fx.split_last().map(|(p, s)| (p, s.clone())),
        Some((layer.key("fx"), Step::Index(0)))
    );
}

#[test]
fn indices_order_by_number() {
    let at = |i| Pointer::root().key("layers").index(i);
    assert!(at(10) > at(9));
    assert!(at(2).key("fx") > at(2));
}
