//! Unit tests for `src/nodes/layers/sheet.rs`: a scene that is one sheet.

use pretty_assertions::assert_eq;

use crate::model::Value as Kept;
use crate::nodes::layers::tests::{lowered, notes, stacks, value};

/// A renderer of a twisted plane that a noise pushes out, `more` between
/// the plane and what pushes it, seen under a light.
fn scene(plane: &str) -> crate::nodes::layers::Lowered {
    lowered(&format!(
        "B = Background {{ Inputs = {{ TopLeftRed = Input {{ Value = 1 }} }} }},
         N = FastNoise {{ Inputs = {{ }} }},
         P = ImagePlane3D {{ Inputs = {{ {plane}
             [\"SurfacePlaneInputs.SubdivisionWidth\"] = Input {{ Value = 40 }},
             [\"MtlStdInputs.Specular.Intensity\"] = Input {{ Value = 0.5 }},
             MaterialInput = Input {{ SourceOp = \"B\", Source = \"Output\" }} }} }},
         D = Displace3D {{ Inputs = {{ Scale = Input {{ Value = 1 }},
             SceneInput = Input {{ SourceOp = \"P\", Source = \"Output\" }},
             Input = Input {{ SourceOp = \"N\", Source = \"Output\" }} }} }},
         T = Bender3D {{ Inputs = {{ Bender = Input {{ Value = FuID {{ \"Twist\" }} }},
             Amount = Input {{ Value = 0.5 }}, Axis = Input {{ Value = 0 }},
             SceneInput = Input {{ SourceOp = \"D\", Source = \"Output\" }} }} }},
         L = LightDirectional {{ Inputs = {{
             [\"Transform3DOp.Rotate.X\"] = Input {{ Value = 10 }},
             [\"Transform3DOp.Rotate.Y\"] = Input {{ Value = 30 }} }} }},
         M = Merge3D {{ Inputs = {{
             SceneInput1 = Input {{ SourceOp = \"T\", Source = \"Output\" }},
             SceneInput2 = Input {{ SourceOp = \"L\", Source = \"Output\" }} }} }},
         R = Renderer3D {{ Inputs = {{
             RendererType = Input {{ Value = FuID {{ \"RendererOpenGL\" }} }},
             [\"RendererOpenGL.LightingEnabled\"] = Input {{ Value = 1 }},
             SceneInput = Input {{ SourceOp = \"M\", Source = \"Output\" }} }} }},"
    ))
}

#[test]
fn a_scene_of_one_sheet_is_an_effect_on_its_picture() {
    let made = scene("[\"Transform3DOp.Scale.X\"] = Input { Value = 5 },");
    let all = stacks(&made);
    let sheet = all
        .iter()
        .flat_map(|(_, stack)| &stack.layers)
        .find(|layer| value(layer, "Sheet-Twist", 0.0).is_some())
        .expect("a sheet");
    let is = |name: &str| match value(sheet, name, 0.0) {
        Some(Kept::Number(n)) => (n * 100.0).round() / 100.0,
        other => panic!("`{name}`: {other:?}"),
    };
    assert_eq!(
        [is("Sheet-Twist"), is("Sheet-Columns"), is("Sheet-Rows")],
        [180.0, 40.0, 40.0]
    );
    // The camera is two units away, and a unit is as wide as the plane.
    assert_eq!(is("Sheet-Distance"), is("Sheet-Zoom"));
    assert!((is("Sheet-Relief") * 2.0 - is("Sheet-Zoom")).abs() < 0.02);
    assert_eq!([is("Sheet-Up"), is("Sheet-Right")], [-10.0, 30.0]);
    assert_eq!([is("Sheet-Shine"), is("Sheet-Sharp")], [0.5, 50.0]);
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn a_sheet_that_is_moved_is_no_effect() {
    let made = scene("[\"Transform3DOp.Translate.X\"] = Input { Value = 1 },");
    let all = stacks(&made);
    let mut layers = all.iter().flat_map(|(_, stack)| &stack.layers);
    assert!(layers.all(|layer| value(layer, "Sheet-Twist", 0.0).is_none()));
    assert!(!notes(&made).is_empty());
}
