//! Unit tests for `src/map.rs`: a whole import of the sample project, and
//! how the composition to import is chosen.

use pretty_assertions::assert_eq;

use super::*;
use crate::test_support::sample_project;

/// The sample project imported with `options`.
fn imported(options: &Options) -> Import {
    import(&sample_project(), options).expect("the sample imports")
}

#[test]
fn imports_the_sample_with_its_report() {
    let import = imported(&Options {
        comp: None,
        fonts: vec!["fonts".into()],
        ..Options::default()
    });
    let scene = nakkash_format::write_document(&import.json);
    insta::assert_snapshot!(format!("{scene}\n{}", import.mapping));
}

#[test]
fn layers_stack_bottom_first_and_keep_their_parent() {
    let import = imported(&Options::default());
    let layers = import.document.scene().root.layers.clone();
    let ids: Vec<&str> = layers.iter().map(|layer| layer.id.as_str()).collect();
    assert_eq!(ids, ["ctrl", "title"]);
    assert_eq!(layers[1].parent.as_deref(), Some("ctrl"));
    let named: Vec<(&str, &str)> = import
        .mapping
        .ids
        .iter()
        .map(|named| (named.name.as_str(), named.id.as_str()))
        .collect();
    assert_eq!(
        named,
        [("Main", "main"), ("Title", "title"), ("Ctrl", "ctrl")]
    );
}

#[test]
fn reports_what_the_scene_cannot_hold() {
    let mapping = imported(&Options::default()).mapping;
    let what: Vec<&str> = mapping.by_what().into_keys().collect();
    assert_eq!(what, ["`ADBE Layer Source Alternate`"]);
    assert_eq!(mapping.counts["ADBE Position"].mapped, 1);
    assert_eq!(mapping.counts["ADBE Slider Control"].ignored, 1);
}

#[test]
fn chooses_the_composition_by_name_or_refuses_to_guess() {
    let mut project = sample_project();
    let second = project.items[1].clone();
    project.items.push(Item {
        id: 4,
        name: "Alt".into(),
        ..second
    });
    let error = import(&project, &Options::default()).unwrap_err();
    assert_eq!(error.kind, Kind::Conflict);
    assert!(error.expected.is_some());
    let chosen = Options {
        comp: Some("Alt".into()),
        ..Options::default()
    };
    assert_eq!(import(&project, &chosen).unwrap().mapping.scene, "Alt");
    let unknown = Options {
        comp: Some("Nope".into()),
        ..Options::default()
    };
    assert_eq!(
        import(&project, &unknown).unwrap_err().kind,
        Kind::UnknownName
    );
}

#[test]
fn an_empty_composition_is_no_choice_while_another_is_not() {
    use crate::test_support::build::{comp, project};
    let empty = || comp(Vec::new(), 2.0);
    let mut held = sample_project();
    held.items.push(Item {
        id: 4,
        name: "Left over".into(),
        folder: None,
        kind: ItemKind::Composition(empty()),
    });
    let import_of = |project: &Project, name: Option<&str>| {
        let options = Options {
            comp: name.map(str::to_owned),
            ..Options::default()
        };
        import(project, &options).map(|import| import.mapping.scene)
    };
    assert_eq!(import_of(&held, None).unwrap(), "Main");
    assert_eq!(import_of(&held, Some("Left over")).unwrap(), "Left over");
    // Of nothing but empty ones none stands out.
    let bare = project(vec![(1, "One", empty()), (2, "Two", empty())]);
    assert_eq!(import_of(&bare, None).unwrap_err().kind, Kind::Conflict);
}

#[test]
fn a_project_without_compositions_says_so() {
    let mut project = sample_project();
    project
        .items
        .retain(|item| !matches!(item.kind, ItemKind::Composition(_)));
    let error = import(&project, &Options::default()).unwrap_err();
    assert_eq!(error.kind, Kind::Missing);
    assert_eq!(error.message, "the project holds no composition to import");
}

/// What the import of one comp holding `layers` reports, as `(at, what)`.
fn findings(layers: Vec<crate::model::Layer>) -> Vec<(String, String)> {
    use crate::test_support::build::{comp, project};
    let project = project(vec![(1, "Main", comp(layers, 2.0))]);
    import(&project, &Options::default())
        .expect("it imports")
        .mapping
        .unsupported
        .into_iter()
        .map(|finding| (finding.at, finding.what))
        .collect()
}

#[test]
fn a_layer_whose_source_is_missing_is_reported() {
    use crate::test_support::build::layer;
    let mut orphan = layer(2, "Orphan", vec![]);
    orphan.source = Some(99);
    let found = findings(vec![orphan]);
    assert_eq!(
        found,
        [(
            "Main/Orphan".to_owned(),
            "a source the project does not hold (drawn as nothing)".to_owned()
        )]
    );
}

#[test]
fn a_parent_outside_the_composition_is_reported() {
    use crate::test_support::build::layer;
    let mut child = layer(2, "Child", vec![]);
    child.parent = Some(99);
    let found = findings(vec![child]);
    assert_eq!(
        found,
        [(
            "Main/Child".to_owned(),
            "a parent that is not in its composition (drawn without a parent)".to_owned()
        )]
    );
}

/// A layer that runs backwards keeps its in point after its out point,
/// and shows between the two; one whose points meet never shows.
#[test]
fn a_layer_running_backwards_shows_between_its_points() {
    use crate::test_support::build::{comp, layer, project, solid};
    let timed = |id: u32, (in_point, out_point): (f64, f64), stretch: f64| {
        let mut timed = layer(id, &format!("Layer {id}"), vec![]);
        timed.source = Some(9);
        (timed.in_point, timed.out_point) = (in_point, out_point);
        (timed.start_time, timed.stretch) = (in_point, stretch);
        timed
    };
    let mut project = project(vec![(
        1,
        "Main",
        comp(
            vec![
                timed(2, (3.0, 1.0), -1.0),
                timed(3, (1.0, 3.0), 1.0),
                timed(4, (2.0, 2.0), -1.0),
            ],
            4.0,
        ),
    )]);
    project.items.push(solid(9, 20, 10));
    let import = import(&project, &Options::default()).expect("it imports");
    let timing = |i: usize| {
        let layer = &import.json["layers"][i];
        ["span", "offset", "stretch", "hidden"].map(|key| layer[key].clone())
    };
    // Layers are written top first: the last one listed is drawn first.
    assert_eq!(
        timing(2),
        [json!("1s-3s"), json!("3s"), json!(-1), Json::Null]
    );
    assert_eq!(
        timing(1),
        [json!("1s-3s"), json!("1s"), Json::Null, Json::Null]
    );
    assert_eq!(timing(0)[3], json!(true));
}

/// A layer that runs past its composition's end keeps its span, which a
/// remap to the composition's end needs to tell it from one that ends
/// there; one that starts at 0 and ends with the composition needs none.
#[test]
fn a_span_past_the_composition_end_is_kept() {
    use crate::test_support::build::{comp, layer, project, solid};
    let timed = |id: u32, out_point: f64| {
        let mut timed = layer(id, &format!("Layer {id}"), vec![]);
        timed.source = Some(9);
        (timed.in_point, timed.out_point) = (0.0, out_point);
        timed
    };
    let mut project = project(vec![(
        1,
        "Main",
        comp(vec![timed(2, 4.0), timed(3, 6.5), timed(4, 3.0)], 4.0),
    )]);
    project.items.push(solid(9, 20, 10));
    let import = import(&project, &Options::default()).expect("it imports");
    let span = |i: usize| import.json["layers"][i]["span"].clone();
    // Layers are written top first: the last one listed is drawn first.
    assert_eq!(
        [span(2), span(1), span(0)],
        [Json::Null, json!("0s-6.5s"), json!("0s-3s")]
    );
}

/// The sample project with a second composition called `name`, item id 4,
/// 300 wide where the first is not.
fn with_second(name: &str) -> Project {
    let mut project = sample_project();
    let mut second = project.items[1].clone();
    if let ItemKind::Composition(composition) = &mut second.kind {
        composition.width = 300;
    }
    project.items.push(Item {
        id: 4,
        name: name.into(),
        ..second
    });
    project
}

/// The width of the scene `options` imports from `project`.
fn width(project: &Project, options: &Options) -> String {
    let import = import(project, options).unwrap();
    import.json["size"]
        .as_str()
        .unwrap()
        .split('x')
        .next()
        .unwrap()
        .to_owned()
}

/// `--comp` set to `comp`.
fn comp(comp: &str) -> Options {
    Options {
        comp: Some(comp.into()),
        ..Options::default()
    }
}

#[test]
fn a_name_two_compositions_share_is_refused_and_an_id_chooses() {
    let project = with_second("Main");
    let error = import(&project, &comp("Main")).unwrap_err();
    assert_eq!(error.kind, Kind::Conflict);
    assert_eq!(
        error.expected.as_deref(),
        Some("one of them by its item id (`--comp <id>`)")
    );
    let first = project.items[1].id.to_string();
    assert_ne!(width(&project, &comp(&first)), "300");
    assert_eq!(width(&project, &comp("4")), "300");
}

#[test]
fn a_name_wins_over_an_id() {
    let project = with_second("4");
    assert_eq!(width(&project, &comp("4")), "300");
    let first = project.items[1].id.to_string();
    assert_ne!(width(&project, &comp(&first)), "300");
}

#[test]
fn a_stored_value_outside_the_range_is_clamped_and_reported() {
    use crate::test_support::build::{comp, layer, number, project, property, transform};
    let title = layer(
        1,
        "Title",
        vec![transform(vec![property("ADBE Opacity", number(1.5))])],
    );
    let import = import(
        &project(vec![(5, "Main", comp(vec![title], 2.0))]),
        &Options::default(),
    )
    .expect("a value outside the range still imports");
    assert_eq!(import.json["layers"][0]["opacity"], serde_json::json!(1));
    assert_eq!(import.mapping.clamped.len(), 1);
    assert_eq!(import.mapping.clamped[0].what, "1 value outside 0..=1");
    assert!(
        import
            .mapping
            .to_string()
            .contains("clamped into the scene's range")
    );
}

/// Effects: the transform effect, points in fractions of the layer's effect
/// space, pseudo effects and effects that draw in place of their layer.
mod effects {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::{Import, Options, import};
    use crate::model::{
        Child, Control, EffectDefinition, Group, LayerKind, Parameter, Property, Stream, Value,
    };
    use crate::test_support::build::{comp, group, layer, project, property};

    /// A parameter of `control`.
    fn parameter(match_name: &str, control: Control) -> Parameter {
        Parameter {
            match_name: match_name.into(),
            name: String::new(),
            invisible: false,
            animatable: true,
            control,
        }
    }

