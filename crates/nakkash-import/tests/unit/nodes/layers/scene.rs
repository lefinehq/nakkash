//! Unit tests for `src/nodes/layers/scene.rs`: scenes in space.

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks};

/// How many px a unit of the file is in a picture 100 px high whose camera
/// is the usual one.
const UNIT: f64 = 60.355_339_059_327_38;

/// The scene of `tools`, whose `root` is pictured with its lights on.
fn scene(root: &str, tools: &str) -> Lowered {
    lowered(&format!(
        "{tools} Out = Renderer3D {{ Inputs = {{ SceneInput = Input {{ SourceOp = \"{root}\" }},
             RendererType = Input {{ Value = FuID {{ \"RendererOpenGL\" }} }},
             [\"RendererOpenGL.LightingEnabled\"] = Input {{ Value = 1 }} }} }},"
    ))
}

/// Letters a unit large, with `inputs` besides.
fn letters(name: &str, inputs: &str) -> String {
    format!(
        "{name} = Text3D {{ Inputs = {{ StyledText = Input {{ Value = \"Hello\" }},
             Size = Input {{ Value = 1 }}, {inputs} }} }}, "
    )
}

fn is(name: &str, value: f64) -> String {
    format!("[\"{name}\"] = Input {{ Value = {value} }}, ")
}

/// The numbers the property `name` has anywhere in `layer`, at the start.
fn numbers(layer: &Layer, name: &str) -> Option<Vec<f64>> {
    fn find(group: &Group, name: &str) -> Option<Vec<f64>> {
        group.children.iter().find_map(|child| match child {
            Child::Group(group) => find(group, name),
            Child::Property(property) if property.match_name == name => {
                Some(property.value.value_at(0.0).numbers()?.to_vec())
            }
            _ => None,
        })
    }
    find(&layer.properties, name)
}

fn number_of(layer: &Layer, name: &str) -> Option<f64> {
    numbers(layer, name).map(|numbers| numbers[0])
}

/// The layers of the scene `made` holds: those of the composition with a
/// camera.
fn top(made: &Lowered) -> &[Layer] {
    let camera = |layer: &Layer| layer.kind == LayerKind::Camera;
    let mut all = stacks(made).into_iter();
    let found = all.find(|(_, stack)| stack.layers.iter().any(camera));
    &found.expect("a scene").1.layers
}

/// The one layer of `kind` that is no null.
fn only(made: &Lowered, kind: LayerKind) -> &Layer {
    let mut found = top(made)
        .iter()
        .filter(|layer| layer.kind == kind && !layer.switches.null);
    let first = found.next().expect("a layer of that kind");
    assert!(found.next().is_none(), "another");
    first
}

fn near(ours: f64, theirs: f64) {
    assert!((ours - theirs).abs() < 1e-6, "{ours}, not {theirs}");
}

#[test]
fn the_eye_that_is_not_said_stands_two_units_before_the_middle() {
    let made = scene("T", &letters("T", ""));
    let eye = only(&made, LayerKind::Camera);
    near(number_of(eye, "ADBE Camera Zoom").unwrap(), 2.0 * UNIT);
    let place = numbers(eye, "ADBE Position").unwrap();
    near(place[2], -2.0 * UNIT);
    assert_eq!(place[..2], [100.0, 50.0]);
    // What is nearer than a twentieth of a unit is cut.
    near(number_of(eye, own_camera::NEAR).unwrap(), 0.05 * UNIT);
    assert_eq!(number_of(eye, own_camera::CLEAR), None);
}

#[test]
fn letters_without_a_light_are_black() {
    let made = scene("T", &letters("T", ""));
    let light = only(&made, LayerKind::Light);
    assert_eq!(light.light_type, Some(LightType::Ambient));
    assert_eq!(number_of(light, "ADBE Light Intensity"), Some(0.0));
}

#[test]
fn letters_come_towards_the_eye_from_their_plane() {
    let deep = is("ExtrusionDepth", 0.2) + &is("BevelDepth", 0.03) + &is("BevelWidth", 0.01);
    let made = scene("T", &letters("T", &deep));
    let text = only(&made, LayerKind::Text);
    // Its back is bevelled too, behind the plane.
    near(number_of(text, own_solid::EXTRUDE).unwrap(), 0.26 * UNIT);
    near(
        number_of(text, own_solid::BEVEL_DEPTH).unwrap(),
        0.03 * UNIT,
    );
    near(number_of(text, own_solid::BEVEL_BACK).unwrap(), 0.03 * UNIT);
    near(number_of(text, own_solid::OUT).unwrap(), 0.01 * UNIT);
    // Its front stands as far before the plane as that and the other bevel.
    let holds = top(&made)
        .iter()
        .find(|layer| Some(layer.id) == text.parent);
    let place = numbers(holds.expect("a null"), "ADBE Position").unwrap();
    near(place[2], -0.23 * UNIT);

    let made = scene("T", &letters("T", &(deep + &is("BackBevel", 0.0))));
    let text = only(&made, LayerKind::Text);
    near(number_of(text, own_solid::EXTRUDE).unwrap(), 0.23 * UNIT);
    assert_eq!(number_of(text, own_solid::BEVEL_BACK), None);
}

#[test]
fn what_a_scene_joins_hangs_from_it() {
    let tools = [
        letters("T", ""),
        "L = LightPoint { Inputs = { [\"Transform3DOp.Translate.Y\"] = Input { Value = 2 } } }, "
            .to_owned(),
        "M = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"T\" },
             SceneInput2 = Input { SourceOp = \"L\" },
             [\"Transform3DOp.Rotate.Y\"] = Input { Value = 30 } } }, "
            .to_owned(),
    ];
    let made = scene("M", &tools.concat());
    assert_eq!(notes(&made), Vec::<String>::new());
    let held = top(&made).iter().find(|layer| layer.name == "M");
    // Up there is down here, and round the other way.
    assert_eq!(
        number_of(held.expect("a null"), "ADBE Rotate Y"),
        Some(-30.0)
    );
    let light = only(&made, LayerKind::Light);
    assert_eq!(light.light_type, Some(LightType::Point));
}

#[test]
fn a_fade_by_depth_is_the_camera_s() {
    let tools = letters("T", "")
        + "S = SoftClip { Inputs = { SceneInput = Input { SourceOp = \"T\" },
             OpaqueDistance = Input { Value = 3 } } }, ";
    let made = scene("S", &tools);
    let eye = only(&made, LayerKind::Camera);
    near(number_of(eye, own_camera::OPAQUE).unwrap(), 3.0 * UNIT);
    near(number_of(eye, own_camera::CLEAR).unwrap(), 0.05 * UNIT);
}

#[test]
fn a_cylinder_is_a_picture_rolled_all_the_way() {
    let shape = |kind: &str| {
        format!(
            "P = Background {{ }}, C = Shape3D {{ Inputs = {{ Shape = Input {{ Value = FuID {{
                 \"{kind}\" }} }}, MaterialInput = Input {{ SourceOp = \"P\" }} }} }}, "
        )
    };
    let made = scene("C", &shape("SurfaceCylinderInputs"));
    let rolled = top(&made)
        .iter()
        .find(|layer| number_of(layer, own_solid::ROLL).is_some())
        .expect("a rolled layer");
    assert_eq!(number_of(rolled, own_solid::ROLL), Some(360.0));
    // 200 px go round a cylinder one unit wide and two units high.
    let scale = numbers(rolled, "ADBE Scale").unwrap();
    near(scale[0], UNIT / (200.0 / std::f64::consts::TAU));
    near(scale[1], 2.0 * UNIT / 100.0);

    let made = scene("C", &shape("SurfaceSphereInputs"));
    assert!(
        notes(&made)
            .iter()
            .any(|note| note.ends_with("a `Sphere` in a scene (left out)")),
        "{:?}",
        notes(&made)
    );
}

#[test]
fn a_scene_wired_to_itself_ends() {
    let tools = "A = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"B\" } } },
         B = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"A\" } } }, ";
    let made = scene("A", tools);
    assert!(top(&made).len() < 200);
}
