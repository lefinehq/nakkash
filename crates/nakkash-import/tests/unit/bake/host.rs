//! Unit tests for `src/bake/host.rs`: the project as an expression reads it.

use pretty_assertions::assert_eq;

use super::*;
use crate::test_support::build::{
    comp, expressed, group, layer, number, point, project, property, slider, transform,
};

/// Main: CONTROLS (a slider left at its default), and Title (opacity at
/// half, scale whole, and a position under an expression), parented to it.
fn host() -> (ProjectHost, Vec<NodeId>) {
    let controls = layer(1, "CONTROLS", vec![slider("Speed", None)]);
    let title = Layer {
        parent: Some(1),
        ..layer(
            2,
            "Title",
            vec![transform(vec![
                property("ADBE Opacity", number(0.5)),
                property(
                    "ADBE Scale",
                    Stream::Static(Value::Vector3([1.0, 1.0, 1.0])),
                ),
                expressed("ADBE Position", point(10.0, 20.0), "value + [1, 0]"),
            ])],
        )
    };
    let project = project(vec![(5, "Main", comp(vec![controls, title], 2.0))]);
    let (host, targets) = ProjectHost::new(&project, &super::super::Layouts::default());
    let nodes = targets.iter().map(|t| t.node).collect();
    (host, nodes)
}

fn child(host: &ProjectHost, node: NodeId, select: Select<'_>) -> NodeId {
    host.child(node, select)
        .unwrap_or_else(|| panic!("no {select:?} under {node}"))
}

#[test]
fn children_are_found_by_name_index_match_name_and_attribute() {
    let (host, _) = host();
    let main = child(&host, PROJECT, Select::Name("Main"));
    let controls = child(&host, main, Select::Index(1));
    assert_eq!(child(&host, main, Select::Name("CONTROLS")), controls);
    let effects = child(&host, controls, Select::Attribute("effect"));
    let speed = child(&host, effects, Select::Name("Speed"));
    assert_eq!(
        child(&host, effects, Select::Name("ADBE Slider Control")),
        speed
    );
    // The slider the project leaves out is there, at its index and name.
    let by_name = child(&host, speed, Select::Name("Slider"));
    assert_eq!(child(&host, speed, Select::Index(1)), by_name);
    assert_eq!(host.value_at(by_name, 0.0, false), Ok(Val::Number(0.0)));
    assert_eq!(host.kind(by_name), NodeKind::Property);
}

#[test]
fn a_layer_reaches_its_transform_and_its_parent() {
    let (host, _) = host();
    let main = child(&host, PROJECT, Select::Name("Main"));
    let title = child(&host, main, Select::Name("Title"));
    let opacity = child(&host, title, Select::Attribute("opacity"));
    let transform = child(&host, title, Select::Attribute("transform"));
    assert_eq!(child(&host, transform, Select::Name("Opacity")), opacity);
    assert_eq!(
        host.link(title, "parent"),
        Some(child(&host, main, Select::Index(1)))
    );
    assert_eq!(host.attribute(title, "index"), Some(Val::Number(2.0)));
    assert_eq!(host.attribute(title, "width"), Some(Val::Number(200.0)));
    assert_eq!(
        host.attribute(opacity, "name"),
        Some(Val::Text("Opacity".into()))
    );
    assert_eq!(
        host.attribute(main, "frameDuration"),
        Some(Val::Number(0.1))
    );
}

#[test]
fn scale_and_opacity_read_in_percent() {
    let (host, _) = host();
    let main = child(&host, PROJECT, Select::Name("Main"));
    let title = child(&host, main, Select::Name("Title"));
    let opacity = child(&host, title, Select::Attribute("opacity"));
    let scale = child(&host, title, Select::Attribute("scale"));
    assert_eq!(host.value_at(opacity, 0.0, false), Ok(Val::Number(50.0)));
    assert_eq!(
        host.value_at(scale, 0.0, false),
        Ok(Val::Vector(vec![100.0; 2]))
    );
}