    /// The transform effect's definition, as a project keeps it.
    fn geometry() -> EffectDefinition {
        let slider = |default| Control::Slider {
            default,
            min: None,
            max: None,
            percent: false,
        };
        EffectDefinition {
            name: "Transform".into(),
            parameters: vec![
                parameter("ADBE Geometry2-0000", Control::Layer),
                parameter(
                    "ADBE Geometry2-0001",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
                parameter(
                    "ADBE Geometry2-0002",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
                parameter("ADBE Geometry2-0011", Control::Checkbox { default: true }),
                parameter("ADBE Geometry2-0003", slider(100.0)),
                parameter("ADBE Geometry2-0004", slider(100.0)),
                parameter("ADBE Geometry2-0007", Control::Angle { default: 0.0 }),
                parameter("ADBE Geometry2-0008", slider(100.0)),
            ],
        }
    }

    /// A 200 by 100 comp holding one shape layer with the effect groups
    /// `effects`, imported.
    fn imported(effects: Vec<Group>) -> nakkash_format::Result<Import> {
        defined(effects, vec![("ADBE Geometry2", geometry())])
    }

    /// Like [`imported`], with the project keeping `definitions`.
    fn defined(
        effects: Vec<Group>,
        definitions: Vec<(&str, EffectDefinition)>,
    ) -> nakkash_format::Result<Import> {
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.properties.children = vec![
            Child::Group(group(
                "ADBE Root Vectors Group",
                vec![Child::Group(group("ADBE Vector Shape - Rect", vec![]))],
            )),
            Child::Group(group(
                "ADBE Effect Parade",
                effects.into_iter().map(Child::Group).collect(),
            )),
        ];
        let mut project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
        for (name, definition) in definitions {
            project.effects.insert(name.into(), definition);
        }
        // The effects as written, not bound to slots.
        let options = Options {
            plain: true,
            ..Options::default()
        };
        import(&project, &options)
    }

    /// Like [`imported`], with the shape layer's adjustment switch on.
    fn adjusting_shape(effects: Vec<Group>) -> Import {
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.switches.adjustment = true;
        shape.properties.children = vec![
            Child::Group(group(
                "ADBE Root Vectors Group",
                vec![Child::Group(group("ADBE Vector Shape - Rect", vec![]))],
            )),
            Child::Group(group(
                "ADBE Effect Parade",
                effects.into_iter().map(Child::Group).collect(),
            )),
        ];
        let mut project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
        project.effects.insert("ADBE Geometry2".into(), geometry());
        import(&project, &Options::default()).expect("imports")
    }

    #[test]
    fn a_shape_adjustment_layer_adjusts_where_its_shapes_are() {
        let import = adjusting_shape(vec![transform(vec![number("ADBE Geometry2-0007", 90.0)])]);
        let layer = &import.json["layers"][0];
        assert_eq!(layer["adjust"], true);
        assert!(layer["shapes"].is_array(), "{layer}");
        assert_eq!(layer["fx"][0]["rotate"], 90);
    }

    #[test]
    fn a_shape_adjustment_layer_without_a_drawn_effect_draws_nothing() {
        let import = adjusting_shape(vec![group("ADBE Unsupported Example", vec![])]);
        let layer = &import.json["layers"][0];
        assert_eq!(layer["pivot"], true);
        assert!(
            layer.get("shapes").is_none() && layer.get("adjust").is_none(),
            "{layer}"
        );
    }

    /// The transform effect holding `properties`.
    fn transform(properties: Vec<Property>) -> Group {
        group(
            "ADBE Geometry2",
            properties.into_iter().map(Child::Property).collect(),
        )
    }

    fn number(match_name: &str, n: f64) -> Property {
        property(match_name, Stream::Static(Value::Number(n)))
    }

    /// A flat shape layer runs its effects after its transform (D120): it
    /// is collapsed, and its effects' points are its composition's px from
    /// its top left, so the default anchor, the middle of that box, is
    /// written out.
    #[test]
    fn the_transform_effect_takes_its_points_in_pixels_of_the_composition() {
        let import = imported(vec![transform(vec![
            property(
                "ADBE Geometry2-0002",
                Stream::Static(Value::Vector2([0.25, 0.5])),
            ),
            number("ADBE Geometry2-0003", 150.0),
            // A uniform scale's width is left as it was set apart.
            number("ADBE Geometry2-0004", 40.0),
            number("ADBE Geometry2-0007", 30.0),
            number("ADBE Geometry2-0008", 50.0),
        ])])
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"transform":1.5,"position":[50,50],"anchor":[100,50],"rotate":30,"opacity":0.5}])
        );
        assert_eq!(import.json["layers"][0]["collapse"], true);
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A shape layer with `effects`, 3D when `three_d` says so, in a 200 by
    /// 100 comp, imported as the project writes it.
    fn shape_with(effects: Vec<Group>, three_d: bool) -> serde_json::Value {
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.switches.three_d = three_d;
        shape.properties.children = vec![
            Child::Group(group(
                "ADBE Root Vectors Group",
                vec![Child::Group(group("ADBE Vector Shape - Rect", vec![]))],
            )),
            Child::Group(group(
                "ADBE Effect Parade",
                effects.into_iter().map(Child::Group).collect(),
            )),
        ];
        let mut project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
        project.effects.insert("ADBE Geometry2".into(), geometry());
        let options = Options {
            plain: true,
            ..Options::default()
        };
        let import = import(&project, &options).expect("imports");
        import.json["layers"][0].clone()
    }

    /// A 3D shape layer runs its effects in its own coordinates, before its
    /// plane: it is not collapsed, and its effects' points are measured from
    /// the middle of its box. One without effects has nothing to collapse.
    #[test]
    fn a_3d_shape_layer_or_one_without_effects_is_not_collapsed() {
        let point = || {
            vec![transform(vec![property(
                "ADBE Geometry2-0002",
                Stream::Static(Value::Vector2([0.25, 0.5])),
            )])]
        };
        let flat = shape_with(point(), false);
        assert_eq!(flat["collapse"], true);
        assert_eq!(
            flat["fx"],
            json!([{"transform":[1,1],"position":[50,50],"anchor":[100,50]}])
        );
        let deep = shape_with(point(), true);
        assert!(deep.get("collapse").is_none(), "{deep}");
        assert_eq!(deep["fx"], json!([{"transform":[1,1],"position":[-50,0]}]));
        let bare = shape_with(Vec::new(), false);
        assert!(
            bare.get("collapse").is_none() && bare.get("fx").is_none(),
            "{bare}"
        );
    }

    /// A flat text layer with effects runs them after its transform
    /// (D172): it is collapsed and its effects' points are measured from
    /// its composition's top left, while a 3D text layer or one without
    /// effects is not collapsed.
    #[test]
    fn a_flat_text_layer_with_effects_is_collapsed() {
        use crate::test_support::sample_document;
        let text_with = |effects: Vec<Group>, three_d: bool| {
            let mut text = layer(1, "Title", vec![]);
            text.kind = LayerKind::Text;
            text.switches.three_d = three_d;
            text.properties.children = vec![
                Child::Group(group(
                    "ADBE Text Properties",
                    vec![Child::Property(property(
                        "ADBE Text Document",
                        Stream::Static(Value::Text(Box::new(sample_document()))),
                    ))],
                )),
                Child::Group(group(
                    "ADBE Effect Parade",
                    effects.into_iter().map(Child::Group).collect(),
                )),
            ];
            let mut project = project(vec![(2, "Main", comp(vec![text], 2.0))]);
            project.effects.insert("ADBE Geometry2".into(), geometry());
            let options = Options {
                plain: true,
                ..Options::default()
            };
            let import = import(&project, &options).expect("imports");
            import.json["layers"][0].clone()
        };
        let point = || {
            vec![transform(vec![property(
                "ADBE Geometry2-0002",
                Stream::Static(Value::Vector2([0.25, 0.5])),
            )])]
        };
        let flat = text_with(point(), false);
        assert_eq!(flat["collapse"], true);
        assert_eq!(
            flat["fx"],
            json!([{"transform":[1,1],"position":[50,50],"anchor":[100,50]}])
        );
        let deep = text_with(point(), true);
        assert!(deep.get("collapse").is_none(), "{deep}");
        assert_eq!(deep["fx"], json!([{"transform":[1,1],"position":[-50,0]}]));
        let bare = text_with(Vec::new(), false);
        assert!(
            bare.get("collapse").is_none() && bare.get("fx").is_none(),
            "{bare}"
        );
    }

    /// A layer with a source measures its effects' points from the
    /// source's top left, in fractions of the source's size.
    #[test]
    fn a_layer_with_a_source_takes_its_points_from_the_top_left() {
        let mut nested = layer(1, "Nested", vec![]);
        nested.source = Some(3);
        nested.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![Child::Group(transform(vec![property(
                "ADBE Geometry2-0002",
                Stream::Static(Value::Vector2([0.25, 0.5])),
            )]))],
        ))];
        let mut project = project(vec![
            (2, "Main", comp(vec![nested], 2.0)),
            (3, "Inner", comp(vec![], 2.0)),
        ]);
        project.effects.insert("ADBE Geometry2".into(), geometry());
        let import = import(&project, &Options::default()).expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"transform":[1,1],"anchor":[100,50],"position":[50,50]}])
        );
    }

    /// A collapsed composition draws into the one it sits in, and its
    /// effects measure their points in that one's box, from its top left.
    #[test]
    fn a_collapsed_composition_takes_its_points_in_its_parents_box() {
        let mut nested = layer(1, "Nested", vec![]);
        nested.source = Some(3);
        nested.switches.collapse = true;
        nested.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![Child::Group(transform(vec![property(
                "ADBE Geometry2-0002",
                Stream::Static(Value::Vector2([0.25, 0.5])),
            )]))],
        ))];
        let mut inner = comp(vec![], 2.0);
        (inner.width, inner.height) = (40, 20);
        let mut project = project(vec![
            (2, "Main", comp(vec![nested], 2.0)),
            (3, "Inner", inner),
        ]);
        project.effects.insert("ADBE Geometry2".into(), geometry());
        let import = import(&project, &Options::default()).expect("imports");
        let layer = &import.json["layers"][0];
        assert_eq!(layer["collapse"], true);
        assert_eq!(
            layer["fx"],
            json!([{"transform":[1,1],"anchor":[100,50],"position":[50,50]}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    #[test]
    fn a_scale_set_apart_goes_to_each_axis() {
        let import = imported(vec![transform(vec![
            number("ADBE Geometry2-0011", 0.0),
            number("ADBE Geometry2-0003", 150.0),
            number("ADBE Geometry2-0004", -100.0),
        ])])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["transform"], json!([-1, 1.5]), "{fx}");
    }

    /// A scale set apart with one axis left out keeps that axis at its
    /// rest, 1: a 0 would flatten the layer to nothing.
    #[test]
    fn a_scale_set_apart_keeps_the_axis_it_leaves_out_at_its_rest() {
        let import = imported(vec![transform(vec![
            number("ADBE Geometry2-0011", 0.0),
            number("ADBE Geometry2-0004", 150.0),
        ])])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["transform"], json!([1.5, 1]), "{fx}");
    }

    #[test]
    fn a_pseudo_effect_is_an_expression_control() {
        let import = imported(vec![group("Pseudo/MHAC PrCtrl", vec![])]).expect("imports");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
        assert!(import.json["layers"][0].get("fx").is_none());
    }

    #[rstest::rstest]
    #[case::particular("tc Particular")]
    fn an_effect_drawing_in_place_of_its_layer_leaves_it_drawing_nothing(#[case] effect: &str) {
        let import = imported(vec![transform(vec![]), group(effect, vec![])]).expect("imports");
        let layer = &import.json["layers"][0];
        assert_eq!(layer["pivot"], true);
        assert!(
            layer.get("shapes").is_none() && layer.get("fx").is_none(),
            "{layer}"
        );
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        let drawn = format!("layers whose `{effect}` draws in their place (drawn as nothing)");
        assert!(what.contains(&drawn.as_str()), "{what:?}");
        assert!(what.contains(&format!("`{effect}`").as_str()), "{what:?}");
    }

    /// CC Star Burst becomes `starfield`, each of its parameters the
    /// property of the same meaning, and is no longer reported.
    #[test]
    fn a_star_burst_becomes_a_starfield() {
        let rows = [
            ("0001", 50.0),
            ("0002", 0.01),
            ("0003", 90.0),
            ("0004", 8.0),
            ("0005", 40.0),
            ("0006", 0.25),
        ]
        .map(|(n, v)| Child::Property(number(&format!("CC Star Burst-{n}"), v)))
        .to_vec();
        let import = imported(vec![group("CC Star Burst", rows)]).expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        let want = json!({
            "starfield": 0.01, "scatter": 50, "phase": 90, "spacing": 8, "size": 40, "blend": 0.25
        });
        for (key, value) in want.as_object().expect("an object") {
            assert_eq!(fx[key], *value, "{key}: {fx}");
        }
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert!(!what.iter().any(|w| w.contains("Star Burst")), "{what:?}");
    }

    /// CC Particle Systems II's Particle Type, Line (1) when the project
    /// leaves it out, becomes `shape`: a line reaching back one frame of
    /// its composition (10 a second here), a star, a shaded sphere as a
    /// disc; a textured type, which the scene cannot draw, is reported.
    #[rstest::rstest]
    #[case::left_out(None, Some("line"))]
    #[case::line(Some(1.0), Some("line"))]
    #[case::star(Some(2.0), Some("star"))]
    #[case::shaded_sphere(Some(4.0), Some("disc"))]
    #[case::motion_polygon(Some(9.0), Some("motion-polygon"))]
    #[case::tri_polygon(Some(10.0), Some("tri-polygon"))]
    #[case::quad_polygon(Some(11.0), Some("quad-polygon"))]
    #[case::textured(Some(15.0), None)]
    fn a_particle_type_becomes_a_shape(#[case] code: Option<f64>, #[case] shape: Option<&str>) {
        let rows = code
            .map(|code| Child::Property(number("CC Particle Systems II-0018", code)))
            .into_iter()
            .collect();
        let import = imported(vec![group("CC Particle Systems II", rows)]).expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["streak"], json!(0.1), "{fx}");
        let reported = import
            .mapping
            .by_what()
            .contains_key("a `shape` the scene does not have");
        match shape {
            Some(shape) => assert!(fx["shape"] == json!(shape) && !reported, "{fx}"),
            None => assert!(fx.get("shape").is_none() && reported, "{fx}"),
        }
    }

    /// The particle producer's radii are in units of 10 px, read
    /// off m563's comets and m827's bursts and logo reveal (D221).
    #[test]
    fn a_producer_radius_is_ten_px_a_unit() {
        let import = imported(vec![group(
            "CC Particle Systems II",
            vec![
                Child::Property(number("CC Particle Systems II-0005", 5.0)),
                Child::Property(number("CC Particle Systems II-0006", 2.5)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["radius-x"].as_f64(), Some(50.0), "{fx}");
        assert_eq!(fx["radius-y"].as_f64(), Some(25.0), "{fx}");
    }

    /// The channel menu and the sliders of a levels effect only show the
    /// levels its data keeps: without data, the effect changes nothing.
    #[test]
    fn a_levels_panel_draws_nothing_of_its_own() {
        let import = imported(vec![group(
            "ADBE Easy Levels2",
            vec![
                Child::Property(number("ADBE Easy Levels2-0001", 2.0)),
                Child::Property(number("ADBE Easy Levels2-0005", 1.5)),
            ],
        )])
        .expect("imports");
        assert_eq!(import.json["layers"][0]["fx"], json!([{"levels":1}]));
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A linear wipe takes its completion from percent, its angle and
    /// feather as they are; an iris its count, radii, rotation, feather and
    /// whether it is a star, and six corners where the project leaves the
    /// count out.
    #[test]
    fn wipes_keep_their_edges() {
        let import = imported(vec![
            group(
                "ADBE Linear Wipe",
                vec![
                    Child::Property(number("ADBE Linear Wipe-0001", 45.0)),
                    Child::Property(number("ADBE Linear Wipe-0002", 180.0)),
                    Child::Property(number("ADBE Linear Wipe-0003", 300.0)),
                ],
            ),
            group(
                "ADBE IRIS_WIPE",
                vec![
                    Child::Property(number("ADBE IRIS_WIPE-0003", 225.0)),
                    Child::Property(number("ADBE IRIS_WIPE-0004", 1.0)),
                    Child::Property(number("ADBE IRIS_WIPE-0005", 40.0)),
                    Child::Property(number("ADBE IRIS_WIPE-0006", 15.0)),
                    Child::Property(number("ADBE IRIS_WIPE-0007", 704.0)),
                ],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(
            fx[0],
            json!({"linear-wipe":0.45,"angle":180,"feather":300}),
            "{fx}"
        );
        assert_eq!(fx[1]["iris-wipe"], 225, "{fx}");
        // Six corners, the scene's own rest, so nothing is written.
        assert!(fx[1].get("points").is_none(), "{fx}");
        assert_eq!(fx[1]["inner"], "on", "{fx}");
        assert_eq!(fx[1]["inner-radius"], 40, "{fx}");
        assert_eq!(fx[1]["rotation"], 15, "{fx}");
        assert_eq!(fx[1]["feather"], 704, "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A radial wipe takes its completion from percent, its start angle and
    /// feather as they are, and its popup's way (1 clockwise, 2
    /// anticlockwise, 3 both) as `direction`; its centre rests in the
    /// middle of the layer.
    #[test]
    fn a_radial_wipe_keeps_its_way_round() {
        let import = imported(vec![group(
            "ADBE Radial Wipe",
            vec![
                Child::Property(number("ADBE Radial Wipe-0001", 30.0)),
                Child::Property(number("ADBE Radial Wipe-0002", 45.0)),
                Child::Property(number("ADBE Radial Wipe-0004", 2.0)),
                Child::Property(number("ADBE Radial Wipe-0005", 12.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["radial-wipe"], 0.3, "{fx}");
        assert_eq!(fx["start-angle"], 45, "{fx}");
        assert_eq!(fx["direction"], "anticlockwise", "{fx}");
        assert_eq!(fx["feather"], 12, "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A laser is a beam: its length and time as they are, its thickness in
    /// px, and its 3D perspective flag mapped onto `perspective`.
    #[test]
    fn a_laser_is_a_beam() {
        let import = imported(vec![group(
            "ADBE Laser",
            vec![
                Child::Property(number("ADBE Laser-0003", 1.0)),
                Child::Property(number("ADBE Laser-0004", 0.5)),
                Child::Property(number("ADBE Laser-0005", 10.0)),
                Child::Property(number("ADBE Laser-0010", 0.0)),
                Child::Property(number("ADBE Laser-0011", 1.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["beam"], 0.5, "{fx}");
        assert_eq!(fx["length"], 1.0, "{fx}");
        assert_eq!(fx["start-thickness"], 10.0, "{fx}");
        assert_eq!(fx["composite"], "on", "{fx}");
        assert!(import.json["layers"][0].get("pivot").is_none());
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );

        let persp = imported(vec![group(
            "ADBE Laser",
            vec![Child::Property(number("ADBE Laser-0010", 1.0))],
        )])
        .expect("imports");
        assert_eq!(
            persp.json["layers"][0]["fx"][0]["perspective"], "on",
            "{}",
            persp.json["layers"][0]["fx"][0]
        );
    }

    /// Tiles keep their reach in px and their tiling; a tiling the scene
    /// does not draw, and tiles blended across their borders, are
    /// reported.
    #[test]
    fn repeated_tiles_take_their_reach_and_tiling() {
        let tiles = |properties: Vec<Property>| {
            group(
                "CC RepeTile",
                properties.into_iter().map(Child::Property).collect(),
            )
        };
        let import = imported(vec![
            tiles(vec![
                number("CC RepeTile-0001", 743.0),
                number("CC RepeTile-0002", 741.0),
            ]),
            tiles(vec![
                number("CC RepeTile-0003", 500.0),
                number("CC RepeTile-0004", 400.0),
                number("CC RepeTile-0005", 17.0),
            ]),
            tiles(vec![
                number("CC RepeTile-0001", 30.0),
                number("CC RepeTile-0005", 11.0),
            ]),
            tiles(vec![
                number("CC RepeTile-0005", 9.0),
                number("CC RepeTile-0006", 0.5),
            ]),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(
            fx[0],
            json!({"repeat-tile":"repeat","right":743,"left":741})
        );
        assert_eq!(fx[1], json!({"repeat-tile":"brick","down":500,"up":400}));
        assert_eq!(fx[2], json!({"repeat-tile":"none","right":30}));
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(
            what,
            [
                "a `tiling` the scene does not have",
                "tiles blended across their borders"
            ]
        );
    }

    #[test]
    fn blurs_take_their_settings_and_levels() {
        let import = imported(vec![
            group(
                "ADBE Drop Shadow",
                vec![
                    Child::Property(number("ADBE Drop Shadow-0002", 51.0)),
                    Child::Property(number("ADBE Drop Shadow-0004", 12.0)),
                    Child::Property(number("ADBE Drop Shadow-0006", 1.0)),
                ],
            ),
            group(
                "ADBE Fast Blur",
                vec![
                    Child::Property(number("ADBE Fast Blur-0001", 20.0)),
                    Child::Property(number("ADBE Fast Blur-0002", 3.0)),
                    Child::Property(number("ADBE Fast Blur-0003", 1.0)),
                ],
            ),
            group(
                "ADBE Glo2",
                vec![
                    Child::Property(number("ADBE Glo2-0002", 102.0)),
                    Child::Property(number("ADBE Glo2-0006", 6.0)),
                ],
            ),
            group(
                "ADBE Glo2",
                vec![
                    Child::Property(number("ADBE Glo2-0005", 1.0)),
                    Child::Property(number("ADBE Glo2-0006", 2.0)),
                ],
            ),
            group(
                "ADBE Glo2",
                vec![
                    Child::Property(number("ADBE Glo2-0005", 3.0)),
                    Child::Property(number("ADBE Glo2-0006", 25.0)),
                ],
            ),
            group(
                "ADBE Glo2",
                vec![Child::Property(number("ADBE Glo2-0006", 1.0))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["drop-shadow"], 12, "{fx}");
        assert_eq!(fx[0]["opacity"], 0.2, "{fx}");
        assert_eq!(fx[0]["layer"], "hidden", "{fx}");
        // As the original moves it, which the project does not say.
        assert_eq!(fx[0]["snap"], "px", "{fx}");
        assert_eq!(
            fx[1],
            json!({"gaussian-blur":20,"dimensions":"vertical","edges":"repeat"})
        );
        assert_eq!(fx[2]["threshold"], 0.4, "{fx}");
        // The menu read in order: 6 is screen, 2 normal, 25 alpha add; the
        // original on top (1) draws the glow behind it.
        assert_eq!(fx[2]["operation"], "screen", "{fx}");
        assert_eq!(
            fx[3],
            json!({"glow":10,"composite":"behind-original","operation":"normal"})
        );
        assert_eq!(
            fx[4],
            json!({"glow":10,"composite":"glow-only","operation":"alpha-add"})
        );
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["a `operation` the scene does not have"]);
    }

    #[test]
    fn a_shadow_that_is_not_the_originals_moves_as_far_as_it_says() {
        let import = imported(vec![group(
            "ADBE Drop Shadow",
            vec![
                Child::Property(number("ADBE Drop Shadow-0004", 12.0)),
                Child::Property(number(crate::map::SHADOW_SNAP, 0.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["drop-shadow"], 12, "{fx}");
        assert_ne!(fx[0]["snap"], "px", "{fx}");
    }

    #[test]
    fn cc_slant_leans_the_box_by_its_slant_as_a_share() {
        let import = imported(vec![
            group(
                "CC Slant",
                vec![
                    Child::Property(number("CC Slant-0000", 1.0)),
                    Child::Property(number("CC Slant-0001", -23.0)),
                ],
            ),
            group(
                "CC Slant",
                vec![
                    Child::Property(number("CC Slant-0001", 22.0)),
                    Child::Property(number("CC Slant-0003", 50.0)),
                ],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0], json!({"slant": -0.23}), "{fx}");
        assert_eq!(fx[1], json!({"slant": 0.22}), "{fx}");
        let unsupported = &import.mapping.unsupported;
        assert_eq!(unsupported.len(), 1, "{unsupported:?}");
        assert!(
            unsupported[0].at.contains("CC Slant-0003"),
            "{unsupported:?}"
        );
    }

    #[test]
    fn basic_3d_turns_the_box_by_its_swivel_and_tilt() {
        let import = imported(vec![
            group(
                "ADBE Basic 3D",
                vec![
                    Child::Property(number("ADBE Basic 3D-0000", 1.0)),
                    Child::Property(number("ADBE Basic 3D-0001", 22.0)),
                    Child::Property(number("ADBE Basic 3D-0002", -75.0)),
                    Child::Property(number("ADBE Basic 3D-0003", 0.0)),
                    Child::Property(number("ADBE Basic 3D-0004", 0.0)),
                    Child::Property(number("ADBE Basic 3D-0005", 1.0)),
                ],
            ),
            group(
                "ADBE Basic 3D",
                vec![
                    Child::Property(number("ADBE Basic 3D-0001", 0.0)),
                    Child::Property(number("ADBE Basic 3D-0002", 10.0)),
                    Child::Property(number("ADBE Basic 3D-0003", 40.0)),
                ],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0], json!({"swivel-tilt": 22, "tilt": -75}), "{fx}");
        assert_eq!(fx[1], json!({"swivel-tilt": 0, "tilt": 10}), "{fx}");
        let unsupported = &import.mapping.unsupported;
        assert_eq!(unsupported.len(), 1, "{unsupported:?}");
        assert!(
            unsupported[0].at.contains("ADBE Basic 3D-0003"),
            "{unsupported:?}"
        );
    }

    #[test]
    fn legacy_gaussian_blur_scales_blurriness_and_maps_settings() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, n: f64| Keyframe {
            time,
            value: Value::Number(n),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let import = imported(vec![
            group(
                "ADBE Gaussian Blur",
                vec![
                    Child::Property(number("ADBE Gaussian Blur-0000", 1.0)),
                    Child::Property(number("ADBE Gaussian Blur-0001", 30.0)),
                    Child::Property(number("ADBE Gaussian Blur-0002", 2.0)),
                    Child::Property(number("ADBE Force CPU GPU", 1.0)),
                ],
            ),
            group(
                "ADBE Gaussian Blur",
                vec![
                    Child::Property(number("ADBE Gaussian Blur-0001", 15.0)),
                    Child::Property(number("ADBE Gaussian Blur-0002", 3.0)),
                    Child::Property(number("ADBE Gaussian Blur-0003", 1.0)),
                ],
            ),
            group(
                "ADBE Gaussian Blur",
                vec![Child::Property(property(
                    "ADBE Gaussian Blur-0001",
                    Stream::Animated(vec![key(0.0, 30.0), key(0.6, 0.0)]),
                ))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(
            fx[0],
            json!({"gaussian-blur": 40, "dimensions": "horizontal"}),
            "{fx}"
        );
        assert_eq!(
            fx[1],
            json!({"gaussian-blur": 20, "dimensions": "vertical", "edges": "repeat"}),
            "{fx}"
        );
        assert_eq!(
            fx[2],
            json!({
                "gaussian-blur": 40,
                "anim": {
                    "blurriness": [
                        {"t": "0s", "v": 40, "curve": "linear"},
                        {"t": "0.6s", "v": 0}
                    ]
                }
            }),
            "{fx}"
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    #[test]
    fn legacy_box_blur_maps_radius_iterations_and_settings() {
        let import = imported(vec![group(
            "ADBE Box Blur",
            vec![
                Child::Property(number("ADBE Box Blur-0000", 1.0)),
                Child::Property(number("ADBE Box Blur-0001", 12.0)),
                Child::Property(number("ADBE Box Blur-0002", 3.0)),
                Child::Property(number("ADBE Box Blur-0003", 2.0)),
                Child::Property(number("ADBE Box Blur-0004", 1.0)),
                Child::Property(number("ADBE Force CPU GPU", 1.0)),
            ],
        )])
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"][0],
            json!({
                "box-blur": 12,
                "iterations": 3,
                "dimensions": "horizontal",
                "edges": "repeat"
            })
        );
        assert!(import.mapping.unsupported.is_empty());
    }

    /// A glow in its own A and B colours (D137) carries its colours and
    /// its ramp; an arbitrary map, which the scene has no choice for, is
    /// reported.
    #[test]
    fn a_glow_takes_its_own_a_and_b_colours_and_its_ramp() {
        let red = Value::Color(crate::model::Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        });
        let import = imported(vec![
            group(
                "ADBE Glo2",
                vec![
                    Child::Property(number("ADBE Glo2-0007", 2.0)),
                    Child::Property(number("ADBE Glo2-0008", 1.0)),
                    Child::Property(number("ADBE Glo2-0009", 3.0)),
                    Child::Property(number("ADBE Glo2-0010", 90.0)),
                    Child::Property(number("ADBE Glo2-0011", 0.25)),
                    Child::Property(property("ADBE Glo2-0013", Stream::Static(red))),
                ],
            ),
            group(
                "ADBE Glo2",
                vec![Child::Property(number("ADBE Glo2-0007", 3.0))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["colors"], "a-and-b", "{fx}");
        assert_eq!(fx[0]["looping"], "sawtooth-a-b", "{fx}");
        assert_eq!(fx[0]["loops"], 3.0, "{fx}");
        assert_eq!(fx[0]["phase"], 90.0, "{fx}");
        assert_eq!(fx[0]["midpoint"], 0.25, "{fx}");
        assert_eq!(fx[0]["color-b"], json!([1, 0, 0, 1]), "{fx}");
        assert!(fx[1].get("colors").is_none(), "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["a `colors` the scene does not have"]);
    }

    /// A mosaic takes its blocks across and down and, from its sharp
    /// colours checkbox, which colour fills each block; nothing is
    /// reported.
    #[test]
    fn a_mosaic_takes_its_blocks_and_its_sharp_colours() {
        let import = imported(vec![
            group(
                "ADBE Mosaic",
                vec![
                    Child::Property(number("ADBE Mosaic-0001", 120.0)),
                    Child::Property(number("ADBE Mosaic-0002", 64.0)),
                    Child::Property(number("ADBE Mosaic-0003", 1.0)),
                ],
            ),
            group(
                "ADBE Mosaic",
                vec![Child::Property(number("ADBE Mosaic-0003", 0.0))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["mosaic"], 120.0, "{fx}");
        assert_eq!(fx[0]["rows"], 64.0, "{fx}");
        assert_eq!(fx[0]["color"], "center", "{fx}");
        assert_eq!(fx[1]["color"], "mean", "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// An extract takes its range and softness in 8-bit levels as they
    /// are, its channel and invert by the project's codes, and leaves its
    /// histogram out; nothing is reported.
    #[test]
    fn an_extract_takes_its_range_channel_and_invert() {
        let import = imported(vec![
            group(
                "ADBE Extract",
                vec![
                    Child::Property(number("ADBE Extract-0002", 3.0)),
                    Child::Property(number("ADBE Extract-0003", 39.0)),
                    Child::Property(number("ADBE Extract-0004", 119.0)),
                    Child::Property(number("ADBE Extract-0005", 12.0)),
                    Child::Property(number("ADBE Extract-0006", 30.0)),
                    Child::Property(number("ADBE Extract-0007", 1.0)),
                ],
            ),
            group(
                "ADBE Extract",
                vec![Child::Property(number("ADBE Extract-0002", 5.0))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["extract"], "green", "{fx}");
        assert_eq!(fx[0]["black"], 39.0, "{fx}");
        assert_eq!(fx[0]["white"], 119.0, "{fx}");
        assert_eq!(fx[0]["black-softness"], 12.0, "{fx}");
        assert_eq!(fx[0]["white-softness"], 30.0, "{fx}");
        assert_eq!(fx[0]["keep"], "outside", "{fx}");
        assert_eq!(fx[1]["extract"], "alpha", "{fx}");
        assert!(fx[1].get("keep").is_none(), "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A linear colour key takes its colour, its tolerance and softness as
    /// shares, and its matching and operation by the project's codes; a
    /// view other than the final output is reported.
    #[test]
    fn a_linear_colour_key_takes_its_colour_shares_and_codes() {
        let black = Value::Color(crate::model::Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        });
        let import = imported(vec![
            group(
                "ADBE Linear Color Key2",
                vec![
                    Child::Property(property(
                        "ADBE Linear Color Key2-0003",
                        Stream::Static(black),
                    )),
                    Child::Property(number("ADBE Linear Color Key2-0005", 4.0)),
                    Child::Property(number("ADBE Linear Color Key2-0006", 10.0)),
                ],
            ),
            group(
                "ADBE Linear Color Key2",
                vec![
                    Child::Property(number("ADBE Linear Color Key2-0002", 3.0)),
                    Child::Property(number("ADBE Linear Color Key2-0004", 2.0)),
                    Child::Property(number("ADBE Linear Color Key2-0007", 2.0)),
                ],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["color-key"], json!([0, 0, 0, 1]), "{fx}");
        assert_eq!(fx[0]["tolerance"], 0.04, "{fx}");
        assert_eq!(fx[0]["softness"], 0.1, "{fx}");
        assert!(fx[0].get("match").is_none(), "{fx}");
        assert_eq!(fx[1]["match"], "hue", "{fx}");
        assert_eq!(fx[1]["operation"], "keep", "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(
            what,
            ["a view of the source or the matte alone, for setting the key up"]
        );
    }

    /// A tritone takes its three colours and its blend as a share; a colour
    /// the project leaves out takes its definition's default, as the
    /// template's tritones that set only midtones and shadows do.
    #[test]
    fn a_tritone_takes_its_colours_and_its_blend() {
        let colour = |r, g, b, a| Value::Color(crate::model::Color { r, g, b, a });
        let default = |r, g, b| Control::Color {
            default: crate::model::Color { r, g, b, a: 0.0 },
        };
        let definition = EffectDefinition {
            name: "Tritone".into(),
            parameters: vec![
                parameter("ADBE Tritone-0000", Control::Layer),
                parameter("ADBE Tritone-0001", default(1.0, 1.0, 1.0)),
                parameter("ADBE Tritone-0002", default(0.5, 0.4, 0.25)),
                parameter("ADBE Tritone-0003", default(0.0, 0.0, 0.0)),
                parameter(
                    "ADBE Tritone-0004",
                    Control::Slider {
                        default: 0.0,
                        min: Some(0.0),
                        max: Some(100.0),
                        percent: true,
                    },
                ),
            ],
        };
        let white = || colour(1.0, 1.0, 1.0, 1.0);
        let import = defined(
            vec![
                group(
                    "ADBE Tritone",
                    vec![
                        Child::Property(property("ADBE Tritone-0002", Stream::Static(white()))),
                        Child::Property(property("ADBE Tritone-0003", Stream::Static(white()))),
                    ],
                ),
                group(
                    "ADBE Tritone",
                    vec![
                        Child::Property(property(
                            "ADBE Tritone-0001",
                            Stream::Static(colour(0.0, 0.0, 1.0, 1.0)),
                        )),
                        Child::Property(number("ADBE Tritone-0004", 25.0)),
                    ],
                ),
            ],
            vec![("ADBE Tritone", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["tritone"], json!([1, 1, 1, 1]), "{fx}");
        assert_eq!(fx[0]["shadows"], json!([1, 1, 1, 1]), "{fx}");
        assert!(fx[0].get("blend").is_none(), "{fx}");
        assert_eq!(fx[1]["highlights"], json!([0, 0, 1, 1]), "{fx}");
        assert_eq!(fx[1]["tritone"], json!([0.5, 0.4, 0.25, 1]), "{fx}");
        assert_eq!(fx[1]["blend"], 0.25, "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    /// A spherize takes its radius in px and its centre as a point of the
    /// layer; a centre the project leaves out rests at its definition's
    /// default, the middle of the layer.
    #[test]
    fn a_spherize_takes_its_radius_and_its_centre() {
        let definition = EffectDefinition {
            name: "Spherize".into(),
            parameters: vec![
                parameter("ADBE Spherize-0000", Control::Layer),
                parameter(
                    "ADBE Spherize-0001",
                    Control::Slider {
                        default: 0.0,
                        min: Some(0.0),
                        max: Some(2500.0),
                        percent: false,
                    },
                ),
                parameter(
                    "ADBE Spherize-0002",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Spherize",
                    vec![
                        Child::Property(number("ADBE Spherize-0001", 270.0)),
                        Child::Property(property(
                            "ADBE Spherize-0002",
                            Stream::Static(Value::Vector2([0.25, 0.75])),
                        )),
                    ],
                ),
                group(
                    "ADBE Spherize",
                    vec![Child::Property(number("ADBE Spherize-0001", 40.0))],
                ),
            ],
            vec![("ADBE Spherize", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["spherize"], 270.0, "{fx}");
        assert_eq!(fx[1]["spherize"], 40.0, "{fx}");
        assert_ne!(fx[0]["center"], fx[1]["center"], "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    /// A grid's lines are 1 px thinner than its border says, and half as
    /// wide below 2 px, about the middle of the px its points name; its
    /// cells keep their size.
    #[test]
    fn a_grid_takes_its_lines_as_they_are_drawn() {
        let point = |x: f64, y: f64| Control::Point {
            default: vec![x, y],
        };
        let definition = EffectDefinition {
            name: "Grid".into(),
            parameters: vec![
                parameter("ADBE Grid-0000", Control::Layer),
                parameter("ADBE Grid-0001", point(0.5, 0.5)),
                parameter("ADBE Grid-0003", point(0.6, 0.6)),
                parameter("ADBE Grid-0006", slider(5.0, 0.0, 4000.0)),
            ],
        };
        let at = |x: f64, y: f64| Stream::Static(Value::Vector2([x, y]));
        let import = defined(
            vec![
                group(
                    "ADBE Grid",
                    vec![
                        Child::Property(property("ADBE Grid-0001", at(0.0, 0.0))),
                        Child::Property(property("ADBE Grid-0003", at(0.5, 0.5))),
                        Child::Property(number("ADBE Grid-0006", 2.0)),
                    ],
                ),
                group("ADBE Grid", vec![]),
                group(
                    "ADBE Grid",
                    vec![Child::Property(number("ADBE Grid-0006", 1.0))],
                ),
                group(
                    "ADBE Grid",
                    vec![Child::Property(number("ADBE Grid-0006", 0.0))],
                ),
            ],
            vec![("ADBE Grid", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["grid"], 1, "{fx}");
        assert_eq!(fx[1]["grid"], 4, "the definition's own border: {fx}");
        // A line 1 px wide is half seen, not lost.
        assert_eq!(fx[2]["grid"], 0.5, "{fx}");
        assert_eq!(fx[3]["grid"], 0, "{fx}");
        let number = |i: usize, key: &str, dim: usize| {
            let n = fx[i][key][dim].as_f64();
            n.unwrap_or_else(|| panic!("{key} {dim} of {fx}"))
        };
        for dim in 0..2 {
            // From 0 to half the layer, and from its middle a tenth on.
            let half = number(0, "corner", dim) - number(0, "anchor", dim);
            let tenth = number(1, "corner", dim) - number(1, "anchor", dim);
            assert!((tenth * 5.0 - half).abs() < 1e-3, "{fx}");
            let middle = number(1, "anchor", dim) - number(0, "anchor", dim);
            assert!((middle - half).abs() < 1e-3, "{fx}");
            // Points of whole px lie half a px in.
            assert_eq!(number(0, "anchor", dim).rem_euclid(1.0), 0.5, "{fx}");
        }
        assert!(import.mapping.by_what().is_empty());
    }

    /// A block dissolve takes its completion as a share and its blocks in
    /// px; a feather, which it does not draw, is reported.
    #[test]
    fn a_block_dissolve_takes_its_completion_and_blocks() {
        let import = imported(vec![
            group(
                "ADBE Block Dissolve",
                vec![
                    Child::Property(number("ADBE Block Dissolve-0001", 25.0)),
                    Child::Property(number("ADBE Block Dissolve-0002", 40.0)),
                    Child::Property(number("ADBE Block Dissolve-0003", 30.0)),
                    Child::Property(number("ADBE Block Dissolve-0005", 0.0)),
                ],
            ),
            group(
                "ADBE Block Dissolve",
                vec![
                    Child::Property(number("ADBE Block Dissolve-0004", 6.0)),
                    Child::Property(number("ADBE Block Dissolve-0005", 1.0)),
                ],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["block-dissolve"], 0.25, "{fx}");
        assert_eq!(fx[0]["block-width"], 40.0, "{fx}");
        assert_eq!(fx[0]["block-height"], 30.0, "{fx}");
        assert_eq!(fx[0]["edges"], "hard", "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(
            what,
            [
                "a `edges` the scene does not have",
                "a feather softening the blocks' edges"
            ]
        );
    }

    fn slider(default: f64, min: f64, max: f64) -> Control {
        Control::Slider {
            default,
            min: Some(min),
            max: Some(max),
            percent: false,
        }
    }

    /// Noise takes its amount in percent as a share, and Use Color Noise
    /// and Clip Result Values as settings; a checkbox the project leaves
    /// out takes its definition's default, on.
    #[test]
    fn noise_takes_its_amount_and_its_two_checkboxes() {
        let definition = EffectDefinition {
            name: "Noise".into(),
            parameters: vec![
                parameter("ADBE Noise2-0000", Control::Layer),
                parameter("ADBE Noise2-0001", slider(0.0, 0.0, 100.0)),
                parameter("ADBE Noise2-0002", Control::Checkbox { default: true }),
                parameter("ADBE Noise2-0003", Control::Checkbox { default: true }),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Noise2",
                    vec![
                        Child::Property(number("ADBE Noise2-0001", 6.0)),
                        Child::Property(number("ADBE Noise2-0002", 0.0)),
                    ],
                ),
                group(
                    "ADBE Noise2",
                    vec![
                        Child::Property(number("ADBE Noise2-0001", 40.0)),
                        Child::Property(number("ADBE Noise2-0003", 0.0)),
                    ],
                ),
            ],
            vec![("ADBE Noise2", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["add-noise"], 0.06, "{fx}");
        assert_eq!(fx[0]["color"], "off", "{fx}");
        assert!(
            fx[0]["clipping"].is_null() || fx[0]["clipping"] == "on",
            "{fx}"
        );
        assert_eq!(fx[1]["add-noise"], 0.4, "{fx}");
        assert!(fx[1]["color"].is_null() || fx[1]["color"] == "on", "{fx}");
        assert_eq!(fx[1]["clipping"], "off", "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    /// Legacy Noise maps its amount in percent, colour-noise and clipping
    /// checkboxes, GPU-rendering selector, built-in `mix`, and animated keys
    /// onto `add-noise` (D210).
    #[test]
    fn legacy_noise_maps_to_add_noise() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, n: f64| Keyframe {
            time,
            value: Value::Number(n),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let definition = EffectDefinition {
            name: "Noise".into(),
            parameters: vec![
                parameter("ADBE Noise-0000", Control::Layer),
                parameter("ADBE Noise-0001", slider(0.0, 0.0, 100.0)),
                parameter("ADBE Noise-0002", Control::Checkbox { default: true }),
                parameter("ADBE Noise-0003", Control::Checkbox { default: true }),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Noise",
                    vec![
                        Child::Property(number("ADBE Noise-0000", 1.0)),
                        Child::Property(number("ADBE Noise-0001", 2.0)),
                        Child::Property(number("ADBE Force CPU GPU", 1.0)),
                        Child::Group(group(
                            "ADBE Effect Built In Params",
                            vec![Child::Property(number("ADBE Effect Mask Opacity", 75.0))],
                        )),
                    ],
                ),
                group(
                    "ADBE Noise",
                    vec![
                        Child::Property(number("ADBE Noise-0001", 3.0)),
                        Child::Property(number("ADBE Noise-0002", 0.0)),
                        Child::Property(number("ADBE Noise-0003", 0.0)),
                    ],
                ),
                group(
                    "ADBE Noise",
                    vec![Child::Property(property(
                        "ADBE Noise-0001",
                        Stream::Animated(vec![key(0.0, 0.0), key(1.0, 33.0)]),
                    ))],
                ),
            ],
            vec![("ADBE Noise", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["add-noise"], 0.02, "{fx}");
        assert_eq!(fx[0]["mix"], 0.75, "{fx}");
        assert!(fx[0]["color"].is_null() || fx[0]["color"] == "on", "{fx}");
        assert!(
            fx[0]["clipping"].is_null() || fx[0]["clipping"] == "on",
            "{fx}"
        );
        assert_eq!(fx[1]["add-noise"], 0.03, "{fx}");
        assert_eq!(fx[1]["color"], "off", "{fx}");
        assert_eq!(fx[1]["clipping"], "off", "{fx}");
        assert_eq!(
            fx[2],
            json!({
                "add-noise": 0,
                "anim": {
                    "amount": [
                        {"t": "0s", "v": 0, "curve": "linear"},
                        {"t": "1s", "v": 0.33}
                    ]
                }
            }),
            "{fx}"
        );
        assert!(
            import.mapping.by_what().is_empty(),
            "{:?}",
            import.mapping.by_what()
        );
    }

    /// A Fill whose Fill Mask names no mask (0, the path parameter's rest)
    /// fills the whole layer, as the scene's `fill` does: nothing is
    /// reported. One that names a mask is (D179).
    #[test]
    fn a_fill_that_names_no_mask_is_at_its_default() {
        let definition = |name: &str| EffectDefinition {
            name: name.into(),
            parameters: vec![
                parameter("ADBE Fill-0000", Control::Layer),
                parameter("ADBE Fill-0001", Control::Other { code: 12 }),
                parameter("ADBE Fill-0007", Control::Checkbox { default: false }),
            ],
        };
        let fill = |mask: f64| {
            group(
                "ADBE Fill",
                vec![
                    Child::Property(number("ADBE Fill-0001", mask)),
                    Child::Property(number("ADBE Fill-0007", 0.0)),
                ],
            )
        };
        let none =
            defined(vec![fill(0.0)], vec![("ADBE Fill", definition("Fill"))]).expect("imports");
        assert!(
            none.mapping.by_what().is_empty(),
            "{:?}",
            none.mapping.by_what()
        );
        let named =
            defined(vec![fill(1.0)], vec![("ADBE Fill", definition("Fill"))]).expect("imports");
        assert!(
            format!("{:?}", named.mapping.by_what()).contains("filling only inside a mask"),
            "{:?}",
            named.mapping.by_what()
        );
    }

    /// Posterize takes its level as it is, and its definition's 7 when
    /// the project leaves it out.
    #[test]
    fn a_posterize_takes_its_levels() {
        let definition = EffectDefinition {
            name: "Posterize".into(),
            parameters: vec![
                parameter("ADBE Posterize-0000", Control::Layer),
                parameter("ADBE Posterize-0001", slider(7.0, 2.0, 255.0)),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Posterize",
                    vec![Child::Property(number("ADBE Posterize-0001", 255.0))],
                ),
                group("ADBE Posterize", vec![]),
            ],
            vec![("ADBE Posterize", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["posterize"], 255.0, "{fx}");
        assert!(
            fx[1]["posterize"].is_null() || fx[1]["posterize"] == 7.0,
            "{fx}"
        );
        assert!(fx[1].get("posterize").is_some(), "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    /// Directional Blur, kept under the match name `ADBE Motion Blur`,
    /// takes its direction in degrees and its length in px as they are.
    #[test]
    fn a_directional_blur_takes_its_direction_and_length() {
        let definition = EffectDefinition {
            name: "Directional Blur".into(),
            parameters: vec![
                parameter("ADBE Motion Blur-0000", Control::Layer),
                parameter("ADBE Motion Blur-0001", Control::Angle { default: 0.0 }),
                parameter("ADBE Motion Blur-0002", slider(0.0, 0.0, 1000.0)),
            ],
        };
        let import = defined(
            vec![group(
                "ADBE Motion Blur",
                vec![
                    Child::Property(number("ADBE Motion Blur-0001", -316.0)),
                    Child::Property(number("ADBE Motion Blur-0002", 500.0)),
                ],
            )],
            vec![("ADBE Motion Blur", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["directional-blur"], 500.0, "{fx}");
        assert_eq!(fx[0]["direction"], -316.0, "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    /// CC Lens takes its centre as a point of the layer, its Size as a
    /// radius in px (Size 100 spans the diagonal of the layer's effect
    /// space) and its convergence in percent as a share; a convergence the
    /// project leaves out takes its definition's 100, a share of 1.
    #[test]
    fn a_lens_takes_its_centre_size_and_convergence() {
        let definition = EffectDefinition {
            name: "CC Lens".into(),
            parameters: vec![
                parameter("CC Lens-0000", Control::Layer),
                parameter(
                    "CC Lens-0001",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
                parameter("CC Lens-0002", slider(50.0, 0.0, 500.0)),
                parameter("CC Lens-0003", slider(100.0, -200.0, 100.0)),
            ],
        };
        let import = defined(
            vec![
                group(
                    "CC Lens",
                    vec![
                        Child::Property(property(
                            "CC Lens-0001",
                            Stream::Static(Value::Vector2([0.5, 0.85])),
                        )),
                        Child::Property(number("CC Lens-0002", 500.0)),
                    ],
                ),
                group(
                    "CC Lens",
                    vec![Child::Property(number("CC Lens-0003", -150.0))],
                ),
            ],
            vec![("CC Lens", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        // Size 500 spans five diagonals of the layer's effect space, here its
        // 200 by 100 px composition: a radius of 2.5 * hypot(200, 100) px.
        assert_eq!(fx[0]["lens"], 559.016994, "{fx}");
        assert!(
            fx[0]["convergence"].is_null() || fx[0]["convergence"] == 1.0,
            "{fx}"
        );
        assert_eq!(fx[1]["convergence"], -1.5, "{fx}");
        assert_ne!(fx[0]["center"], fx[1]["center"], "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    #[test]
    fn wave_warp_takes_its_wave_shape_pinning_and_parameters() {
        let definition = EffectDefinition {
            name: "Wave Warp".into(),
            parameters: vec![
                parameter("ADBE Wave Warp-0000", Control::Layer),
                parameter(
                    "ADBE Wave Warp-0001",
                    Control::Popup {
                        default: 1,
                        choices: vec![
                            "Sine".into(),
                            "Square".into(),
                            "Triangle".into(),
                            "Sawtooth".into(),
                            "Circle".into(),
                            "Semicircle".into(),
                            "Unpinned".into(),
                            "Noise".into(),
                            "Smooth Noise".into(),
                        ],
                    },
                ),
                parameter("ADBE Wave Warp-0002", slider(10.0, -10_000.0, 10_000.0)),
                parameter("ADBE Wave Warp-0003", slider(50.0, 1.0, 100_000.0)),
                parameter("ADBE Wave Warp-0004", slider(90.0, -32_000.0, 32_000.0)),
                parameter("ADBE Wave Warp-0005", slider(1.0, -100.0, 100.0)),
                parameter(
                    "ADBE Wave Warp-0006",
                    Control::Popup {
                        default: 1,
                        choices: vec![
                            "None".into(),
                            "All Edges".into(),
                            "Left Edge".into(),
                            "Right Edge".into(),
                            "Top Edge".into(),
                            "Bottom Edge".into(),
                            "Vertical Edges".into(),
                            "Horizontal Edges".into(),
                        ],
                    },
                ),
                parameter("ADBE Wave Warp-0007", slider(0.0, -32_000.0, 32_000.0)),
                parameter("ADBE Wave Warp-0008", slider(1.0, 1.0, 3.0)),
            ],
        };
        let import = defined(
            vec![group(
                "ADBE Wave Warp",
                vec![
                    Child::Property(number("ADBE Wave Warp-0001", 2.0)),
                    Child::Property(number("ADBE Wave Warp-0002", 13.0)),
                    Child::Property(number("ADBE Wave Warp-0003", 171.3)),
                    Child::Property(number("ADBE Wave Warp-0004", 58.0)),
                    Child::Property(number("ADBE Wave Warp-0005", 0.0)),
                    Child::Property(number("ADBE Wave Warp-0006", 2.0)),
                    Child::Property(number("ADBE Wave Warp-0007", 694.0)),
                    Child::Property(number("ADBE Wave Warp-0008", 2.0)),
                ],
            )],
            vec![("ADBE Wave Warp", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["wave-warp"], 13.0, "{fx}");
        assert_eq!(fx[0]["width"], 171.3, "{fx}");
        assert_eq!(fx[0]["direction"], 58.0, "{fx}");
        assert_eq!(fx[0]["speed"], 0.0, "{fx}");
        assert_eq!(fx[0]["phase"], 694.0, "{fx}");
        assert_eq!(fx[0]["shape"], "square", "{fx}");
        assert_eq!(fx[0]["pinning"], "all", "{fx}");
        assert!(
            import.mapping.by_what().is_empty(),
            "{:?}",
            import.mapping.by_what()
        );
    }

    fn cc_radial_blur() -> EffectDefinition {
        EffectDefinition {
            name: "CC Radial Blur".into(),
            parameters: vec![
                parameter("CC Radial Blur-0000", Control::Layer),
                parameter(
                    "CC Radial Blur-0001",
                    Control::Popup {
                        default: 6,
                        choices: vec![],
                    },
                ),
                parameter("CC Radial Blur-0002", slider(0.0, -250.0, 250.0)),
                parameter("CC Radial Blur-0003", slider(50.0, 10.0, 100.0)),
                parameter(
                    "CC Radial Blur-0004",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
            ],
        }
    }

    /// CC Radial Blur's Scratch is a spin taken evenly both ways, Amount
    /// × 1.5 degrees (D157); the other types keep Amount / 2. A type the
    /// project leaves out is the definition's default, Scratch.
    #[test]
    fn cc_radial_blur_scratch_is_a_spin_of_its_own_scale() {
        let blur = |kind: Option<f64>| {
            let mut children = vec![Child::Property(number("CC Radial Blur-0002", 33.0))];
            if let Some(kind) = kind {
                children.push(Child::Property(number("CC Radial Blur-0001", kind)));
            }
            group("CC Radial Blur", children)
        };
        let import = defined(
            vec![blur(Some(6.0)), blur(Some(1.0)), blur(None)],
            vec![("CC Radial Blur", cc_radial_blur())],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        for scratch in [&fx[0], &fx[2]] {
            assert_eq!(scratch["radial-blur"], 49.5, "{fx}");
            assert_eq!(scratch["type"], "spin", "{fx}");
            assert_eq!(scratch["stretch"], "across", "{fx}");
        }
        assert_eq!(fx[1]["radial-blur"], 16.5, "{fx}");
        assert!(fx[1]["type"].is_null() || fx[1]["type"] == "zoom", "{fx}");
        assert!(import.mapping.by_what().is_empty());
    }

    /// A setting whose expression holds one value takes that value, and
    /// picks the rows it switches to; nothing is reported.
    #[test]
    fn a_setting_held_by_its_expression_takes_the_held_value() {
        let import = defined(
            vec![group(
                "CC Radial Blur",
                vec![
                    Child::Property(crate::test_support::build::expressed(
                        "CC Radial Blur-0001",
                        Stream::Static(Value::Number(1.0)),
                        "6",
                    )),
                    Child::Property(number("CC Radial Blur-0002", 33.0)),
                ],
            )],
            vec![("CC Radial Blur", cc_radial_blur())],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["type"], "spin", "{fx}");
        assert_eq!(fx[0]["radial-blur"], 49.5, "{fx}");
        assert!(
            import.mapping.by_what().is_empty(),
            "{:?}",
            import.mapping.by_what()
        );
    }

    /// A glow based on alpha (D140) says so, as one based on colour
    /// channels does when the project stores it; neither is reported.
    #[test]
    fn a_glow_takes_what_it_is_based_on() {
        let import = imported(vec![
            group(
                "ADBE Glo2",
                vec![
                    Child::Property(number("ADBE Glo2-0001", 1.0)),
                    Child::Property(number("ADBE Glo2-0007", 2.0)),
                ],
            ),
            group(
                "ADBE Glo2",
                vec![Child::Property(number("ADBE Glo2-0001", 2.0))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["based-on"], "alpha", "{fx}");
        assert_eq!(fx[0]["colors"], "a-and-b", "{fx}");
        assert_eq!(fx[1]["based-on"], "color-channels", "{fx}");
        assert!(
            import.mapping.by_what().is_empty(),
            "{:?}",
            import.mapping.by_what()
        );
    }

    /// An imported Fill replaces the layer's colour whatever its opacity,
    /// and fades the filled layer by it: the opacity is the scene fill's
    /// `layer-opacity`, and its own `opacity`, the mix with the layer's
    /// colour, stays whole.
    #[test]
    fn a_fills_opacity_fades_its_layer_and_does_not_mix_colours() {
        let import = imported(vec![
            group(
                "ADBE Fill",
                vec![Child::Property(number("ADBE Fill-0005", 0.75))],
            ),
            group("ADBE Fill", vec![]),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["layer-opacity"], 0.75, "{fx}");
        assert!(fx[0].get("opacity").is_none(), "{fx}");
        assert!(fx[1].get("layer-opacity").is_none(), "{fx}");
        assert!(
            import.mapping.by_what().is_empty(),
            "{:?}",
            import.mapping.by_what()
        );
    }

    /// On an adjustment layer the Fill's opacity mixes its colour into what
    /// is below, as m614 shows, rather than fading the composition: it is
    /// the scene fill's `opacity`, static or keyed, and nothing fades.
    #[test]
    fn a_fills_opacity_on_an_adjustment_layer_mixes_its_colour() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, n: f64| Keyframe {
            time,
            value: Value::Number(n),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let keyed = property(
            "ADBE Fill-0005",
            Stream::Animated(vec![key(0.0, 0.5), key(1.0, 0.0)]),
        );
        let import = adjusting_shape(vec![
            group(
                "ADBE Fill",
                vec![Child::Property(number("ADBE Fill-0005", 0.75))],
            ),
            group("ADBE Fill", vec![Child::Property(keyed)]),
            group("ADBE Fill", vec![]),
        ]);
        let layer = &import.json["layers"][0];
        assert_eq!(layer["adjust"], true, "{layer}");
        let fx = &layer["fx"];
        assert_eq!(fx[0]["opacity"], 0.75, "{fx}");
        assert!(fx[1]["anim"]["opacity"].is_array(), "{fx}");
        assert!(fx[2].get("opacity").is_none(), "{fx}");
        for (i, fill) in fx.as_array().expect("effects").iter().enumerate() {
            assert!(fill.get("layer-opacity").is_none(), "{i}: {fill}");
            assert!(fill["anim"].get("layer-opacity").is_none(), "{i}: {fill}");
            assert_eq!(
                fill.as_object()
                    .and_then(|f| f.keys().next())
                    .map(String::as_str),
                Some("fill")
            );
        }
    }

    /// The solid composite takes its opacities as shares and its blending
    /// mode by the project's menu, separators counted.
    #[test]
    fn a_solid_composite_takes_its_opacities_and_its_mode() {
        let black = Value::Color(crate::model::Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        });
        let import = imported(vec![
            group(
                "ADBE Solid Composite",
                vec![
                    Child::Property(number("ADBE Solid Composite-0001", 50.0)),
                    Child::Property(property("ADBE Solid Composite-0002", Stream::Static(black))),
                    Child::Property(number("ADBE Solid Composite-0003", 25.0)),
                    Child::Property(number("ADBE Solid Composite-0004", 5.0)),
                ],
            ),
            group(
                "ADBE Solid Composite",
                vec![Child::Property(number("ADBE Solid Composite-0004", 21.0))],
            ),
            group(
                "ADBE Solid Composite",
                vec![Child::Property(number("ADBE Solid Composite-0004", 2.0))],
            ),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(
            fx[0],
            json!({"solid-composite":[0,0,0,1],"source-opacity":0.5,"opacity":0.25,"mode":"screen"})
        );
        assert_eq!(fx[1]["mode"], "luminosity", "{fx}");
        // Code 2 is a separator, which no project can hold.
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["a `mode` the scene does not have"]);
    }

    /// The particle world reads its animation, particle type and colour
    /// map by its own menus, separators counted: a project's textured disc
    /// is 25, past the 22 entries the type's menu has without them.
    #[test]
    fn a_particle_world_reads_its_menus_with_their_separators() {
        let one = |animation: f64, shape: f64, colors: f64| {
            group(
                "CC Particle World",
                vec![
                    Child::Property(number("CC Particle World-0004", 2.0)),
                    Child::Property(number("CC Particle World-0015", animation)),
                    Child::Property(number("CC Particle World-0023", shape)),
                    Child::Property(number("CC Particle World-0028", colors)),
                ],
            )
        };
        let import = imported(vec![
            one(3.0, 5.0, 5.0),
            one(11.0, 25.0, 1.0),
            one(7.0, 12.0, 2.0),
            one(13.0, 15.0, 2.0),
            // A separator of each menu, then entries not established.
            one(4.0, 3.0, 3.0),
            one(14.0, 6.0, 4.0),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        let settings = |i: usize| {
            ["animation", "shape", "color-map"].map(|key| fx[i][key].as_str().unwrap_or("-"))
        };
        assert_eq!(
            settings(0),
            ["cone-axis", "faded-sphere", "origin-constant"],
            "{fx}"
        );
        assert_eq!(
            settings(1),
            ["jet-sideways", "textured-quad", "custom"],
            "{fx}"
        );
        assert_eq!(
            settings(2),
            ["twirly", "quad-polygon", "birth-to-death"],
            "{fx}"
        );
        assert_eq!(
            settings(3),
            ["fractal-omni", "tri-polygon", "birth-to-death"],
            "{fx}"
        );
        assert_eq!(settings(4), ["-", "-", "-"], "{fx}");
        assert_eq!(settings(5), ["-", "-", "-"], "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(
            what,
            [
                "a `animation` the scene does not have",
                "a `color-map` the scene does not have",
                "a `shape` the scene does not have",
            ],
            "{fx}"
        );
    }

    /// Each generator reads its blending mode by its own menu: fractal
    /// noise has no colour mode, and the grid's third is a stencil.
    #[test]
    fn generators_read_their_blending_modes_by_their_own_menus() {
        let one = |name: &str, code: f64| {
            group(
                name,
                vec![Child::Property(number(
                    &format!(
                        "{name}-{}",
                        match name {
                            "ADBE Fractal Noise" => "0030",
                            _ => "0014",
                        }
                    ),
                    code,
                ))],
            )
        };
        let import = imported(vec![
            one("ADBE Fractal Noise", 5.0),
            one("ADBE Fractal Noise", 6.0),
            one("ADBE Fractal Noise", 21.0),
            one("ADBE 4ColorGradient", 21.0),
            one("ADBE 4ColorGradient", 22.0),
            one("ADBE Grid", 3.0),
            one("ADBE Grid", 7.0),
            one("ADBE Grid", 4.0),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        let modes: Vec<&str> = (0..7)
            .map(|i| fx[i]["mode"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(
            modes,
            [
                "multiply",
                "screen",
                "luminosity",
                "color",
                "luminosity",
                "stencil-alpha",
                "screen"
            ],
            "{fx}"
        );
        // Code 4 of the grid's menu is a separator.
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["a `mode` the scene does not have"]);
    }

    /// A radial blur's type is several settings at once: which lines, which
    /// stretch of them, whether it fades and, for the spin/zoom blur, that
    /// its edges repeat. Scratch is a spin (D157); the
    /// spin/zoom blur's zoom takes Amount as a percentage of the distance,
    /// half either side of each pixel.
    #[test]
    fn radial_blurs_take_their_streaks_from_their_type() {
        let center = |match_name: &str| {
            Child::Property(property(
                match_name,
                Stream::Static(Value::Vector2([0.25, 0.5])),
            ))
        };
        let definition = EffectDefinition {
            name: "CC Radial Blur".into(),
            parameters: vec![
                parameter("CC Radial Blur-0000", Control::Layer),
                parameter(
                    "CC Radial Blur-0004",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
            ],
        };
        let import = defined(
            vec![
                group(
                    "CC Radial Blur",
                    vec![
                        Child::Property(number("CC Radial Blur-0001", 2.0)),
                        Child::Property(number("CC Radial Blur-0002", 100.0)),
                        center("CC Radial Blur-0004"),
                    ],
                ),
                group(
                    "ADBE Radial Blur",
                    vec![
                        Child::Property(number("ADBE Radial Blur-0001", 10.0)),
                        Child::Property(number("ADBE Radial Blur-0003", 1.0)),
                        Child::Property(number("ADBE Radial Blur-0004", 2.0)),
                    ],
                ),
                group(
                    "CC Radial Blur",
                    vec![Child::Property(number("CC Radial Blur-0001", 6.0))],
                ),
                group(
                    "ADBE Radial Blur",
                    vec![
                        Child::Property(number("ADBE Radial Blur-0001", 4.0)),
                        Child::Property(number("ADBE Radial Blur-0003", 2.0)),
                    ],
                ),
            ],
            vec![("CC Radial Blur", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(
            fx[0],
            json!({"radial-blur":50,"type":"zoom","stretch":"behind","fade":"linear","center":[50,50]}),
            "{fx}"
        );
        for (i, amount, kind) in [(1, 10, "spin"), (3, 4, "zoom")] {
            assert_eq!(fx[i]["radial-blur"], amount, "{fx}");
            assert_eq!(fx[i]["type"], kind, "{fx}");
            assert_eq!(fx[i]["stretch"], "across", "{fx}");
            assert_eq!(fx[i]["fade"], "none", "{fx}");
            assert_eq!(fx[i]["edges"], "repeat", "{fx}");
        }
        // `CC Radial Blur` keeps the default edges.
        assert_eq!(fx[0].get("edges"), None, "{fx}");
        // Scratch spins both ways about the pixel (D157).
        assert_eq!(fx[2]["type"], "spin", "{fx}");
        assert_eq!(fx[2]["stretch"], "across", "{fx}");
        assert!(import.mapping.by_what().is_empty(), "{fx}");
    }

    /// A vector blur keeps its amount, angle and softness as they are and
    /// takes its type and the level it reads by the project's codes.
    #[test]
    fn a_vector_blur_takes_its_type_and_level() {
        let import = imported(vec![group(
            "CC Vector Blur",
            vec![
                Child::Property(number("CC Vector Blur-0001", 3.0)),
                Child::Property(number("CC Vector Blur-0002", 40.0)),
                Child::Property(number("CC Vector Blur-0003", 30.0)),
                Child::Property(number("CC Vector Blur-0004", 20.0)),
                Child::Property(number("CC Vector Blur-0006", 5.0)),
                Child::Property(number("CC Vector Blur-0007", 90.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(
            *fx,
            json!({"vector-blur":40,"type":"perpendicular","angle":30,"ridge-smoothness":20,
                "map-level":"luminance","softness":90}),
            "{fx}"
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A lens blur takes its radius in px, its iris and its edges; a gain
    /// on its highlights is reported.
    #[test]
    fn a_lens_blur_takes_its_iris_and_reports_a_gain() {
        let import = imported(vec![group(
            "ADBE Camera Lens Blur",
            vec![
                Child::Property(number("ADBE Camera Lens Blur-0001", 20.0)),
                Child::Property(number("ADBE Camera Lens Blur-0003", 3.0)),
                Child::Property(number("ADBE Camera Lens Blur-0004", 50.0)),
                Child::Property(number("ADBE Camera Lens Blur-0005", 1.06)),
                Child::Property(number("ADBE Camera Lens Blur-0017", 100.0)),
                Child::Property(number("ADBE Camera Lens Blur-0018", 0.5)),
                Child::Property(number("ADBE Camera Lens Blur-0021", 1.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["lens-blur"], 20, "{fx}");
        assert_eq!(fx["iris"], "pentagon", "{fx}");
        assert_eq!(fx["roundness"], 0.5, "{fx}");
        assert_eq!(fx["aspect"], 1.06, "{fx}");
        assert_eq!(fx["edges"], "repeat", "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["highlights brightened before they spread"]);
    }

    /// A compound blur takes its maximum as its blurriness; a map centred
    /// on the layer and an inverted blur are settings.
    #[test]
    fn a_compound_blur_takes_its_maximum_and_its_map_settings() {
        let import = imported(vec![group(
            "ADBE Compound Blur",
            vec![
                Child::Property(number("ADBE Compound Blur-0002", 40.0)),
                Child::Property(number("ADBE Compound Blur-0003", 0.0)),
                Child::Property(number("ADBE Compound Blur-0004", 1.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(
            *fx,
            json!({"compound-blur":40,"placement":"center","inverted":"on"}),
            "{fx}"
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// CC Page Turn's definition as a project keeps it: its Classic UI and
    /// Front Page are not the menus' defaults.
    fn page_turn_definition() -> EffectDefinition {
        let popup = |default, choices: &[&str]| Control::Popup {
            default,
            choices: choices.iter().map(|c| (*c).into()).collect(),
        };
        EffectDefinition {
            name: "CC Page Turn".into(),
            parameters: vec![
                parameter("CC Page Turn-0000", Control::Layer),
                parameter(
                    "CC Page Turn-0008",
                    popup(
                        6,
                        &[
                            "Classic UI",
                            "(-",
                            "Top Left Corner",
                            "Top Right Corner",
                            "Bottom Left Corner",
                            "Bottom Right Corner",
                        ],
                    ),
                ),
                parameter(
                    "CC Page Turn-0001",
                    Control::Point {
                        default: vec![0.75, 0.5],
                    },
                ),
                parameter("CC Page Turn-0002", Control::Angle { default: -60.0 }),
                parameter("CC Page Turn-0003", slider(50.0, 4.0, 1_000.0)),
                parameter("CC Page Turn-0004", Control::Angle { default: -60.0 }),
                parameter(
                    "CC Page Turn-0007",
                    popup(1, &["Front & Back Page", "Back Page", "Front Page"]),
                ),
                parameter("CC Page Turn-0005", Control::Layer),
                parameter("CC Page Turn-0009", slider(85.0, 0.0, 100.0)),
            ],
        }
    }

    /// A page turned by its Classic UI to its front page is a page-turn:
    /// the fold position a point of the layer in px, its direction and
    /// radius as they are (D230).
    #[test]
    fn a_classic_page_turn_drawing_its_front_is_a_page_turn() {
        let import = defined(
            vec![group(
                "CC Page Turn",
                vec![
                    Child::Property(number("CC Page Turn-0008", 1.0)),
                    Child::Property(property(
                        "CC Page Turn-0001",
                        Stream::Static(Value::Vector2([0.25, 0.5])),
                    )),
                    Child::Property(number("CC Page Turn-0002", -15.0)),
                    Child::Property(number("CC Page Turn-0003", 180.0)),
                    Child::Property(number("CC Page Turn-0007", 3.0)),
                ],
            )],
            vec![("CC Page Turn", page_turn_definition())],
        )
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"page-turn":[50,50],"controls":"classic","direction":-15,"radius":180}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// Corner page-turn controls map to `controls`; a render with the back
    /// still draws the front and reports the back as unsupported.
    #[test]
    fn a_page_turn_by_a_corner_maps_and_its_back_is_unsupported() {
        let import = defined(
            vec![
                group(
                    "CC Page Turn",
                    vec![
                        Child::Property(number("CC Page Turn-0008", 6.0)),
                        Child::Property(number("CC Page Turn-0007", 3.0)),
                    ],
                ),
                group(
                    "CC Page Turn",
                    vec![
                        Child::Property(number("CC Page Turn-0008", 1.0)),
                        Child::Property(number("CC Page Turn-0007", 1.0)),
                    ],
                ),
                group("CC Page Turn", vec![]),
            ],
            vec![("CC Page Turn", page_turn_definition())],
        )
        .expect("imports");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["the back of a turned page (drawn as nothing)"]);
        assert_eq!(import.mapping.unsupported.len(), 2);
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([
                {"page-turn":[150,50],"controls":"bottom-right","direction":-60},
                {"page-turn":[150,50],"controls":"classic","direction":-60},
                {"page-turn":[150,50],"controls":"bottom-right","direction":-60},
            ])
        );
    }

    /// Card Wipe's position and rotation jitter amounts are drawn only at
    /// their definition's default, none, so a card wipe that jitters is
    /// reported; a jitter speed alone moves nothing and stays quiet.
    #[test]
    fn a_card_wipe_that_jitters_is_reported() {
        let definition = EffectDefinition {
            name: "Card Wipe".into(),
            parameters: [
                "APC CardWipeCam-0074",
                "APC CardWipeCam-0078",
                "APC CardWipeCam-0082",
                "APC CardWipeCam-0086",
                "APC CardWipeCam-0090",
                "APC CardWipeCam-0094",
            ]
            .iter()
            .map(|name| parameter(name, slider(0.0, 0.0, 360.0)))
            .collect(),
        };
        let import = defined(
            vec![
                group(
                    "APC CardWipeCam",
                    vec![
                        Child::Property(number("APC CardWipeCam-0082", 15.0)),
                        Child::Property(number("APC CardWipeCam-0090", 30.0)),
                    ],
                ),
                group(
                    "APC CardWipeCam",
                    vec![
                        Child::Property(number("APC CardWipeCam-0074", 0.0)),
                        Child::Property(number("APC CardWipeCam-0076", 5.0)),
                    ],
                ),
            ],
            vec![("APC CardWipeCam", definition)],
        )
        .expect("imports");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(
            what,
            ["card Y rotation jitter amount", "card Z jitter amount"]
        );
        assert_eq!(import.mapping.unsupported.len(), 2);
    }

    /// Transition preset control effects draw nothing and emit no unsupported
    /// diagnostics.
    #[test]
    fn transition_preset_controls_are_ignored_cleanly() {
        let import = imported(vec![
            group(
                "ADBE CM TransCard",
                vec![Child::Property(number("ADBE CM TransCard-0001", 50.0))],
            ),
            group(
                "ADBE CM TransFade",
                vec![Child::Property(number("ADBE CM TransFade-0001", 25.0))],
            ),
            group(
                "ADBE CM TransDissolve",
                vec![Child::Property(number("ADBE CM TransDissolve-0001", 75.0))],
            ),
        ])
        .expect("imports");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A time displacement takes its maximum time as its primary and its
    /// resolution as a property; a map centred on the layer is a setting.
    #[test]
    fn a_time_displacement_takes_its_time_and_resolution() {
        let import = imported(vec![group(
            "ADBE Time Displacement",
            vec![
                Child::Property(number("ADBE Time Displacement-0002", 0.5)),
                Child::Property(number("ADBE Time Displacement-0003", 30.0)),
                Child::Property(number("ADBE Time Displacement-0004", 0.0)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(
            *fx,
            json!({"time-displace":0.5,"resolution":30,"placement":"center"}),
            "{fx}"
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A mirror's centre is a point of the layer's effect space, a flat
    /// shape layer's composition from its top left (D120); one the project
    /// leaves out is its definition's, the right edge's middle.
    #[test]
    fn a_mirror_takes_its_centre_in_pixels_and_its_angle_in_degrees() {
        let definition = EffectDefinition {
            name: "Mirror".into(),
            parameters: vec![
                parameter("ADBE Mirror-0000", Control::Layer),
                parameter(
                    "ADBE Mirror-0001",
                    Control::Point {
                        default: vec![1.0, 0.5],
                    },
                ),
                parameter("ADBE Mirror-0002", Control::Angle { default: 0.0 }),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Mirror",
                    vec![
                        Child::Property(property(
                            "ADBE Mirror-0001",
                            Stream::Static(Value::Vector2([0.25, 0.5])),
                        )),
                        Child::Property(number("ADBE Mirror-0002", 90.0)),
                    ],
                ),
                group("ADBE Mirror", vec![]),
            ],
            vec![("ADBE Mirror", definition)],
        )
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"mirror":[50,50],"angle":90},{"mirror":[200,50]}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A lens takes its field of view in degrees and its axis in pixels;
    /// removing the lens, its field and its growth are settings. A lens
    /// fitted to keep the most pixels and growth without a limit are
    /// reported.
    #[test]
    fn a_lens_takes_its_field_axis_and_settings() {
        let popup = |default, choices: &[&str]| Control::Popup {
            default,
            choices: choices.iter().map(|c| (*c).into()).collect(),
        };
        let definition = EffectDefinition {
            name: "Lens".into(),
            parameters: vec![
                parameter("ADBE Optics Compensation-0000", Control::Layer),
                parameter(
                    "ADBE Optics Compensation-0001",
                    Control::Slider {
                        default: 0.0,
                        min: Some(0.0),
                        max: Some(180.0),
                        percent: false,
                    },
                ),
                parameter(
                    "ADBE Optics Compensation-0002",
                    Control::Checkbox { default: false },
                ),
                parameter(
                    "ADBE Optics Compensation-0003",
                    popup(1, &["Horizontal", "Vertical", "Diagonal"]),
                ),
                parameter(
                    "ADBE Optics Compensation-0004",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
                parameter(
                    "ADBE Optics Compensation-0005",
                    Control::Checkbox { default: false },
                ),
                parameter(
                    "ADBE Optics Compensation-0006",
                    popup(1, &["Off", "Max 2X", "Max 4X", "Unlimited"]),
                ),
            ],
        };
        let lens = |properties: Vec<Property>| {
            group(
                "ADBE Optics Compensation",
                properties.into_iter().map(Child::Property).collect(),
            )
        };
        let import = defined(
            vec![
                lens(vec![
                    number("ADBE Optics Compensation-0001", 52.5),
                    number("ADBE Optics Compensation-0002", 1.0),
                    number("ADBE Optics Compensation-0003", 3.0),
                    property(
                        "ADBE Optics Compensation-0004",
                        Stream::Static(Value::Vector2([0.5, 1.0])),
                    ),
                    number("ADBE Optics Compensation-0006", 2.0),
                ]),
                lens(vec![
                    number("ADBE Optics Compensation-0001", 50.0),
                    number("ADBE Optics Compensation-0005", 1.0),
                    number("ADBE Optics Compensation-0006", 4.0),
                ]),
            ],
            vec![("ADBE Optics Compensation", definition)],
        )
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([
                {"lens-distortion":52.5,"grow":"2x","distortion":"remove","field":"diagonal","center":[100,100]},
                {"lens-distortion":50,"center":[100,50]}
            ])
        );
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert!(
            what.contains(&"a lens fitted to keep the most pixels"),
            "{what:?}"
        );
        assert!(
            what.contains(&"a `grow` the scene does not have"),
            "{what:?}"
        );
    }

    /// A warp's points are fractions of the layer's effect space; each
    /// becomes the px it moves from where its parameter rests. Its quality
    /// changes nothing the scene draws.
    #[test]
    fn a_bezier_warp_takes_each_point_as_its_move_from_rest() {
        let point = |match_name: &str, default: [f64; 2]| {
            parameter(
                match_name,
                Control::Point {
                    default: default.to_vec(),
                },
            )
        };
        let definition = EffectDefinition {
            name: "Warp".into(),
            parameters: vec![
                parameter("ADBE BEZMESH-0000", Control::Layer),
                point("ADBE BEZMESH-0001", [0.0, 0.0]),
                point("ADBE BEZMESH-0002", [0.25, 0.0]),
                point("ADBE BEZMESH-0007", [1.0, 1.0]),
                parameter(
                    "ADBE BEZMESH-0014",
                    Control::Slider {
                        default: 8.0,
                        min: Some(1.0),
                        max: Some(10.0),
                        percent: false,
                    },
                ),
            ],
        };
        let vector = |match_name: &str, at: [f64; 2]| {
            Child::Property(property(match_name, Stream::Static(Value::Vector2(at))))
        };
        let import = defined(
            vec![group(
                "ADBE BEZMESH",
                vec![
                    vector("ADBE BEZMESH-0001", [-0.18, -0.26]),
                    vector("ADBE BEZMESH-0002", [0.5, -0.05]),
                    vector("ADBE BEZMESH-0007", [1.0, 1.0]),
                    Child::Property(number("ADBE BEZMESH-0014", 10.0)),
                ],
            )],
            vec![("ADBE BEZMESH", definition)],
        )
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"bezier-warp":[-36,-26],"bottom-right":[0,0],"top-handle-left":[50,-5]}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A corner pin's corners are fractions of the layer's effect space;
    /// each becomes the px it moves from where it rests, the lower left and
    /// lower right in the scene's clockwise order.
    #[test]
    fn a_corner_pin_takes_each_corner_as_its_move_from_rest() {
        let point = |match_name: &str, default: [f64; 2]| {
            parameter(
                match_name,
                Control::Point {
                    default: default.to_vec(),
                },
            )
        };
        let definition = EffectDefinition {
            name: "Corner Pin".into(),
            parameters: vec![
                parameter("ADBE Corner Pin-0000", Control::Layer),
                point("ADBE Corner Pin-0001", [0.0, 0.0]),
                point("ADBE Corner Pin-0002", [1.0, 0.0]),
                point("ADBE Corner Pin-0003", [0.0, 1.0]),
                point("ADBE Corner Pin-0004", [1.0, 1.0]),
            ],
        };
        let vector = |match_name: &str, at: [f64; 2]| {
            Child::Property(property(match_name, Stream::Static(Value::Vector2(at))))
        };
        let import = defined(
            vec![group(
                "ADBE Corner Pin",
                vec![
                    vector("ADBE Corner Pin-0001", [0.1, 0.05]),
                    vector("ADBE Corner Pin-0002", [0.9, 0.0]),
                    vector("ADBE Corner Pin-0003", [0.0, 1.0]),
                    vector("ADBE Corner Pin-0004", [1.05, 0.9]),
                ],
            )],
            vec![("ADBE Corner Pin", definition)],
        )
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"corner-pin":[20,5],"top-right":[-20,0],"bottom-left":[0,0],"bottom-right":[10,-10]}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// Find edges takes its inversion as which lines it draws, light on
    /// dark when on, and its blend as it is.
    #[test]
    fn found_edges_take_their_lines_and_blend() {
        let edges = |properties: Vec<Property>| {
            group(
                "ADBE Find Edges",
                properties.into_iter().map(Child::Property).collect(),
            )
        };
        let import = imported(vec![
            edges(vec![
                number("ADBE Find Edges-0001", 1.0),
                number("ADBE Find Edges-0002", 0.07),
            ]),
            edges(vec![number("ADBE Find Edges-0001", 0.0)]),
        ])
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([
                {"find-edges":"light-on-dark","blend":0.07},
                {"find-edges":"dark-on-light"}
            ])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A bevel takes its thickness in px, its light's angle in degrees,
    /// its colour and its intensity as they are.
    #[test]
    fn a_bevel_takes_its_light_as_it_is() {
        let import = imported(vec![group(
            "ADBE Bevel Alpha",
            vec![
                Child::Property(number("ADBE Bevel Alpha-0001", 20.0)),
                Child::Property(number("ADBE Bevel Alpha-0002", 122.0)),
                Child::Property(number("ADBE Bevel Alpha-0004", 0.8)),
            ],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        assert_eq!(fx["bevel"], 20, "{fx}");
        assert_eq!(fx["angle"], 122, "{fx}");
        assert_eq!(fx["intensity"], 0.8, "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// Strokes along contours take their threshold as a level, their
    /// settings by the definition's codes, and a blend mode the project
    /// leaves out from the definition, which is not the scene's default.
    /// Bunched strokes are reported.
    #[test]
    fn contour_strokes_take_their_settings_and_the_definitions_mode() {
        let definition = EffectDefinition {
            name: "Strokes".into(),
            parameters: vec![
                parameter("APC Vegas-0000", Control::Layer),
                parameter(
                    "APC Vegas-0008",
                    Control::Popup {
                        default: 2,
                        choices: ["Transparent", "Over", "Under", "Stencil"]
                            .map(String::from)
                            .to_vec(),
                    },
                ),
                parameter(
                    "APC Vegas-0026",
                    Control::Popup {
                        default: 2,
                        choices: ["Bunched", "Even"].map(String::from).to_vec(),
                    },
                ),
            ],
        };
        let strokes = |properties: Vec<Property>| {
            group(
                "APC Vegas",
                properties.into_iter().map(Child::Property).collect(),
            )
        };
        let import = defined(
            vec![
                strokes(vec![
                    number("APC Vegas-0008", 1.0),
                    number("APC Vegas-0012", 51.0),
                    number("APC Vegas-0020", 3.0),
                    number("APC Vegas-0024", 0.6),
                    number("APC Vegas-0028", 1.0),
                    number("APC Vegas-0030", 221.0),
                    number("APC Vegas-0032", 1.0),
                    number("APC Vegas-0051", 0.0),
                ]),
                strokes(vec![number("APC Vegas-0026", 1.0)]),
            ],
            vec![("APC Vegas", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["contour-strokes"], 3, "{fx}");
        assert_eq!(fx[0]["mode"], "transparent", "{fx}");
        assert_eq!(fx[0]["threshold"], 0.2, "{fx}");
        assert_eq!(fx[0]["length"], 0.6, "{fx}");
        assert_eq!(fx[0]["segments"], 1, "{fx}");
        assert_eq!(fx[0]["rotation"], 221, "{fx}");
        assert_eq!(fx[0]["random-phase"], "on", "{fx}");
        assert_eq!(fx[1]["mode"], "over", "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["strokes bunched together round their contour"]);
    }

    #[test]
    fn a_displacement_map_names_its_map_layer() {
        let map = |layer: u32| {
            group(
                "ADBE Displacement Map",
                vec![
                    Child::Property(property(
                        "ADBE Displacement Map-0001",
                        Stream::Static(Value::Layer(layer)),
                    )),
                    Child::Property(number("ADBE Displacement Map-0003", 20.0)),
                ],
            )
        };
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![Child::Group(map(7)), Child::Group(map(1))],
        ))];
        let mut noise = layer(7, "Noise", vec![]);
        noise.kind = LayerKind::Shape;
        let project = project(vec![(2, "Main", comp(vec![shape, noise], 2.0))]);
        let import = import(&project, &Options::default()).expect("imports");
        let shape = import.json["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["id"] == "shape"))
            .expect("the shape layer");
        assert_eq!(shape["fx"][0]["map"], "noise", "{shape}");
        assert_eq!(shape["fx"][0]["displacement-map"], 20, "{shape}");
        // A map that is the layer itself is what the effect reads anyway.
        assert!(shape["fx"][1].get("map").is_none(), "{shape}");
    }

    #[test]
    fn stereo_3d_imports_convergence_and_vertical_according_to_units() {
        let stereo = |units: Option<f64>| {
            let mut children = vec![
                Child::Property(number("ADBE 3D Glasses2-0003", 19.0)),
                Child::Property(number("ADBE 3D Glasses2-0007", 25.0)),
                Child::Property(number("ADBE 3D Glasses2-0005", 12.0)),
            ];
            if let Some(code) = units {
                children.push(Child::Property(number("ADBE 3D Glasses2-0008", code)));
            }
            group("ADBE 3D Glasses2", children)
        };
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![
                Child::Group(stereo(None)),
                Child::Group(stereo(Some(1.0))),
                Child::Group(stereo(Some(2.0))),
            ],
        ))];
        let project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
        let import = import(&project, &Options::default()).expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        // Omitted is pixels in the project, which a scene must say; 1 is pixels too.
        assert_eq!(fx[0]["stereo-3d"], 19, "{fx}");
        assert_eq!(fx[0]["vertical"], 25, "{fx}");
        assert_eq!(fx[0]["units"], "pixels", "{fx}");
        assert_eq!(fx[1]["stereo-3d"], 19, "{fx}");
        assert_eq!(fx[1]["vertical"], 25, "{fx}");
        assert_eq!(fx[1]["units"], "pixels", "{fx}");
        // 2 -> percent (scaled by 0.01).
        assert_eq!(fx[2]["stereo-3d"], 0.19, "{fx}");
        assert_eq!(fx[2]["vertical"], 0.25, "{fx}");
        assert_eq!(fx[2]["units"], "percent", "{fx}");
    }

    /// A matte names its layer and keeps the project's choices; one taken
    /// from the layer itself names none, and reads the layer before its
    /// effects.
    #[test]
    fn a_set_matte_names_its_matte_layer_and_its_choices() {
        let matte = |layer: u32, codes: &[(&str, f64)]| {
            let mut children = vec![Child::Property(property(
                "ADBE Set Matte3-0001",
                Stream::Static(Value::Layer(layer)),
            ))];
            children.extend(
                codes
                    .iter()
                    .map(|(name, code)| Child::Property(number(name, *code))),
            );
            group("ADBE Set Matte3", children)
        };
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![
                Child::Group(matte(
                    7,
                    &[
                        ("ADBE Set Matte3-0002", 5.0),
                        ("ADBE Set Matte3-0003", 1.0),
                        ("ADBE Set Matte3-0004", 0.0),
                        ("ADBE Set Matte3-0005", 0.0),
                        ("ADBE Set Matte3-0006", 0.0),
                    ],
                )),
                Child::Group(matte(1, &[("ADBE Set Matte3-0002", 1.0)])),
                Child::Group(matte(7, &[])),
            ],
        ))];
        let mut logo = layer(7, "Logo", vec![]);
        logo.kind = LayerKind::Shape;
        let project = project(vec![(2, "Main", comp(vec![shape, logo], 2.0))]);
        let import = import(&project, &Options::default()).expect("imports");
        let shape = import.json["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["id"] == "shape"))
            .expect("the shape layer");
        assert_eq!(
            shape["fx"],
            json!([
                {"set-matte":"luminance","matte":"logo","inverted":"on","behaviour":"center",
                 "composite":"off","premultiply":"off"},
                {"set-matte":"red"},
                {"set-matte":"alpha","matte":"logo"}
            ]),
            "{shape}"
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A blob names its blob layer, takes its level by the project's code
    /// and its softness, cut and light as they are; a light at a point,
    /// which it does not draw, is reported.
    #[test]
    fn a_blob_names_its_blob_layer_and_reports_a_light_at_a_point() {
        let blob = |codes: &[(&str, f64)]| {
            let mut children = vec![Child::Property(property(
                "CC Blobbylize-0002",
                Stream::Static(Value::Layer(7)),
            ))];
            children.extend(
                codes
                    .iter()
                    .map(|(name, code)| Child::Property(number(name, *code))),
            );
            group("CC Blobbylize", children)
        };
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        shape.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            vec![
                Child::Group(blob(&[
                    ("CC Blobbylize-0003", 4.0),
                    ("CC Blobbylize-0004", 16.5),
                    ("CC Blobbylize-0005", 13.0),
                    ("CC Blobbylize-0008", 50.0),
                    ("CC Blobbylize-0011", 95.0),
                ])),
                Child::Group(blob(&[
                    ("CC Blobbylize-0003", 6.0),
                    ("CC Blobbylize-0010", 2.0),
                ])),
            ],
        ))];
        let mut logo = layer(7, "Logo", vec![]);
        logo.kind = LayerKind::Shape;
        let project = project(vec![(2, "Main", comp(vec![shape, logo], 2.0))]);
        let import = import(&project, &Options::default()).expect("imports");
        let shape = import.json["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["id"] == "shape"))
            .expect("the shape layer");
        let fx = &shape["fx"];
        assert_eq!(fx[0]["blob"], 16.5, "{fx}");
        assert_eq!(fx[0]["layer"], "logo", "{fx}");
        assert_eq!(fx[0]["level"], "alpha", "{fx}");
        assert_eq!(fx[0]["cut-away"], 13, "{fx}");
        assert_eq!(fx[0]["intensity"], 50, "{fx}");
        assert_eq!(fx[0]["height"], 95, "{fx}");
        assert_eq!(fx[1]["level"], "lightness", "{fx}");
        let reported = format!("{:?}", import.mapping.unsupported);
        assert!(reported.contains("CC Blobbylize-0010"), "{reported}");
        assert!(!reported.contains("CC Blobbylize-0003"), "{reported}");
    }

    /// Shifted channels keep the project's choice for each channel, by its
    /// code.
    #[test]
    fn shifted_channels_keep_each_channels_choice() {
        let import = imported(vec![group(
            "ADBE Shift Channels",
            vec![
                Child::Property(number("ADBE Shift Channels-0001", 9.0)),
                Child::Property(number("ADBE Shift Channels-0002", 10.0)),
                Child::Property(number("ADBE Shift Channels-0003", 5.0)),
                Child::Property(number("ADBE Shift Channels-0004", 1.0)),
            ],
        )])
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"shift-channels":"full","red-from":"off","green-from":"luminance",
                    "blue-from":"alpha"}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A colour cycle writes its stored stops as four curves, keeps its
    /// choices by code, and reports a pixel selection it does not draw.
    #[test]
    fn a_colour_cycle_keeps_its_stops_and_choices() {
        let stops = [(0, [255, 0, 0, 0]), (65_535, [255, 230, 239, 255])];
        let cycle = |extra: Vec<Property>| {
            let mut children = vec![Child::Property(property(
                "APC Colorama-0012",
                Stream::Static(Value::Data(crate::map::cycle::tests::data(&stops, 0))),
            ))];
            children.extend(extra.into_iter().map(Child::Property));
            group("APC Colorama", children)
        };
        let import = imported(vec![
            cycle(vec![
                number("APC Colorama-0002", 6.0),
                number("APC Colorama-0016", 8.0),
                number("APC Colorama-0018", 0.0),
                number("APC Colorama-0014", 0.0),
                number("APC Colorama-0038", 2.0),
                number("APC Colorama-0036", 25.0),
            ]),
            cycle(vec![number("APC Colorama-0026", 2.0)]),
        ])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["color-cycle"], "lightness", "{fx}");
        assert_eq!(fx[0]["red"], "M 0,0 L 1,0.901961", "{fx}");
        assert_eq!(fx[0]["alpha"], "M 0,1 L 1,1", "{fx}");
        assert_eq!(fx[0]["modify"], "hue", "{fx}");
        assert_eq!(fx[0]["modify-alpha"], "off", "{fx}");
        assert_eq!(fx[0]["interpolate"], "off", "{fx}");
        assert_eq!(fx[0]["repetitions"], 2, "{fx}");
        assert_eq!(fx[0]["blend"], 0.25, "{fx}");
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert!(
            what.contains(&"a colour cycle kept to the pixels near a matching colour"),
            "{what:?}"
        );
    }

    /// A switched-off matte is kept, hidden, so it draws nothing and is
    /// not reported.
    #[test]
    fn a_switched_off_set_matte_is_hidden() {
        let mut off = group(
            "ADBE Set Matte3",
            vec![Child::Property(number("ADBE Set Matte3-0002", 1.0))],
        );
        off.enabled = false;
        let import = imported(vec![off]).expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"set-matte":"red","hidden":true}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A conversion the project leaves out is its definition's default,
    /// which is not the scene's.
    #[test]
    fn polar_coordinates_take_their_conversion_from_the_definition() {
        let definition = EffectDefinition {
            name: "Polar Coordinates".into(),
            parameters: vec![
                parameter("ADBE Polar Coordinates-0000", Control::Layer),
                parameter(
                    "ADBE Polar Coordinates-0001",
                    Control::Slider {
                        default: 0.0,
                        min: Some(0.0),
                        max: Some(1.0),
                        percent: false,
                    },
                ),
                parameter(
                    "ADBE Polar Coordinates-0002",
                    Control::Popup {
                        default: 2,
                        choices: vec!["Rect to Polar".into(), "Polar to Rect".into()],
                    },
                ),
            ],
        };
        let polar = |properties: Vec<Property>| {
            group(
                "ADBE Polar Coordinates",
                properties.into_iter().map(Child::Property).collect(),
            )
        };
        let import = defined(
            vec![
                polar(vec![
                    number("ADBE Polar Coordinates-0001", 0.81),
                    number("ADBE Polar Coordinates-0002", 1.0),
                ]),
                polar(vec![number("ADBE Polar Coordinates-0001", 1.0)]),
            ],
            vec![("ADBE Polar Coordinates", definition)],
        )
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([
                {"polar-coordinates":0.81,"conversion":"rect-to-polar"},
                {"polar-coordinates":1,"conversion":"polar-to-rect"}
            ])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    #[test]
    fn curves_come_from_the_data_kept_for_them() {
        let straight: &[[u16; 2]] = &[[0, 0], [255, 255]];
        let data = crate::map::curves::tests::data([
            &[[0, 0], [128, 160], [255, 255]],
            straight,
            straight,
            &[[0, 51], [255, 255]],
            straight,
        ]);
        let curves = |stream| {
            imported(vec![group(
                "ADBE CurvesCustom",
                vec![Child::Property(property("ADBE CurvesCustom-0001", stream))],
            )])
            .expect("imports")
        };
        let import = curves(Stream::Static(Value::Data(data.clone())));
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"curves":"M 0,0 L 0.501961,0.627451 L 1,1","blue":"M 0,0.2 L 1,1"}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
        let unread = curves(Stream::Static(Value::Data(data[..100].to_vec())));
        let what: Vec<&str> = unread.mapping.by_what().into_keys().collect();
        assert!(
            what.contains(&"curves kept in a layout the import does not read"),
            "{what:?}"
        );
    }

    #[test]
    fn animated_curves_move_from_key_to_key_on_shared_inputs() {
        use crate::model::{Interpolation, Keyframe};
        let straight: &[[u16; 2]] = &[[0, 0], [255, 255]];
        let key = |time: f64, rgb: &[[u16; 2]]| Keyframe {
            time,
            value: Value::Data(crate::map::curves::tests::data([
                rgb, straight, straight, straight, straight,
            ])),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let import = imported(vec![group(
            "ADBE CurvesCustom",
            vec![Child::Property(property(
                "ADBE CurvesCustom-0001",
                Stream::Animated(vec![
                    key(0.0, &[[0, 0], [129, 67], [255, 255]]),
                    key(0.5, &[[0, 0], [47, 33], [177, 184], [255, 255]]),
                ]),
            ))],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        let keys = fx["anim"]["rgb"].as_array().expect("an rgb track");
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0]["curve"], "linear");
        // Both keys on the inputs of both: 0, 47, 129, 177 and 255.
        let inputs =
            |key: &serde_json::Value| key["v"].as_str().unwrap().matches(['M', 'L']).count();
        assert_eq!((inputs(&keys[0]), inputs(&keys[1])), (5, 5));
        // The kind's key holds the first key's curve; the other curves stay
        // straight and are not written.
        assert_eq!(fx["curves"], keys[0]["v"]);
        assert!(fx.get("red").is_none());
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    /// A Hue/Saturation effect draws with the master its channel range
    /// data keeps, in degrees (whole turns kept) and percent; a master
    /// number at 0 is the effect's rest and is not written. The master
    /// sliders only show the panel's channel and are not read.
    #[test]
    fn hue_and_saturation_come_from_the_channel_range_data() {
        let data = |master| crate::map::hue::tests::data(master, [[0; 3]; 6]);
        let hue_saturation = |stream| {
            imported(vec![group(
                "ADBE HUE SATURATION",
                vec![
                    Child::Property(property("ADBE HUE SATURATION-0003", stream)),
                    Child::Property(property(
                        "ADBE HUE SATURATION-0004",
                        Stream::Static(Value::Number(90.0)),
                    )),
                ],
            )])
            .expect("imports")
        };
        let import = hue_saturation(Stream::Static(Value::Data(data([739, 0, 0]))));
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"hue-saturation": 739}])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
        let import = hue_saturation(Stream::Static(Value::Data(data([-113, -58, 2]))));
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"hue-saturation": -113, "saturation": -0.58, "lightness": 0.02}])
        );
        // Data laid out otherwise is reported, and the effect changes nothing.
        let unread = hue_saturation(Stream::Static(Value::Data(vec![0; 20])));
        assert_eq!(
            unread.json["layers"][0]["fx"],
            json!([{"hue-saturation": 0}])
        );
        let what: Vec<&str> = unread.mapping.by_what().into_keys().collect();
        assert!(
            what.contains(&"hue and saturation kept in a layout the import does not read"),
            "{what:?}"
        );
    }

    /// Keying `Master Hue` in an `.aep` project keys the channel range data:
    /// each key's master becomes a key of the scene's numbers, and a colour
    /// range's own change is reported with the master kept.
    #[test]
    fn keyed_channel_range_data_keys_the_master() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, master: [i32; 3], ranges: [[i32; 3]; 6]| Keyframe {
            time,
            value: Value::Data(crate::map::hue::tests::data(master, ranges)),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let import = imported(vec![group(
            "ADBE HUE SATURATION",
            vec![Child::Property(property(
                "ADBE HUE SATURATION-0003",
                Stream::Animated(vec![
                    key(0.0, [0, 0, 0], [[0; 3]; 6]),
                    key(1.0, [298, 0, 0], [[0; 3]; 6]),
                ]),
            ))],
        )])
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"][0];
        let keys = &fx["anim"]["hue"];
        assert_eq!(keys[0]["v"], json!(0), "{fx}");
        assert_eq!(keys[1]["v"], json!(298), "{fx}");
        assert!(fx["anim"].get("saturation").is_none(), "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
        let mut blues = [[0; 3]; 6];
        blues[4] = [30, 0, 0];
        let import = imported(vec![group(
            "ADBE HUE SATURATION",
            vec![Child::Property(property(
                "ADBE HUE SATURATION-0003",
                Stream::Static(key(0.0, [20, 0, 0], blues).value),
            ))],
        )])
        .expect("imports");
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([{"hue-saturation": 20}])
        );
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert!(
            what.contains(
                &"a hue, saturation or lightness change of one colour range (the master's is kept)"
            ),
            "{what:?}"
        );
    }

    #[test]
    fn color_balance_hls_maps_to_hue_saturation() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, n: f64| Keyframe {
            time,
            value: Value::Number(n),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let definition = EffectDefinition {
            name: "Color Balance (HLS)".into(),
            parameters: vec![
                parameter("ADBE Color Balance (HLS)-0000", Control::Layer),
                parameter(
                    "ADBE Color Balance (HLS)-0001",
                    Control::Angle { default: 0.0 },
                ),
                parameter("ADBE Color Balance (HLS)-0002", slider(0.0, -100.0, 100.0)),
                parameter("ADBE Color Balance (HLS)-0003", slider(0.0, -100.0, 100.0)),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Color Balance (HLS)",
                    vec![
                        Child::Property(number("ADBE Color Balance (HLS)-0000", 1.0)),
                        Child::Property(number("ADBE Color Balance (HLS)-0002", -100.0)),
                        Child::Property(number("ADBE Color Balance (HLS)-0003", -50.0)),
                        Child::Property(number("ADBE Force CPU GPU", 1.0)),
                        Child::Group(group(
                            "ADBE Effect Built In Params",
                            vec![Child::Property(number("ADBE Effect Mask Opacity", 75.0))],
                        )),
                    ],
                ),
                group(
                    "ADBE Color Balance (HLS)",
                    vec![
                        Child::Property(number("ADBE Color Balance (HLS)-0001", 135.0)),
                        Child::Property(number("ADBE Color Balance (HLS)-0003", 30.0)),
                    ],
                ),
                group(
                    "ADBE Color Balance (HLS)",
                    vec![
                        Child::Property(property(
                            "ADBE Color Balance (HLS)-0001",
                            Stream::Animated(vec![key(0.0, 0.0), key(1.0, 180.0)]),
                        )),
                        Child::Property(property(
                            "ADBE Color Balance (HLS)-0002",
                            Stream::Animated(vec![key(0.0, 0.0), key(1.0, -50.0)]),
                        )),
                    ],
                ),
            ],
            vec![("ADBE Color Balance (HLS)", definition)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(
            fx[0],
            json!({"hue-saturation": 0, "lightness": -1, "saturation": -0.5, "mix": 0.75}),
            "{fx}"
        );
        assert_eq!(
            fx[1],
            json!({"hue-saturation": 135, "saturation": 0.3}),
            "{fx}"
        );
        assert_eq!(
            fx[2],
            json!({
                "hue-saturation": 0,
                "anim": {
                    "hue": [
                        {"t": "0s", "v": 0, "curve": "linear"},
                        {"t": "1s", "v": 180}
                    ],
                    "lightness": [
                        {"t": "0s", "v": 0, "curve": "linear"},
                        {"t": "1s", "v": -0.5}
                    ]
                }
            }),
            "{fx}"
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    #[test]
    fn levels_come_from_the_data_kept_for_them() {
        use crate::map::levels::IDENTITY;
        let rgb = [0.137_255, 1.0, 2.1, 0.0, 1.0];
        let red = [0.066_667, 1.0, 1.14, 0.0, 1.0];
        let blue = [0.0, 0.8, 1.0, 0.1, 1.0];
        let data = crate::map::levels::tests::data(2, [rgb, red, IDENTITY, blue, IDENTITY]);
        let levels = |stream, enabled| {
            let mut effect = group(
                "ADBE Easy Levels2",
                vec![
                    Child::Property(property(
                        "ADBE Easy Levels2-0001",
                        Stream::Static(Value::Number(2.0)),
                    )),
                    Child::Property(property("ADBE Easy Levels2-0002", stream)),
                    // The sliders show the panel's channel as it last
                    // showed it, which the data overrules.
                    Child::Property(property(
                        "ADBE Easy Levels2-0003",
                        Stream::Static(Value::Number(0.5)),
                    )),
                ],
            );
            effect.enabled = enabled;
            imported(vec![effect]).expect("imports")
        };
        let import = levels(Stream::Static(Value::Data(data.clone())), true);
        assert_eq!(
            import.json["layers"][0]["fx"],
            json!([
                {"levels":1.14,"input-black":0.066667,"channel":"red"},
                {"levels":1,"input-white":0.8,"output-black":0.1,"channel":"blue"},
                {"levels":2.1,"input-black":0.137255}
            ])
        );
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
        // An effect turned off is off in every step.
        let off = levels(Stream::Static(Value::Data(data.clone())), false);
        let hidden: Vec<_> = off.json["layers"][0]["fx"]
            .as_array()
            .expect("effects")
            .iter()
            .map(|item| item["hidden"].clone())
            .collect();
        assert_eq!(hidden, vec![json!(true); 3]);
        let unread = levels(Stream::Static(Value::Data(data[..100].to_vec())), true);
        let what: Vec<&str> = unread.mapping.by_what().into_keys().collect();
        assert!(
            what.contains(&"levels kept in a layout the import does not read"),
            "{what:?}"
        );
    }

    #[test]
    fn pro_levels_maps_histogram_and_individual_channel_controls() {
        use crate::map::levels::IDENTITY;
        use crate::{Interpolation, Keyframe};
        let key = |time: f64, n: f64| Keyframe {
            time,
            value: Value::Number(n),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let data = crate::map::levels::tests::data(0, [IDENTITY; 5]);
        let effect = group(
            "ADBE Pro Levels2",
            vec![
                Child::Property(property(
                    "ADBE Pro Levels2-0002",
                    Stream::Static(Value::Data(data)),
                )),
                Child::Property(property(
                    "ADBE Pro Levels2-0008",
                    Stream::Static(Value::Number(0.51)),
                )),
                Child::Property(property(
                    "ADBE Pro Levels2-0011",
                    Stream::Static(Value::Number(0.1)),
                )),
                Child::Property(property(
                    "ADBE Pro Levels2-0036",
                    Stream::Animated(vec![key(0.0, 0.2), key(1.0, 0.9)]),
                )),
            ],
        );
        let import = imported(vec![effect]).expect("imports");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
        assert_eq!(
            import.json["layers"][0]["fx"][0],
            json!({"levels":1,"input-black":0.1,"channel":"red"})
        );
        assert_eq!(import.json["layers"][0]["fx"][1]["channel"], json!("alpha"));
        assert!(import.json["layers"][0]["fx"][1]["anim"]["output-white"].is_array());
        assert_eq!(
            import.json["layers"][0]["fx"][2],
            json!({"levels":1,"output-white":0.51})
        );
    }

    /// A 200 by 100 comp holding a 300 by 200 adjustment solid with the
    /// effect groups `effects`, imported.
    fn adjusting(effects: Vec<Group>) -> Import {
        let mut adjustment = layer(1, "Adjust", vec![]);
        adjustment.source = Some(9);
        adjustment.switches.adjustment = true;
        adjustment.properties.children = vec![Child::Group(group(
            "ADBE Effect Parade",
            effects.into_iter().map(Child::Group).collect(),
        ))];
        let mut project = project(vec![(2, "Main", comp(vec![adjustment], 2.0))]);
        project.effects.insert("ADBE Geometry2".into(), geometry());
        project.items.push(crate::model::Item {
            id: 9,
            name: "Adjustment Layer 1".into(),
            folder: None,
            kind: crate::model::ItemKind::Footage(crate::model::Footage {
                width: 300,
                height: 200,
                pixel_aspect: 1.0,
                frame_rate: 0.0,
                duration: 0.0,
                alpha: crate::model::AlphaMode::Straight,
                source: crate::model::Source::Solid {
                    color: crate::model::Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                },
            }),
        });
        import(&project, &Options::default()).expect("imports")
    }

    #[test]
    fn a_null_whose_anchor_the_project_leaves_out_rests_at_its_corner() {
        // A null over a 100 by 100 solid at the composition's centre, and a
        // child at its origin: the child sits where the null's position is.
        let mut null = layer(1, "Null 1", vec![]);
        null.source = Some(9);
        null.switches.null = true;
        let mut child = layer(2, "Child", vec![]);
        child.parent = Some(1);
        child.properties.children = vec![crate::test_support::build::transform(vec![
            crate::test_support::build::property(
                "ADBE Position",
                crate::model::Stream::Static(crate::model::Value::Vector3([0.0, 0.0, 0.0])),
            ),
        ])];
        let mut project = project(vec![(2, "Main", comp(vec![child, null], 2.0))]);
        project.items.push(crate::model::Item {
            id: 9,
            name: "Null 1".into(),
            folder: None,
            kind: crate::model::ItemKind::Footage(crate::model::Footage {
                width: 100,
                height: 100,
                pixel_aspect: 1.0,
                frame_rate: 0.0,
                duration: 0.0,
                alpha: crate::model::AlphaMode::Straight,
                source: crate::model::Source::Solid {
                    color: crate::model::Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                },
            }),
        });
        let import = import(&project, &Options::default()).expect("imports");
        let null = import.json["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["pivot"] == true)
            .expect("the null");
        assert!(
            null.get("anchor").is_none_or(|a| *a == json!([0, 0])),
            "{null}"
        );
    }

    #[test]
    fn an_adjustment_layer_adjusts_where_its_solid_is() {
        let import = adjusting(vec![transform(vec![number("ADBE Geometry2-0007", 90.0)])]);
        let layer = &import.json["layers"][0];
        assert_eq!(layer["adjust"], true);
        assert_eq!(layer["rect"], "300x200");
        assert_eq!(layer["fx"][0]["rotate"], 90);
        // Its points are in pixels of the solid, not the composition.
        assert_eq!(layer["fx"][0]["position"], json!([150, 100]));
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    #[test]
    fn an_adjustment_layer_without_an_effect_the_scene_draws_draws_nothing() {
        let import = adjusting(vec![group("ADBE Unsupported Example", vec![])]);
        let layer = &import.json["layers"][0];
        assert_eq!(layer["pivot"], true);
        assert!(
            layer.get("rect").is_none() && layer.get("adjust").is_none(),
            "{layer}"
        );
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert_eq!(what, ["`ADBE Unsupported Example`"]);
    }

    #[test]
    fn ramp_scatter_maps_static_default_and_animated_values() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, n: f64| Keyframe {
            time,
            value: Value::Number(n),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let ramp_def = EffectDefinition {
            name: "Gradient Ramp".into(),
            parameters: vec![
                parameter("ADBE Ramp-0000", Control::Layer),
                parameter(
                    "ADBE Ramp-0001",
                    Control::Point {
                        default: vec![0.5, 0.0],
                    },
                ),
                parameter(
                    "ADBE Ramp-0002",
                    Control::Color {
                        default: crate::model::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        },
                    },
                ),
                parameter(
                    "ADBE Ramp-0003",
                    Control::Point {
                        default: vec![0.5, 1.0],
                    },
                ),
                parameter(
                    "ADBE Ramp-0004",
                    Control::Color {
                        default: crate::model::Color {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        },
                    },
                ),
                parameter(
                    "ADBE Ramp-0005",
                    Control::Popup {
                        default: 1,
                        choices: vec!["Linear Ramp".into(), "Radial Ramp".into()],
                    },
                ),
                parameter(
                    "ADBE Ramp-0006",
                    Control::Slider {
                        default: 0.0,
                        min: Some(0.0),
                        max: Some(512.0),
                        percent: false,
                    },
                ),
                parameter(
                    "ADBE Ramp-0007",
                    Control::Slider {
                        default: 0.0,
                        min: Some(0.0),
                        max: Some(1.0),
                        percent: false,
                    },
                ),
            ],
        };
        let import = defined(
            vec![
                group(
                    "ADBE Ramp",
                    vec![Child::Property(number("ADBE Ramp-0006", 79.7))],
                ),
                group("ADBE Ramp", vec![]),
                group(
                    "ADBE Ramp",
                    vec![Child::Property(property(
                        "ADBE Ramp-0006",
                        Stream::Animated(vec![key(0.0, 0.0), key(1.0, 200.0)]),
                    ))],
                ),
            ],
            vec![("ADBE Ramp", ramp_def)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        assert_eq!(fx[0]["scatter"], 79.7, "{fx}");
        assert!(fx[1].get("scatter").is_none(), "{fx}");
        assert!(fx[2].get("scatter").is_none(), "{fx}");
        assert!(fx[2]["anim"]["scatter"].is_array(), "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }

    #[test]
    fn cc_radial_fast_blur_maps_defaults_modes_and_animated_center() {
        use crate::model::{Interpolation, Keyframe};
        let key = |time: f64, xy: [f64; 2]| Keyframe {
            time,
            value: Value::Vector2(xy),
            in_interpolation: Interpolation::Linear,
            out_interpolation: Interpolation::Linear,
            in_ease: Vec::new(),
            out_ease: Vec::new(),
            spatial: None,
            continuous: false,
            auto_bezier: false,
            roving: false,
            progress: Vec::new(),
        };
        let slider = |default, min, max| Control::Slider {
            default,
            min: Some(min),
            max: Some(max),
            percent: false,
        };
        let rfb_def = EffectDefinition {
            name: "CC Radial Fast Blur".into(),
            parameters: vec![
                parameter("CC Radial Fast Blur-0000", Control::Layer),
                parameter(
                    "CC Radial Fast Blur-0001",
                    Control::Point {
                        default: vec![0.5, 0.5],
                    },
                ),
                parameter("CC Radial Fast Blur-0002", slider(50.0, 0.0, 100.0)),
                parameter(
                    "CC Radial Fast Blur-0003",
                    Control::Popup {
                        default: 1,
                        choices: vec!["Standard".into(), "Brightest".into(), "Darkest".into()],
                    },
                ),
            ],
        };
        let import = defined(
            vec![
                group("CC Radial Fast Blur", vec![]),
                group(
                    "CC Radial Fast Blur",
                    vec![
                        Child::Property(number("CC Radial Fast Blur-0002", 72.0)),
                        Child::Property(number("CC Radial Fast Blur-0003", 2.0)),
                    ],
                ),
                group(
                    "CC Radial Fast Blur",
                    vec![
                        Child::Property(property(
                            "CC Radial Fast Blur-0001",
                            Stream::Animated(vec![key(0.0, [0.25, 0.5]), key(1.0, [0.75, 0.5])]),
                        )),
                        Child::Property(number("CC Radial Fast Blur-0003", 3.0)),
                    ],
                ),
            ],
            vec![("CC Radial Fast Blur", rfb_def)],
        )
        .expect("imports");
        let fx = &import.json["layers"][0]["fx"];
        // Comp size is 200x100, default center [0.5, 0.5] -> [100, 50], amount 50, mode standard.
        assert_eq!(fx[0]["radial-fast-blur"], 50.0, "{fx}");
        assert_eq!(fx[0]["center"], json!([100, 50]), "{fx}");
        assert!(fx[0].get("mode").is_none(), "{fx}");

        assert_eq!(fx[1]["radial-fast-blur"], 72.0, "{fx}");
        assert_eq!(fx[1]["mode"], "brightest", "{fx}");
        assert_eq!(fx[1]["center"], json!([100, 50]), "{fx}");

        assert_eq!(fx[2]["radial-fast-blur"], 50.0, "{fx}");
        assert_eq!(fx[2]["mode"], "darkest", "{fx}");
        assert_eq!(fx[2]["anim"]["center"][0]["v"], json!([50, 50]), "{fx}");
        assert_eq!(fx[2]["anim"]["center"][1]["v"], json!([150, 50]), "{fx}");
        assert!(
            import.mapping.unsupported.is_empty(),
            "{:?}",
            import.mapping.unsupported
        );
    }
}

/// The scene layer called `name` of `import`.
fn scene_layer<'i>(import: &'i Import, name: &str) -> &'i serde_json::Value {
    import.json["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .find(|l| l["id"] == name)
        .unwrap_or_else(|| panic!("no layer {name}"))
}

#[test]
fn a_layer_with_a_source_keeps_its_anchor_in_fractions_of_it() {
    use crate::model::{Ease, Interpolation, Keyframe, LayerKind, Spatial, Stream, Value};
    use crate::test_support::build::{comp, layer, project, property, solid, transform};
    use serde_json::json;
    let anchor = |stream| transform(vec![property("ADBE Anchor Point", stream)]);
    let at = |x, y| Stream::Static(Value::Vector3([x, y, 0.0]));
    let key = |time, x, y, tangent: [f64; 2]| Keyframe {
        time,
        value: Value::Vector3([x, y, 0.0]),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: vec![Ease {
            speed: 0.0,
            influence: 0.0,
        }],
        out_ease: vec![Ease {
            speed: 0.0,
            influence: 0.0,
        }],
        spatial: Some(Spatial {
            in_tangent: vec![-tangent[0], -tangent[1], 0.0],
            out_tangent: vec![tangent[0], tangent[1], 0.0],
            continuous: false,
            auto_bezier: false,
        }),
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    // A 300 by 200 solid anchored at a quarter of its width and its foot,
    // the same solid with keys and a bent path, a null over a 100 by 100
    // solid at its middle, and a shape layer, whose anchor is in pixels.
    let mut sized = layer(1, "Sized", vec![anchor(at(0.25, 1.0))]);
    sized.source = Some(9);
    let mut keyed = layer(
        2,
        "Keyed",
        vec![anchor(Stream::Animated(vec![
            key(0.0, 0.0, 0.0, [0.1, 0.0]),
            key(1.0, 1.0, 1.0, [0.0, 0.5]),
        ]))],
    );
    keyed.source = Some(9);
    let mut null = layer(3, "Null", vec![anchor(at(0.5, 0.5))]);
    null.source = Some(8);
    null.switches.null = true;
    let mut shape = layer(4, "Shape", vec![anchor(at(10.0, 20.0))]);
    shape.kind = LayerKind::Shape;
    let mut left_out = layer(5, "Left out", vec![]);
    left_out.source = Some(9);
    let mut project = project(vec![(
        2,
        "Main",
        comp(vec![sized, keyed, null, shape, left_out], 2.0),
    )]);
    project
        .items
        .extend([solid(9, 300, 200), solid(8, 100, 100)]);
    let import = import(&project, &Options::default()).expect("imports");
    assert_eq!(scene_layer(&import, "sized")["anchor"], json!([75, 200]));
    assert_eq!(scene_layer(&import, "null")["anchor"], json!([50, 50]));
    assert_eq!(scene_layer(&import, "shape")["anchor"], json!([10, 20]));
    assert_eq!(
        scene_layer(&import, "left-out")["anchor"],
        json!([150, 100])
    );
    let keys = &scene_layer(&import, "keyed")["anim"]["anchor"];
    assert_eq!(keys[0]["v"], json!([0, 0]));
    assert_eq!(keys[1]["v"], json!([300, 200]));
    // The path's handles are in pixels of the source too.
    assert_eq!(keys[0]["path"], json!([[30, 0], [0, -100]]));
}

#[test]
fn a_blend_mode_the_scene_has_is_written_and_another_reported() {
    use crate::BlendMode;
    let imported = |mode| {
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                c.layers
                    .iter_mut()
                    .for_each(|layer| layer.blend_mode = mode);
            }
        }
        import(&sample, &Options::default()).expect("the sample imports")
    };
    let screen = imported(BlendMode::Screen);
    assert_eq!(screen.json["layers"][0]["blend"], "screen");
    // The stencils, silhouettes, linear light and subtract, codes 17 to 20,
    // 31 and 37.
    for (mode, name) in [
        (BlendMode::Subtract, "subtract"),
        (BlendMode::StencilAlpha, "stencil-alpha"),
        (BlendMode::StencilLuma, "stencil-luma"),
        (BlendMode::SilhouetteAlpha, "silhouette-alpha"),
        (BlendMode::SilhouetteLuma, "silhouette-luma"),
        (BlendMode::LinearLight, "linear-light"),
    ] {
        let laid = imported(mode);
        assert_eq!(laid.json["layers"][0]["blend"], name);
        assert!(
            !laid
                .mapping
                .unsupported
                .iter()
                .any(|f| f.what.contains("blend mode")),
            "{name}"
        );
    }
    let dissolve = imported(BlendMode::Dissolve);
    assert!(dissolve.json["layers"][0].get("blend").is_none());
    assert!(
        dissolve
            .mapping
            .unsupported
            .iter()
            .any(|f| f.what == "the blend mode `dissolve`")
    );
}

#[test]
fn motion_blur_follows_the_switches_and_the_composition_keeps_its_shutter() {
    use crate::model::MotionBlur;
    use crate::test_support::build::{comp, layer, project};
    let imported = |on: bool| {
        let mut blurred = layer(1, "Ball", vec![]);
        blurred.kind = crate::model::LayerKind::Shape;
        blurred.switches.motion_blur = true;
        let main = crate::model::Composition {
            motion_blur: MotionBlur {
                on,
                angle: 360.0,
                phase: -180.0,
                samples: 8,
            },
            ..comp(vec![blurred], 2.0)
        };
        import(&project(vec![(5, "Main", main)]), &Options::default()).expect("it imports")
    };
    let on = imported(true);
    assert_eq!(on.json["shutter"], "360 -180 8");
    assert_eq!(on.json["layers"][0]["mblur"], true);
    let off = imported(false);
    assert!(off.json.get("shutter").is_none());
    assert!(off.json["layers"][0].get("mblur").is_none());
    assert!(
        off.mapping.unsupported.is_empty(),
        "{:?}",
        off.mapping.unsupported
    );
}

/// A null's switch blurs nothing in the original, so its pivot does not
/// take `mblur`, which would blur what it carries.
#[test]
fn a_null_does_not_carry_its_motion_blur_switch() {
    use crate::model::MotionBlur;
    use crate::test_support::build::{comp, layer, project};
    let mut null = layer(1, "Rig", vec![]);
    null.switches.motion_blur = true;
    null.switches.null = true;
    let main = crate::model::Composition {
        motion_blur: MotionBlur {
            on: true,
            angle: 180.0,
            phase: -90.0,
            samples: 16,
        },
        ..comp(vec![null], 2.0)
    };
    let imported =
        import(&project(vec![(5, "Main", main)]), &Options::default()).expect("it imports");
    assert_eq!(imported.json["layers"][0]["pivot"], true);
    assert!(imported.json["layers"][0].get("mblur").is_none());
}

#[test]
fn a_star_maps_its_rows_settings_and_defaults_and_reports_an_unknown_direction() {
    use crate::model::{Child, LayerKind};
    use crate::test_support::build::{comp, group, layer, number, point, project, property};
    let star = |properties: Vec<(&str, crate::model::Stream)>| {
        Child::Group(group(
            "ADBE Vector Shape - Star",
            properties
                .into_iter()
                .map(|(name, value)| Child::Property(property(name, value)))
                .collect(),
        ))
    };
    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    shape.properties.children = vec![Child::Group(group(
        "ADBE Root Vectors Group",
        vec![
            star(vec![
                ("ADBE Vector Star Type", number(2.0)),
                ("ADBE Vector Star Points", number(6.0)),
                ("ADBE Vector Star Position", point(3.0, -4.0)),
                ("ADBE Vector Star Rotation", number(30.0)),
                ("ADBE Vector Star Inner Radius", number(20.0)),
                ("ADBE Vector Star Outer Radius", number(80.0)),
                ("ADBE Vector Star Inner Roundess", number(10.0)),
                ("ADBE Vector Star Outer Roundess", number(67.0)),
                ("ADBE Vector Shape Direction", number(3.0)),
            ]),
            star(vec![]),
            star(vec![("ADBE Vector Shape Direction", number(2.0))]),
            star(vec![("ADBE Vector Shape Direction", number(4.0))]),
            Child::Group(group("ADBE Vector Graphic - Fill", vec![])),
        ],
    ))];
    let import = import(
        &project(vec![(2, "Main", comp(vec![shape], 2.0))]),
        &Options::default(),
    )
    .unwrap();
    let shapes = &import.json["layers"][0]["shapes"];
    assert_eq!(
        shapes[0],
        serde_json::json!({
            "star": 6, "type": "polygon", "position": [3, -4], "rotate": 30,
            "inner-radius": 20, "outer-radius": 80, "inner-roundness": 0.1,
            "outer-roundness": 0.67, "direction": "counterclockwise"
        })
    );
    // Left out, a star is the original's default: five points, 100 and 50 px.
    assert_eq!(shapes[1], serde_json::json!({ "star": 5 }));
    // The first of the two buttons, pressed.
    assert_eq!(
        shapes[2],
        serde_json::json!({ "star": 5, "direction": "clockwise" })
    );
    let found: Vec<(&str, &str)> = import
        .mapping
        .unsupported
        .iter()
        .map(|f| (f.at.as_str(), f.what.as_str()))
        .collect();
    assert_eq!(
        found,
        [(
            "Main/Shape/ADBE Root Vectors Group/ADBE Vector Shape - Star/ADBE Vector Shape Direction",
            "a `direction` the scene does not have"
        )]
    );
}

/// The sample project with `animators` in its title's text, imported: the
/// title's animators as the scene writes them, and what was reported
/// unsupported under them.
fn with_animators(animators: Vec<crate::model::Group>) -> (serde_json::Value, Vec<String>) {
    use crate::model::{Child, Group};
    use crate::test_support::build::group;
    let animators = Child::Group(group(
        "ADBE Text Animators",
        animators.into_iter().map(Child::Group).collect(),
    ));
    let mut sample = sample_project();
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            for layer in &mut c.layers {
                for child in &mut layer.properties.children {
                    if let Child::Group(Group {
                        match_name,
                        children,
                        ..
                    }) = child
                        && match_name == "ADBE Text Properties"
                    {
                        children.push(animators.clone());
                    }
                }
            }
        }
    }
    let import = import(&sample, &Options::default()).expect("the sample imports");
    let unsupported = import
        .mapping
        .unsupported
        .iter()
        .filter(|f| f.at.contains("ADBE Text Animators"))
        .map(|f| format!("{}: {}", f.at, f.what))
        .collect();
    (
        scene_layer(&import, "title")["animate"].clone(),
        unsupported,
    )
}

/// A text animator of `selectors` and `properties`, each a match name and
/// a number.
fn animator_of(
    selectors: Vec<crate::model::Group>,
    properties: &[(&str, f64)],
) -> crate::model::Group {
    use crate::model::Child;
    use crate::test_support::build::{group, number, property};
    group(
        "ADBE Text Animator",
        vec![
            Child::Group(group(
                "ADBE Text Selectors",
                selectors.into_iter().map(Child::Group).collect(),
            )),
            Child::Group(group(
                "ADBE Text Animator Properties",
                properties
                    .iter()
                    .map(|(name, n)| Child::Property(property(name, number(*n))))
                    .collect(),
            )),
        ],
    )
}

/// A selector of `match_name` with `rows`, each a match name and a number,
/// and `advanced` rows in its advanced group when there are any.
fn selector_of(
    match_name: &str,
    rows: &[(&str, f64)],
    advanced: &[(&str, f64)],
) -> crate::model::Group {
    use crate::model::Child;
    use crate::test_support::build::{group, number, property};
    let mut children: Vec<Child> = rows
        .iter()
        .map(|(name, n)| Child::Property(property(name, number(*n))))
        .collect();
    if !advanced.is_empty() {
        children.push(Child::Group(group(
            "ADBE Text Range Advanced",
            advanced
                .iter()
                .map(|(name, n)| Child::Property(property(name, number(*n))))
                .collect(),
        )));
    }
    group(match_name, children)
}

/// The template decode animator: a range in a random order of seed 2,
/// intersected by a wiggly selector, fades the characters it chooses and
/// turns them towards code point 155 anywhere in Unicode, right aligned.
/// A second animator offsets its characters by 19 within their groups.
/// Every row maps; nothing is unsupported.
#[test]
fn character_animators_wiggly_selectors_and_random_order_map() {
    let decode = animator_of(
        vec![
            selector_of(
                "ADBE Text Selector",
                &[("ADBE Text Percent Start", 40.0)],
                &[
                    ("ADBE Text Levels Min Ease", 100.0),
                    ("ADBE Text Randomize Order", 1.0),
                    ("ADBE Text Random Seed", 2.0),
                ],
            ),
            selector_of(
                "ADBE Text Wiggly Selector",
                &[
                    ("ADBE Text Selector Mode", 3.0),
                    ("ADBE Text Wiggly Max Amount", 80.0),
                    ("ADBE Text Wiggly Min Amount", 0.0),
                    ("ADBE Text Range Type2", 3.0),
                    ("ADBE Text Temporal Freq", 0.0),
                    ("ADBE Text Character Correlation", 0.0),
                    ("ADBE Text Temporal Phase", 90.0),
                    ("ADBE Text Spatial Phase", 45.0),
                    ("ADBE Text Wiggly Lock Dim", 1.0),
                    ("ADBE Text Wiggly Random Seed", 7.0),
                ],
                &[],
            ),
        ],
        &[
            ("ADBE Text Opacity", 0.0),
            ("ADBE Text Character Change Type", 3.0),
            ("ADBE Text Character Range", 2.0),
            ("ADBE Text Character Replace", 155.0),
        ],
    );
    let offset = animator_of(
        vec![selector_of("ADBE Text Selector", &[], &[])],
        &[
            ("ADBE Text Character Change Type", 1.0),
            ("ADBE Text Character Range", 1.0),
            ("ADBE Text Character Offset", 19.0),
        ],
    );
    let (animate, unsupported) = with_animators(vec![decode, offset]);
    assert_eq!(unsupported, Vec::<String>::new());
    assert_eq!(
        animate[0],
        serde_json::json!({
            "animator": [
                {"range": "char", "start": 0.4, "ease-low": 1, "order": "random", "seed": 2},
                {"wiggly": "word", "mode": "intersect", "max": 0.8, "min": 0, "wiggles": 0,
                 "correlation": 0, "time-phase": 90, "space-phase": 45, "lock": "together",
                 "seed": 7}
            ],
            "opacity": 0, "char-align": "right", "char-range": "unicode", "char-value": 155
        })
    );
    assert_eq!(
        animate[1],
        serde_json::json!({
            "animator": [{"range": "char"}],
            "char-align": "left", "char-range": "case-and-digits", "char-offset": 19
        })
    );
}

/// Randomize Order and Random Seed become the range's `order` and `seed`
/// (D163) in percent and index units alike, with nothing reported; off,
/// it is `first`, reading order, and the seed is kept as the project
/// stores it.
#[test]
fn a_ranges_random_order_and_seed_map_in_either_units() {
    let imported = |advanced: &[(&str, f64)]| {
        let selector = selector_of("ADBE Text Selector", &[], advanced);
        let animator = animator_of(vec![selector], &[("ADBE Text Opacity", 0.0)]);
        let (animate, unsupported) = with_animators(vec![animator]);
        assert_eq!(unsupported, Vec::<String>::new());
        animate[0]["animator"][0].clone()
    };
    let random = [
        ("ADBE Text Randomize Order", 1.0),
        ("ADBE Text Random Seed", 3.0),
    ];
    assert_eq!(
        imported(&random),
        serde_json::json!({"range": "char", "order": "random", "seed": 3})
    );
    let mut in_index = random.to_vec();
    in_index.push(("ADBE Text Range Units", 2.0));
    assert_eq!(
        imported(&in_index),
        serde_json::json!({"range": "char", "units": "index", "order": "random", "seed": 3})
    );
    assert_eq!(
        imported(&[
            ("ADBE Text Randomize Order", 0.0),
            ("ADBE Text Random Seed", 0.0)
        ]),
        serde_json::json!({"range": "char", "order": "first", "seed": 0})
    );
}

#[test]
fn a_range_in_index_units_takes_its_index_rows() {
    use crate::model::{Child, Group};
    use crate::test_support::build::{group, number, property};
    let selector = |units: f64| {
        let advanced = group(
            "ADBE Text Range Advanced",
            vec![Child::Property(property(
                "ADBE Text Range Units",
                number(units),
            ))],
        );
        let rows = [
            ("ADBE Text Percent Start", 20.0),
            ("ADBE Text Percent End", 60.0),
            ("ADBE Text Percent Offset", 10.0),
            ("ADBE Text Index Start", 1.0),
            ("ADBE Text Index End", 4.0),
            ("ADBE Text Index Offset", 7.0),
        ];
        let mut children: Vec<Child> = rows
            .into_iter()
            .map(|(name, n)| Child::Property(property(name, number(n))))
            .collect();
        children.push(Child::Group(advanced));
        group("ADBE Text Selector", children)
    };
    let imported = |units: f64| {
        let animator = group(
            "ADBE Text Animator",
            vec![
                Child::Group(group(
                    "ADBE Text Selectors",
                    vec![Child::Group(selector(units))],
                )),
                Child::Group(group(
                    "ADBE Text Animator Properties",
                    vec![Child::Property(property("ADBE Text Opacity", number(0.0)))],
                )),
            ],
        );
        let animators = Child::Group(group("ADBE Text Animators", vec![Child::Group(animator)]));
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    for child in &mut layer.properties.children {
                        if let Child::Group(Group {
                            match_name,
                            children,
                            ..
                        }) = child
                            && match_name == "ADBE Text Properties"
                        {
                            children.push(animators.clone());
                        }
                    }
                }
            }
        }
        let import = import(&sample, &Options::default()).expect("the sample imports");
        let range = scene_layer(&import, "title")["animate"][0]["animator"][0].clone();
        (range, import)
    };
    let (index, import) = imported(2.0);
    assert_eq!(
        index,
        serde_json::json!({"range": "char", "units": "index", "start": 1, "end": 4, "offset": 7})
    );
    assert!(
        import
            .mapping
            .unsupported
            .iter()
            .all(|f| !f.at.contains("ADBE Text Animators")),
        "{:?}",
        import.mapping.unsupported
    );
    let (percent, _) = imported(1.0);
    assert_eq!(
        percent,
        serde_json::json!({"range": "char", "units": "fraction", "start": 0.2, "end": 0.6, "offset": 0.1})
    );
}

#[test]
fn text_path_options_name_the_mask_and_become_style_keys() {
    use crate::model::{
        Child, Group, Interpolation, Keyframe, MaskSettings, Path, Stream, Value, Vertex,
    };
    use crate::test_support::build::{group, number, property};
    let arc = Path {
        closed: false,
        vertices: [[0.0, 0.0], [50.0, -20.0], [100.0, 0.0]]
            .map(|point| Vertex {
                point,
                in_tangent: [0.0, 0.0],
                out_tangent: [0.0, 0.0],
            })
            .to_vec(),
    };
    let masks = Child::Group(group(
        "ADBE Mask Parade",
        vec![Child::Group(Group {
            name: Some("Arc".into()),
            mask: Some(MaskSettings {
                inverted: false,
                motion_blur: 0,
                linear_falloff: false,
                mode: 0,
                id: 7,
            }),
            ..group(
                "ADBE Mask Atom",
                vec![Child::Property(property(
                    "ADBE Mask Shape",
                    Stream::Static(Value::Path(arc)),
                ))],
            )
        })],
    ));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let imported = |mask: u32| {
        let mut sample = sample_project();
        let options = Child::Group(group(
            "ADBE Text Path Options",
            vec![
                Child::Property(property(
                    "ADBE Text Path",
                    Stream::Static(Value::Mask(mask)),
                )),
                Child::Property(property("ADBE Text Reverse Path", number(1.0))),
                Child::Property(property("ADBE Text Perpendicular To Path", number(0.0))),
                Child::Property(property("ADBE Text Force Align Path", number(0.0))),
                Child::Property(property("ADBE Text First Margin", number(12.0))),
                Child::Property(property(
                    "ADBE Text Last Margin",
                    Stream::Animated(vec![key(0.0, 4.0), key(1.0, 40.0)]),
                )),
            ],
        ));
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    let mut text = false;
                    for child in &mut layer.properties.children {
                        if let Child::Group(Group {
                            match_name,
                            children,
                            ..
                        }) = child
                            && match_name == "ADBE Text Properties"
                        {
                            children.push(options.clone());
                            text = true;
                        }
                    }
                    if text {
                        layer.properties.children.push(masks.clone());
                    }
                }
            }
        }
        import(&sample, &Options::default()).expect("the sample imports")
    };
    let on_arc = imported(7);
    let title = scene_layer(&on_arc, "title");
    assert_eq!(title["mask"][0]["id"], "arc", "{title}");
    let path: serde_json::Map<String, serde_json::Value> = title["style"]
        .as_object()
        .expect("a style")
        .iter()
        .filter(|(key, _)| key.starts_with("path"))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    assert_eq!(
        serde_json::Value::Object(path),
        serde_json::json!({
            "path": "arc",
            "path-reverse": true,
            "path-perpendicular": false,
            "path-margins": [12, 4]
        }),
    );
    let reported: Vec<&str> = on_arc
        .mapping
        .unsupported
        .iter()
        .map(|f| f.at.as_str())
        .collect();
    assert!(
        reported
            .iter()
            .all(|at| !at.contains("Path Options") || at.contains("ADBE Text Last Margin")),
        "{reported:?}"
    );
    assert!(
        reported
            .iter()
            .any(|at| at.contains("ADBE Text Last Margin")),
        "an animated margin is reported: {reported:?}"
    );
    // A mask the layer does not have is reported, and the text stays straight.
    let astray = imported(99);
    assert!(scene_layer(&astray, "title")["style"].get("path").is_none());
    assert!(
        astray
            .mapping
            .unsupported
            .iter()
            .any(|f| f.at.contains("ADBE Text Path Options")),
        "{:?}",
        astray.mapping.unsupported
    );
}

#[test]
fn the_whole_text_options_become_style_keys_and_blending_is_reported() {
    use crate::model::{Child, Group};
    use crate::test_support::build::{group, number, point, property};
    let imported = |options: Vec<(&str, crate::model::Stream)>| {
        let mut sample = sample_project();
        let more = Child::Group(group(
            "ADBE Text More Options",
            options
                .into_iter()
                .map(|(name, value)| Child::Property(property(name, value)))
                .collect(),
        ));
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    for child in &mut layer.properties.children {
                        if let Child::Group(Group {
                            match_name,
                            children,
                            ..
                        }) = child
                            && match_name == "ADBE Text Properties"
                        {
                            children.push(more.clone());
                        }
                    }
                }
            }
        }
        import(&sample, &Options::default()).expect("the sample imports")
    };
    let words = imported(vec![
        ("ADBE Text Anchor Point Option", number(2.0)),
        ("ADBE Text Anchor Point Align", point(-25.0, -30.0)),
        ("ADBE Text Render Order", number(2.0)),
        ("ADBE Text Character Blend Mode", number(1.0)),
    ]);
    let style = &scene_layer(&words, "title")["style"];
    assert_eq!(style["anchor-by"], "word");
    assert_eq!(style["anchor-align"], serde_json::json!([-0.25, -0.3]));
    assert_eq!(style["paint-across"], "fills-over");
    assert!(
        words
            .mapping
            .unsupported
            .iter()
            .all(|f| !f.at.contains("More"))
    );
    // At their defaults, the options write nothing.
    let plain = imported(vec![
        ("ADBE Text Anchor Point Option", number(1.0)),
        ("ADBE Text Render Order", number(1.0)),
    ]);
    let style = &scene_layer(&plain, "title")["style"];
    assert!(style.get("anchor-by").is_none() && style.get("paint-across").is_none());
    // Blending between characters other than normal is reported.
    let blended = imported(vec![("ADBE Text Character Blend Mode", number(3.0))]);
    assert!(
        blended
            .mapping
            .unsupported
            .iter()
            .any(|f| f.what == "blending between the characters of a text")
    );
}

/// The sample project with one text animator on its title, of a range
/// selector, the track type `track_type` (left out when `None`) and the
/// tracking amount `tracking` (left out when `None`), imported.
fn tracked(track_type: Option<crate::model::Stream>, tracking: Option<f64>) -> Import {
    use crate::model::{Child, Group};
    use crate::test_support::build::{group, number, property};
    let mut values = Vec::new();
    if let Some(track_type) = track_type {
        values.push(Child::Property(property(
            "ADBE Text Track Type",
            track_type,
        )));
    }
    if let Some(t) = tracking {
        values.push(Child::Property(property(
            "ADBE Text Tracking Amount",
            number(t),
        )));
    }
    let animator = group(
        "ADBE Text Animator",
        vec![
            Child::Group(group(
                "ADBE Text Selectors",
                vec![Child::Group(group("ADBE Text Selector", vec![]))],
            )),
            Child::Group(group("ADBE Text Animator Properties", values)),
        ],
    );
    let animators = Child::Group(group("ADBE Text Animators", vec![Child::Group(animator)]));
    let mut sample = sample_project();
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            for layer in &mut c.layers {
                for child in &mut layer.properties.children {
                    if let Child::Group(Group {
                        match_name,
                        children,
                        ..
                    }) = child
                        && match_name == "ADBE Text Properties"
                    {
                        children.push(animators.clone());
                    }
                }
            }
        }
    }
    import(&sample, &Options::default()).expect("the sample imports")
}

#[test]
fn an_animators_fill_and_stroke_opacity_map_from_percent() {
    let animator = animator_of(
        Vec::new(),
        &[
            ("ADBE Text Fill Opacity", 25.0),
            ("ADBE Text Stroke Opacity", 60.0),
        ],
    );
    let (animate, unsupported) = with_animators(vec![animator]);
    assert_eq!(unsupported, Vec::<String>::new());
    assert_eq!(animate[0]["fill-opacity"], serde_json::json!(0.25));
    assert_eq!(animate[0]["stroke-opacity"], serde_json::json!(0.6));
}

#[test]
fn an_animators_line_anchor_maps_from_percent() {
    let animator = animator_of(Vec::new(), &[("ADBE Text Line Anchor", 34.0)]);
    let (animate, unsupported) = with_animators(vec![animator]);
    assert_eq!(unsupported, Vec::<String>::new());
    assert_eq!(animate[0]["line-anchor"], serde_json::json!(0.34));
}

#[test]
fn an_animators_tracking_counts_px_around_each_part() {
    use crate::test_support::build::number;
    let animator = |track_type, tracking| {
        let import = tracked(track_type, tracking);
        let animator = scene_layer(&import, "title")["animate"][0].clone();
        (
            animator["tracking"].clone(),
            animator["tracking-units"].clone(),
            animator["track"].clone(),
        )
    };
    let json = |v: &str| serde_json::json!(v);
    // "Before & After", set or left out: px, half before each part and
    // half after it.
    let around = (serde_json::json!(20), json("px"), json("around"));
    assert_eq!(animator(Some(number(1.0)), Some(20.0)), around);
    assert_eq!(animator(None, Some(20.0)), around);
    // Another type keeps the scene's default place, which the report names.
    assert_eq!(
        animator(Some(number(2.0)), Some(20.0)),
        (serde_json::json!(20), json("px"), serde_json::Value::Null)
    );
    // An animator that does not track says nothing of how it would.
    let (_, units, track) = animator(Some(number(1.0)), None);
    assert_eq!(
        (units, track),
        (serde_json::Value::Null, serde_json::Value::Null)
    );
}

#[test]
fn how_tracking_applies_is_reported_only_where_there_is_tracking() {
    use crate::model::{Interpolation, Keyframe, Stream, Value};
    use crate::test_support::build::number;
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let reported = |track_type: Stream, tracking: Option<f64>| {
        tracked(Some(track_type), tracking)
            .mapping
            .unsupported
            .iter()
            .any(|f| f.what == "tracking before and after")
    };
    // Another type with tracking to apply is reported.
    assert!(reported(number(2.0), Some(20.0)));
    // With no tracking, or none to apply, the type changes nothing.
    assert!(!reported(number(2.0), Some(0.0)));
    assert!(!reported(number(3.0), None));
    // Keys that all hold the default hold it all the time.
    assert!(!reported(
        Stream::Animated(vec![key(0.5, 1.0), key(1.0, 1.0)]),
        Some(20.0)
    ));
    assert!(reported(
        Stream::Animated(vec![key(0.5, 1.0), key(1.0, 2.0)]),
        Some(20.0)
    ));
}

#[test]
fn markers_become_labels_of_their_composition() {
    use crate::model::{CompMarker, Marker};
    use crate::test_support::build::{comp, project};
    let marker = |time: f64, comment: &str, duration: f64| CompMarker {
        time,
        marker: Marker {
            comment: comment.into(),
            duration,
            ..Marker::default()
        },
    };
    let main = crate::model::Composition {
        markers: vec![
            marker(0.5, "Logo In!", 0.0),
            marker(1.0, "", 0.5),
            marker(1.25, "logo in", 0.0),
            marker(1.5, "2 Go", 0.0),
            // Past the composition's end: no moment of it.
            marker(3.0, "late", 0.0),
        ],
        ..comp(vec![], 2.0)
    };
    let imported =
        import(&project(vec![(1, "Main", main)]), &Options::default()).expect("it imports");
    assert_eq!(
        imported.json["labels"],
        serde_json::json!({
            "logo_in": "0.5s",
            "m2": "1s",
            "m2_end": "m2+0.5s",
            "logo_in_2": "1.25s",
            "m_2_go": "1.5s"
        })
    );
}

/// A stretched composition layer shows a composition with protected
/// regions through a remap in its own time (D223): the regions at their
/// speed, the time between them slower, so its keys keep the stretch.
#[test]
fn a_stretched_layer_remaps_a_composition_with_protected_regions() {
    use crate::model::{CompMarker, Marker};
    use crate::test_support::build::{comp, layer, project};
    let region = |time: f64| CompMarker {
        time,
        marker: Marker {
            duration: 1.0,
            protected_region: true,
            ..Marker::default()
        },
    };
    let inner = crate::model::Composition {
        markers: vec![region(0.0), region(3.0)],
        ..comp(vec![], 6.0)
    };
    let mut shown = layer(2, "Inner", vec![]);
    shown.source = Some(5);
    (shown.in_point, shown.out_point, shown.stretch) = (0.0, 9.0, 1.5);
    let main = comp(vec![shown], 9.0);
    let imported = import(
        &project(vec![(1, "Main", main), (5, "Inner", inner)]),
        &Options::default(),
    )
    .expect("it imports");
    let layer = &imported.json["layers"][0];
    assert_eq!(layer["stretch"], serde_json::json!(1.5));
    let keys: Vec<(String, f64)> = layer["anim"]["remap"]
        .as_array()
        .expect("it remaps")
        .iter()
        .map(|k| {
            (
                k["t"].as_str().unwrap().to_owned(),
                k["v"].as_f64().unwrap(),
            )
        })
        .collect();
    // In the layer's own time, which the stretch runs at two thirds.
    let expected = [
        ("0s", 0.0),
        ("0.666667s", 1.0),
        ("3s", 3.0),
        ("3.666667s", 4.0),
        ("6s", 6.0),
    ];
    assert_eq!(keys, expected.map(|(t, v)| (t.to_owned(), v)).to_vec());
}

#[test]
fn label_names_keep_letters_and_digits() {
    assert_eq!(label_name("Section 1: Intro"), "section_1_intro");
    assert_eq!(label_name("  --  "), "");
    assert_eq!(label_name("3"), "m_3");
    assert_eq!(label_name(&"x".repeat(40)).len(), 32);
}

/// A stroke's dashes ([#300](https://github.com/lefinehq/nakkash/issues/300)).
mod dashes {
    use pretty_assertions::assert_eq;
    use serde_json::{Value as Json, json};

    use super::*;
    use crate::model::{Child, Group, LayerKind, Property};
    use crate::test_support::build::{comp, expressed, group, layer, number, project, property};

    /// A shape layer whose root holds a rectangle and a stroke of width 4
    /// with `dashes` in its dashes group, imported plain; the stroke's scene
    /// item and the unsupported findings.
    fn stroke(paint: &str, dashes: Vec<Property>) -> (Json, Vec<String>) {
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        let dashes = group(
            "ADBE Vector Stroke Dashes",
            dashes.into_iter().map(Child::Property).collect(),
        );
        let stroke = Group {
            ..group(
                paint,
                vec![
                    Child::Property(property("ADBE Vector Stroke Width", number(4.0))),
                    Child::Group(dashes),
                ],
            )
        };
        shape.properties.children = vec![Child::Group(group(
            "ADBE Root Vectors Group",
            vec![
                Child::Group(group("ADBE Vector Shape - Rect", vec![])),
                Child::Group(stroke),
            ],
        ))];
        let options = Options {
            plain: true,
            ..Options::default()
        };
        let import = import(
            &project(vec![(2, "Main", comp(vec![shape], 2.0))]),
            &options,
        )
        .expect("it imports");
        let unsupported = import
            .mapping
            .unsupported
            .iter()
            .map(|f| f.what.clone())
            .collect();
        (import.json["layers"][0]["shapes"][1].clone(), unsupported)
    }

    /// The dash lengths and offset `item` writes, by scene name.
    fn lengths(item: &Json) -> Json {
        let keys = [
            "dash",
            "gap",
            "dash-2",
            "gap-2",
            "dash-3",
            "gap-3",
            "dash-offset",
        ];
        Json::Object(
            keys.iter()
                .filter_map(|key| Some(((*key).to_owned(), item.get(*key)?.clone())))
                .collect(),
        )
    }

    #[test]
    fn a_dash_and_gap_with_an_offset_become_the_strokes() {
        let (item, unsupported) = stroke(
            "ADBE Vector Graphic - Stroke",
            vec![
                property("ADBE Vector Stroke Dash 1", number(12.0)),
                property("ADBE Vector Stroke Gap 1", number(6.0)),
                property("ADBE Vector Stroke Offset", number(3.0)),
            ],
        );
        assert_eq!(unsupported, Vec::<String>::new());
        assert_eq!(
            lengths(&item),
            json!({"dash": 12, "gap": 6, "dash-offset": 3})
        );
    }

    #[test]
    fn an_odd_count_of_lengths_repeats_to_pairs() {
        let (item, _) = stroke(
            "ADBE Vector Graphic - Stroke",
            vec![property("ADBE Vector Stroke Dash 1", number(10.0))],
        );
        assert_eq!(lengths(&item), json!({"dash": 10, "gap": 10}));
        let (item, _) = stroke(
            "ADBE Vector Graphic - G-Stroke",
            vec![
                property("ADBE Vector Stroke Dash 1", number(8.0)),
                property("ADBE Vector Stroke Gap 1", number(4.0)),
                property("ADBE Vector Stroke Dash 2", number(2.0)),
            ],
        );
        assert_eq!(
            lengths(&item),
            json!({"dash": 8, "gap": 4, "dash-2": 2, "gap-2": 8, "dash-3": 4, "gap-3": 2})
        );
    }

    #[test]
    fn five_lengths_are_reported() {
        let names = [
            "ADBE Vector Stroke Dash 1",
            "ADBE Vector Stroke Gap 1",
            "ADBE Vector Stroke Dash 2",
            "ADBE Vector Stroke Gap 2",
            "ADBE Vector Stroke Dash 3",
        ];
        let (_, unsupported) = stroke(
            "ADBE Vector Graphic - Stroke",
            names.iter().map(|n| property(n, number(5.0))).collect(),
        );
        assert_eq!(
            unsupported,
            ["dashes of five lengths, which repeat to ten (drawn as six, the last gap 0)"]
        );
    }

    #[test]
    fn an_offset_driven_by_time_is_baked_into_keys() {
        // `Scene 2/Box Line` of #300 moves its dashes along with `time*50`.
        let (item, unsupported) = stroke(
            "ADBE Vector Graphic - Stroke",
            vec![
                property("ADBE Vector Stroke Dash 1", number(10.0)),
                expressed("ADBE Vector Stroke Offset", number(0.0), "time*50"),
            ],
        );
        assert_eq!(unsupported, Vec::<String>::new());
        let track = item["anim"]["dash-offset"]
            .as_array()
            .expect("the offset is keyed");
        assert_eq!(track.first().map(|k| k["v"].clone()), Some(json!(0)));
        // Baked at every frame of the 2 s composition at 10 a second.
        assert_eq!(track.last().map(|k| k["v"].clone()), Some(json!(95)));
    }
}

/// A stroke's taper and wave ([D124]).
///
/// [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md
mod tapers {
    use pretty_assertions::assert_eq;
    use serde_json::{Value as Json, json};

    use super::*;
    use crate::model::{Child, LayerKind, Property};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    /// A shape layer whose root holds an ellipse and a stroke of `paint`
    /// with `taper` in its taper group and `wave` in its wave group,
    /// imported plain; the stroke's scene item and the unsupported findings.
    fn stroke(paint: &str, taper: Vec<Property>, wave: Vec<Property>) -> (Json, Vec<String>) {
        let mut shape = layer(1, "Shape", vec![]);
        shape.kind = LayerKind::Shape;
        let part = |name: &str, properties: Vec<Property>| {
            Child::Group(group(
                name,
                properties.into_iter().map(Child::Property).collect(),
            ))
        };
        let stroke = group(
            paint,
            vec![
                Child::Property(property("ADBE Vector Stroke Width", number(8.0))),
                part("ADBE Vector Stroke Taper", taper),
                part("ADBE Vector Stroke Wave", wave),
            ],
        );
        shape.properties.children = vec![Child::Group(group(
            "ADBE Root Vectors Group",
            vec![
                Child::Group(group("ADBE Vector Shape - Ellipse", vec![])),
                Child::Group(stroke),
            ],
        ))];
        let options = Options {
            plain: true,
            ..Options::default()
        };
        let import = import(
            &project(vec![(2, "Main", comp(vec![shape], 2.0))]),
            &options,
        )
        .expect("it imports");
        let unsupported = import
            .mapping
            .unsupported
            .iter()
            .map(|f| f.what.clone())
            .collect();
        (import.json["layers"][0]["shapes"][1].clone(), unsupported)
    }

    /// The taper and wave keys `item` writes, by scene name.
    fn taper(item: &Json) -> Json {
        let keys = [
            "taper-units",
            "taper-start-length",
            "taper-end-length",
            "taper-start-width",
            "taper-end-width",
            "taper-start-ease",
            "taper-end-ease",
            "wave-units",
            "wave-amount",
            "wavelength",
            "wave-phase",
        ];
        Json::Object(
            keys.iter()
                .filter_map(|key| Some(((*key).to_owned(), item.get(*key)?.clone())))
                .collect(),
        )
    }

    #[test]
    fn a_taper_in_percent_becomes_shares() {
        let (item, unsupported) = stroke(
            "ADBE Vector Graphic - Stroke",
            vec![
                property("ADBE Vector Taper Start Length", number(25.0)),
                property("ADBE Vector Taper End Length", number(50.0)),
                property("ADBE Vector Taper Start Width", number(10.0)),
                property("ADBE Vector Taper End Width", number(40.0)),
                property("ADBE Vector Taper Start Ease", number(30.0)),
                property("ADBE Vector Taper End Ease", number(-20.0)),
            ],
            vec![],
        );
        assert_eq!(unsupported, Vec::<String>::new());
        assert_eq!(
            taper(&item),
            json!({
                "taper-start-length": 0.25,
                "taper-end-length": 0.5,
                "taper-start-width": 0.1,
                "taper-end-width": 0.4,
                "taper-start-ease": 0.3,
                "taper-end-ease": -0.2,
            })
        );
    }

    #[test]
    fn a_taper_in_px_keeps_its_lengths() {
        let (item, unsupported) = stroke(
            "ADBE Vector Graphic - G-Stroke",
            vec![
                property("ADBE Vector Taper Length Units", number(2.0)),
                property("ADBE Vector Taper Start Length", number(40.0)),
                property("ADBE Vector Taper End Width", number(50.0)),
            ],
            vec![],
        );
        assert_eq!(unsupported, Vec::<String>::new());
        assert_eq!(
            taper(&item),
            json!({"taper-units": "px", "taper-start-length": 40, "taper-end-width": 0.5})
        );
    }

    #[test]
    fn a_wave_keeps_its_length_and_phase_and_its_amount_becomes_a_share() {
        let (item, unsupported) = stroke(
            "ADBE Vector Graphic - Stroke",
            vec![],
            vec![
                property("ADBE Vector Taper Wave Amount", number(60.0)),
                property("ADBE Vector Taper Wave Units", number(2.0)),
                property("ADBE Vector Taper Wavelength", number(5.0)),
                property("ADBE Vector Taper Wave Phase", number(90.0)),
            ],
        );
        assert_eq!(unsupported, Vec::<String>::new());
        assert_eq!(
            taper(&item),
            json!({
                "wave-units": "cycles",
                "wave-amount": 0.6,
                "wavelength": 5,
                "wave-phase": 90,
            })
        );
    }

    #[test]
    fn empty_groups_and_the_default_units_write_nothing() {
        let (item, unsupported) = stroke("ADBE Vector Graphic - Stroke", vec![], vec![]);
        assert_eq!(unsupported, Vec::<String>::new());
        assert_eq!(taper(&item), json!({}));
    }
}

/// m570's titles bring each letter 2000 px towards the camera with an
/// animator's `ADBE Text Position 3D` under per-character 3D. On a 3D layer
/// the depth becomes the animator's `z`, written only off 0, so animators
/// that stay in the plane keep their scene, under a random order too.
/// Where the scene cannot keep it, an anchor's depth or a flat layer, it is
/// reported, not dropped silently.
#[test]
fn a_text_animators_depth_is_its_z_or_reported() {
    use crate::model::{Child, Group, Interpolation, Keyframe, Stream, Value};
    use crate::test_support::build::{group, property};
    use serde_json::{Value as Json, json};
    let key = |time: f64, z: f64| Keyframe {
        time,
        value: Value::Vector3([0.0, 10.0, z]),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    // What is reported of per-character 3D, and the animator's `z`.
    let imported_as = |match_name: &str, value: Stream, three_d: bool, shuffled: bool| {
        let order = Stream::Static(Value::Number(f64::from(u8::from(shuffled))));
        let animator = group(
            "ADBE Text Animator",
            vec![
                Child::Group(group(
                    "ADBE Text Selectors",
                    vec![Child::Group(group(
                        "ADBE Text Selector",
                        vec![Child::Property(property(
                            "ADBE Text Randomize Order",
                            order,
                        ))],
                    ))],
                )),
                Child::Group(group(
                    "ADBE Text Animator Properties",
                    vec![Child::Property(property(match_name, value))],
                )),
            ],
        );
        let animators = Child::Group(group("ADBE Text Animators", vec![Child::Group(animator)]));
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    layer.switches.three_d = three_d;
                    for child in &mut layer.properties.children {
                        if let Child::Group(Group {
                            match_name,
                            children,
                            ..
                        }) = child
                            && match_name == "ADBE Text Properties"
                        {
                            children.push(animators.clone());
                        }
                    }
                }
            }
        }
        let import = import(&sample, &Options::default()).expect("the sample imports");
        let reported = import
            .mapping
            .unsupported
            .iter()
            .filter(|f| f.what.starts_with("per-character 3D"))
            .count();
        let layers = import.json["layers"].as_array().expect("layers").clone();
        let animator = layers
            .iter()
            .find_map(|layer| layer.get("animate"))
            .map(|animate| animate[0].clone())
            .expect("an animator");
        let z = animator
            .get("z")
            .or_else(|| animator.get("anim").and_then(|anim| anim.get("z")))
            .cloned();
        (reported, z)
    };
    let imported = |match_name: &str, value: Stream, three_d: bool| {
        imported_as(match_name, value, three_d, false)
    };
    let flat = Stream::Static(Value::Vector3([0.0, 10.0, 0.0]));
    let deep = Stream::Static(Value::Vector3([0.0, 0.0, -2000.0]));
    let position = "ADBE Text Position 3D";
    let anchor = "ADBE Text Anchor Point 3D";
    assert_eq!(imported(position, flat.clone(), true), (0, None));
    assert_eq!(
        imported(position, deep.clone(), true),
        (0, Some(json!(-2000)))
    );
    assert_eq!(imported(position, deep.clone(), false), (1, None));
    // Under a random order the scene's range shuffles its parts too, so
    // their depth is kept.
    assert_eq!(
        imported_as(position, deep.clone(), true, true),
        (0, Some(json!(-2000)))
    );
    assert_eq!(imported(anchor, deep.clone(), true), (1, None));
    assert_eq!(imported(anchor, flat, true), (0, None));
    let keyed = |zs: [f64; 2]| Stream::Animated(vec![key(0.0, zs[0]), key(1.0, zs[1])]);
    let (reported, z) = imported(position, keyed([0.0, -300.0]), true);
    assert_eq!(reported, 0);
    let keys: Vec<Json> = z
        .and_then(|z| z.as_array().cloned())
        .expect("z keyed")
        .iter()
        .map(|k| k["v"].clone())
        .collect();
    assert_eq!(keys, [json!(0), json!(-300)]);
    assert_eq!(imported(position, keyed([0.0, 0.0]), true), (0, None));
}

/// m622's title is a black text whose colour overlay style paints it white:
/// a colour overlay switched on becomes a finish `overlay`, its opacity
/// from percent. One switched off is ignored, one laid by a blend mode the
/// file stores is unsupported, as every other style switched on is.
#[test]
fn a_colour_overlay_style_becomes_a_finish_overlay() {
    use crate::model::{Child, Group, Stream, Value};
    use crate::test_support::build::{group, property};
    let style = |enabled: bool, mode: Option<f64>| {
        let mut values = vec![
            Child::Property(property(
                "solidFill/color",
                Stream::Static(Value::Color(crate::model::Color {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                })),
            )),
            Child::Property(property(
                "solidFill/opacity",
                Stream::Static(Value::Number(50.0)),
            )),
        ];
        if let Some(mode) = mode {
            values.push(Child::Property(property(
                "solidFill/mode2",
                Stream::Static(Value::Number(mode)),
            )));
        }
        Child::Group(Group {
            enabled,
            ..group("solidFill/enabled", values)
        })
    };
    let satin = Child::Group(group("chromeFX/enabled", vec![]));
    let imported = |styles: Vec<Child>| {
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    layer
                        .properties
                        .children
                        .push(Child::Group(group("ADBE Layer Styles", styles.clone())));
                }
            }
        }
        let import = import(&sample, &Options::default()).expect("the sample imports");
        let finishes: Vec<serde_json::Value> = import.json["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .filter_map(|layer| layer.get("finish").cloned())
            .collect();
        let unsupported: Vec<String> = import
            .mapping
            .unsupported
            .iter()
            .map(|f| f.what.clone())
            .collect();
        (finishes, unsupported)
    };
    let (finishes, unsupported) = imported(vec![style(true, None), style(false, None)]);
    assert!(!finishes.is_empty());
    for finish in &finishes {
        let finish = finish.as_array().expect("a list");
        assert_eq!(finish.len(), 1, "{finish:?}");
        assert!(finish[0].get("overlay").is_some(), "{finish:?}");
        assert_eq!(finish[0]["opacity"], serde_json::json!(0.5));
    }
    assert!(
        unsupported.iter().all(|w| !w.contains("solidFill")),
        "{unsupported:?}"
    );
    let (finishes, unsupported) = imported(vec![style(true, Some(5.0)), satin]);
    assert!(finishes.is_empty(), "{finishes:?}");
    assert!(
        unsupported
            .iter()
            .any(|w| w == "a colour overlay laid by another blend mode than normal")
    );
    assert!(
        unsupported
            .iter()
            .any(|w| w == "the layer style `chromeFX`")
    );
}

/// The inset shadow, the inner and outer glows and the outline styles
/// become finishes in the group's order, their menus read with each
/// separator taking a code ([D226]); one switched off, or hidden because it
/// was never added, emits nothing.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
#[test]
fn inset_glow_and_outline_styles_become_finishes() {
    use crate::model::{Child, Group, Stream, Value};
    use crate::test_support::build::{group, property};
    let number =
        |name: &str, v: f64| Child::Property(property(name, Stream::Static(Value::Number(v))));
    let grey = |name: &str| {
        Child::Property(property(
            name,
            Stream::Static(Value::Color(crate::model::Color {
                r: 0.5,
                g: 0.5,
                b: 0.5,
                a: 1.0,
            })),
        ))
    };
    let style = |name: &str, enabled: bool, hidden: bool, values: Vec<Child>| {
        Child::Group(Group {
            enabled,
            hidden,
            ..group(name, values)
        })
    };
    let mut sample = sample_project();
    let styles = vec![
        style(
            "innerShadow/enabled",
            true,
            false,
            vec![
                grey("innerShadow/color"),
                number("innerShadow/distance", 25.0),
                number("innerShadow/blur", 25.0),
                number("innerShadow/chokeMatte", 10.0),
            ],
        ),
        style(
            "outerGlow/enabled",
            true,
            false,
            vec![
                number("outerGlow/mode2", 1.0),
                number("outerGlow/blur", 40.0),
                number("outerGlow/chokeMatte", 20.0),
            ],
        ),
        style(
            "innerGlow/enabled",
            true,
            false,
            vec![
                number("innerGlow/mode2", 5.0),
                grey("innerGlow/color"),
                number("innerGlow/blur", 50.0),
                number("innerGlow/innerGlowSource", 1.0),
            ],
        ),
        style(
            "frameFX/enabled",
            true,
            false,
            vec![number("frameFX/size", 5.0), number("frameFX/style", 3.0)],
        ),
        style(
            "frameFX/enabled",
            true,
            true,
            vec![number("frameFX/size", 9.0)],
        ),
        style(
            "innerGlow/enabled",
            false,
            false,
            vec![number("innerGlow/blur", 9.0)],
        ),
    ];
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            for layer in &mut c.layers {
                layer
                    .properties
                    .children
                    .push(Child::Group(group("ADBE Layer Styles", styles.clone())));
            }
        }
    }
    let res = import(&sample, &Options::default()).expect("the sample imports");
    let finishes = res.json["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .find_map(|l| l.get("finish"))
        .and_then(|f| f.as_array())
        .expect("finish")
        .clone();
    let kinds: Vec<&str> = finishes
        .iter()
        .map(|f| {
            ["inset-shadow", "outer-glow", "inner-glow", "outline"]
                .into_iter()
                .find(|k| f.get(*k).is_some())
                .expect("a finish kind")
        })
        .collect();
    assert_eq!(
        kinds,
        ["inset-shadow", "outer-glow", "inner-glow", "outline"]
    );
    assert_eq!(finishes[0]["inset-shadow"], serde_json::json!(25));
    assert_eq!(finishes[0]["size"], serde_json::json!(25));
    assert_eq!(finishes[0]["choke"], serde_json::json!(0.1));
    assert_eq!(finishes[1]["outer-glow"], serde_json::json!(40));
    assert_eq!(finishes[1]["mode"], serde_json::json!("normal"));
    assert_eq!(finishes[1]["spread"], serde_json::json!(0.2));
    assert_eq!(finishes[2]["inner-glow"], serde_json::json!(50));
    assert_eq!(finishes[2]["mode"], serde_json::json!("multiply"));
    assert_eq!(finishes[2]["source"], serde_json::json!("center"));
    assert_eq!(finishes[3]["outline"], serde_json::json!(5));
    assert_eq!(finishes[3]["position"], serde_json::json!("center"));
    assert!(
        res.mapping
            .unsupported
            .iter()
            .all(|u| !u.what.contains("layer style")),
        "{:?}",
        res.mapping.unsupported
    );
}

#[test]
fn outer_glow_bevel_emboss_and_gradient_overlay_styles_become_finishes() {
    use crate::model::{AlphaStop, Child, ColorStop, GradientStops, Group, Stream, Value};
    use crate::test_support::build::{group, property};
    let imported = |styles: Vec<Child>| {
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    layer
                        .properties
                        .children
                        .push(Child::Group(group("ADBE Layer Styles", styles.clone())));
                }
            }
        }
        import(&sample, &Options::default()).expect("the sample imports")
    };
    let finishes_of = |res: &Import| {
        res.json["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .find_map(|l| l.get("finish"))
            .and_then(|f| f.as_array())
            .expect("finish")
            .clone()
    };

    let res = imported(vec![
        Child::Group(Group {
            enabled: true,
            ..group(
                "outerGlow/enabled",
                vec![
                    Child::Property(property(
                        "outerGlow/opacity",
                        Stream::Static(Value::Number(100.0)),
                    )),
                    Child::Property(property(
                        "outerGlow/blur",
                        Stream::Static(Value::Number(124.0)),
                    )),
                ],
            )
        }),
        Child::Group(Group {
            enabled: true,
            ..group(
                "bevelEmboss/enabled",
                vec![
                    Child::Property(property(
                        "bevelEmboss/strengthRatio",
                        Stream::Static(Value::Number(159.0)),
                    )),
                    Child::Property(property(
                        "bevelEmboss/softness",
                        Stream::Static(Value::Number(1.2)),
                    )),
                    Child::Property(property(
                        "bevelEmboss/highlightOpacity",
                        Stream::Static(Value::Number(100.0)),
                    )),
                ],
            )
        }),
        Child::Group(Group {
            enabled: true,
            ..group(
                "gradientFill/enabled",
                vec![Child::Property(property(
                    "gradientFill/gradient",
                    Stream::Static(Value::Gradient(Box::new(GradientStops {
                        colors: vec![
                            ColorStop {
                                offset: 0.0,
                                midpoint: 0.5,
                                color: [0.0, 0.0, 0.0, 1.0],
                            },
                            ColorStop {
                                offset: 1.0,
                                midpoint: 0.5,
                                color: [1.0, 1.0, 1.0, 1.0],
                            },
                        ],
                        alphas: vec![
                            AlphaStop {
                                offset: 0.0,
                                midpoint: 0.5,
                                alpha: 1.0,
                            },
                            AlphaStop {
                                offset: 1.0,
                                midpoint: 0.5,
                                alpha: 1.0,
                            },
                        ],
                    }))),
                ))],
            )
        }),
    ]);
    assert!(
        res.mapping.unsupported.iter().all(|u| {
            !u.what.contains("outerGlow")
                && !u.what.contains("bevelEmboss")
                && !u.what.contains("gradientFill")
        }),
        "{:?}",
        res.mapping.unsupported
    );
    let finishes = finishes_of(&res);
    assert_eq!(finishes.len(), 3, "{finishes:?}");
    assert_eq!(finishes[0]["outer-glow"], serde_json::json!(124));
    assert_eq!(finishes[0]["opacity"], serde_json::json!(1));
    // A glow left at its default range of 50 % keeps it (D316).
    assert_eq!(finishes[0]["range"], serde_json::json!(0.5));
    assert_eq!(finishes[1]["bevel-emboss"], serde_json::json!(5));
    assert_eq!(finishes[1]["depth"], serde_json::json!(1.59));
    assert_eq!(finishes[1]["soften"], serde_json::json!(1.2));
    assert!(finishes[2]["gradient-overlay"].is_array());

    // A stored range is read as a share.
    let res = imported(vec![Child::Group(Group {
        enabled: true,
        ..group(
            "outerGlow/enabled",
            vec![Child::Property(property(
                "outerGlow/range",
                Stream::Static(Value::Number(20.0)),
            ))],
        )
    })]);
    let finishes = finishes_of(&res);
    assert_eq!(finishes[0]["range"], serde_json::json!(0.2), "{finishes:?}");
    assert!(
        res.mapping.ignored.keys().all(|why| !why.contains("range")),
        "{:?}",
        res.mapping.ignored
    );
}

#[test]
fn a_drop_shadow_style_becomes_a_finish_shadow() {
    use crate::model::{Child, Group, Stream, Value};
    use crate::test_support::build::{group, property};
    let shadow_group = |enabled: bool, values: Vec<Child>| {
        Child::Group(Group {
            enabled,
            ..group("dropShadow/enabled", values)
        })
    };
    let imported = |styles: Vec<Child>| {
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    layer
                        .properties
                        .children
                        .push(Child::Group(group("ADBE Layer Styles", styles.clone())));
                }
            }
        }
        import(&sample, &Options::default()).expect("the sample imports")
    };
    let finishes_of = |res: &Import| {
        res.json["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .find_map(|l| l.get("finish"))
            .and_then(|f| f.as_array())
            .expect("finish")
            .clone()
    };

    // Enabled dropShadow with local angle, mode2=1, spread, blur, noise, knockout=0,
    // plus a disabled one that must not emit.
    let res = imported(vec![
        shadow_group(
            true,
            vec![
                Child::Property(property(
                    "dropShadow/mode2",
                    Stream::Static(Value::Number(1.0)),
                )),
                Child::Property(property(
                    "dropShadow/color",
                    Stream::Static(Value::Color(crate::model::Color {
                        r: 0.125,
                        g: 0.5,
                        b: 0.25,
                        a: 1.0,
                    })),
                )),
                Child::Property(property(
                    "dropShadow/opacity",
                    Stream::Static(Value::Number(45.0)),
                )),
                Child::Property(property(
                    "dropShadow/localLightingAngle",
                    Stream::Static(Value::Number(-120.0)),
                )),
                Child::Property(property(
                    "dropShadow/distance",
                    Stream::Static(Value::Number(30.0)),
                )),
                Child::Property(property(
                    "dropShadow/chokeMatte",
                    Stream::Static(Value::Number(16.0)),
                )),
                Child::Property(property(
                    "dropShadow/blur",
                    Stream::Static(Value::Number(100.0)),
                )),
                Child::Property(property(
                    "dropShadow/noise",
                    Stream::Static(Value::Number(2.0)),
                )),
                Child::Property(property(
                    "dropShadow/layerConceals",
                    Stream::Static(Value::Number(0.0)),
                )),
            ],
        ),
        shadow_group(false, vec![]),
    ]);
    assert!(
        res.mapping
            .unsupported
            .iter()
            .all(|u| !u.what.contains("dropShadow")),
        "{:?}",
        res.mapping.unsupported
    );
    let finishes = finishes_of(&res);
    assert_eq!(finishes.len(), 1, "{finishes:?}");
    assert_eq!(
        res.json["slots"]["accent"]["color"],
        serde_json::json!([0.125, 0.5, 0.25, 1])
    );
    assert_eq!(
        finishes[0],
        serde_json::json!({
            "shadow": 30,
            "mode": "normal",
            "color": "$accent",
            "opacity": 0.45,
            "direction": 390,
            "spread": 0.16,
            "size": 100,
            "noise": 0.02,
            "knockout": "off"
        })
    );

    // useGlobalAngle=1 ignores localLightingAngle and keeps default direction.
    let global = imported(vec![shadow_group(
        true,
        vec![
            Child::Property(property(
                "dropShadow/useGlobalAngle",
                Stream::Static(Value::Number(1.0)),
            )),
            Child::Property(property(
                "dropShadow/localLightingAngle",
                Stream::Static(Value::Number(0.0)),
            )),
            Child::Property(property(
                "dropShadow/blur",
                Stream::Static(Value::Number(65.0)),
            )),
        ],
    )]);
    let global_finish = global.json["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .find_map(|l| l.get("finish"))
        .expect("global finish");
    assert_eq!(
        global_finish[0],
        serde_json::json!({
            "shadow": 5,
            "size": 65
        })
    );

    // Unknown mode2 reports cleanly as unsupported.
    let bad_mode = imported(vec![shadow_group(
        true,
        vec![Child::Property(property(
            "dropShadow/mode2",
            Stream::Static(Value::Number(99.0)),
        ))],
    )]);
    assert!(
        bad_mode
            .mapping
            .unsupported
            .iter()
            .any(|u| u.what == "a `mode` the scene does not have"),
        "{:?}",
        bad_mode.mapping.unsupported
    );
}

#[test]
fn effect_compositing_opacity_maps_to_mix_and_reports_other_options() {
    use crate::model::{Child, Interpolation, Keyframe, Stream, Value};
    use crate::test_support::build::{group, property};
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let import_with_builtin = |builtin_children: Vec<Child>| {
        let mut sample = sample_project();
        for item in &mut sample.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                for layer in &mut c.layers {
                    layer.properties.children.push(Child::Group(group(
                        "ADBE Effect Parade",
                        vec![Child::Group(group(
                            "ADBE Glo2",
                            vec![Child::Group(group(
                                "ADBE Effect Built In Params",
                                builtin_children.clone(),
                            ))],
                        ))],
                    )));
                }
            }
        }
        import(&sample, &Options::default()).expect("the sample imports")
    };

    // Static 70% effect mask opacity maps to `mix: 0.7` with no unsupported warning.
    let imported = import_with_builtin(vec![Child::Property(property(
        "ADBE Effect Mask Opacity",
        Stream::Static(Value::Number(70.0)),
    ))]);
    let fx = imported.json["layers"][0]["fx"].as_array().unwrap();
    assert_eq!(fx[0]["mix"], serde_json::json!(0.7));
    assert!(
        imported
            .mapping
            .unsupported
            .iter()
            .all(|u| u.what != "an effect's compositing options"),
        "{:?}",
        imported.mapping.unsupported
    );

    // Animated effect mask opacity maps to `anim.mix`.
    let imported = import_with_builtin(vec![Child::Property(property(
        "ADBE Effect Mask Opacity",
        Stream::Animated(vec![key(0.0, 0.0), key(0.5, 100.0)]),
    ))]);
    let fx = imported.json["layers"][0]["fx"].as_array().unwrap();
    assert!(fx[0]["anim"]["mix"].is_array(), "{:?}", fx[0]);
    assert!(
        imported
            .mapping
            .unsupported
            .iter()
            .all(|u| u.what != "an effect's compositing options"),
        "{:?}",
        imported.mapping.unsupported
    );

    // Non-empty mask sub-group alongside opacity still maps `mix` and reports the masks.
    let imported = import_with_builtin(vec![
        Child::Property(property(
            "ADBE Effect Mask Opacity",
            Stream::Static(Value::Number(50.0)),
        )),
        Child::Group(group(
            "ADBE Effect Mask",
            vec![Child::Property(property(
                "ADBE Effect Mask MaskId",
                Stream::Static(Value::Number(1.0)),
            ))],
        )),
    ]);
    let fx = imported.json["layers"][0]["fx"].as_array().unwrap();
    assert_eq!(fx[0]["mix"], serde_json::json!(0.5));
    assert!(
        imported
            .mapping
            .unsupported
            .iter()
            .any(|u| u.what == "an effect's compositing options"),
        "{:?}",
        imported.mapping.unsupported
    );
}

#[test]
fn cc_composite_maps_modes_opacity_rgb_only_and_mix() {
    use crate::model::{
        Child, Control, EffectDefinition, Interpolation, Keyframe, Parameter, Stream, Value,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let definition = EffectDefinition {
        name: "CC Composite".into(),
        parameters: vec![
            parameter("CC Composite-0000", Control::Layer),
            parameter("CC Composite-0001", slider(100.0, 0.0, 100.0)),
            parameter(
                "CC Composite-0002",
                Control::Popup {
                    default: 3,
                    choices: vec![
                        "Copy".into(),
                        "Behind".into(),
                        "In front".into(),
                        "(-".into(),
                        "Darken".into(),
                    ],
                },
            ),
            parameter("CC Composite-0003", Control::Checkbox { default: true }),
        ],
    };

    // Omitted params take definition defaults: In front (3), Opacity 100%, RGB Only true.
    let mut sample = sample_project();
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group("CC Composite", vec![]))],
            )));
        }
    }
    sample
        .effects
        .insert("CC Composite".into(), definition.clone());
    let plain = Options {
        plain: true,
        ..Options::default()
    };
    let imported = import(&sample, &plain).expect("imports");
    assert_eq!(
        imported.json["layers"][1]["fx"],
        serde_json::json!([{"composite-original": "in-front"}])
    );
    assert!(
        imported.mapping.unsupported.iter().all(|u| {
            !u.at.contains("CC Composite") && u.what != "an effect's compositing options"
        }),
        "{:?}",
        imported.mapping.unsupported
    );

    // Explicit static opacity, modes across separators, rgb-only off, and mix.
    let cases = [
        (1.0, "copy"),
        (2.0, "behind"),
        (3.0, "in-front"),
        (7.0, "linear-burn"),
        (9.0, "color-burn"),
        (13.0, "screen"),
        (14.0, "add"),
        (16.0, "color-dodge"),
        (18.0, "overlay"),
        (22.0, "vivid-light"),
        (23.0, "pin-light"),
        (24.0, "hard-mix"),
        (27.0, "difference"),
        (35.0, "stencil-alpha"),
        (40.0, "alpha-add"),
        (41.0, "premultiplied-over"),
    ];
    for (code, mode_name) in cases {
        let mut s = sample_project();
        for item in &mut s.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                c.layers[0].properties.children.push(Child::Group(group(
                    "ADBE Effect Parade",
                    vec![Child::Group(group(
                        "CC Composite",
                        vec![
                            Child::Property(number("CC Composite-0001", 50.0)),
                            Child::Property(number("CC Composite-0002", code)),
                            Child::Property(number("CC Composite-0003", 0.0)),
                            Child::Group(group(
                                "ADBE Effect Built In Params",
                                vec![Child::Property(number("ADBE Effect Mask Opacity", 60.0))],
                            )),
                        ],
                    ))],
                )));
            }
        }
        s.effects.insert("CC Composite".into(), definition.clone());
        let imp = import(&s, &Options::default()).expect("imports");
        let fx = &imp.json["layers"][1]["fx"][0];
        assert_eq!(
            fx["composite-original"],
            serde_json::json!(mode_name),
            "code {code}"
        );
        assert_eq!(fx["rgb-only"], serde_json::json!("off"));
        assert_eq!(fx["opacity"], serde_json::json!(0.5));
        assert_eq!(fx["mix"], serde_json::json!(0.6));
        assert!(
            imp.mapping.unsupported.iter().all(|u| {
                !u.at.contains("CC Composite") && u.what != "an effect's compositing options"
            }),
            "{:?}",
            imp.mapping.unsupported
        );
    }

    // Animated opacity maps to `anim.opacity`.
    let mut anim_sample = sample_project();
    for item in &mut anim_sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "CC Composite",
                    vec![Child::Property(property(
                        "CC Composite-0001",
                        Stream::Animated(vec![key(0.0, 25.0), key(1.0, 75.0)]),
                    ))],
                ))],
            )));
        }
    }
    anim_sample
        .effects
        .insert("CC Composite".into(), definition.clone());
    let anim_imp = import(&anim_sample, &Options::default()).expect("imports");
    let anim_fx = &anim_imp.json["layers"][1]["fx"][0];
    assert!(anim_fx["anim"]["opacity"].is_array(), "{anim_fx:?}");
    assert!(
        anim_imp.mapping.unsupported.iter().all(|u| {
            !u.at.contains("CC Composite") && u.what != "an effect's compositing options"
        }),
        "{:?}",
        anim_imp.mapping.unsupported
    );

    // Unknown mode code (such as separator 4 or unmapped 99) is reported.
    let mut bad = sample_project();
    for item in &mut bad.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "CC Composite",
                    vec![Child::Property(number("CC Composite-0002", 99.0))],
                ))],
            )));
        }
    }
    bad.effects.insert("CC Composite".into(), definition);
    let imp = import(&bad, &Options::default()).expect("imports");
    assert!(
        imp.mapping
            .unsupported
            .iter()
            .any(|u| u.what.contains("`mode`")),
        "{:?}",
        imp.mapping.unsupported
    );
}

#[test]
fn maps_adbe_minimax_parameters_and_defaults() {
    use crate::model::{
        Child, Control, EffectDefinition, Interpolation, Keyframe, Parameter, Stream, Value,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let definition = EffectDefinition {
        name: "ADBE Minimax".into(),
        parameters: vec![
            parameter("ADBE Minimax-0000", Control::Layer),
            parameter(
                "ADBE Minimax-0001",
                Control::Popup {
                    default: 2,
                    choices: vec![
                        "Minimum".into(),
                        "Maximum".into(),
                        "Minimum Then Maximum".into(),
                        "Maximum Then Minimum".into(),
                    ],
                },
            ),
            parameter("ADBE Minimax-0002", slider(0.0, 0.0, 32_000.0)),
            parameter(
                "ADBE Minimax-0003",
                Control::Popup {
                    default: 1,
                    choices: vec![
                        "Color".into(),
                        "Alpha and Color".into(),
                        "Red".into(),
                        "Green".into(),
                        "Blue".into(),
                        "Alpha".into(),
                    ],
                },
            ),
            parameter(
                "ADBE Minimax-0004",
                Control::Popup {
                    default: 1,
                    choices: vec![
                        "Horizontal & Vertical".into(),
                        "Just Horizontal".into(),
                        "Just Vertical".into(),
                    ],
                },
            ),
            parameter("ADBE Minimax-0005", Control::Checkbox { default: false }),
        ],
    };

    // Omitted params take definition defaults -> radius 0, maximum, color, both, transparent.
    let mut sample = sample_project();
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group("ADBE Minimax", vec![]))],
            )));
        }
    }
    sample
        .effects
        .insert("ADBE Minimax".into(), definition.clone());
    let plain = Options {
        plain: true,
        ..Options::default()
    };
    let imported = import(&sample, &plain).expect("imports");
    assert_eq!(
        imported.json["layers"][1]["fx"],
        serde_json::json!([{"minimax": 0}])
    );
    assert!(
        imported.mapping.unsupported.iter().all(|u| {
            !u.at.contains("ADBE Minimax") && u.what != "an effect's compositing options"
        }),
        "{:?}",
        imported.mapping.unsupported
    );

    // Every Operation (1..=4), Channel (1..=6), Direction (1..=3), Don't Shrink Edges (0/1),
    // fractional radius, and built-in compositing mix.
    let ops = [
        (1.0, "minimum"),
        (2.0, "maximum"),
        (3.0, "minimum-then-maximum"),
        (4.0, "maximum-then-minimum"),
    ];
    let channels = [
        (1.0, "color"),
        (2.0, "alpha-and-color"),
        (3.0, "red"),
        (4.0, "green"),
        (5.0, "blue"),
        (6.0, "alpha"),
    ];
    let dims = [(1.0, "both"), (2.0, "horizontal"), (3.0, "vertical")];
    let edges = [(0.0, "transparent"), (1.0, "repeat")];
    for i in 0..6 {
        let (op_code, op_name) = ops[i % ops.len()];
        let (ch_code, ch_name) = channels[i];
        let (dim_code, dim_name) = dims[i % dims.len()];
        let (edge_code, edge_name) = edges[i % edges.len()];
        let mut s = sample_project();
        for item in &mut s.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                c.layers[0].properties.children.push(Child::Group(group(
                    "ADBE Effect Parade",
                    vec![Child::Group(group(
                        "ADBE Minimax",
                        vec![
                            Child::Property(number("ADBE Minimax-0001", op_code)),
                            Child::Property(number("ADBE Minimax-0002", 32.5)),
                            Child::Property(number("ADBE Minimax-0003", ch_code)),
                            Child::Property(number("ADBE Minimax-0004", dim_code)),
                            Child::Property(number("ADBE Minimax-0005", edge_code)),
                            Child::Group(group(
                                "ADBE Effect Built In Params",
                                vec![Child::Property(number("ADBE Effect Mask Opacity", 40.0))],
                            )),
                        ],
                    ))],
                )));
            }
        }
        s.effects.insert("ADBE Minimax".into(), definition.clone());
        let imp = import(&s, &Options::default()).expect("imports");
        let fx = &imp.json["layers"][1]["fx"][0];
        assert_eq!(fx["minimax"], serde_json::json!(32.5));
        assert_eq!(fx["operation"], serde_json::json!(op_name));
        assert_eq!(fx["channel"], serde_json::json!(ch_name));
        assert_eq!(fx["dimensions"], serde_json::json!(dim_name));
        assert_eq!(fx["edges"], serde_json::json!(edge_name));
        assert_eq!(fx["mix"], serde_json::json!(0.4));
        assert!(
            imp.mapping.unsupported.iter().all(|u| {
                !u.at.contains("ADBE Minimax") && u.what != "an effect's compositing options"
            }),
            "{:?}",
            imp.mapping.unsupported
        );
    }

    // Animated Radius maps to `anim.radius`.
    let mut anim_sample = sample_project();
    for item in &mut anim_sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "ADBE Minimax",
                    vec![Child::Property(property(
                        "ADBE Minimax-0002",
                        Stream::Animated(vec![key(0.0, 0.0), key(1.0, 65.0)]),
                    ))],
                ))],
            )));
        }
    }
    anim_sample
        .effects
        .insert("ADBE Minimax".into(), definition);
    let anim_imp = import(&anim_sample, &Options::default()).expect("imports");
    let anim_fx = &anim_imp.json["layers"][1]["fx"][0];
    assert!(anim_fx["anim"]["radius"].is_array(), "{anim_fx:?}");
    assert!(
        anim_imp.mapping.unsupported.iter().all(|u| {
            !u.at.contains("ADBE Minimax") && u.what != "an effect's compositing options"
        }),
        "{:?}",
        anim_imp.mapping.unsupported
    );
}

#[test]
fn maps_adbe_roughen_edges_parameters_modes_and_defaults() {
    use crate::model::{
        Child, Color, Control, EffectDefinition, Interpolation, Keyframe, Parameter, Stream, Value,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let definition = EffectDefinition {
        name: "ADBE Roughen Edges".into(),
        parameters: vec![
            parameter("ADBE Roughen Edges-0000", Control::Layer),
            parameter(
                "ADBE Roughen Edges-0001",
                Control::Popup {
                    default: 1,
                    choices: vec![
                        "Roughen".into(),
                        "Roughen Color".into(),
                        "Cut".into(),
                        "Spiky".into(),
                        "Rusty".into(),
                        "Rusty Color".into(),
                        "Photocopy".into(),
                        "Photocopy Color".into(),
                    ],
                },
            ),
            parameter(
                "ADBE Roughen Edges-0010",
                Control::Color {
                    default: Color {
                        r: 0.6,
                        g: 0.2,
                        b: 0.0,
                        a: 1.0,
                    },
                },
            ),
            parameter("ADBE Roughen Edges-0002", slider(8.0, 0.0, 500.0)),
            parameter("ADBE Roughen Edges-0003", slider(1.0, 0.0, 10.0)),
            parameter("ADBE Roughen Edges-0004", slider(1.0, 0.0, 1.0)),
            parameter("ADBE Roughen Edges-0005", slider(100.0, 10.0, 1000.0)),
            parameter("ADBE Roughen Edges-0006", slider(0.0, -100.0, 100.0)),
            parameter(
                "ADBE Roughen Edges-0007",
                Control::Point {
                    default: vec![0.0, 0.0],
                },
            ),
            parameter("ADBE Roughen Edges-0008", slider(2.0, 1.0, 10.0)),
            parameter("ADBE Roughen Edges-0009", Control::Angle { default: 0.0 }),
            parameter("ADBE Roughen Edges-0011", Control::Other { code: 0xd }),
            parameter(
                "ADBE Roughen Edges-0012",
                Control::Checkbox { default: false },
            ),
            parameter("ADBE Roughen Edges-0013", slider(1.0, 1.0, 88.0)),
            parameter("ADBE Roughen Edges-0014", slider(0.0, 0.0, 100_000.0)),
            parameter("ADBE Roughen Edges-0015", Control::Other { code: 0xe }),
        ],
    };

    // Omitted parameters take definition defaults cleanly with zero unsupported entries.
    let mut sample = sample_project();
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group("ADBE Roughen Edges", vec![]))],
            )));
        }
    }
    sample
        .effects
        .insert("ADBE Roughen Edges".into(), definition.clone());
    let plain = Options {
        plain: true,
        ..Options::default()
    };
    let imported = import(&sample, &plain).expect("imports");
    assert_eq!(
        imported.json["layers"][1]["fx"],
        serde_json::json!([{"roughen-edges": 8, "offset": [-960, -540]}])
    );
    assert!(
        imported.mapping.unsupported.iter().all(|u| {
            !u.at.contains("ADBE Roughen Edges") && u.what != "an effect's compositing options"
        }),
        "{:?}",
        imported.mapping.unsupported
    );

    // Every Edge Type popup code (1..=8), non-default parameters (including out-of-order -0010),
    // percent conversion on scale/stretch, point conversion on offset, and built-in compositing mix.
    let modes = [
        (1.0, "roughen"),
        (2.0, "roughen-color"),
        (3.0, "cut"),
        (4.0, "spiky"),
        (5.0, "rusty"),
        (6.0, "rusty-color"),
        (7.0, "photocopy"),
        (8.0, "photocopy-color"),
    ];
    for &(code, edge_name) in &modes {
        let mut s = sample_project();
        for item in &mut s.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                c.layers[0].properties.children.push(Child::Group(group(
                    "ADBE Effect Parade",
                    vec![Child::Group(group(
                        "ADBE Roughen Edges",
                        vec![
                            Child::Property(number("ADBE Roughen Edges-0001", code)),
                            Child::Property(property(
                                "ADBE Roughen Edges-0010",
                                Stream::Static(Value::Color(Color {
                                    r: 0.15,
                                    g: 0.45,
                                    b: 0.85,
                                    a: 1.0,
                                })),
                            )),
                            Child::Property(number("ADBE Roughen Edges-0002", 43.0)),
                            Child::Property(number("ADBE Roughen Edges-0003", 1.86)),
                            Child::Property(number("ADBE Roughen Edges-0004", 0.47)),
                            Child::Property(number("ADBE Roughen Edges-0005", 400.0)),
                            Child::Property(number("ADBE Roughen Edges-0006", -35.0)),
                            Child::Property(property(
                                "ADBE Roughen Edges-0007",
                                Stream::Static(Value::Vector2([0.5, 0.25])),
                            )),
                            Child::Property(number("ADBE Roughen Edges-0008", 6.0)),
                            Child::Property(number("ADBE Roughen Edges-0009", 90.0)),
                            Child::Property(number("ADBE Roughen Edges-0012", 0.0)),
                            Child::Property(number("ADBE Roughen Edges-0014", 42.0)),
                            Child::Group(group(
                                "ADBE Effect Built In Params",
                                vec![Child::Property(number("ADBE Effect Mask Opacity", 60.0))],
                            )),
                        ],
                    ))],
                )));
            }
        }
        s.effects
            .insert("ADBE Roughen Edges".into(), definition.clone());
        let imp = import(&s, &plain).expect("imports");
        let fx = &imp.json["layers"][1]["fx"][0];
        assert_eq!(fx["roughen-edges"], serde_json::json!(43));
        assert_eq!(fx["edge"], serde_json::json!(edge_name));
        assert_eq!(fx["color"], serde_json::json!([0.15, 0.45, 0.85, 1]));
        assert_eq!(fx["sharpness"], serde_json::json!(1.86));
        assert_eq!(fx["influence"], serde_json::json!(0.47));
        assert_eq!(fx["scale"], serde_json::json!(4));
        assert_eq!(fx["stretch"], serde_json::json!(-0.35));
        // Default sample_project layer `title` has 1920x1080 comp effect box with origin [960, 540]
        // -> [0.5 * 1920 - 960, 0.25 * 1080 - 540] = [0, -270].
        assert_eq!(fx["offset"], serde_json::json!([0, -270]));
        assert_eq!(fx["complexity"], serde_json::json!(6));
        assert_eq!(fx["evolution"], serde_json::json!(90));
        assert_eq!(fx["seed"], serde_json::json!(42));
        assert_eq!(fx["mix"], serde_json::json!(0.6));
        assert!(
            imp.mapping.unsupported.iter().all(|u| {
                !u.at.contains("ADBE Roughen Edges") && u.what != "an effect's compositing options"
            }),
            "{:?}",
            imp.mapping.unsupported
        );
    }

    // Animated Border + Evolution map to `anim`, while non-default Cycle Evolution reports
    // unsupported.
    let mut anim_sample = sample_project();
    for item in &mut anim_sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "ADBE Roughen Edges",
                    vec![
                        Child::Property(property(
                            "ADBE Roughen Edges-0002",
                            Stream::Animated(vec![key(0.0, 0.0), key(1.0, 120.0)]),
                        )),
                        Child::Property(property(
                            "ADBE Roughen Edges-0009",
                            Stream::Animated(vec![key(0.0, 0.0), key(1.0, 360.0)]),
                        )),
                        Child::Property(number("ADBE Roughen Edges-0012", 1.0)),
                    ],
                ))],
            )));
        }
    }
    anim_sample
        .effects
        .insert("ADBE Roughen Edges".into(), definition);
    let anim_imp = import(&anim_sample, &plain).expect("imports");
    let anim_fx = &anim_imp.json["layers"][1]["fx"][0];
    assert!(anim_fx["anim"]["border"].is_array(), "{anim_fx:?}");
    assert!(anim_fx["anim"]["evolution"].is_array(), "{anim_fx:?}");
    assert!(
        anim_imp
            .mapping
            .unsupported
            .iter()
            .any(|u| u.what.contains("a cycled evolution")),
        "{:?}",
        anim_imp.mapping.unsupported
    );
}

/// `ADBE Echo` maps time, count, intensity, decay, all seven operator codes,
/// built-in `mix`, animated tracks, and disabled switches (`hidden: true`).
#[test]
fn echo_maps_parameters_and_operators() {
    use crate::model::{
        Child, Control, EffectDefinition, Interpolation, Keyframe, Parameter, Stream, Value,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let definition = EffectDefinition {
        name: "Echo".into(),
        parameters: vec![
            parameter("ADBE Echo-0000", Control::Layer),
            parameter("ADBE Echo-0001", slider(-1.0 / 30.0, -30_000.0, 30_000.0)),
            parameter("ADBE Echo-0002", slider(1.0, 0.0, 30_000.0)),
            parameter("ADBE Echo-0003", slider(1.0, 0.0, 1.0)),
            parameter("ADBE Echo-0004", slider(1.0, 0.0, 100.0)),
            parameter(
                "ADBE Echo-0005",
                Control::Popup {
                    default: 1,
                    choices: vec![
                        "Add".into(),
                        "Maximum".into(),
                        "Minimum".into(),
                        "Screen".into(),
                        "Composite In Back".into(),
                        "Composite In Front".into(),
                        "Blend".into(),
                    ],
                },
            ),
        ],
    };

    let plain = Options {
        plain: true,
        ..Options::default()
    };

    // Omitted parameters take definition defaults cleanly; when they match the
    // scene format's rest (-1/30 s), only the primary `"echo"` key is written.
    let mut def_sample = sample_project();
    for item in &mut def_sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group("ADBE Echo", vec![]))],
            )));
        }
    }
    def_sample
        .effects
        .insert("ADBE Echo".into(), definition.clone());
    let def_imp = import(&def_sample, &plain).expect("imports");
    let def_fx = &def_imp.json["layers"][1]["fx"][0];
    assert_eq!(def_fx, &serde_json::json!({"echo": 1}));
    assert!(
        def_imp
            .mapping
            .unsupported
            .iter()
            .all(|u| !u.at.contains("ADBE Echo")),
        "{:?}",
        def_imp.mapping.unsupported
    );

    // Every Echo Operator popup code (1..=7) and built-in compositing `mix`.
    let operators = [
        (1.0, "add"),
        (2.0, "maximum"),
        (3.0, "minimum"),
        (4.0, "screen"),
        (5.0, "in-back"),
        (6.0, "in-front"),
        (7.0, "blend"),
    ];
    for &(code, op_name) in &operators {
        let mut s = sample_project();
        for item in &mut s.items {
            if let crate::model::ItemKind::Composition(c) = &mut item.kind {
                c.layers[0].properties.children.push(Child::Group(group(
                    "ADBE Effect Parade",
                    vec![Child::Group(group(
                        "ADBE Echo",
                        vec![
                            Child::Property(number("ADBE Echo-0001", -0.001)),
                            Child::Property(number("ADBE Echo-0002", 60.0)),
                            Child::Property(number("ADBE Echo-0003", 0.6)),
                            Child::Property(number("ADBE Echo-0004", 0.5)),
                            Child::Property(number("ADBE Echo-0005", code)),
                            Child::Group(group(
                                "ADBE Effect Built In Params",
                                vec![Child::Property(number("ADBE Effect Mask Opacity", 80.0))],
                            )),
                        ],
                    ))],
                )));
            }
        }
        s.effects.insert("ADBE Echo".into(), definition.clone());
        let imp = import(&s, &plain).expect("imports");
        let fx = &imp.json["layers"][1]["fx"][0];
        assert_eq!(fx["echo"], serde_json::json!(60));
        assert_eq!(fx["time"], serde_json::json!(-0.001));
        assert_eq!(fx["intensity"], serde_json::json!(0.6));
        assert_eq!(fx["decay"], serde_json::json!(0.5));
        assert_eq!(fx["operator"], serde_json::json!(op_name));
        assert_eq!(fx["mix"], serde_json::json!(0.8));
        assert!(
            imp.mapping.unsupported.iter().all(|u| {
                !u.at.contains("ADBE Echo") && u.what != "an effect's compositing options"
            }),
            "{:?}",
            imp.mapping.unsupported
        );
    }

    // Animated time/count and disabled switch -> `hidden: true`.
    let mut anim_sample = sample_project();
    for item in &mut anim_sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            let mut echo_group = group(
                "ADBE Echo",
                vec![
                    Child::Property(property(
                        "ADBE Echo-0001",
                        Stream::Animated(vec![key(0.0, -0.05), key(1.0, -0.01)]),
                    )),
                    Child::Property(property(
                        "ADBE Echo-0002",
                        Stream::Animated(vec![key(0.0, 2.0), key(1.0, 10.0)]),
                    )),
                ],
            );
            echo_group.enabled = false;
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(echo_group)],
            )));
        }
    }
    anim_sample.effects.insert("ADBE Echo".into(), definition);
    let anim_imp = import(&anim_sample, &plain).expect("imports");
    let anim_fx = &anim_imp.json["layers"][1]["fx"][0];
    assert_eq!(anim_fx["hidden"], serde_json::json!(true));
    assert!(anim_fx["anim"]["time"].is_array(), "{anim_fx:?}");
    assert!(anim_fx["anim"]["count"].is_array(), "{anim_fx:?}");
}

#[test]
fn emboss_maps_direction_relief_contrast_blend_and_compositing_mix() {
    use crate::model::{
        Child, Control, EffectDefinition, Interpolation, Keyframe, Parameter, Stream, Value,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let definition = EffectDefinition {
        name: "Emboss".into(),
        parameters: vec![
            parameter("ADBE Emboss-0000", Control::Layer),
            parameter("ADBE Emboss-0001", Control::Angle { default: 45.0 }),
            parameter("ADBE Emboss-0002", slider(1.0, 0.0, 1000.0)),
            parameter("ADBE Emboss-0003", slider(100.0, 0.0, 32767.0)),
            parameter("ADBE Emboss-0004", slider(0.0, 0.0, 100.0)),
        ],
    };
    let plain = Options {
        plain: true,
        ..Options::default()
    };

    // Omitted values keep defaults; primary `emboss` writes default relief `1`.
    let mut def_sample = sample_project();
    for item in &mut def_sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group("ADBE Emboss", vec![]))],
            )));
        }
    }
    def_sample
        .effects
        .insert("ADBE Emboss".into(), definition.clone());
    let def_imp = import(&def_sample, &plain).expect("imports");
    assert_eq!(
        def_imp.json["layers"][1]["fx"][0],
        serde_json::json!({"emboss": 1})
    );
    assert!(
        def_imp
            .mapping
            .unsupported
            .iter()
            .all(|u| !u.at.contains("ADBE Emboss")),
        "{:?}",
        def_imp.mapping.unsupported
    );

    // Explicit static values + built-in mix + animated keyframes.
    let mut sample = sample_project();
    for item in &mut sample.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![
                    Child::Group(group(
                        "ADBE Emboss",
                        vec![
                            Child::Property(number("ADBE Emboss-0001", 90.0)),
                            Child::Property(number("ADBE Emboss-0002", 4.2)),
                            Child::Property(number("ADBE Emboss-0003", 153.0)),
                            Child::Property(number("ADBE Emboss-0004", 25.0)),
                            Child::Group(group(
                                "ADBE Effect Built In Params",
                                vec![Child::Property(number("ADBE Effect Mask Opacity", 60.0))],
                            )),
                        ],
                    )),
                    Child::Group(group(
                        "ADBE Emboss",
                        vec![
                            Child::Property(property(
                                "ADBE Emboss-0001",
                                Stream::Animated(vec![key(0.0, 0.0), key(1.0, 90.0)]),
                            )),
                            Child::Property(property(
                                "ADBE Emboss-0002",
                                Stream::Animated(vec![key(0.0, 1.0), key(1.0, 5.0)]),
                            )),
                        ],
                    )),
                ],
            )));
        }
    }
    sample.effects.insert("ADBE Emboss".into(), definition);
    let imp = import(&sample, &plain).expect("imports");
    let fx0 = &imp.json["layers"][1]["fx"][0];
    assert_eq!(fx0["emboss"], serde_json::json!(4.2));
    assert_eq!(fx0["direction"], serde_json::json!(90));
    assert_eq!(fx0["contrast"], serde_json::json!(1.53));
    assert_eq!(fx0["blend"], serde_json::json!(0.25));
    assert_eq!(fx0["mix"], serde_json::json!(0.6));
    let fx1 = &imp.json["layers"][1]["fx"][1];
    assert!(fx1["anim"]["direction"].is_array(), "{fx1:?}");
    assert!(fx1["anim"]["relief"].is_array(), "{fx1:?}");
    assert!(
        imp.mapping
            .unsupported
            .iter()
            .all(|u| !u.at.contains("ADBE Emboss")),
        "{:?}",
        imp.mapping.unsupported
    );
}

#[test]
fn path_stroke_maps_masks_settings_percentages_and_implicit_first_mask() {
    use crate::model::{
        Child, Control, EffectDefinition, Group, Interpolation, Keyframe, MaskSettings, Parameter,
        Path, Stream, Value, Vertex,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let definition = EffectDefinition {
        name: "Stroke".into(),
        parameters: vec![
            parameter("ADBE Stroke-0000", Control::Layer),
            parameter("ADBE Stroke-0001", Control::Layer),
            parameter("ADBE Stroke-0010", Control::Checkbox { default: false }),
            parameter("ADBE Stroke-0011", Control::Checkbox { default: true }),
            parameter(
                "ADBE Stroke-0002",
                Control::Color {
                    default: crate::model::Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                },
            ),
            parameter("ADBE Stroke-0003", slider(2.0, 0.0, 200.0)),
            parameter("ADBE Stroke-0004", slider(0.75, 0.0, 0.95)),
            parameter("ADBE Stroke-0005", slider(1.0, 0.0, 1.0)),
            parameter("ADBE Stroke-0008", slider(0.0, 0.0, 100.0)),
            parameter("ADBE Stroke-0009", slider(100.0, 0.0, 100.0)),
            parameter("ADBE Stroke-0006", slider(15.0, 0.0, 100.0)),
            parameter(
                "ADBE Stroke-0007",
                Control::Popup {
                    default: 1,
                    choices: vec![
                        "On Original Image".into(),
                        "On Transparent".into(),
                        "Reveal Original Image".into(),
                    ],
                },
            ),
        ],
    };
    let line = Path {
        closed: false,
        vertices: [[0.0, 0.0], [50.0, 0.0]]
            .map(|point| Vertex {
                point,
                in_tangent: [0.0, 0.0],
                out_tangent: [0.0, 0.0],
            })
            .to_vec(),
    };
    let mask_atom = |name: &str, id: u32| {
        Child::Group(Group {
            name: Some(name.into()),
            mask: Some(MaskSettings {
                inverted: false,
                motion_blur: 0,
                linear_falloff: false,
                mode: 6,
                id,
            }),
            ..group(
                "ADBE Mask Atom",
                vec![Child::Property(property(
                    "ADBE Mask Shape",
                    Stream::Static(Value::Path(line.clone())),
                ))],
            )
        })
    };
    let plain = Options {
        plain: true,
        ..Options::default()
    };

    // 1. Omitted `ADBE Stroke-0001` & omitted `All Masks`: binds to the layer's first mask.
    // Explicit hardness/opacity stay 0..1 while Start/End/Spacing divide by 100.
    let mut implicit = sample_project();
    for item in &mut implicit.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Mask Parade",
                vec![mask_atom("Mask 1", 10), mask_atom("Mask 2", 20)],
            )));
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "ADBE Stroke",
                    vec![
                        Child::Property(number("ADBE Stroke-0003", 14.1)),
                        Child::Property(number("ADBE Stroke-0004", 0.95)),
                        Child::Property(number("ADBE Stroke-0005", 0.5)),
                        Child::Property(number("ADBE Stroke-0006", 0.0)),
                        Child::Property(number("ADBE Stroke-0007", 3.0)),
                        Child::Property(number("ADBE Stroke-0011", 0.0)),
                        Child::Property(property(
                            "ADBE Stroke-0008",
                            Stream::Animated(vec![key(0.0, 10.0), key(1.0, 50.0)]),
                        )),
                        Child::Property(property(
                            "ADBE Stroke-0009",
                            Stream::Animated(vec![key(0.0, 20.0), key(1.0, 100.0)]),
                        )),
                        Child::Group(group(
                            "ADBE Effect Built In Params",
                            vec![Child::Property(number("ADBE Effect Mask Opacity", 75.0))],
                        )),
                    ],
                ))],
            )));
        }
    }
    implicit
        .effects
        .insert("ADBE Stroke".into(), definition.clone());
    let imp1 = import(&implicit, &plain).expect("imports");
    let layer1 = &imp1.json["layers"][1];
    assert_eq!(layer1["mask"][0]["id"], serde_json::json!("mask-1"));
    assert!(layer1["mask"][1].get("id").is_none(), "{layer1}");
    let fx0 = &layer1["fx"][0];
    assert_eq!(fx0["path-stroke"], serde_json::json!(14.1));
    assert_eq!(fx0["along"], serde_json::json!("mask-1"));
    assert_eq!(fx0["hardness"], serde_json::json!(0.95));
    assert_eq!(fx0["opacity"], serde_json::json!(0.5));
    assert_eq!(fx0["spacing"], serde_json::json!(0));
    assert_eq!(fx0["paint"], serde_json::json!("reveal"));
    assert_eq!(fx0["sequential"], serde_json::json!("off"));
    assert_eq!(fx0["mix"], serde_json::json!(0.75));
    assert_eq!(
        fx0["anim"]["start"][0]["v"],
        serde_json::json!(0.1),
        "{fx0:?}"
    );
    assert_eq!(
        fx0["anim"]["end"][0]["v"],
        serde_json::json!(0.2),
        "{fx0:?}"
    );
    assert!(
        imp1.mapping
            .unsupported
            .iter()
            .all(|u| !u.at.contains("ADBE Stroke")),
        "{:?}",
        imp1.mapping.unsupported
    );

    // 2. Explicit `Path = mask(20)`, explicit `Path = 0` + `All Masks = 1`, and explicit `Path = 0` alone.
    let mut explicit = sample_project();
    for item in &mut explicit.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Mask Parade",
                vec![mask_atom("Mask 1", 10), mask_atom("Mask 2", 20)],
            )));
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![
                    Child::Group(group(
                        "ADBE Stroke",
                        vec![
                            Child::Property(property(
                                "ADBE Stroke-0001",
                                Stream::Static(Value::Mask(20)),
                            )),
                            Child::Property(number("ADBE Stroke-0007", 2.0)),
                        ],
                    )),
                    Child::Group(group(
                        "ADBE Stroke",
                        vec![
                            Child::Property(number("ADBE Stroke-0001", 0.0)),
                            Child::Property(number("ADBE Stroke-0010", 1.0)),
                            Child::Property(number("ADBE Stroke-0003", 4.0)),
                        ],
                    )),
                    Child::Group(group(
                        "ADBE Stroke",
                        vec![Child::Property(number("ADBE Stroke-0001", 0.0))],
                    )),
                ],
            )));
        }
    }
    explicit.effects.insert("ADBE Stroke".into(), definition);
    let imp2 = import(&explicit, &plain).expect("imports");
    let fxs = &imp2.json["layers"][1]["fx"];
    assert_eq!(fxs[0]["along"], serde_json::json!("mask-2"));
    assert_eq!(fxs[0]["paint"], serde_json::json!("on-transparent"));
    assert_eq!(fxs[1]["masks"], serde_json::json!("all"));
    assert!(fxs[1].get("along").is_none(), "{fxs}");
    assert!(fxs[2].get("along").is_none(), "{fxs}");
    assert!(fxs[2].get("masks").is_none(), "{fxs}");
}

#[test]
fn apc_shatter_maps_extrusion_camera_and_lighting_and_reports_active_shatter() {
    use crate::model::{
        BlendMode, Child, Control, EffectDefinition, Interpolation, Keyframe, Layer, LayerKind,
        Parameter, Stream, Switches, TrackMatte, Value,
    };
    use crate::test_support::build::{group, property};
    let parameter = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let slider = |default: f64, min: f64, max: f64| Control::Slider {
        default,
        min: Some(min),
        max: Some(max),
        percent: false,
    };
    let modes = vec![
        "Color".into(),
        "Layer".into(),
        "Tinted Layer".into(),
        "Color + Opacity".into(),
        "Layer + Opacity".into(),
        "Tinted Layer + Opacity".into(),
    ];
    let definition = EffectDefinition {
        name: "Shatter".into(),
        parameters: vec![
            parameter("APC Shatter-0000", Control::Layer),
            parameter(
                "APC Shatter-0002",
                Control::Popup {
                    default: 5,
                    choices: vec![
                        "Rendered".into(),
                        "Wireframe Front View".into(),
                        "Wireframe".into(),
                        "Wireframe Front View + Forces".into(),
                        "Wireframe + Forces".into(),
                    ],
                },
            ),
            parameter(
                "APC Shatter-0004",
                Control::Popup {
                    default: 1,
                    choices: vec!["All".into(), "Layer".into(), "Pieces".into()],
                },
            ),
            parameter("APC Shatter-0016", slider(0.2, 0.0, 10.0)),
            parameter("APC Shatter-0018", slider(0.0, 0.0, 100.0)),
            parameter("APC Shatter-0028", slider(0.4, 0.0, 5.0)),
            parameter("APC Shatter-0030", slider(5.0, -50.0, 50.0)),
            parameter("APC Shatter-0036", slider(0.0, 0.0, 5.0)),
            parameter("APC Shatter-0038", slider(5.0, -50.0, 50.0)),
            parameter(
                "APC Shatter-0056",
                Control::Color {
                    default: crate::model::Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                },
            ),
            parameter("APC Shatter-0058", slider(1.0, 0.0, 1.0)),
            parameter(
                "APC Shatter-0060",
                Control::Popup {
                    default: 2,
                    choices: modes.clone(),
                },
            ),
            parameter(
                "APC Shatter-0064",
                Control::Popup {
                    default: 2,
                    choices: modes.clone(),
                },
            ),
            parameter(
                "APC Shatter-0068",
                Control::Popup {
                    default: 2,
                    choices: modes,
                },
            ),
            parameter(
                "APC Shatter-0072",
                Control::Popup {
                    default: 1,
                    choices: vec![
                        "Camera Position".into(),
                        "Corner Pins".into(),
                        "Comp Camera".into(),
                    ],
                },
            ),
            parameter("APC Shatter-0074", Control::Angle { default: 0.0 }),
            parameter("APC Shatter-0076", Control::Angle { default: 0.0 }),
            parameter("APC Shatter-0078", Control::Angle { default: 0.0 }),
            parameter(
                "APC Shatter-0080",
                Control::Point {
                    default: vec![0.5, 0.5],
                },
            ),
            parameter("APC Shatter-0082", slider(2.0, -1000.0, 1000.0)),
            parameter("APC Shatter-0084", slider(70.0, 10.0, 1000.0)),
            parameter(
                "APC Shatter-0086",
                Control::Popup {
                    default: 1,
                    choices: vec!["Rotate XYZ, Position".into(), "Rotate XZY, Position".into()],
                },
            ),
            parameter("APC Shatter-0100", slider(1.0, 0.0, 50.0)),
            parameter(
                "APC Shatter-0102",
                Control::Color {
                    default: crate::model::Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                },
            ),
            parameter(
                "APC Shatter-0104",
                Control::Point {
                    default: vec![0.5, 0.5],
                },
            ),
            parameter("APC Shatter-0106", slider(1.0, -100.0, 100.0)),
            parameter(
                "APC Shatter-0108",
                Control::Popup {
                    default: 2,
                    choices: vec![
                        "Point Source".into(),
                        "Distant Source".into(),
                        "First Comp Light".into(),
                    ],
                },
            ),
            parameter("APC Shatter-0110", slider(0.25, 0.0, 2.0)),
            parameter("APC Shatter-0112", slider(0.75, 0.0, 2.0)),
            parameter("APC Shatter-0114", slider(0.0, 0.0, 2.0)),
            parameter("APC Shatter-0116", slider(10.0, 0.0, 100.0)),
        ],
    };
    let number = |match_name: &str, n: f64| property(match_name, Stream::Static(Value::Number(n)));
    let key = |time: f64, n: f64| Keyframe {
        time,
        value: Value::Number(n),
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let plain = Options {
        plain: true,
        ..Options::default()
    };

    // 1. Pure 3D extrusion (zero forces, Rendered view, First Comp Light with no light in comp).
    let mut pure = sample_project();
    for item in &mut pure.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "APC Shatter",
                    vec![
                        Child::Property(number("APC Shatter-0002", 1.0)),
                        Child::Property(number("APC Shatter-0016", 0.45)),
                        Child::Property(number("APC Shatter-0028", 0.0)),
                        Child::Property(number("APC Shatter-0030", 0.0)),
                        Child::Property(number("APC Shatter-0038", 0.0)),
                        Child::Property(property(
                            "APC Shatter-0056",
                            Stream::Static(Value::Color(crate::model::Color {
                                r: 0.8,
                                g: 0.75,
                                b: 1.0,
                                a: 1.0,
                            })),
                        )),
                        Child::Property(number("APC Shatter-0064", 1.0)),
                        Child::Property(property(
                            "APC Shatter-0074",
                            Stream::Animated(vec![key(0.0, -29.0), key(1.0, -43.0)]),
                        )),
                        Child::Property(number("APC Shatter-0076", -34.0)),
                        Child::Property(number("APC Shatter-0082", 8.554428)),
                        Child::Property(number("APC Shatter-0084", 255.39822)),
                        Child::Property(number("APC Shatter-0108", 3.0)),
                        Child::Property(number("APC Shatter-0110", 1.15)),
                    ],
                ))],
            )));
        }
    }
    pure.effects
        .insert("APC Shatter".into(), definition.clone());
    let imp1 = import(&pure, &plain).expect("imports");
    let fx = &imp1.json["layers"][1]["fx"][0];
    // sample_project comp width is 1920; 0.45 * 0.05 * 1920 = 43.2.
    assert_eq!(fx["extrude"], serde_json::json!(43.2));
    assert_eq!(fx["side-mode"], serde_json::json!("color"));
    assert_eq!(fx["ambient"], serde_json::json!(1.15));
    assert_eq!(fx["rotate-y"], serde_json::json!(-34));
    assert!(fx["anim"]["rotate-x"].is_array(), "{fx:?}");
    assert!(fx.get("light-type").is_none(), "{fx:?}");
    assert!(
        imp1.mapping
            .unsupported
            .iter()
            .all(|u| !u.at.contains("APC Shatter")),
        "{:?}",
        imp1.mapping.unsupported
    );

    // 2. Active forces (default Radius=0.4, Strength=5), non-Rendered view, separate texture layer,
    //    and First Comp Light when a Light layer exists in the comp all report unsupported.
    let mut active = sample_project();
    for item in &mut active.items {
        if let crate::model::ItemKind::Composition(c) = &mut item.kind {
            let light_layer = Layer {
                id: 99,
                name: "Key Light".into(),
                kind: LayerKind::Light,
                light_type: Some(crate::model::LightType::Point),
                source: None,
                parent: None,
                in_point: 0.0,
                out_point: 5.0,
                start_time: 0.0,
                stretch: 1.0,
                switches: Switches {
                    enabled: true,
                    three_d: true,
                    ..Switches::default()
                },
                blend_mode: BlendMode::Normal,
                track_matte: TrackMatte::None,
                matte_layer: None,
                properties: group("", vec![]),
            };
            c.layers.push(light_layer);
            c.layers[0].properties.children.push(Child::Group(group(
                "ADBE Effect Parade",
                vec![Child::Group(group(
                    "APC Shatter",
                    vec![
                        Child::Property(number("APC Shatter-0002", 5.0)),
                        Child::Property(property(
                            "APC Shatter-0066",
                            Stream::Static(Value::Layer(77)),
                        )),
                        Child::Property(number("APC Shatter-0108", 3.0)),
                    ],
                ))],
            )));
        }
    }
    active.effects.insert("APC Shatter".into(), definition);
    let imp2 = import(&active, &plain).expect("imports");
    let whats: Vec<&str> = imp2
        .mapping
        .unsupported
        .iter()
        .map(|u| u.what.as_str())
        .collect();
    assert!(
        whats.contains(&"a shatter preview view (drawn rendered)"),
        "{whats:?}"
    );
    assert!(
        whats.contains(&"a separate shatter texture layer"),
        "{whats:?}"
    );
    assert!(
        whats.contains(&"shatter physics forces (drawn unshattered)"),
        "{whats:?}"
    );
    assert!(
        whats.contains(&"a shatter effect linked to a composition light"),
        "{whats:?}"
    );
}

