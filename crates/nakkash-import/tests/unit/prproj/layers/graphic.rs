//! Unit tests for `src/prproj/layers/graphic.rs`: which texts and shapes
//! are over which, what groups and masks do to them, and shadows.

use pretty_assertions::assert_eq;

use super::*;
use crate::format::Note;
use crate::model::Project;
use crate::prproj::layers::layered;
use crate::prproj::test_support::{File, PAINTS, Settings, corners, element, link, spelled};

/// A shape called `name` with the paints `paints`, numbered `id`.
fn shape_of(file: &mut File, name: &str, id: u32, paints: &str, masks: &[u32]) -> u32 {
    let outline = file.blob(1, &corners(&[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0]], true));
    let paints = file.blob(2, &spelled(paints));
    file.component_with(
        "EX.ADBE Shape",
        &[outline, paints],
        &(element("InstanceName", name) + &element("ID", id.to_string())),
        masks,
    )
}

fn group_of(file: &mut File, name: &str, id: u32, params: &[u32]) -> u32 {
    file.component_with(
        "EX.ADBE Graphic SubGroup",
        params,
        &(element("InstanceName", name) + &element("ID", id.to_string())),
        &[],
    )
}

/// A graphic clip `Graphic` of `components`, each of `pins` a child and its
/// group.
fn graphic(mut file: File, components: &[u32], pins: &[(u32, u32)]) -> (Project, Vec<Note>) {
    let pins: String = pins
        .iter()
        .map(|(child, parent)| {
            let pin = file.add(
                "PinVectorItem",
                element("ChildPinID", child.to_string())
                    + &element("ParentPinID", parent.to_string()),
            );
            link("PinVectorItem", pin)
        })
        .collect();
    let map = file.add("ComponentGroupMap", element("PinVector", pins));
    let source = file.graphic([200, 100]);
    let clip = file.clip(
        "Graphic",
        source,
        [0.0, 2.0],
        Settings {
            components: components.to_vec(),
            chain: link("ComponentGroupMap", map),
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    layered(&file.read())
}

/// The layers of the last composition called `name`, each with whether it
/// shows, its matte, and the name of its parent.
fn layers<'p>(project: &'p Project, name: &str) -> Vec<(&'p str, bool, TrackMatte, &'p str)> {
    let composition = project
        .items
        .iter()
        .rev()
        .find_map(|item| match &item.kind {
            ItemKind::Composition(composition) if item.name == name => Some(composition),
            _ => None,
        })
        .expect("a composition");
    let named = |id: u32| {
        composition
            .layers
            .iter()
            .find(|layer| layer.id == id)
            .map_or("?", |layer| layer.name.as_str())
    };
    composition
        .layers
        .iter()
        .map(|layer| {
            (
                layer.name.as_str(),
                layer.switches.enabled,
                layer.track_matte,
                layer.parent.map_or("", named),
            )
        })
        .collect()
}

#[test]
fn the_first_of_the_chain_is_on_top() {
    let mut file = File::default();
    let top = shape_of(&mut file, "top", 1, PAINTS, &[]);
    let low = shape_of(&mut file, "low", 2, PAINTS, &[]);
    let (project, notes) = graphic(file, &[top, low], &[]);
    let names: Vec<_> = layers(&project, "Graphic").iter().map(|l| l.0).collect();
    assert_eq!(names, ["top", "low"]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_group_that_is_moved_is_the_parent_of_its_parts() {
    let mut file = File::default();
    let position = file.still(1, 6, "0.75:0.5");
    let moved = group_of(&mut file, "moved", 1, &[position]);
    let still = group_of(&mut file, "still", 2, &[]);
    let a = shape_of(&mut file, "a", 3, PAINTS, &[]);
    let b = shape_of(&mut file, "b", 4, PAINTS, &[]);
    let (project, _) = graphic(file, &[moved, a, still, b], &[(3, 1), (4, 2)]);
    let read: Vec<_> = layers(&project, "Graphic")
        .iter()
        .map(|(name, _, _, parent)| (*name, *parent))
        .collect();
    assert_eq!(read, [("moved", ""), ("a", "moved"), ("b", "")]);
}

#[test]
fn a_shape_that_masks_cuts_what_is_below_it_in_its_group() {
    let mut file = File::default();
    let masking = PAINTS.replace("{\"mFillVisible\"", "{\"mIsMask\":true,\"mFillVisible\"");
    let group = group_of(&mut file, "cut", 1, &[]);
    let mask = shape_of(&mut file, "mask", 2, &masking, &[]);
    let inside = shape_of(&mut file, "inside", 3, PAINTS, &[]);
    let outside = shape_of(&mut file, "outside", 4, PAINTS, &[]);
    let (project, _) = graphic(file, &[group, mask, inside, outside], &[(2, 1), (3, 1)]);
    // Its last composition is the whole, with the group's cut over the rest.
    let whole = layers(&project, "Graphic");
    assert_eq!(whole.len(), 2);
    assert_eq!(whole[1].0, "outside");
    let mattes = project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Composition(composition) => Some(&composition.layers),
            _ => None,
        })
        .flatten()
        .filter(|layer| layer.track_matte == TrackMatte::Alpha)
        .count();
    assert_eq!(mattes, 1);
}

#[test]
fn an_effect_between_two_shapes_changes_the_lower_alone() {
    let mut file = File::default();
    let top = shape_of(&mut file, "top", 1, PAINTS, &[]);
    let invert = file.component("EX.ADBE Invert", &[]);
    let low = shape_of(&mut file, "low", 2, PAINTS, &[]);
    let (project, _) = graphic(file, &[top, invert, low], &[]);
    let names: Vec<_> = layers(&project, "Graphic").iter().map(|l| l.0).collect();
    assert_eq!(names, ["top", "Graphic"]);
}

#[test]
fn groups_that_hold_one_another_are_left_out_and_said() {
    let mut file = File::default();
    let a = group_of(&mut file, "a", 1, &[]);
    let b = group_of(&mut file, "b", 2, &[]);
    let shape = shape_of(&mut file, "shape", 3, PAINTS, &[]);
    let (project, notes) = graphic(file, &[a, b, shape], &[(1, 2), (2, 1), (3, 1)]);
    assert!(layers(&project, "Graphic").is_empty());
    let what: Vec<_> = notes.iter().map(|note| note.what.as_str()).collect();
    assert_eq!(what, ["groups inside themselves (left out)"]);
}

#[test]
fn groups_that_share_a_number_draw_their_parts_once() {
    // Two groups of each number, each in the one before: were each drawn
    // whole, the last would be drawn 2^24 times.
    let mut file = File::default();
    let mut components = Vec::new();
    let mut pins = Vec::new();
    for id in 1..=24 {
        components.push(group_of(&mut file, "g", id, &[]));
        components.push(group_of(&mut file, "g", id, &[]));
        if id > 1 {
            pins.push((id, id - 1));
        }
    }
    components.push(shape_of(&mut file, "shape", 25, PAINTS, &[]));
    pins.push((25, 24));
    let (project, _) = graphic(file, &components, &pins);
    assert_eq!(layers(&project, "Graphic").len(), 1);
}

#[test]
fn a_shadow_is_an_effect_whose_opacity_is_a_level() {
    let Child::Property(opacity) = &cast(&Shadow {
        color: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        },
        opacity: 100.0,
        angle: 135.0,
        distance: 7.0,
        size: 0.0,
        blur: 40.0,
    })
    .children[1] else {
        panic!("a property");
    };
    assert_eq!(opacity.match_name, "ADBE Drop Shadow-0002");
    let Stream::Static(Value::Number(level)) = opacity.value else {
        panic!("a number");
    };
    assert!((level - 255.0).abs() < 1e-9);
}