#[test]
fn a_mask_opacity_reads_in_percent() {
    let mask = Child::Group(crate::model::Group {
        mask: Some(crate::model::MaskSettings {
            inverted: false,
            motion_blur: 0,
            linear_falloff: false,
            mode: 1,
            id: 1,
        }),
        ..group(
            "ADBE Mask Atom",
            vec![Child::Property(property("ADBE Mask Opacity", number(0.8)))],
        )
    });
    let masked = layer(
        1,
        "Masked",
        vec![Child::Group(group("ADBE Mask Parade", vec![mask]))],
    );
    let project = project(vec![(5, "Main", comp(vec![masked], 2.0))]);
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let masked = child(&host, main, Select::Name("Masked"));
    let atom = child(
        &host,
        child(&host, masked, Select::Attribute("mask")),
        Select::Index(1),
    );
    let opacity = child(&host, atom, Select::Attribute("maskOpacity"));
    assert_eq!(host.value_at(opacity, 0.0, false), Ok(Val::Number(80.0)));
}

#[test]
fn a_property_under_an_expression_waits_until_baked() {
    let (host, targets) = host();
    let position = targets[0];
    assert_eq!(
        host.value_at(position, 0.5, false),
        Err(Missing::Pending(position))
    );
    assert_eq!(host.demand.take(), Some((position, 0.5)));
    // Its own value is what `value` reads inside its expression.
    assert_eq!(
        host.value_at(position, 0.5, true),
        Ok(Val::Vector(vec![10.0, 20.0]))
    );
    host.baked.borrow_mut().insert(
        position,
        Baked::Values(HashMap::from([(
            0.5f64.to_bits(),
            Val::Vector(vec![1.0, 2.0]),
        )])),
    );
    assert_eq!(
        host.value_at(position, 0.5, false),
        Ok(Val::Vector(vec![1.0, 2.0]))
    );
}

#[test]
fn a_sourced_layers_anchor_reads_in_pixels_of_its_source() {
    use crate::test_support::build::solid;
    // A null over a 100 by 100 solid stores its middle as [0.5, 0.5]; a
    // layer without a source stores its anchor in pixels.
    let anchored = |id, name| {
        layer(
            id,
            name,
            vec![transform(vec![property(
                "ADBE Anchor Point",
                point(0.5, 0.25),
            )])],
        )
    };
    let null = Layer {
        source: Some(9),
        ..anchored(1, "Null")
    };
    let mut project = project(vec![(
        5,
        "Main",
        comp(vec![null, anchored(2, "Free")], 2.0),
    )]);
    project.items.push(solid(9, 100, 100));
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let anchor = |name| {
        let layer = child(&host, main, Select::Name(name));
        host.value_at(
            child(&host, layer, Select::Attribute("anchorPoint")),
            0.0,
            false,
        )
    };
    assert_eq!(anchor("Null"), Ok(Val::Vector(vec![50.0, 25.0])));
    assert_eq!(anchor("Free"), Ok(Val::Vector(vec![0.5, 0.25])));
}

#[test]
fn a_2d_layers_transform_reads_in_two_components_a_3d_layers_in_three() {
    use crate::model::{Interpolation, Keyframe, LayerKind};
    // The project keeps three components of each; an expression sees two
    // of a 2D layer's anchor point, position and scale, keyed or not.
    let still = || Stream::Static(Value::Vector3([1.0, 2.0, 3.0]));
    let keyed = Stream::Animated(vec![Keyframe {
        time: 0.0,
        value: Value::Vector3([4.0, 5.0, 6.0]),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: vec![],
        out_ease: vec![],
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    }]);
    let transformed = |id, name| {
        layer(
            id,
            name,
            vec![transform(vec![
                property("ADBE Anchor Point", still()),
                property("ADBE Position", keyed.clone()),
                property("ADBE Scale", still()),
                property("ADBE Orientation", still()),
            ])],
        )
    };
    let mut three_d = transformed(2, "Deep");
    three_d.switches.three_d = true;
    let camera = Layer {
        kind: LayerKind::Camera,
        ..transformed(3, "Camera")
    };
    let project = project(vec![(
        5,
        "Main",
        comp(vec![transformed(1, "Flat"), three_d, camera], 2.0),
    )]);
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let read = |name, attribute| {
        let layer = child(&host, main, Select::Name(name));
        let node = child(&host, layer, Select::Attribute(attribute));
        (host.value_at(node, 0.0, false), host.key(node, 1))
    };
    assert_eq!(
        read("Flat", "anchorPoint").0,
        Ok(Val::Vector(vec![1.0, 2.0]))
    );
    assert_eq!(
        read("Flat", "position"),
        (
            Ok(Val::Vector(vec![4.0, 5.0])),
            Some((0.0, Val::Vector(vec![4.0, 5.0])))
        )
    );
    assert_eq!(read("Flat", "scale").0, Ok(Val::Vector(vec![100.0, 200.0])));
    assert_eq!(
        read("Flat", "orientation").0,
        Ok(Val::Vector(vec![1.0, 2.0, 3.0])),
        "a 3D-only property keeps its three"
    );
    for name in ["Deep", "Camera"] {
        assert_eq!(
            read(name, "anchorPoint").0,
            Ok(Val::Vector(vec![1.0, 2.0, 3.0]))
        );
        assert_eq!(
            read(name, "position").0,
            Ok(Val::Vector(vec![4.0, 5.0, 6.0]))
        );
        assert_eq!(
            read(name, "scale").0,
            Ok(Val::Vector(vec![100.0, 200.0, 300.0]))
        );
    }
}