#[test]
fn zigzag_modifier_maps_size_ridges_and_points() {
    use crate::model::{Child, LayerKind};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    shape.properties.children = vec![Child::Group(group(
        "ADBE Root Vectors Group",
        vec![
            Child::Group(group("ADBE Vector Shape - Rect", vec![])),
            Child::Group(group(
                "ADBE Vector Filter - Zigzag",
                vec![
                    Child::Property(property("ADBE Vector Zigzag Size", number(14.0))),
                    Child::Property(property("ADBE Vector Zigzag Detail", number(7.0))),
                    Child::Property(property("ADBE Vector Zigzag Points", number(2.0))),
                ],
            )),
            Child::Group(group("ADBE Vector Graphic - Stroke", vec![])),
        ],
    ))];
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let imp = import(
        &project(vec![(2, "Main", comp(vec![shape], 2.0))]),
        &options,
    )
    .expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    let zz = &imp.json["layers"][0]["shapes"][1];
    assert_eq!(zz["zigzag"], json!(14));
    assert_eq!(zz["ridges"], json!(7));
    assert_eq!(zz["points"], json!("smooth"));
}

/// The buttons of a shape's direction stand beside its name, so the project
/// stores the property hidden (D452).
#[test]
fn a_direction_counts_though_it_is_hidden() {
    use crate::model::{Child, LayerKind};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    let ellipse = |code: f64| {
        let mut direction = property("ADBE Vector Shape Direction", number(code));
        direction.hidden = true;
        let direction = vec![Child::Property(direction)];
        Child::Group(group("ADBE Vector Shape - Ellipse", direction))
    };
    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    let mut items: Vec<Child> = [1.0, 2.0, 3.0].map(ellipse).into();
    items.push(Child::Group(group("ADBE Vector Graphic - Fill", vec![])));
    shape.properties.children = vec![Child::Group(group("ADBE Root Vectors Group", items))];
    let project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
    let imp = import(&project, &Options::default()).expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    let shapes = &imp.json["layers"][0]["shapes"];
    let runs = [0, 1, 2].map(|i| shapes[i]["direction"].as_str().unwrap_or("clockwise"));
    assert_eq!(runs, ["clockwise", "clockwise", "counterclockwise"]);
}

