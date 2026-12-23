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

#[test]
fn brief_infers_domain_neutral_structural_section_roles() {
    let raw = r##"{
        "nakkash": 1,
        "size": "320x180",
        "fps": 24,
        "dur": "96f",
        "bg": "#101218",
        "comps": {
            "a": { "size": "320x180", "dur": "24f", "layers": [{ "id": "r", "rect": "40x40", "fill": "#FFFFFF" }] },
            "b": { "size": "320x180", "dur": "24f", "layers": [{ "id": "r", "rect": "40x40", "fill": "#FFFFFF" }] },
            "c": { "size": "320x180", "dur": "24f", "layers": [{ "id": "r", "rect": "40x40", "fill": "#FFFFFF" }] },
            "d": { "size": "320x180", "dur": "24f", "layers": [{ "id": "r", "rect": "40x40", "fill": "#FFFFFF" }] }
        },
        "layers": [
            { "id": "part1", "comp": "a", "span": "0f-24f" },
            { "id": "bridge", "comp": "b", "span": "24f-48f", "offset": "24f" },
            { "id": "part2", "comp": "c", "span": "48f-72f", "offset": "48f" },
            { "id": "part3", "comp": "d", "span": "72f-96f", "offset": "72f" }
        ]
    }"##;
    let session: Session = raw.parse().unwrap();
    let b = brief(&session, "doc.json", None).unwrap();
    let roles: Vec<(&str, &str, bool)> = b
        .sections
        .iter()
        .map(|s| (s.id.as_str(), s.role.as_str(), s.inferred))
        .collect();
    assert_eq!(
        roles,
        vec![
            ("part1", "opening", true),
            ("bridge", "transition", true),
            ("part2", "body", true),
            ("part3", "closing", true),
        ]
    );

    // Explicit instance roles override inferred structural roles verbatim.
    let mut given = BTreeMap::new();
    given.insert("part2".to_owned(), "chapter".to_owned());
    let pinned = Pinned {
        template: "doc.json",
        hash: "sha256:00",
        look: None,
        sections: &given,
    };
    let b2 = brief(&session, "inst.json", Some(pinned)).unwrap();
    assert_eq!(b2.sections[2].role, "chapter");
    assert!(!b2.sections[2].inferred);
}
