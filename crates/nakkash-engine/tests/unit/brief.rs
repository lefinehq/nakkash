//! Unit tests for `src/brief.rs`: what each colour slot is said to paint.

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

/// A finish's colour is named by its kind ([D99]), as an effect's is: an
/// overlay's slot paints `overlay`, a shadow's `shadow`, the same word a
/// drop shadow effect's gets.
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
#[test]
fn a_finish_colour_paints_its_kind() {
    let raw = json!({"nakkash":1,"dur":"1s",
        "slots":{"accent":"#FFFFFF","ink":"#000000","glow":"#E63946"},
        "layers":[
            {"id":"t","text":"Sale","fill":"$ink",
             "finish":[{"overlay":"$accent"},{"shadow":5,"color":"$ink"}]},
            {"id":"p","rect":"10x10","fx":[{"drop-shadow":5,"color":"$glow"}]}]});
    let uses = colour_uses(&raw);
    assert_eq!(uses["accent"], ["overlay"]);
    assert_eq!(uses["ink"], ["text", "shadow"]);
    assert_eq!(uses["glow"], ["shadow"]);
}