#[test]
fn a_bloat_filter_maps_its_amount_as_a_share() {
    use crate::model::{Child, LayerKind};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    let amount = property("ADBE Vector PuckerBloat Amount", number(-35.0));
    shape.properties.children = vec![Child::Group(group(
        "ADBE Root Vectors Group",
        vec![
            Child::Group(group("ADBE Vector Shape - Rect", vec![])),
            Child::Group(group(
                "ADBE Vector Filter - PB",
                vec![Child::Property(amount)],
            )),
            Child::Group(group("ADBE Vector Graphic - Stroke", vec![])),
        ],
    ))];
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let project = project(vec![(2, "Main", comp(vec![shape], 2.0))]);
    let imp = import(&project, &options).expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    assert_eq!(imp.json["layers"][0]["shapes"][1]["bloat"], json!(-0.35));
}

#[test]
fn paint_composite_order_maps_below_and_above() {
    use crate::model::{Child, LayerKind};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    shape.properties.children = vec![Child::Group(group(
        "ADBE Root Vectors Group",
        vec![
            Child::Group(group("ADBE Vector Shape - Rect", vec![])),
            Child::Group(group(
                "ADBE Vector Graphic - Fill",
                vec![Child::Property(property(
                    "ADBE Vector Composite Order",
                    number(1.0),
                ))],
            )),
            Child::Group(group(
                "ADBE Vector Graphic - Stroke",
                vec![Child::Property(property(
                    "ADBE Vector Composite Order",
                    number(2.0),
                ))],
            )),
        ],
    ))];
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let imp = import(
        &project(vec![(2, "Main", comp(vec![shape], 2.0))]),
        &options,
    )
    .expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    let fill = &imp.json["layers"][0]["shapes"][1];
    let stroke = &imp.json["layers"][0]["shapes"][2];
    assert_eq!(fill["composite"], json!("below"));
    assert_eq!(stroke["composite"], json!("above"));
}

