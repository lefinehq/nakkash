//! Unit tests for `src/nodes/layers/scene.rs`: scenes in space.

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{anchor_depths, lowered, notes, numbers, stacks};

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
    // It turns about the middle of the cylinder, a radius behind it.
    let deepest = anchor_depths(&made).into_iter().fold(0.0, f64::max);
    assert!(
        (deepest - 200.0 / std::f64::consts::TAU).abs() < 1e-5,
        "{deepest}"
    );

    let made = scene("C", &shape("SurfaceTorusInputs"));
    assert!(
        notes(&made)
            .iter()
            .any(|note| note.ends_with("a `Torus` in a scene (left out)")),
        "{:?}",
        notes(&made)
    );
}

/// A shape of `kind` with `inputs`.
fn shape(name: &str, kind: &str, inputs: &str) -> String {
    format!(
        "{name} = Shape3D {{ Inputs = {{ Shape = Input {{ Value = FuID {{ \"{kind}\" }} }},
             {inputs} }} }}, "
    )
}

#[test]
fn a_ball_keeps_the_part_of_it_that_is_swept() {
    let inputs = is("SurfaceSphereInputs.Radius", 0.4)
        + &is("SurfaceSphereInputs.StartSweep", 180.0)
        + &is("SurfaceSphereInputs.SubdivisionLevelBase", 100.0)
        + &is("MtlStdInputs.Diffuse.Color.Green", 0.5);
    let made = scene("S", &shape("S", "SurfaceSphereInputs", &inputs));
    let ball = top(&made)
        .iter()
        .find(|layer| number_of(layer, own_ball::RADIUS).is_some())
        .expect("a ball");
    near(number_of(ball, own_ball::RADIUS).unwrap(), 0.4 * UNIT);
    assert_eq!(number_of(ball, own_ball::START), Some(180.0));
    assert_eq!(number_of(ball, own_ball::END), None);
    assert_eq!(
        numbers(ball, own_ball::COLOR).unwrap()[..3],
        [1.0, 0.5, 1.0]
    );
    // Its inside is as bright as its outside there.
    assert_eq!(number_of(ball, own_light::TWO_SIDED), Some(0.0));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_flat_sheet_is_as_large_as_it_says() {
    let inputs = is("SurfacePlaneInputs.SizeLock", 0.0)
        + &is("SurfacePlaneInputs.Width", 3.0)
        + &is("SurfacePlaneInputs.Height", 0.5);
    let made = scene("P", &shape("P", "SurfacePlaneInputs", &inputs));
    let sheet = only(&made, LayerKind::Av);
    let scale = numbers(sheet, "ADBE Scale").unwrap();
    // A solid of whole px, stretched to the size it has.
    near(scale[0], 3.0 * UNIT / (3.0 * UNIT).round());
    near(scale[1], 0.5 * UNIT / (0.5 * UNIT).round());
}

#[test]
fn what_a_camera_holds_up_fills_what_it_sees_and_lies_behind() {
    let camera = "P = Background { }, C = Camera3D { Inputs = { ImageInput = Input {
         SourceOp = \"P\" }, IDepth = Input { Value = 4 }, AoV = Input { Value = 90 } } }, ";
    let merge = "M = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"C\" },
         SceneInput2 = Input { SourceOp = \"T\" } } }, ";
    let made = scene("M", &(letters("T", "") + camera + merge));
    let layers = top(&made);
    let at = |kind| {
        layers
            .iter()
            .position(|layer| layer.kind == kind && !layer.switches.null)
    };
    let (sheet, text) = (at(LayerKind::Av).unwrap(), at(LayerKind::Text).unwrap());
    assert!(sheet > text, "{sheet} is over {text}");
    near(
        numbers(&layers[sheet], "ADBE Position").unwrap()[2],
        4.0 * UNIT,
    );
    // It sees as high as twice that far away; the picture is 100 px high.
    near(
        numbers(&layers[sheet], "ADBE Scale").unwrap()[0],
        8.0 * UNIT / 100.0,
    );
}

#[test]
fn a_spot_light_casts_the_shadows_the_scene_shows() {
    let lamp = |more: &str| {
        let on = is("ShadowLightInputs3D.ShadowsEnabled", 1.0);
        format!("L = LightSpot {{ Inputs = {{ {on} {more} }} }}, ")
    };
    let soft = "[\"ShadowLightInputs3D.SoftnessType\"] = Input { Value = FuID { \"Constant\" } }, "
        .to_owned()
        + &is("ShadowLightInputs3D.ConstantSoftness", 0.01)
        + &is("ShadowLightInputs3D.ShadowMapSize", 2000.0);
    let merge = "M = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"L\" },
         SceneInput2 = Input { SourceOp = \"T\" } } }, ";
    let tools = |light: &str| {
        format!(
            "{light} {} {merge} Out = Renderer3D {{ Inputs = {{ SceneInput = Input {{
                 SourceOp = \"M\" }}, RendererType = Input {{ Value = FuID {{
                 \"RendererOpenGL\" }} }}, {} {} }} }},",
            letters("T", ""),
            is("RendererOpenGL.LightingEnabled", 1.0),
            is("RendererOpenGL.ShadowsEnabled", 1.0),
        )
    };
    let made = lowered(&tools(&lamp(&soft)));
    let light = only(&made, LayerKind::Light);
    assert_eq!(number_of(light, own_light::SHADOW), Some(0.5));
    assert_eq!(number_of(light, own_light::SOFTNESS), Some(0.01));
    assert_eq!(number_of(light, own_light::BIAS), Some(0.005));
    assert_eq!(
        notes(&made),
        ["Out: the shadows of letters and of cylinders in a scene (left out)"]
    );
    // One that casts none, and a scene that shows none.
    let none = lowered(&tools("L = LightSpot { }, "));
    assert_eq!(
        number_of(only(&none, LayerKind::Light), own_light::SHADOW),
        None
    );
    let hidden = scene("M", &(lamp(&soft) + &letters("T", "") + merge));
    assert_eq!(
        number_of(only(&hidden, LayerKind::Light), own_light::SHADOW),
        None
    );
}

#[test]
fn a_scene_wired_to_itself_ends() {
    let tools = "A = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"B\" } } },
         B = Merge3D { Inputs = { SceneInput1 = Input { SourceOp = \"A\" } } }, ";
    let made = scene("A", tools);
    assert!(top(&made).len() < 200);
}
