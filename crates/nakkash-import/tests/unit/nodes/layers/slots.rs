//! Unit tests for `src/nodes/layers/slots.rs`: the inputs a macro publishes
//! become slots the scene follows.

use pretty_assertions::assert_eq;

use crate::map::Options;
use crate::nodes::layers::tests::composition;
use crate::nodes::read;

/// A macro of a bar over a colour, which publishes `inputs`.
fn published(inputs: &str) -> String {
    format!(
        "Bar = MacroOperator {{
             Inputs = ordered() {{ {inputs} }},
             Outputs = {{ MainOutput1 = InstanceOutput {{ SourceOp = \"Over\", Source = \"Output\" }} }},
             Tools = {{
                 Paint = Background {{ Inputs = {{ TopLeftRed = Input {{ Value = 1 }} }} }},
                 Box = sRectangle {{ Inputs = {{ Red = Input {{ Value = 0.5 }}, Angle = Input {{ Value = 30 }} }} }},
                 Draw = sRender {{ Inputs = {{ Input = Input {{ SourceOp = \"Box\" }} }} }},
                 Over = Merge {{ Inputs = {{ Blend = Input {{ Value = 0.75 }},
                     Background = Input {{ SourceOp = \"Paint\" }}, Foreground = Input {{ SourceOp = \"Draw\" }} }} }},
             }}
         }},"
    )
}

fn input(id: &str, tool: &str, input: &str, more: &str) -> String {
    format!("{id} = InstanceInput {{ SourceOp = \"{tool}\", Source = \"{input}\", {more} }}, ")
}

#[test]
fn published_inputs_are_slots_the_scene_follows() {
    use crate::format::Opened;
    let made = composition(&published(
        &[
            input("Input1", "Paint", "TopLeftRed", "Name = \"Backdrop\""),
            input("Input2", "Paint", "TopLeftGreen", ""),
            input("Input3", "Paint", "TopLeftBlue", ""),
            input("Input4", "Box", "Angle", "Name = \"Tilt\""),
            input("Input5", "Over", "Blend", ""),
            input("Input6", "Box", "Width", "Name = \"Wide\""),
            input("MainInput1", "Over", "Foreground", ""),
        ]
        .concat(),
    ));
    let import = made.layered().import(&Options::default()).expect("imports");
    let slot = |id: &str| import.json["slots"][id].clone();
    assert_eq!(slot("backdrop")["color"], serde_json::json!([1, 0, 0, 1]));
    assert_eq!(slot("tilt")["number"], serde_json::json!(-30));
    assert_eq!(slot("blend")["number"], serde_json::json!(0.75));
    let panel = import.mapping.panel.expect("a panel");
    assert_eq!((panel.controls, panel.slots), (4, 3));
    // Two inputs give the one size of a rectangle, so neither sets it.
    assert_eq!(panel.left_out[0].at, "Wide");
}

#[test]
fn no_mark_is_left_behind() {
    use crate::format::Opened;
    let made = composition(&published(&input("Input1", "Box", "Red", "")));
    let layered = made.layered();
    for item in &layered.project.items {
        if let crate::model::ItemKind::Composition(stack) = &item.kind {
            for layer in &stack.layers {
                assert!(layer.properties.properties().all(|p| p.name.is_none()));
            }
        }
    }
}

#[test]
fn a_file_that_publishes_nothing_has_no_panel() {
    use crate::format::Opened;
    let made = read(b"{ Tools = { A = Background { } } }").expect("reads");
    let import = made.layered().import(&Options::default()).expect("imports");
    assert_eq!(import.mapping.panel, None);
}