#[test]
fn an_anchor_point_on_a_sourced_3d_layer_reads_depth_in_source_height() {
    let mut sourced = layer(
        1,
        "Card",
        vec![transform(vec![property(
            "ADBE Anchor Point",
            Stream::Static(Value::Vector3([0.5, 0.5, 196.0 / 1080.0])),
        )])],
    );
    sourced.source = Some(10);
    sourced.switches.three_d = true;
    let mut proj = project(vec![(5, "Main", comp(vec![sourced], 2.0))]);
    proj.items
        .push(crate::test_support::build::solid(10, 1920, 1080));
    let (host, _) = ProjectHost::new(&proj, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let card = child(&host, main, Select::Name("Card"));
    let node = child(&host, card, Select::Attribute("anchorPoint"));
    assert_eq!(
        host.value_at(node, 0.0, false),
        Ok(Val::Vector(vec![960.0, 540.0, 196.0]))
    );
}

#[test]
fn a_glow_threshold_reads_in_percent() {
    // The file keeps Glow Threshold from 0 to 255, its default 153; an
    // expression sees it as the original shows it, 60 %, and a value an
    // expression gives in percent goes back as 0 to 255 (D157).
    let glow = group(
        "ADBE Glo2",
        vec![Child::Property(property("ADBE Glo2-0002", number(153.0)))],
    );
    let glowing = layer(
        1,
        "Glowing",
        vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![Child::Group(glow)],
        ))],
    );
    let project = project(vec![(5, "Main", comp(vec![glowing], 2.0))]);
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let glowing = child(&host, main, Select::Name("Glowing"));
    let parade = child(&host, glowing, Select::Name("ADBE Effect Parade"));
    let effect = child(&host, parade, Select::Index(1));
    let threshold = child(&host, effect, Select::Name("ADBE Glo2-0002"));
    match host.value_at(threshold, 0.0, false) {
        Ok(Val::Number(n)) => assert!((n - 60.0).abs() < 1e-9, "{n}"),
        other => panic!("{other:?}"),
    }
    assert!((unit("ADBE Glo2-0002") - 100.0 / 255.0).abs() < 1e-12);
    assert_eq!(unit("ADBE Glo2-0003"), 1.0);
}

