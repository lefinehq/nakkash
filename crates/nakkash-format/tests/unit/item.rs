//! Unit tests for `src/item.rs`: the kind tables and their registries.

use super::*;
use crate::table::names;

#[test]
fn kind_names_are_unique_in_each_table() {
    for kinds in [
        &SHAPES[..],
        &EFFECTS[..],
        &ANIMATORS[..],
        &SELECTORS[..],
        &PART_KINDS[..],
        &STOPS[..],
        &FINISH[..],
    ] {
        let mut all: Vec<&str> = names(kinds).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count, "{all:?}");
    }
}

/// Every kind of every table.
fn all_kinds() -> impl Iterator<Item = &'static ItemKind> {
    SHAPES
        .iter()
        .chain(&EFFECTS)
        .chain(&ANIMATORS)
        .chain(&SELECTORS)
        .chain(&PART_KINDS)
        .chain(&STOPS)
        .chain(&PINS)
        .chain(&FINISH)
}

/// Particles, the starfield, the timecode overlay and wiggle items change
/// with time by themselves.
#[test]
fn particles_and_the_starfield_are_the_effects_that_run_on_with_time() {
    let timed: Vec<&str> = all_kinds()
        .chain(&MASKS)
        .filter(|kind| kind.timed)
        .map(|kind| kind.name)
        .collect();
    assert_eq!(
        timed,
        [
            "wiggle-paths",
            "pixel-polly",
            "particle-world",
            "particles",
            "starfield",
            "timecode",
            "wiggly",
        ]
    );
}

#[test]
fn every_kind_has_its_primary_settings_and_docs() {
    for kind in all_kinds() {
        assert!(!kind.doc.is_empty(), "{}", kind.name);
        assert_eq!(
            kind.items().is_some(),
            matches!(kind.role, Role::Group | Role::Animator)
                || [
                    "parts",
                    "gradient-fill",
                    "gradient-stroke",
                    "gradient-overlay",
                    "puppet",
                ]
                .contains(&kind.name),
            "only groups, animators, the `parts` selector, gradient paints and puppets hold \
             items: {}",
            kind.name
        );
        if let Some(prop) = kind.primary_prop() {
            assert!(std::ptr::eq(prop.registry(), kind.registry));
        }
        if let Some(at) = kind.primary_setting() {
            assert_eq!(Some(kind.settings[at].name), kind.primary_name());
        }
        for setting in kind.settings {
            assert!(
                setting.choices.contains(&setting.default),
                "{}",
                setting.name
            );
            assert_eq!(
                kind.setting(setting.name).map(|s| s.name),
                Some(setting.name)
            );
            assert!(
                kind.registry.prop(setting.name).is_none(),
                "a setting and a property share `{}`",
                setting.name
            );
        }
    }
    assert!(shape_kind("rect").is_some_and(|k| k.role == Role::Geometry));
    assert!(effect_kind("fill").is_some_and(|k| k.role == Role::Effect));
    assert!(shape_kind("blur").is_none());
}

#[test]
fn every_registry_names_its_rows_once_and_rests_at_its_type() {
    for kind in all_kinds() {
        let all: Vec<&str> = kind.registry.target_names().collect();
        let mut unique = all.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), all.len(), "{all:?}");
        for prop in kind.registry.props() {
            let Rest::Value(rest) = &prop.spec().rest else {
                panic!("{} rests at a value", prop.name());
            };
            assert_eq!(rest.value_type(), prop.spec().ty, "{}", prop.name());
            assert!(!prop.spec().doc.is_empty(), "{}", prop.name());
        }
    }
}

/// Only a number row of an item kind has a running total, which the
/// compile works out; particles' `rate` is the one row today.
#[test]
fn only_number_rows_have_a_running_total() {
    let integral: Vec<String> = all_kinds()
        .flat_map(|kind| kind.registry.rows.iter().map(move |row| (kind, row)))
        .filter(|(_, row)| row.integral)
        .inspect(|(kind, row)| assert_eq!(row.ty, ValueType::Number, "{}.{}", kind.name, row.name))
        .map(|(kind, row)| format!("{}.{}", kind.name, row.name))
        .collect();
    assert_eq!(integral, ["particle-world.rate", "particles.rate"]);
    assert!(crate::property::PROPERTIES.iter().all(|row| !row.integral));
}

