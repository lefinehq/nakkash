//! Unit tests for `src/prproj/layers/cut.rs`: a crop as wipes from its
//! sides, and masks with what of them is left out.

use pretty_assertions::assert_eq;

use super::*;
use crate::format::Note;
use crate::layered::groups;
use crate::model::{ItemKind, Layer};
use crate::prproj::layers::layered;
use crate::prproj::test_support::{File, Settings, element};

/// The layer of a clip with `components`, and the notes.
fn one(mut file: File, components: Vec<u32>) -> (Layer, Vec<Note>) {
    let source = file.media("a.mov", [200, 100], 10.0);
    let clip = file.clip(
        "a",
        source,
        [0.0, 1.0],
        Settings {
            components,
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let (project, notes) = layered(&file.read());
    let layer = project
        .items
        .into_iter()
        .find_map(|item| match item.kind {
            ItemKind::Composition(composition) if item.name == "Main" => {
                composition.layers.into_iter().next()
            }
            _ => None,
        })
        .expect("a layer");
    (layer, notes)
}

/// What `layer` has in its group `name`.
fn inside<'l>(layer: &'l Layer, name: &str) -> Vec<&'l Group> {
    let group = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(group) if group.match_name == name => Some(group),
            _ => None,
        });
    group
        .into_iter()
        .flat_map(|group| &group.children)
        .filter_map(|child| match child {
            Child::Group(group) => Some(group),
            Child::Property(_) => None,
        })
        .collect()
}

fn number(group: &Group, name: &str) -> f64 {
    group
        .children
        .iter()
        .find_map(|child| match child {
            Child::Property(property) if property.match_name == name => match property.value {
                Stream::Static(Value::Number(n)) => Some(n),
                _ => None,
            },
            _ => None,
        })
        .expect("a number")
}

#[test]
fn a_crop_wipes_from_each_side_it_takes_something_off() {
    let mut file = File::default();
    let params = [
        file.still(1, 2, "10"),
        file.still(2, 2, "0"),
        file.still(3, 2, "0"),
        file.still(4, 2, "25"),
        file.still(5, 4, "false"),
        file.still(6, 2, "0"),
    ];
    let crop = file.component("EX.ADBE AECrop", &params);
    let (layer, notes) = one(file, vec![crop]);
    let wipes: Vec<_> = inside(&layer, groups::EFFECTS)
        .into_iter()
        .map(|wipe| {
            assert_eq!(wipe.match_name, "ADBE Linear Wipe");
            (
                number(wipe, "ADBE Linear Wipe-0001"),
                number(wipe, "ADBE Linear Wipe-0002"),
            )
        })
        .collect();
    assert_eq!(wipes, [(10.0, 90.0), (25.0, 0.0)]);
    assert!(notes.is_empty(), "{notes:?}");
}

/// A mask of one corner, its value for the parameters `more`.
fn mask(file: &mut File, name: &str, outline: u32, more: &[u32]) -> u32 {
    let mut blob = b"kcin\x01\0\0\0\x01\0\0\0".to_vec();
    blob.resize(blob.len() + 28, 0);
    let outline = file.blob(outline, &blob);
    file.component(name, &[&[outline], more].concat())
}

#[test]
fn a_mask_keeps_its_softness_reach_and_side() {
    let mut file = File::default();
    let more = [
        file.still(7, 2, "20"),
        file.still(8, 2, "50"),
        file.still(9, 2, "4"),
        file.still(10, 4, "true"),
    ];
    let mask = mask(&mut file, "EX.ADBE AEMask", 6, &more);
    let opacity = file.component_with("EX.ADBE Opacity", &[], "", &[mask]);
    let (layer, notes) = one(file, vec![opacity]);
    let masks = inside(&layer, groups::MASKS);
    let [mask] = masks.as_slice() else {
        panic!("one mask");
    };
    assert!(mask.mask.expect("its settings").inverted);
    assert_eq!(number(mask, "ADBE Mask Opacity"), 0.5);
    assert_eq!(number(mask, "ADBE Mask Offset"), 4.0);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_mask_that_does_more_says_so() {
    let mut file = File::default();
    let more = [
        file.still(26, 2, "50"),
        file.still(21, 7, "1"),
        file.still(22, 7, "1"),
    ];
    let newer = mask(&mut file, "EX.ADBE AEMask2", 7, &more);
    let unknown = file.component("EX.ADBE AEMask9", &[]);
    let opacity = file.component_with("EX.ADBE Opacity", &[], "", &[newer, unknown]);
    let (_, notes) = one(file, vec![opacity]);
    let what: Vec<_> = notes.iter().map(|note| note.what.as_str()).collect();
    assert_eq!(
        what,
        [
            "a mask turned or scaled as a whole (its outline as drawn)",
            "how a mask combines with those above it (added to them)",
            "a mask drawn as a picture (its outline in its place)",
            "a mask the reader does not know (left out)",
        ]
    );
}

/// The layers of the composition `layer` shows, among `project`'s.
fn within<'p>(project: &'p crate::model::Project, layer: &Layer) -> &'p [Layer] {
    project
        .items
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Composition(made) if Some(item.id) == layer.source => Some(&made.layers[..]),
            _ => None,
        })
        .expect("a composition")
}