#[test]
fn omitted_vector_mask_and_marker_properties_resolve_at_rest() {
    use crate::model::{LayerKind, MaskSettings};
    let vector_group = Child::Group(crate::model::Group {
        name: Some("Shape 1".into()),
        ..group(
            "ADBE Vector Group",
            vec![
                Child::Group(group(
                    "ADBE Vectors Group",
                    vec![
                        Child::Group(crate::model::Group {
                            name: Some("Ellipse Path 1".into()),
                            ..group("ADBE Vector Shape - Ellipse", vec![])
                        }),
                        Child::Group(crate::model::Group {
                            name: Some("Stroke 1".into()),
                            ..group("ADBE Vector Graphic - Stroke", vec![])
                        }),
                    ],
                )),
                Child::Group(group("ADBE Vector Transform Group", vec![])),
            ],
        )
    });
    let bare_group = Child::Group(crate::model::Group {
        name: Some("Shape 2".into()),
        ..group("ADBE Vector Group", vec![])
    });
    let offset = Child::Group(crate::model::Group {
        name: Some("Offset Paths 1".into()),
        ..group("ADBE Vector Filter - Offset", vec![])
    });
    let contents = Child::Group(group(
        "ADBE Root Vectors Group",
        vec![vector_group, bare_group, offset],
    ));
    let mask = Child::Group(crate::model::Group {
        mask: Some(MaskSettings {
            inverted: false,
            motion_blur: 0,
            linear_falloff: false,
            mode: 1,
            id: 1,
        }),
        ..group("ADBE Mask Atom", vec![])
    });
    let shape = Layer {
        kind: LayerKind::Shape,
        ..layer(
            1,
            "Shape",
            vec![
                contents,
                Child::Group(group("ADBE Mask Parade", vec![mask])),
            ],
        )
    };
    let project = project(vec![(5, "Main", comp(vec![shape], 2.0))]);
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let shape = child(&host, main, Select::Name("Shape"));

    let shape1 = child(
        &host,
        child(&host, shape, Select::Attribute("content")),
        Select::Name("Shape 1"),
    );
    let shape1_tx = child(&host, shape1, Select::Attribute("transform"));
    assert_eq!(
        host.value_at(
            child(&host, shape1_tx, Select::Attribute("opacity")),
            0.0,
            false
        ),
        Ok(Val::Number(100.0))
    );
    assert_eq!(
        host.value_at(
            child(&host, shape1_tx, Select::Attribute("scale")),
            0.0,
            false
        ),
        Ok(Val::Vector(vec![100.0, 100.0]))
    );

    let shape1_content = child(&host, shape1, Select::Attribute("content"));
    let ellipse = child(&host, shape1_content, Select::Name("Ellipse Path 1"));
    assert_eq!(
        host.value_at(
            child(&host, ellipse, Select::Attribute("position")),
            0.0,
            false
        ),
        Ok(Val::Vector(vec![0.0, 0.0]))
    );
    assert_eq!(
        host.value_at(child(&host, ellipse, Select::Attribute("size")), 0.0, false),
        Ok(Val::Vector(vec![100.0, 100.0]))
    );

    let stroke = child(&host, shape1_content, Select::Name("Stroke 1"));
    assert_eq!(
        host.value_at(child(&host, stroke, Select::Attribute("color")), 0.0, false),
        Ok(Val::Vector(vec![1.0, 1.0, 1.0, 1.0]))
    );
    assert_eq!(
        host.value_at(
            child(&host, stroke, Select::Attribute("opacity")),
            0.0,
            false
        ),
        Ok(Val::Number(100.0))
    );
    assert_eq!(
        host.value_at(
            child(&host, stroke, Select::Attribute("miterLimit")),
            0.0,
            false
        ),
        Ok(Val::Number(4.0))
    );

    let shape2 = child(
        &host,
        child(&host, shape, Select::Attribute("content")),
        Select::Name("Shape 2"),
    );
    let shape2_tx = child(&host, shape2, Select::Attribute("transform"));
    assert_eq!(
        host.value_at(
            child(&host, shape2_tx, Select::Attribute("opacity")),
            0.0,
            false
        ),
        Ok(Val::Number(100.0))
    );

    let offset = child(
        &host,
        child(&host, shape, Select::Attribute("content")),
        Select::Name("Offset Paths 1"),
    );
    assert_eq!(
        host.value_at(
            child(&host, offset, Select::Attribute("amount")),
            0.0,
            false
        ),
        Ok(Val::Number(10.0))
    );

    let mask_atom = child(
        &host,
        child(&host, shape, Select::Attribute("mask")),
        Select::Index(1),
    );
    assert_eq!(
        host.value_at(
            child(&host, mask_atom, Select::Attribute("maskOpacity")),
            0.0,
            false
        ),
        Ok(Val::Number(100.0))
    );
    assert_eq!(
        host.value_at(
            child(&host, mask_atom, Select::Attribute("maskExpansion")),
            0.0,
            false
        ),
        Ok(Val::Number(0.0))
    );

    let marker = child(&host, shape, Select::Attribute("marker"));
    assert_eq!(host.key_count(marker), 0);
}

