//! A hand-written animation with one of most things, for the tests.

use serde_json::{Value as Json, json};

/// A still value.
fn still(value: Json) -> Json {
    json!({"a": 0, "k": value})
}

/// An animation of 200 by 100 px and 60 frames, of `layers`.
pub(crate) fn of(layers: Json) -> Json {
    json!({
        "v": "5.7.4", "nm": "Card", "fr": 30, "ip": 0, "op": 60, "w": 200, "h": 100,
        "layers": layers,
    })
}

/// An animation with shapes, a matte, masks, a text with its outlines, a
/// picture inside it, a composition, effects, an expression and a slot.
pub(crate) fn full() -> Json {
    let moves = json!({"a": 1, "k": [
        {"t": 0, "s": [0, 0], "to": [10, 20], "ti": [-10, 20],
         "o": {"x": 0.3, "y": 0}, "i": {"x": 0.6, "y": 1}},
        {"t": 30, "s": [100, 0], "h": 1},
        {"t": 45, "s": [50, 50]},
    ]});
    let square = json!({"c": true, "v": [[0, 0], [10, 0], [10, 10]],
        "i": [[0, 0], [0, 0], [0, 0]], "o": [[0, 0], [0, 0], [0, 0]]});
    let outline = json!({"ty": "sh", "ks": still(square.clone())});
    let mut file = of(json!([
        {"ty": 4, "nm": "Cut", "ind": 1, "td": 1, "ip": 0, "op": 60, "st": 0, "ks": {}, "shapes": [
            {"ty": "el", "p": still(json!([50, 50])), "s": still(json!([40, 40]))},
            {"ty": "fl", "c": still(json!([1, 1, 1])), "o": still(json!(100))},
        ]},
        {"ty": 4, "nm": "Drawn", "ind": 2, "tt": 1, "parent": 3, "ip": 0, "op": 60, "st": 0,
         "ks": {"p": moves, "s": still(json!([50, 50])), "o": still(json!(80))},
         "masksProperties": [{"mode": "a", "nm": "Mask 1", "inv": false, "o": still(json!(100)),
            "x": still(json!(0)), "pt": still(square.clone())}],
         "ef": [
            {"ty": 25, "nm": "Shadow", "mn": "ADBE Drop Shadow", "en": 1, "ef": [
                {"ty": 2, "nm": "Color", "v": still(json!([0, 0, 0, 1]))},
                {"ty": 0, "nm": "Opacity", "v": still(json!(127))},
                {"ty": 1, "nm": "Direction", "v": still(json!(90))},
                {"ty": 0, "nm": "Distance", "v": still(json!(5))},
                {"ty": 0, "nm": "Softness", "v": still(json!(8))},
                {"ty": 7, "nm": "Only", "v": still(json!(0))},
            ]},
            {"ty": 5, "nm": "Bulge", "mn": "ADBE Bulge", "en": 1, "ef": []},
         ],
         "shapes": [{"ty": "gr", "nm": "Both", "it": [
            outline,
            {"ty": "rc", "p": still(json!([0, 0])), "s": still(json!([20, 10])), "r": still(json!(2))},
            {"ty": "tm", "s": still(json!(0)), "e": still(json!(50)), "o": still(json!(0)), "m": 1},
            {"ty": "st", "c": {"sid": "ink"}, "o": still(json!(100)), "w": still(json!(3)),
             "d": [{"n": "d", "v": still(json!(4))}, {"n": "g", "v": still(json!(2))}]},
            {"ty": "gf", "t": 1, "s": still(json!([0, 0])), "e": still(json!([10, 0])), "o": still(json!(100)),
             "g": {"p": 2, "k": still(json!([0, 1, 0, 0, 1, 0, 0, 1, 0, 1, 1, 0.5]))}},
            {"ty": "tr", "p": still(json!([5, 5])), "r": still(json!(30))},
         ]}]},
        {"ty": 3, "nm": "Carrier", "ind": 3, "ip": 0, "op": 60, "st": 0,
         "ks": {"r": {"a": 0, "k": 0, "x": "var $bm_rt;\n$bm_rt = $bm_mul(time, 90);"}}},
        {"ty": 5, "nm": "Title", "ind": 4, "ip": 0, "op": 60, "st": 0, "ks": {}, "t": {
            "d": {"k": [{"t": 0, "s": {"t": "aa\ra", "f": "Own-Bold", "s": 20, "lh": 24, "fc": [0, 0, 0]}}]},
            "p": {}, "m": {"g": 1}, "a": [{"nm": "In", "a": {"o": still(json!(0))},
                "s": {"t": 0, "b": 1, "r": 1, "sh": 1, "s": still(json!(0)), "e": still(json!(50))}}]}},
        {"ty": 0, "nm": "Inner", "ind": 5, "refId": "inner", "w": 80, "h": 60,
         "ip": 10, "op": 50, "st": 10, "sr": 2, "ks": {}},
        {"ty": 2, "nm": "Photo", "ind": 6, "refId": "photo", "ip": 0, "op": 60, "st": 0, "ks": {}},
        {"ty": 1, "nm": "Paper", "ind": 7, "sw": 200, "sh": 100, "sc": "#ffcc00",
         "ip": 0, "op": 60, "st": 0, "ks": {}},
    ]));
    file["assets"] = json!([
        {"id": "inner", "layers": [
            {"ty": 1, "nm": "Fill", "sw": 80, "sh": 60, "sc": "#0000ff", "ip": 0, "op": 900, "st": 0, "ks": {}},
        ]},
        {"id": "photo", "w": 4, "h": 4, "e": 1, "u": "", "p": "data:image/png;base64,iVBORw0KGgo="},
    ]);
    file["fonts"] = json!({"list": [
        {"fName": "Own-Bold", "fFamily": "Own", "fStyle": "Bold", "ascent": 70},
    ]});
    file["chars"] = json!([
        {"ch": "a", "fFamily": "Own", "style": "Bold", "size": 20, "w": 50, "data": {"shapes": [
            {"ty": "gr", "it": [{"ty": "sh", "ks": still(square)}]},
        ]}},
    ]);
    file["markers"] = json!([{"tm": 15, "cm": "Middle", "dr": 0}]);
    file["slots"] = json!({"ink": {"p": still(json!([1, 0, 0]))}});
    file
}