#[test]
fn text_line_spacing_maps_to_animator_line_spacing() {
    use crate::model::{Child, LayerKind, Stream, Value};
    use crate::test_support::build::{comp, group, layer, project, property};
    use crate::test_support::sample_document;

    let mut text = layer(1, "Copy", vec![]);
    text.kind = LayerKind::Text;
    let mut doc = sample_document();
    doc.text = "Line 1\rLine 2".into();
    text.properties.children = vec![Child::Group(group(
        "ADBE Text Properties",
        vec![
            Child::Property(property(
                "ADBE Text Document",
                Stream::Static(Value::Text(Box::new(doc))),
            )),
            Child::Group(group(
                "ADBE Text Animators",
                vec![Child::Group(group(
                    "ADBE Text Animator",
                    vec![Child::Group(group(
                        "ADBE Text Animator Properties",
                        vec![Child::Property(property(
                            "ADBE Text Line Spacing",
                            Stream::Static(Value::Vector2([5.0, 40.0])),
                        ))],
                    ))],
                ))],
            )),
        ],
    ))];
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let imp =
        import(&project(vec![(2, "Main", comp(vec![text], 2.0))]), &options).expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    let animator = &imp.json["layers"][0]["animate"][0];
    assert_eq!(animator["line-spacing"], json!([5, 40]));
}

