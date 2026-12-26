use nakkash_format::Document;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::*;

fn simple() -> Value {
    json!({"nakkash": 1, "size": "64x48", "fps": 10, "dur": "6f", "bg": "#202020", "layers": [
        {"id": "a", "rect": "20x10", "fill": "#FF8000", "at": "20 20"},
        {"id": "b", "text": "Hi", "font": "Inter Variable 12", "fill": "#FFFFFF", "at": "48 36", "parent": "a"}
    ]})
}

fn valid(scene: &Value) {
    if let Err(e) = Document::from_value(scene.clone()) {
        panic!("{e}\n{scene}");
    }
}

#[test]
fn precomp_moves_every_root_layer_into_one_composition_of_the_canvas() {
    let other = precomp(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.view, View::Same);
    assert_eq!(other.scene["layers"], json!([{"id": RUN, "comp": RUN}]));
    let comp = &other.scene["comps"][RUN];
    assert_eq!(comp["size"], json!("64x48"));
    assert_eq!(comp["fps"], json!(10));
    assert_eq!(comp["layers"], simple()["layers"]);
}

#[test]
fn a_layer_that_reads_what_is_below_it_keeps_the_run_in_place() {
    for (key, value) in [
        ("blend", json!("multiply")),
        ("adjust", json!(true)),
        ("3d", json!(true)),
    ] {
        let mut scene = simple();
        scene["layers"][0][key] = value;
        assert!(precomp(&scene).is_none(), "{key}");
        assert!(translate(&scene).is_none(), "{key}");
    }
    let mut camera = simple();
    camera["layers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "c", "camera": true}));
    assert!(supersample(&camera).is_none());
}

#[test]
fn translate_shows_the_run_moved_by_its_shift() {
    let other = translate(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["position"], json!([35.0, 26.0]));
    assert_eq!(
        other.view,
        View::Shift {
            dx: SHIFT.0,
            dy: SHIFT.1,
            margin: MARGIN
        }
    );
}

#[test]
fn supersample_doubles_the_canvas_and_the_instance() {
    let other = supersample(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["size"], json!("128x96"));
    assert_eq!(other.scene["layers"][0]["scale"], json!([2, 2]));
    assert_eq!(other.view, View::Half);
}

#[rstest::rstest]
// The first campaign's three cases (D103): an effect that reads the grid,
// in a layer and in a composition, and a pattern that repeats in 1 px.
#[case::a_bevel(json!({"nakkash":1,"size":"18x143","dur":"11f","layers":[{"id":"l0","shapes":[{"group":[{"star":1}]},{"stroke":"#FFFFFF"}],"fx":[{"bevel":1}]}]}), false)]
#[case::polar_coordinates_in_a_composition(json!({"nakkash":1,"size":"62x29","dur":"1f","comps":{"c0":{"size":"108x82","dur":"8f","layers":[{"id":"l0","text":"Ö"}]},"w0":{"size":"124x58","dur":"9f","layers":[{"id":"l2","comp":"c0","fx":[{"polar-coordinates":0.1}]}]}},"layers":[{"id":"l2","comp":"w0"}]}), false)]
#[case::a_1_px_dash_pattern(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","shapes":[{"path":"M85.33,17.08 L54.55,57.34 L67.13,78.58 Z"},{"stroke":"#FFFFFF","gap-2":1,"cap":"square"}]}]}), false)]
#[case::an_animated_dash_pattern(json!({"nakkash":1,"size":"94x80","dur":"2f","layers":[{"id":"l0","shapes":[{"rect":[40,40]},{"stroke":"#FFFFFF","dash":6,"anim":{"gap":[[0,1],[1,8]]}}]}]}), false)]
// Edges found on a letter's 3x3 px (repro 8bc9366709b1).
#[case::find_edges_on_a_letter(json!({"nakkash":1,"size":"25x150","dur":"1f","layers":[{"id":"l0","text":"Ş","fx":[{"find-edges":"dark-on-light"}]}]}), false)]
// A disc resampled off the grid and magnified by pi/2 (repro 5891e6af8026).
#[case::spherize_on_a_rect(json!({"nakkash":1,"size":"146x57","dur":"1f","layers":[{"id":"l0","rect":"245x69 r23","anim":{"position":[[0,[102.26,69.88],"linear"]]},"fx":[{"spherize":2580}]}]}), false)]
#[case::spherize_in_a_composition(json!({"nakkash":1,"size":"146x57","dur":"1f","comps":{"c0":{"size":"146x57","dur":"1f","layers":[{"id":"l0","rect":"100x30","fx":[{"spherize":400}]}]}},"layers":[{"id":"l1","comp":"c0"}]}), false)]
// An extrusion a point light shades (repro 1235e9b7089f), and a sphere a 2D collapsed instance hands to the
// root's camera (repro 1c757d2f4d40 is the same sphere in the root).
#[case::a_point_lit_extrusion(json!({"nakkash":1,"dur":"1f","comps":{"w0":{"size":"144x254","dur":"2f","layers":[{"id":"l0","text":"AVAWAY Away","fill":"#875B58","fx":[{"extrude":14494,"ambient":0,"light-intensity":88,"light-offset":[-0.24,0.16],"light-type":"point"}]}]}},"layers":[{"id":"l0","comp":"w0"}]}), false)]
#[case::a_sphere_under_a_collapsed_instance(json!({"nakkash":1,"size":"64x97","dur":"1f","comps":{"c":{"size":"64x97","dur":"1f","layers":[{"id":"l3","sphere":100}]}},"layers":[{"id":"i","comp":"c","collapse":true}]}), false)]
// A pattern of 2 px or more, a solid stroke, and effects that do not read
// the grid are compared; so are an extrusion a distant light shades and a
// sphere an uncollapsed composition draws through its own camera.
#[case::a_2_px_dash_pattern(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","shapes":[{"rect":[40,40]},{"stroke":"#FFFFFF","gap-2":2,"cap":"square"}]}]}), true)]
#[case::a_solid_stroke(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","shapes":[{"rect":[40,40]},{"stroke":"#FFFFFF"}]}]}), true)]
#[case::a_blur(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"gaussian-blur":4}]}]}), true)]
#[case::a_distantly_lit_extrusion(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","text":"Hi","fx":[{"extrude":300,"light-intensity":1,"light-type":"distant"}]}]}), true)]
#[case::a_sphere_in_an_uncollapsed_composition(json!({"nakkash":1,"size":"64x97","dur":"1f","comps":{"c":{"size":"64x97","dur":"1f","layers":[{"id":"l3","sphere":100}]}},"layers":[{"id":"i","comp":"c"}]}), true)]
fn supersample_leaves_out_what_draws_on_the_grid(#[case] scene: Value, #[case] compared: bool) {
    valid(&scene);
    assert_eq!(supersample(&scene).is_some(), compared);
}

#[rstest::rstest]
// Repro 2d91595d531d: white glyph with magenta stroke under `channel-combiner: "hue"`.
#[case::repro_2d91595d531d(json!({"nakkash":1,"size":"306x64","dur":"6f","layers":[{"id":"l0","text":"П","animate":[{"animator":[],"stroke":"#FF00FF"}],"fx":[{"channel-combiner":"hue"}]}]}), false)]
#[case::default_rgb_to_hls(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"rgb-to-hls"}]}]}), false)]
#[case::hls_to_rgb(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"hls-to-rgb"}]}]}), false)]
#[case::yuv_to_rgb(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"yuv-to-rgb"}]}]}), false)]
#[case::straight_to_premultiplied(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"straight-to-premultiplied"}]}]}), false)]
#[case::green_with_default_lightness_target(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"green"}]}]}), false)]
#[case::red_to_alpha(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"alpha"}]}]}), false)]
#[case::red_to_alpha_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"alpha-only"}]}]}), false)]
#[case::red_to_hue(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"hue"}]}]}), false)]
#[case::red_to_hue_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"hue-only"}]}]}), false)]
#[case::red_to_saturation(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"saturation"}]}]}), false)]
#[case::red_to_red_solid_alpha(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"red","solid-alpha":"on"}]}]}), false)]
#[case::rgb_to_yuv_solid_alpha(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"rgb-to-yuv","solid-alpha":"on"}]}]}), false)]
#[case::alpha_to_alpha_inverted(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"alpha","to":"alpha","inverted":"on"}]}]}), false)]
#[case::alpha_to_lightness_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"alpha","to":"lightness-only"}]}]}), false)]
#[case::max_rgb_to_lightness_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"max-rgb","to":"lightness-only"}]}]}), false)]
#[case::min_rgb_to_lightness_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"min-rgb","to":"lightness-only"}]}]}), false)]
#[case::lightness_to_lightness_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"lightness","to":"lightness-only"}]}]}), false)]
#[case::saturation_to_lightness_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"saturation","to":"lightness-only"}]}]}), false)]
#[case::non_linear_in_a_composition(json!({"nakkash":1,"size":"48x48","dur":"1f","comps":{"c0":{"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"hue"}]}]}},"layers":[{"id":"i0","comp":"c0"}]}), false)]
// Linear modes commute with 2 × 2 averaging and stay compared.
#[case::rgb_to_yuv(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"rgb-to-yuv"}]}]}), true)]
#[case::red_to_red(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"red"}]}]}), true)]
#[case::red_to_lightness_only_inverted(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"red","to":"lightness-only","inverted":"on"}]}]}), true)]
#[case::luminance_to_saturation_only_inverted(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"luminance","to":"saturation-only","inverted":"on"}]}]}), true)]
#[case::alpha_to_alpha(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"alpha","to":"alpha"}]}]}), true)]
#[case::alpha_to_alpha_only(json!({"nakkash":1,"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30","fx":[{"channel-combiner":"alpha","to":"alpha-only"}]}]}), true)]
#[case::comp_named_channel_combiner_without_effect(json!({"nakkash":1,"size":"48x48","dur":"1f","comps":{"channel-combiner":{"size":"48x48","dur":"1f","layers":[{"id":"l0","rect":"30x30"}]}},"layers":[{"id":"i0","comp":"channel-combiner"}]}), true)]
fn supersample_leaves_out_non_linear_channel_combiner(
    #[case] scene: Value,
    #[case] compared: bool,
) {
    valid(&scene);
    assert_eq!(supersample(&scene).is_some(), compared);
}

#[rstest::rstest]
// Repro afc00c36bd54: rays of 24464 % over text, 9 levels from `precise`.
#[case::rays_of_24464_percent(json!({"nakkash":1,"dur":"11f","layers":[{"id":"l1","text":"Ab","fill":"#A1B3CB","fx":[{"light-burst":24464}],"collapse":true}]}), false)]
#[case::rays_animated_past_it(json!({"nakkash":1,"dur":"2f","layers":[{"id":"l1","text":"Ab","fx":[{"light-burst":100,"anim":{"intensity":[[0,100],[1,9000]]}}]}]}), false)]
// Within the most gain: drawn `fast` and compared.
#[case::rays_of_1000_percent(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l1","text":"Ab","fx":[{"light-burst":1000}]}]}), true)]
// Repro ef72afe2ceb6: a sphere sharpened by 2938 %, 18 levels apart.
#[case::sharpened_by_2938_percent(json!({"nakkash":1,"dur":"22f","layers":[{"id":"l3","sphere":97.03,"fx":[{"sharpen":2938}]}]}), false)]
#[case::sharpened_animated_past_it(json!({"nakkash":1,"dur":"2f","layers":[{"id":"l3","sphere":97,"fx":[{"sharpen":100,"anim":{"amount":[[0,100],[1,400]]}}]}]}), false)]
#[case::sharpened_by_150_percent(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l3","sphere":97,"fx":[{"sharpen":150}]}]}), true)]
#[case::a_blur(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"gaussian-blur":400}]}]}), true)]
// A grade's controls multiply each other's gain, so their shares add up.
#[case::a_grade_within_its_most(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":1,"contrast":1,"saturation":0.5}]}]}), true)]
#[case::a_grade_past_its_most_exposure(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":3}]}]}), false)]
#[case::a_grade_past_its_most_together(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":1.5,"shadows":1}]}]}), false)]
#[case::a_grade_s_exposure_is_not_its_shadows(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":2}]}]}), true)]
#[case::a_grade_keyed_past_its_most(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":0,"contrast":1,"anim":{"exposure":[[0,0],[1,2.8]]}}]}]}), false)]
#[case::a_grade_that_saturates(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":0,"saturation":1.2}]}]}), false)]
#[case::a_grade_with_deeper_blacks(json!({"nakkash":1,"size":"94x80","dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"grade":0,"anim":{"blacks":[[0,0],[1,-0.2]]}}]}]}), false)]
fn fast_leaves_out_an_effect_past_its_most_gain(#[case] scene: Value, #[case] compared: bool) {
    valid(&scene);
    assert_eq!(fast(&scene).is_some(), compared);
}

#[rstest::rstest]
// Repro 7b4db16e5bd6: a sphere displaced in time by a sphere's map.
#[case::time_displaced(json!({"nakkash":1,"size":"128x310","dur":"1f","layers":[{"id":"l0","sphere":120.54},{"id":"l3","sphere":126.82,"fx":[{"time-displace":1,"map":"l0"}]}]}), false)]
// Repro fe236afeb2ee: the contours of a sphere's level, stroked.
#[case::contours_of_a_level(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l5","sphere":15.23,"fx":[{"contour-strokes":1}]}]}), false)]
#[case::contours_of_a_level_in_a_composition(json!({"nakkash":1,"dur":"1f","comps":{"c":{"size":"1920x1080","dur":"1f","layers":[{"id":"l5","sphere":15.23,"fx":[{"contour-strokes":1}]}]}},"layers":[{"id":"i","comp":"c"}]}), false)]
// A mask's outline reads no level.
#[case::strokes_along_a_mask(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"60x40","mask":[{"mask":"M10,10 L50,10 L50,30 Z","id":"wedge","mode":"none"}],"fx":[{"contour-strokes":2,"source":"outline","along":"wedge"}]}]}), true)]
fn fast_leaves_out_an_effect_a_level_cuts(#[case] scene: Value, #[case] compared: bool) {
    valid(&scene);
    assert_eq!(fast(&scene).is_some(), compared);
}

#[rstest::rstest]
// Repro bdbe318f1703: stroked 3D text under an ambient light keyed to 21, 10 levels apart.
#[case::an_ambient_light_keyed_to_21(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"ŞIK brown","animate":[{"animator":[{"wiggly":"char"}],"stroke":"#54643E"}],"3d":true},{"id":"l5","light":"ambient","anim":{"intensity":[[4,21]]}}]}), false)]
#[case::two_lights_summed_past_it(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"Hi","3d":true},{"id":"a","light":"ambient","intensity":1.5},{"id":"b","light":"point","intensity":1.5}]}), false)]
#[case::a_layer_taking_three_times_the_light(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"Hi","3d":true,"ambient":3},{"id":"a","light":"ambient"}]}), false)]
#[case::a_light_in_a_composition(json!({"nakkash":1,"dur":"1f","comps":{"c":{"size":"1920x1080","dur":"1f","layers":[{"id":"l0","text":"Hi","3d":true},{"id":"a","light":"point","intensity":3}]}},"layers":[{"id":"i","comp":"c"}]}), false)]
// Within the most gain: drawn `fast` and compared.
#[case::ambient_and_point_light_of_1(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"Hi","3d":true},{"id":"a","light":"ambient"},{"id":"b","light":"point"}]}), true)]
#[case::a_point_light_of_2(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"Hi","3d":true,"diffuse":0.5},{"id":"a","light":"point","intensity":2}]}), true)]
#[case::a_material_without_lights(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"Hi","3d":true,"ambient":5}]}), true)]
fn fast_leaves_out_lights_past_their_most_gain(#[case] scene: Value, #[case] compared: bool) {
    valid(&scene);
    assert_eq!(fast(&scene).is_some(), compared);
}

#[test]
fn remap_identity_maps_the_layer_s_time_to_itself() {
    let other = remap_identity(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(
        other.scene["layers"][0]["anim"]["remap"],
        json!([[0, 0, "linear"], [6, 0.6]])
    );
}

#[test]
fn rest_explicit_writes_the_first_free_rest_as_a_value_or_a_one_key_track() {
    let other = rest_explicit(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["opacity"], json!(1.0));
    let mut tracked = simple();
    tracked["layers"][0]["anim"] = json!({"opacity": [[0, 0], [5, 1]]});
    let other = rest_explicit(&tracked).unwrap();
    valid(&other.scene);
    assert_eq!(
        other.scene["layers"][0]["anim"]["rotate"],
        json!([[0, 0.0]])
    );
}

#[test]
fn still_blur_blurs_the_first_layer_nothing_moves() {
    let mut scene = simple();
    scene["layers"][0]["anim"] = json!({"rotate": [[0, 0], [5, 90]]});
    // `a` turns, and `b` is carried by it; nothing is still.
    assert!(still_blur(&scene).is_none());
    let other = still_blur(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["mblur"], json!(true));
}

#[test]
fn still_blur_skips_layers_with_wiggle_paths() {
    // Repro 5b4c8c7be2f4: top-level `wiggle-paths` moves vertices over time.
    let top_level = json!({
        "nakkash": 1,
        "dur": "10f",
        "layers": [{
            "id": "l2",
            "shapes": [
                {"path": "M44.57,163.94 L100.25,39.66 L65.01,97.27 L100.81,125.46 Z"},
                {"wiggle-paths": 1},
                {"gradient-fill": [{"stop": "#FFFFFF"}]}
            ]
        }]
    });
    valid(&top_level);
    assert!(still_blur(&top_level).is_none());

    // Nested inside a `group`, `wiggle-paths` still moves the layer.
    let nested = json!({
        "nakkash": 1,
        "dur": "10f",
        "layers": [{
            "id": "l2",
            "shapes": [{
                "group": [
                    {"rect": [40, 40]},
                    {"wiggle-paths": 1},
                    {"fill": "#FFFFFF"}
                ]
            }]
        }]
    });
    valid(&nested);
    assert!(still_blur(&nested).is_none());

    // A child carried by a `wiggle-paths` parent is not still either.
    let parented = json!({
        "nakkash": 1,
        "dur": "10f",
        "layers": [
            {
                "id": "l1",
                "shapes": [
                    {"rect": [40, 40]},
                    {"wiggle-paths": 1},
                    {"fill": "#FFFFFF"}
                ]
            },
            {"id": "l2", "rect": "20x20", "fill": "#FFFFFF", "parent": "l1"}
        ]
    });
    valid(&parented);
    assert!(still_blur(&parented).is_none());

    // The same shape without `wiggle-paths` is eligible for `still-blur`.
    let plain = json!({
        "nakkash": 1,
        "dur": "10f",
        "layers": [{
            "id": "l2",
            "shapes": [
                {"path": "M44.57,163.94 L100.25,39.66 L65.01,97.27 L100.81,125.46 Z"},
                {"gradient-fill": [{"stop": "#FFFFFF"}]}
            ]
        }]
    });
    valid(&plain);
    let other = still_blur(&plain).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["mblur"], json!(true));
}

#[test]
fn an_instance_s_slot_values_are_written_into_a_copy_of_its_composition() {
    let scene = json!({"nakkash": 1, "dur": "1f", "comps": {"c": {"size": "10x10", "dur": "1f", "bg": "$g",
        "slots": {"g": {"color": "#FF0000"}}, "layers": []}},
        "layers": [{"id": "a", "comp": "c", "overrides": {"$g": "#0000FF"}}]});
    let other = override_inline(&scene).unwrap();
    valid(&other.scene);
    assert_eq!(
        other.scene["comps"]["c-inlined"]["slots"]["g"]["color"],
        json!("#0000FF")
    );
    assert_eq!(
        other.scene["layers"][0],
        json!({"id": "a", "comp": "c-inlined"})
    );
    assert!(override_inline(&simple()).is_none());
}

#[test]
fn roundtrip_reads_back_a_scene_the_format_takes() {
    let other = roundtrip(&simple()).unwrap();
    valid(&other.scene);
}

#[test]
fn neighbours_that_name_each_other_do_not_trade() {
    // `b` is parented to `a`.
    assert!(neighbours(&simple()).is_none());
    let mut free = simple();
    free["layers"][1].as_object_mut().unwrap().remove("parent");
    assert_eq!(neighbours(&free), Some((0, "a".to_owned(), "b".to_owned())));
    let traded = reorder_at(&free, 0).unwrap();
    assert_eq!(traded.scene["layers"][0]["id"], json!("b"));
}

#[test]
fn an_edit_halves_a_written_number_or_sets_opacity_and_its_inverse_undoes_it() {
    assert_eq!(
        edit_lines(&simple()),
        Some(("a opacity=0.5".to_owned(), "a opacity=none".to_owned()))
    );
    let mut written = simple();
    written["layers"][0]["rotate"] = json!(30);
    assert_eq!(
        edit_lines(&written),
        Some(("a rotate=15".to_owned(), "a rotate=30".to_owned()))
    );
}

#[test]
fn quality_skips_bevel_and_extrude_alpha_cuts() {
    let bevel = json!({
        "nakkash": 1,
        "dur": "1f",
        "layers": [{"id": "l", "text": "ç", "fx": [{"bevel": 1}]}]
    });
    valid(&bevel);
    assert!(fast(&bevel).is_none());

    let extrude = json!({
        "nakkash": 1,
        "dur": "1f",
        "layers": [{"id": "l", "sphere": 89.08, "fx": [{"extrude": 1}]}]
    });
    valid(&extrude);
    assert!(fast(&extrude).is_none());
}

#[rstest::rstest]
// Repro d09ee1cb8f54: blurred text under `glass: -591`, 6 levels apart.
#[case::repro_d09ee1cb8f54(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","text":"A","animate":[{"animator":[],"blur":[0,1]}],"fx":[{"glass":-591}]}]}), false)]
#[case::default_glass_height_20(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":20}]}]}), false)]
#[case::zero_softness_amplifies_height_1(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":1,"softness":0}]}]}), false)]
#[case::animated_softness_dropping_to_zero(json!({"nakkash":1,"dur":"2f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":1,"anim":{"softness":[[0,20],[1,0]]}}]}]}), false)]
#[case::high_displacement(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":1,"displacement":1000}]}]}), false)]
#[case::high_light_intensity_at_zero_height(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":0,"light-intensity":10}]}]}), false)]
#[case::high_ambient_at_zero_height(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":0,"ambient":3}]}]}), false)]
#[case::normal_shading_without_refraction(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":15,"displacement":0,"softness":0,"specular":0}]}]}), false)]
#[case::steep_glass_in_a_composition(json!({"nakkash":1,"dur":"1f","comps":{"c":{"size":"64x64","dur":"1f","layers":[{"id":"r","rect":"40x40","fx":[{"glass":20}]}]}},"layers":[{"id":"i","comp":"c"}]}), false)]
// Gentle glass scenes stay compared, including D391 repro 42f2f5164415.
#[case::repro_42f2f5164415_stays_compared(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l1","sphere":233.69,"fx":[{"glass":1}]},{"id":"l5","light":"ambient","color":"#C7C175"}]}), true)]
#[case::flat_default_glass(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":0}]}]}), true)]
#[case::gentle_unrefracted_glass(json!({"nakkash":1,"dur":"1f","layers":[{"id":"l0","rect":"40x40","fx":[{"glass":5,"displacement":0,"softness":0,"specular":0}]}]}), true)]
#[case::comp_named_glass_without_effect(json!({"nakkash":1,"dur":"1f","comps":{"glass":{"size":"64x64","dur":"1f","layers":[{"id":"r","rect":"40x40"}]}},"layers":[{"id":"i","comp":"glass"}]}), true)]
fn fast_leaves_out_glass_past_its_rounding_gain(#[case] scene: Value, #[case] compared: bool) {
    valid(&scene);
    assert_eq!(fast(&scene).is_some(), compared);
}