#[test]
fn layer_source_links_to_composition_or_footage_without_exposing_footage_as_comp() {
    use crate::test_support::build::solid;
    let precomp_layer = Layer {
        source: Some(6),
        ..layer(1, "Precomp", vec![])
    };
    let solid_layer = Layer {
        source: Some(9),
        ..layer(2, "Plate", vec![])
    };
    let mut project = project(vec![
        (5, "Main", comp(vec![precomp_layer, solid_layer], 2.0)),
        (6, "Inner", comp(vec![], 1.0)),
    ]);
    project.items.push(solid(9, 320, 240));
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let inner = child(&host, PROJECT, Select::Name("Inner"));
    let pre = child(&host, main, Select::Name("Precomp"));
    let plate = child(&host, main, Select::Name("Plate"));

    assert_eq!(host.link(pre, "source"), Some(inner));
    let footage = host.link(plate, "source").expect("footage node");
    assert_eq!(host.kind(footage), NodeKind::Group);
    assert_eq!(
        host.attribute(footage, "name"),
        Some(Val::Text("Solid 9".into()))
    );
    assert_eq!(host.attribute(footage, "width"), Some(Val::Number(320.0)));
    assert_eq!(host.attribute(footage, "height"), Some(Val::Number(240.0)));
    assert_eq!(host.child(PROJECT, Select::Name("Solid 9")), None);
}

/// Main: Shape (a bare vector group, its properties and its marker left
/// out) and Title (a position under an expression), with or without a
/// footage item before the comp.
fn seeded(footage: bool) -> (ProjectHost, NodeId) {
    use crate::model::LayerKind;
    let contents = Child::Group(group(
        "ADBE Root Vectors Group",
        vec![Child::Group(group("ADBE Vector Group", vec![]))],
    ));
    let shape = Layer {
        kind: LayerKind::Shape,
        ..layer(1, "Shape", vec![contents])
    };
    let title = layer(
        2,
        "Title",
        vec![transform(vec![expressed(
            "ADBE Position",
            point(10.0, 20.0),
            "wiggle(1, 15)",
        )])],
    );
    let mut project = project(vec![(5, "Main", comp(vec![shape, title], 2.0))]);
    if footage {
        project
            .items
            .insert(0, crate::test_support::build::solid(9, 320, 240));
    }
    let (host, targets) = ProjectHost::new(&project, &super::super::Layouts::default());
    (host, targets[0].node)
}

#[test]
fn a_seed_counts_only_the_nodes_before_it_that_are_not_aids() {
    let (host, title) = seeded(false);
    let counted = host.entries[..title as usize]
        .iter()
        .filter(|e| e.seed.is_some())
        .count();
    assert_eq!(host.seed(title), counted as u64);
    // The bare group's rests and the omitted markers are aids before it.
    assert!(host.seed(title) < u64::from(title));
}

#[test]
fn footage_and_rests_added_for_reading_leave_seeds_alone() {
    let (bare, title) = seeded(false);
    let (with_footage, moved) = seeded(true);
    assert_ne!(title, moved);
    assert_eq!(bare.seed(title), with_footage.seed(moved));
}