#[test]
fn photo_filter_maps_color_density_and_preserve_luminosity() {
    use crate::model::{Child, Color, Control, EffectDefinition, Parameter, Stream, Value};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    let param = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let def = EffectDefinition {
        name: "Photo Filter".into(),
        parameters: vec![
            param("ADBE PhotoFilterPS-0000", Control::Layer),
            param(
                "ADBE PhotoFilterPS-0001",
                Control::Popup {
                    default: 1,
                    choices: vec!["Warming Filter (85)".into()],
                },
            ),
            param(
                "ADBE PhotoFilterPS-0002",
                Control::Color {
                    default: Color {
                        r: 236.0 / 255.0,
                        g: 138.0 / 255.0,
                        b: 0.0,
                        a: 0.0,
                    },
                },
            ),
            param(
                "ADBE PhotoFilterPS-0003",
                Control::Slider {
                    default: 25.0,
                    min: Some(0.0),
                    max: Some(100.0),
                    percent: true,
                },
            ),
            param(
                "ADBE PhotoFilterPS-0004",
                Control::Checkbox { default: true },
            ),
        ],
    };

    let mut solid = layer(1, "CC", vec![]);
    solid.properties.children.push(Child::Group(group(
        "ADBE Effect Parade",
        vec![Child::Group(group(
            "ADBE PhotoFilterPS",
            vec![
                Child::Property(property("ADBE PhotoFilterPS-0001", number(4.0))),
                Child::Property(property(
                    "ADBE PhotoFilterPS-0002",
                    Stream::Static(Value::Color(Color {
                        r: 0.0,
                        g: 0.5,
                        b: 1.0,
                        a: 0.0,
                    })),
                )),
                Child::Property(property("ADBE PhotoFilterPS-0003", number(20.0))),
                Child::Property(property("ADBE PhotoFilterPS-0004", number(0.0))),
            ],
        ))],
    )));
    let mut proj = project(vec![(2, "Main", comp(vec![solid], 2.0))]);
    proj.effects.insert("ADBE PhotoFilterPS".into(), def);
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let imp = import(&proj, &options).expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    let fx = &imp.json["layers"][0]["fx"][0];
    assert_eq!(fx["photo-filter"], json!(0.2));
    assert_eq!(fx["color"], json!([0, 0.5, 1, 1]));
    assert_eq!(fx["preserve-luminosity"], json!("off"));
}