#[test]
fn an_effect_with_a_mask_adjusts_the_clip_so_far_within_it() {
    let mut file = File::default();
    let outline = mask(&mut file, "EX.ADBE AEMask", 6, &[]);
    let below = file.component("EX.ADBE Tint", &[]);
    let within_mask = file.component_with("EX.ADBE Invert", &[], "", &[outline]);
    let above = file.component("EX.ADBE Posterize", &[]);
    let source = file.media("a.mov", [200, 100], 10.0);
    let clip = file.clip(
        "a",
        source,
        [1.0, 3.0],
        Settings {
            components: vec![above, within_mask, below],
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let (project, notes) = layered(&file.read());
    assert!(notes.is_empty(), "{notes:?}");
    let main = project
        .items
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Composition(made) if item.name == "Main" => Some(&made.layers),
            _ => None,
        })
        .expect("the sequence");
    let names = |layer: &Layer| -> Vec<String> {
        let effects = inside(layer, groups::EFFECTS).into_iter();
        effects.map(|effect| effect.match_name.clone()).collect()
    };
    assert_eq!(names(&main[0]), ["ADBE Posterize"]);
    let [over, under] = within(&project, &main[0]) else {
        panic!("two layers");
    };
    assert!(over.switches.adjustment && !under.switches.adjustment);
    assert_eq!(names(over), ["ADBE Invert"]);
    assert_eq!(inside(over, groups::MASKS).len(), 1);
    assert_eq!(names(under), ["ADBE Tint"]);
    assert_eq!((over.in_point, over.out_point), (1.0, 3.0));
}

/// The layers of an adjustment clip at `opacity` per cent whose chain,
/// from the last to apply, is `effects`, each with a mask of its own or
/// not, as their effects and how many masks they have; and the notes.
fn adjusted(opacity: &str, effects: &[(&str, bool)]) -> (Vec<(Vec<String>, usize)>, Vec<String>) {
    let mut file = File::default();
    let shown = file.still(1, 2, opacity);
    let mut components = vec![file.component("EX.ADBE Opacity", &[shown])];
    for (name, masked) in effects {
        let masks: Vec<u32> = masked
            .then(|| mask(&mut file, "EX.ADBE AEMask", 6, &[]))
            .into_iter()
            .collect();
        components.push(file.component_with(name, &[], "", &masks));
    }
    let source = file.media("a.mov", [200, 100], 10.0);
    let clip = file.clip(
        "a",
        source,
        [0.0, 1.0],
        Settings {
            picture: element("AdjustmentLayer", "true"),
            components,
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let (project, notes) = layered(&file.read());
    let made = project.items.iter().find_map(|item| match &item.kind {
        ItemKind::Composition(made) if item.name == "Main" => Some(&made.layers),
        _ => None,
    });
    let layers = made.expect("the sequence").iter().map(|layer| {
        assert!(layer.switches.adjustment);
        let effects = inside(layer, groups::EFFECTS).into_iter();
        (
            effects.map(|effect| effect.match_name.clone()).collect(),
            inside(layer, groups::MASKS).len(),
        )
    });
    let layers = layers.collect();
    (layers, notes.into_iter().map(|note| note.what).collect())
}

fn adjusting(effects: &[&str], masks: usize) -> (Vec<String>, usize) {
    (
        effects.iter().map(|name| (*name).to_owned()).collect(),
        masks,
    )
}

#[test]
fn the_masks_of_the_only_effect_of_an_adjustment_clip_are_the_clip_s() {
    let (layers, notes) = adjusted("50", &[("EX.ADBE Invert", true)]);
    assert_eq!(layers, [adjusting(&["ADBE Invert"], 1)]);
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn an_adjustment_clip_is_a_layer_for_each_reach_of_its_effects() {
    let chain = [
        ("EX.ADBE Posterize", false),
        ("EX.ADBE Invert", true),
        ("EX.ADBE Tint", false),
        ("EX.ADBE Noise", false),
    ];
    let (layers, notes) = adjusted("100", &chain);
    assert_eq!(
        layers,
        [
            adjusting(&["ADBE Posterize"], 0),
            adjusting(&["ADBE Invert"], 1),
            adjusting(&["ADBE Noise", "ADBE Tint"], 0),
        ]
    );
    assert_eq!(notes, Vec::<String>::new());
    // Nothing is left for a layer over the masked one.
    let (layers, _) = adjusted("100", &chain[1..]);
    assert_eq!(layers.len(), 2);
}

#[test]
fn a_mask_on_one_effect_of_an_adjustment_clip_shown_in_part_is_noted() {
    let chain = [("EX.ADBE Posterize", false), ("EX.ADBE Invert", true)];
    let (layers, notes) = adjusted("50", &chain);
    assert_eq!(layers, [adjusting(&["ADBE Invert", "ADBE Posterize"], 0)]);
    assert_eq!(
        notes,
        [
            "a mask on one of several effects of an adjustment clip that fades, blends or is cut \
             (the effect applies everywhere)"
        ]
    );
}