#[test]
fn the_constants_name_the_rows_code_reads() {
    use props::*;
    let expected = [
        (RECT_SIZE, "rect", "size"),
        (RECT_POSITION, "rect", "position"),
        (RECT_ROUND, "rect", "round"),
        (ELLIPSE_SIZE, "ellipse", "size"),
        (ELLIPSE_POSITION, "ellipse", "position"),
        (STAR_POINTS, "star", "points"),
        (STAR_POSITION, "star", "position"),
        (STAR_ROTATE, "star", "rotate"),
        (STAR_OUTER_RADIUS, "star", "outer-radius"),
        (STAR_INNER_RADIUS, "star", "inner-radius"),
        (STAR_OUTER_ROUNDNESS, "star", "outer-roundness"),
        (STAR_INNER_ROUNDNESS, "star", "inner-roundness"),
        (PATH_PATH, "path", "path"),
        (FILL_COLOR, "fill", "color"),
        (FILL_OPACITY, "fill", "opacity"),
        (STROKE_COLOR, "stroke", "color"),
        (STROKE_OPACITY, "stroke", "opacity"),
        (STROKE_WIDTH, "stroke", "width"),
        (STROKE_MITER, "stroke", "miter"),
        (FILL_EFFECT_COLOR, "fill effect", "color"),
        (FILL_EFFECT_OPACITY, "fill effect", "opacity"),
        (ANIMATOR_POSITION, "animator", "position"),
        (ANIMATOR_ANCHOR, "animator", "anchor"),
        (ANIMATOR_SCALE, "animator", "scale"),
        (ANIMATOR_ROTATE, "animator", "rotate"),
        (ANIMATOR_OPACITY, "animator", "opacity"),
        (ANIMATOR_FILL, "animator", "fill"),
        (ANIMATOR_STROKE, "animator", "stroke"),
        (ANIMATOR_STROKE_WIDTH, "animator", "stroke-width"),
        (ANIMATOR_TRACKING, "animator", "tracking"),
        (ANIMATOR_FILL_OPACITY, "animator", "fill-opacity"),
        (ANIMATOR_STROKE_OPACITY, "animator", "stroke-opacity"),
        (ANIMATOR_LINE_ANCHOR, "animator", "line-anchor"),
        (RANGE_START, "range", "start"),
        (RANGE_END, "range", "end"),
        (RANGE_OFFSET, "range", "offset"),
        (RANGE_AMOUNT, "range", "amount"),
        (RANGE_SMOOTH, "range", "smooth"),
        (RANGE_EASE_HIGH, "range", "ease-high"),
        (RANGE_EASE_LOW, "range", "ease-low"),
        (OVERLAY_COLOR, "overlay", "color"),
        (OVERLAY_OPACITY, "overlay", "opacity"),
        (SHADOW_COLOR, "shadow", "color"),
        (SHADOW_OPACITY, "shadow", "opacity"),
        (SHADOW_DIRECTION, "shadow", "direction"),
        (SHADOW_DISTANCE, "shadow", "distance"),
        (SHADOW_SIZE, "shadow", "size"),
        (SHADOW_SPREAD, "shadow", "spread"),
        (SHADOW_NOISE, "shadow", "noise"),
    ];
    for (prop, kind, name) in expected {
        assert_eq!((prop.registry().kind, prop.name()), (kind, name));
    }
    assert_ne!(
        FILL_COLOR, FILL_EFFECT_COLOR,
        "rows of different registries"
    );
}

#[test]
fn an_item_reads_its_values_and_settings() {
    let stroke = shape_kind("stroke").unwrap();
    let item = Item {
        kind: stroke,
        id: None,
        values: vec![(props::STROKE_WIDTH, Value::Number(6.0))],
        settings: vec![1, 2],
        items: Vec::new(),
        anim: Vec::new(),
        hidden: false,
        input: None,
        outline: None,
        pivots: None,
    };
    assert_eq!(item.rest(props::STROKE_WIDTH), Value::Number(6.0));
    assert_eq!(item.rest(props::STROKE_MITER), Value::Number(4.0));
    assert_eq!(item.value(props::STROKE_COLOR), None);
    assert_eq!(
        (item.setting("cap"), item.setting("join")),
        ("round", "bevel")
    );
}

/// The rows of the scene-format table whose header starts with `header`:
/// each row's cells, trimmed.
fn documented(header: &str) -> Vec<Vec<String>> {
    include_str!("../../../../docs/design/scene-format.md")
        .lines()
        .skip_while(|l| !l.starts_with(header))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| l.split('|').skip(1).map(|c| c.trim().to_owned()).collect())
        .collect()
}