#[test]
fn light_sweep_maps_beam_and_edge_parameters() {
    use crate::model::{Child, Color, Control, EffectDefinition, Parameter, Stream, Value};
    use crate::test_support::build::{comp, group, layer, number, project, property};

    let param = |match_name: &str, control: Control| Parameter {
        match_name: match_name.into(),
        name: String::new(),
        invisible: false,
        animatable: true,
        control,
    };
    let def = EffectDefinition {
        name: "CC Light Sweep".into(),
        parameters: vec![
            param("CC Light Sweep-0000", Control::Layer),
            param(
                "CC Light Sweep-0001",
                Control::Point {
                    default: vec![0.5, 0.25],
                },
            ),
            param("CC Light Sweep-0002", Control::Angle { default: -30.0 }),
            param(
                "CC Light Sweep-0003",
                Control::Popup {
                    default: 3,
                    choices: vec!["Linear".into(), "Smooth".into(), "Sharp".into()],
                },
            ),
            param(
                "CC Light Sweep-0004",
                Control::Slider {
                    default: 50.0,
                    min: Some(0.0),
                    max: Some(4000.0),
                    percent: false,
                },
            ),
            param(
                "CC Light Sweep-0005",
                Control::Slider {
                    default: 25.0,
                    min: Some(0.0),
                    max: Some(500.0),
                    percent: false,
                },
            ),
            param(
                "CC Light Sweep-0006",
                Control::Slider {
                    default: 50.0,
                    min: Some(0.0),
                    max: Some(500.0),
                    percent: false,
                },
            ),
            param(
                "CC Light Sweep-0007",
                Control::Slider {
                    default: 4.0,
                    min: Some(0.0),
                    max: Some(20.0),
                    percent: false,
                },
            ),
            param(
                "CC Light Sweep-0008",
                Control::Color {
                    default: Color {
                        r: 1.0,
                        g: 250.0 / 255.0,
                        b: 240.0 / 255.0,
                        a: 1.0,
                    },
                },
            ),
            param(
                "CC Light Sweep-0009",
                Control::Popup {
                    default: 1,
                    choices: vec!["Add".into(), "Composite".into(), "Cutout".into()],
                },
            ),
        ],
    };

    let mut solid = layer(1, "Logo", vec![]);
    solid.properties.children.push(Child::Group(group(
        "ADBE Effect Parade",
        vec![Child::Group(group(
            "CC Light Sweep",
            vec![
                Child::Property(property("CC Light Sweep-0002", number(-45.0))),
                Child::Property(property("CC Light Sweep-0003", number(2.0))),
                Child::Property(property("CC Light Sweep-0004", number(90.0))),
                Child::Property(property("CC Light Sweep-0005", number(40.0))),
                Child::Property(property("CC Light Sweep-0006", number(60.0))),
                Child::Property(property("CC Light Sweep-0007", number(8.0))),
                Child::Property(property(
                    "CC Light Sweep-0008",
                    Stream::Static(Value::Color(Color {
                        r: 1.0,
                        g: 0.5,
                        b: 0.0,
                        a: 1.0,
                    })),
                )),
                Child::Property(property("CC Light Sweep-0009", number(3.0))),
            ],
        ))],
    )));
    let mut proj = project(vec![(2, "Main", comp(vec![solid], 2.0))]);
    proj.effects.insert("CC Light Sweep".into(), def);
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let imp = import(&proj, &options).expect("imports");
    assert!(
        imp.mapping.unsupported.is_empty(),
        "{:?}",
        imp.mapping.unsupported
    );
    let fx = &imp.json["layers"][0]["fx"][0];
    assert_eq!(fx["light-sweep"], json!(0.4));
    assert_eq!(fx["direction"], json!(-45));
    assert_eq!(fx["shape"], json!("smooth"));
    assert_eq!(fx["width"], json!(90));
    assert_eq!(fx["edge-intensity"], json!(0.6));
    assert_eq!(fx["edge-thickness"], json!(8));
    assert_eq!(fx["color"], json!([1, 0.5, 0, 1]));
    assert_eq!(fx["reception"], json!("cutout"));
}