#[test]
fn percent_sliders_read_in_percent_from_their_definitions() {
    let slider_param = |match_name: &str, name: &str, min, max, default, percent| Parameter {
        match_name: match_name.into(),
        name: name.into(),
        invisible: false,
        animatable: true,
        control: Control::Slider {
            default,
            min: Some(min),
            max: Some(max),
            percent,
        },
    };
    let definition = crate::model::EffectDefinition {
        name: "Test Fx".into(),
        parameters: vec![
            slider_param("TEST-0001", "Level Pct", 0.0, 255.0, 127.5, true),
            slider_param("TEST-0002", "Level Default", 0.0, 255.0, 127.5, true),
            slider_param("TEST-0003", "Unit Pct", 0.0, 1.0, 1.0, true),
            slider_param("TEST-0004", "Unit Default", 0.0, 1.0, 0.5, true),
            slider_param("TEST-0005", "Hundred Pct", 0.0, 100.0, 50.0, true),
            slider_param("TEST-0006", "Unit Plain", 0.0, 1.0, 1.0, false),
            slider_param("TEST-0007", "Level Plain", 0.0, 255.0, 1.0, false),
        ],
    };
    let fx = group(
        "TEST FX",
        vec![
            Child::Property(property("TEST-0001", number(192.0))),
            Child::Property(property("TEST-0003", number(0.6))),
            Child::Property(property("TEST-0005", number(37.0))),
            Child::Property(property("TEST-0006", number(0.4))),
            Child::Property(property("TEST-0007", number(2.5))),
        ],
    );
    let solid = layer(
        1,
        "Solid",
        vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![Child::Group(fx)],
        ))],
    );
    let mut project = project(vec![(5, "Main", comp(vec![solid], 2.0))]);
    project.effects.insert("TEST FX".into(), definition);
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let solid = child(&host, main, Select::Name("Solid"));
    let parade = child(&host, solid, Select::Name("ADBE Effect Parade"));
    let effect = child(&host, parade, Select::Index(1));
    let read_num = |mn: &str| {
        let id = child(&host, effect, Select::Name(mn));
        let val = match host.value_at(id, 0.0, false) {
            Ok(Val::Number(n)) => n,
            other => panic!("{mn}: {other:?}"),
        };
        (val, host.unit(id)[0])
    };
    let (v, u) = read_num("TEST-0001");
    assert!((v - 192.0 * 100.0 / 255.0).abs() < 1e-9, "{v}");
    assert!((u - 100.0 / 255.0).abs() < 1e-12, "{u}");
    let (v, u) = read_num("TEST-0002");
    assert!((v - 50.0).abs() < 1e-9, "{v}");
    assert!((u - 100.0 / 255.0).abs() < 1e-12, "{u}");
    let (v, u) = read_num("TEST-0003");
    assert!((v - 60.0).abs() < 1e-9, "{v}");
    assert_eq!(u, 100.0);
    let (v, u) = read_num("TEST-0004");
    assert!((v - 50.0).abs() < 1e-9, "{v}");
    assert_eq!(u, 100.0);
    assert_eq!(read_num("TEST-0005"), (37.0, 1.0));
    assert_eq!(read_num("TEST-0006"), (0.4, 1.0));
    assert_eq!(read_num("TEST-0007"), (2.5, 1.0));
}

/// A star's outer radius is its seventh property and a transform's opacity
/// its seventh, whatever the project leaves out.
#[test]
fn a_shape_property_keeps_its_number() {
    let star = group(
        "ADBE Vector Shape - Star",
        vec![
            Child::Property(property("ADBE Vector Star Outer Radius", number(80.0))),
            Child::Property(property("ADBE Vector Star Points", number(4.0))),
        ],
    );
    let contents = group("ADBE Root Vectors Group", vec![Child::Group(star)]);
    let layer = Layer {
        kind: LayerKind::Shape,
        ..layer(1, "Shape", vec![Child::Group(contents)])
    };
    let project = project(vec![(5, "Main", comp(vec![layer], 2.0))]);
    let (host, _) = ProjectHost::new(&project, &super::super::Layouts::default());
    let main = child(&host, PROJECT, Select::Name("Main"));
    let shape = child(&host, main, Select::Name("Shape"));
    let contents = child(&host, shape, Select::Name("ADBE Root Vectors Group"));
    let star = child(&host, contents, Select::Index(1));
    let read = |index| {
        let node = child(&host, star, Select::Index(index));
        assert_eq!(
            host.attribute(node, "propertyIndex"),
            Some(Val::Number(index as f64))
        );
        host.value_at(node, 0.0, false)
    };
    assert_eq!(read(3), Ok(Val::Number(4.0)));
    assert_eq!(read(7), Ok(Val::Number(80.0)));
    // One left out reads its rest.
    assert_eq!(read(6), Ok(Val::Number(50.0)));
}