/// `names` as the doc writes a list of them: "`a`, `b`".
fn quoted(names: impl Iterator<Item = &'static str>) -> String {
    names
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn scene_format_doc_lists_every_kind_with_its_properties_and_settings() {
    for (header, kinds) in [
        ("| Item |", &SHAPES[..]),
        ("| Effect |", &EFFECTS[..]),
        ("| Animator |", &ANIMATORS[..]),
        ("| Selector |", &SELECTORS[..]),
        ("| Part |", &PART_KINDS[..]),
        ("| Stop |", &STOPS[..]),
        ("| Pin |", &PINS[..]),
        ("| Finish |", &FINISH[..]),
    ] {
        let rows = documented(header);
        assert_eq!(rows.len(), kinds.len(), "{header}");
        for (row, kind) in rows.iter().zip(kinds) {
            assert_eq!(row[0], format!("`{}`", kind.name));
            let holds = kind
                .primary_name()
                .map_or("its items".to_owned(), |p| format!("`{p}`"));
            assert_eq!(row[1], holds, "{}", kind.name);
            assert_eq!(row[2], quoted(kind.registry.names()), "{}", kind.name);
            let settings: Vec<String> = kind
                .settings
                .iter()
                .filter(|s| Some(s.name) != kind.primary_name())
                .map(|s| format!("`{}`: {}", s.name, quoted(s.choices.iter().copied())))
                .collect();
            assert_eq!(row[3], settings.join("; "), "{}", kind.name);
        }
    }
}

/// A finish ([D99]) is a colour `overlay` over its layer and a `shadow`
/// under it, each with the defaults the original's styles rest at, so an
/// import writes only what a project stores.
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
#[test]
fn the_finish_kinds_lie_over_and_under_their_layer_at_the_originals_defaults() {
    let overlay = finish_kind("overlay").expect("an overlay");
    assert_eq!(overlay.role, Role::Over);
    assert_eq!(overlay.primary_name(), Some("color"));
    assert_eq!(
        overlay.registry.names().collect::<Vec<_>>(),
        ["color", "opacity"]
    );
    let shadow = finish_kind("shadow").expect("a shadow");
    assert_eq!(shadow.role, Role::Under);
    assert_eq!(shadow.primary_name(), Some("distance"));
    assert_eq!(
        shadow.registry.names().collect::<Vec<_>>(),
        [
            "color",
            "opacity",
            "direction",
            "distance",
            "size",
            "spread",
            "noise",
            "range"
        ]
    );
    let rest = |kind: &'static ItemKind, name: &str| {
        let prop = kind.registry.prop(name).expect("a row");
        match &prop.spec().rest {
            Rest::Value(value) => value.clone(),
            other => panic!("{name} rests at {other:?}"),
        }
    };
    assert_eq!(rest(overlay, "color"), Value::Color([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(rest(overlay, "opacity"), Value::Number(1.0));
    let shadow_rests = [
        ("color", Value::Color([0.0, 0.0, 0.0, 1.0])),
        ("opacity", Value::Number(0.75)),
        ("direction", Value::Number(150.0)),
        ("distance", Value::Number(5.0)),
        ("size", Value::Number(5.0)),
        ("spread", Value::Number(0.0)),
        ("noise", Value::Number(0.0)),
        ("range", Value::Number(1.0)),
    ];
    for (name, value) in shadow_rests {
        assert_eq!(rest(shadow, name), value, "shadow {name}");
    }
    // Both lay by the one table of layer blend modes, each from its own default.
    for (kind, default) in [(overlay, "normal"), (shadow, "multiply")] {
        let mode = kind.setting("mode").expect("a mode");
        assert_eq!(mode.choices, crate::BLEND_MODES, "{}", kind.name);
        assert_eq!(mode.default, default, "{}", kind.name);
    }
    let knockout = shadow.setting("knockout").expect("a knockout");
    assert_eq!(
        (knockout.choices, knockout.default),
        (&["on", "off"][..], "on")
    );
    assert!(overlay.setting("knockout").is_none());
    // Neither reads another layer, follows a mask, pins corners or runs on with time.
    for kind in &FINISH {
        assert_eq!(
            (kind.input, kind.outline, kind.pivots, kind.timed),
            (None, None, None, false),
            "{}",
            kind.name
        );
    }
    assert!(finish_kind("drop-shadow").is_none());
    assert!(effect_kind("shadow").is_none());
}

/// Lengths and shares have the ranges the design gives: a share from 0 to
/// 1, a length from 0 px, and a direction any number of degrees.
#[test]
fn the_finish_rows_keep_to_their_ranges() {
    let range = |kind: &str, name: &str| {
        finish_kind(kind)
            .and_then(|k| k.registry.prop(name))
            .expect("a row")
            .spec()
            .range
    };
    assert_eq!(range("overlay", "color"), Some((0.0, 1.0)));
    assert_eq!(range("overlay", "opacity"), Some((0.0, 1.0)));
    for share in ["opacity", "spread", "noise"] {
        assert_eq!(range("shadow", share), Some((0.0, 1.0)), "{share}");
    }
    for length in ["distance", "size"] {
        assert_eq!(range("shadow", length), Some((0.0, 4_000.0)), "{length}");
    }
    assert_eq!(range("shadow", "direction"), None);
}