/// A track matte takes the layer its file names, or the one just above.
/// The top layer has none above, and the original draws it unmatted, so
/// it imports without a matte and nothing is reported (D314); a named
/// matte layer the composition lacks is still reported.
#[test]
fn a_top_layers_track_matte_with_no_layer_above_is_left_out() {
    use crate::TrackMatte;
    use crate::model::LayerKind;
    use crate::test_support::build::{comp, layer, project};
    let shape = |id: u32, name: &str, matte: TrackMatte, named: Option<u32>| {
        let mut layer = layer(id, name, vec![]);
        layer.kind = LayerKind::Shape;
        layer.track_matte = matte;
        layer.matte_layer = named;
        layer
    };
    let layers = vec![
        shape(1, "Top", TrackMatte::Alpha, None),
        shape(2, "Below", TrackMatte::Luma, None),
        shape(3, "Lost", TrackMatte::Alpha, Some(99)),
    ];
    let imported = import(
        &project(vec![(5, "Main", comp(layers, 2.0))]),
        &Options::default(),
    )
    .expect("it imports");
    let by_id = |id: &str| {
        imported.json["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["id"] == id))
            .unwrap_or_else(|| panic!("the layer {id}: {}", imported.json))
    };
    assert!(by_id("top").get("matte").is_none(), "{}", by_id("top"));
    assert_eq!(by_id("below")["matte"], "top luma");
    assert!(by_id("lost").get("matte").is_none(), "{}", by_id("lost"));
    let reported: Vec<&str> = imported
        .mapping
        .unsupported
        .iter()
        .map(|f| f.what.as_str())
        .collect();
    assert_eq!(reported, ["a track matte without its matte layer"]);
}
