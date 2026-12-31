//! Unit tests for `src/render/effect.rs`.

use nakkash_format::item::{EFFECTS as SCENE_EFFECTS, Role};
use nakkash_format::{Path, ValueType};
use nakkash_raster::{EFFECTS as RASTER_EFFECTS, ParamType};
use pretty_assertions::assert_eq;

use super::*;
use crate::render::tests::{list, only_layer, scene, session};

/// The rasteriser's parameter type for a scene value type, if it has one.
fn raster_type(ty: ValueType) -> Option<ParamType> {
    match ty {
        ValueType::Number => Some(ParamType::Number),
        ValueType::Color => Some(ParamType::Color),
        ValueType::Point => Some(ParamType::Point),
        ValueType::Path => Some(ParamType::Curve),
        ValueType::Orientation => None,
    }
}

#[test]
fn every_scene_effect_has_a_raster_row_with_the_same_parameters() {
    // A kind that holds its layer's time draws nothing: the scene's
    // evaluation reads it, and the rasteriser never sees it (D134).
    for kind in SCENE_EFFECTS.iter().filter(|k| k.role != Role::Clock) {
        let spec = RASTER_EFFECTS
            .iter()
            .find(|spec| spec.name == kind.name)
            .unwrap_or_else(|| panic!("no raster row for effect `{}`", kind.name));
        let scene: Vec<&str> = kind
            .registry
            .rows
            .iter()
            .map(|row| row.name)
            .chain(kind.settings.iter().map(|setting| setting.name))
            .collect();
        let raster: Vec<&str> = spec.params.iter().map(|param| param.name).collect();
        assert_eq!(scene, raster, "the parameters of `{}`", kind.name);
        for (setting, param) in kind
            .settings
            .iter()
            .zip(&spec.params[kind.registry.rows.len()..])
        {
            assert_eq!(
                setting.choices, param.choices,
                "the choices of `{}.{}`",
                kind.name, setting.name
            );
            assert_eq!(
                setting.default_index(),
                0,
                "`{}.{}` defaults to its first choice",
                kind.name,
                setting.name
            );
        }
        for (row, param) in kind.registry.rows.iter().zip(spec.params) {
            let what = format!("`{}.{}`", kind.name, row.name);
            assert_eq!(
                raster_type(row.ty),
                Some(param.default.param_type()),
                "the type of {what}"
            );
            if row.ty == ValueType::Number {
                assert_eq!(
                    row.range.map(|(lo, hi)| (lo as f32, hi as f32)),
                    param.range,
                    "the range of {what}"
                );
            }
        }
    }
}

#[test]
fn a_layers_effects_keep_their_order_and_values() {
    let frame = list(
        &scene(
            r##"{"id":"a","rect":"10x10","fx":[{"fill":"#FF0000","opacity":0.25,"layer-opacity":0.5},{"fill":"#0000FF80","inverted":"on"}]}"##,
        ),
        0.0,
    );
    let effects = &only_layer(&frame).effects;
    let values: Vec<&[ParamValue]> = effects.iter().map(Effect::values).collect();
    assert_eq!(
        values,
        [
            &[
                ParamValue::Color(nakkash_raster::Color::rgba(1.0, 0.0, 0.0, 1.0)),
                ParamValue::Number(0.25),
                ParamValue::Number(0.5),
                ParamValue::Choice(0),
                ParamValue::Choice(0),
            ][..],
            &[
                ParamValue::Color(nakkash_raster::Color::rgba(0.0, 0.0, 1.0, 128.0 / 255.0)),
                ParamValue::Number(1.0),
                ParamValue::Number(1.0),
                ParamValue::Choice(1),
                ParamValue::Choice(0),
            ][..],
        ]
    );
    assert!(effects.iter().all(|e| e.spec().name == "fill"));
}

/// A colour overlay by normal is drawn as a `fill` after the layer's own
/// effects, with its colour and opacity ([D112]); a shadow and an overlay by
/// another mode add nothing, and a hidden overlay is not drawn.
///
/// [D112]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D112-a-colour-overlay-laid-by-normal-is-drawn-as-its-layer-last.md
#[test]
fn a_normal_overlay_is_the_layers_last_effect_a_fill() {
    let frame = list(
        &scene(
            r##"{"id":"a","rect":"10x10","fx":[{"fill":"#0000FF"}],"finish":[
              {"shadow":5},
              {"overlay":"#FFFFFF","opacity":0.5},
              {"overlay":"#00FF00","mode":"multiply"},
              {"overlay":"#FF0000","hidden":true}]}"##,
        ),
        0.0,
    );
    let effects = &only_layer(&frame).effects;
    let values: Vec<&[ParamValue]> = effects.iter().map(Effect::values).collect();
    assert_eq!(
        values,
        [
            &[
                ParamValue::Color(nakkash_raster::Color::rgba(0.0, 0.0, 1.0, 1.0)),
                ParamValue::Number(1.0),
                ParamValue::Number(1.0),
                ParamValue::Choice(0),
                ParamValue::Choice(0),
            ][..],
            &[
                ParamValue::Color(nakkash_raster::Color::rgba(1.0, 1.0, 1.0, 1.0)),
                ParamValue::Number(0.5),
                ParamValue::Number(1.0),
                ParamValue::Choice(0),
                ParamValue::Choice(0),
            ][..],
        ]
    );
}

/// A path through `points`, with no handles.
fn path(points: &[[f64; 2]]) -> Value {
    Value::Path(Path::new(
        false,
        points.iter().map(|&point| nakkash_format::Vertex {
            point,
            arriving: [0.0; 2],
            leaving: [0.0; 2],
        }),
    ))
}

#[test]
fn points_and_curves_become_their_parameters() {
    assert_eq!(
        param(&Value::Point([1.0, 2.0])).unwrap(),
        ParamValue::Point([1.0, 2.0])
    );
    assert_eq!(
        param(&path(&[])).unwrap(),
        ParamValue::Curve(Curve::IDENTITY)
    );
    assert_eq!(
        param(&path(&[[0.0, 0.0], [0.5, 0.75], [1.0, 1.0]])).unwrap(),
        ParamValue::Curve(Curve::new(&[[0.0, 0.0], [0.5, 0.75], [1.0, 1.0]]).unwrap())
    );
}

#[test]
fn a_path_that_is_no_curve_is_reported() {
    let backwards = param(&path(&[[0.5, 0.0], [0.25, 1.0]])).unwrap_err();
    assert_eq!(backwards.kind, Kind::OutOfRange);
    let outside = param(&path(&[[0.0, 0.0], [1.0, 2.0]])).unwrap_err();
    assert_eq!(outside.kind, Kind::OutOfRange);
    let points: Vec<[f64; 2]> = (0..17).map(|i| [f64::from(i) / 16.0, 0.0]).collect();
    assert_eq!(param(&path(&points)).unwrap_err().kind, Kind::OutOfRange);
}

/// How many pixels of `scene` at `frame` show any colour.
fn lit(scene: &str, frame: f64) -> usize {
    let image = session(scene).render(frame).expect("a frame");
    image
        .pixels()
        .chunks_exact(4)
        .filter(|p| p[..3].iter().any(|&c| c > 0))
        .count()
}

/// A burst: `rate` keyed from 1000 a second down to 0 after 0.2 s. The
/// rate acts on births only, so the burst stays lit after the drop and
/// lives out its `longevity` of 1 s, and a rate that holds draws as before.
#[rstest::rstest]
#[case::while_born(1.0, true)]
#[case::after_the_drop(5.0, true)]
#[case::near_the_end_of_its_life(11.0, true)]
#[case::after_its_longevity(13.0, false)]
fn a_rate_keyed_to_zero_leaves_the_burst_to_live_out_its_longevity(
    #[case] frame: f64,
    #[case] shows: bool,
) {
    let burst = |anim: &str| {
        format!(
            r##"{{"nakkash":1,"size":"64x64","fps":10,"dur":"2s","bg":"#000000","layers":[
              {{"id":"p","rect":"64x64","fill":"#000000","anchor":[0,0],"position":[0,0],
                "fx":[{{"particles":1000,"longevity":1,"position":[32,32],"radius-x":0,
                  "radius-y":0,"velocity":0,"gravity":0,"birth-size":8,"death-size":8,
                  "size-variation":0,"max-opacity":1,"birth-color":"#FFFFFF",
                  "death-color":"#FFFFFF","shape":"disc","opacity-map":"constant"{anim}}}]}}]}}"##
        )
    };
    let cut = burst(r#","anim":{"rate":[[0,1000],[1,1000,"hold"],[2,0]]}"#);
    assert_eq!(lit(&cut, frame) > 0, shows, "frame {frame}");
    // Until the cut, the burst is the rate alone.
    if frame <= 2.0 {
        assert_eq!(lit(&cut, frame), lit(&burst(""), frame));
    }
}

#[test]
fn effect_mix_reaches_the_rasteriser_and_blends_rendered_layers() {
    let scene_json = r##"{"nakkash":1,"size":"16x16","fps":10,"dur":"2s","bg":"#000000","layers":[
      {"id":"a","rect":"16x16","fill":"#0000FF","anchor":[0,0],"position":[0,0],
        "fx":[{"fill":"#FF0000","anim":{"mix":"0 -> 1 @0-10f"}}]}]}"##;
    let frame0 = list(scene_json, 0.0);
    assert_eq!(only_layer(&frame0).effects[0].mix(), 0.0);
    let frame5 = list(scene_json, 5.0);
    assert!((only_layer(&frame5).effects[0].mix() - 0.5).abs() < 1e-5);

    let s = session(scene_json);
    let p0 = s.render(0.0).unwrap().pixels()[..4].to_vec();
    let p5 = s.render(5.0).unwrap().pixels()[..4].to_vec();
    let p10 = s.render(10.0).unwrap().pixels()[..4].to_vec();
    assert_eq!(p0, [0, 0, 255, 255]);
    assert_eq!(p10, [255, 0, 0, 255]);
    assert!((i16::from(p5[0]) - 128).abs() <= 1, "r={:?}", p5);
    assert_eq!(p5[1], 0);
    assert!((i16::from(p5[2]) - 128).abs() <= 1, "b={:?}", p5);
    assert_eq!(p5[3], 255);
}

#[test]
fn shadow_finishes_lower_with_evaluated_properties_and_draw_after_overlay_and_transform() {
    let scene_json = r##"{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#FFFFFF","layers":[
      {"id":"card","shapes":[{"rect":[40,40]},{"fill":"#0000FF"}],
       "position":[40,40],"scale":[0.5,0.5],"rotate":45,
       "finish":[
         {"overlay":"#FF0000"},
         {"shadow":12,"direction":90,"size":0,"color":"#00FF00","opacity":0.5,"mode":"normal","knockout":"off","spread":0.2,"noise":0.1,
          "anim":{"distance":"12 -> 24 @0-10f"}}]}]}"##;
    let f0 = list(scene_json, 0.0);
    let l0 = only_layer(&f0);
    assert_eq!(l0.effects.len(), 1);
    assert_eq!(
        l0.finishes,
        vec![Finish::Shadow(ShadowFinish {
            color: nakkash_raster::Color::rgba(0.0, 1.0, 0.0, 1.0),
            opacity: 0.5,
            direction: 90.0,
            distance: 12.0,
            size: 0.0,
            spread: 0.2,
            noise: 0.1,
            mode: BlendMode::Normal,
            knockout: false,
            range: 1.0,
        })]
    );
    let f5 = list(scene_json, 5.0);
    let Finish::Shadow(s5) = &only_layer(&f5).finishes[0] else {
        unreachable!("the card casts a shadow")
    };
    assert!((s5.distance - 18.0).abs() < 1e-4, "{s5:?}");

    // Scaled down 0.5 and rotated 45°, the overlay keeps the layer red while
    // a 20px composition-space right shadow still falls at x = 40 + 20.
    let render_scene = r##"{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#FFFFFF","layers":[
      {"id":"card","shapes":[{"rect":[20,20]},{"fill":"#0000FF"}],
       "position":[40,40],"scale":[0.5,0.5],"rotate":90,
       "finish":[
         {"overlay":"#FF0000"},
         {"shadow":18,"direction":90,"size":0,"color":"#0000FF","opacity":1,"mode":"normal"}]}]}"##;
    let img = session(render_scene).render(0.0).unwrap();
    assert_eq!(img.pixel(40, 40), Some([255, 0, 0, 255]));
    assert_eq!(img.pixel(58, 40), Some([0, 0, 255, 255]));
}

/// The inset, glow and outline finishes reach the rasteriser in list order
/// with their evaluated values; an outer glow is a shadow that falls
/// nowhere and does not knock out ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
#[test]
fn inset_glow_and_outline_finishes_lower_in_list_order() {
    use nakkash_raster::{InsetFinish, InsetSource, OutlineFinish, OutlinePosition};
    let scene_json = r##"{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#000000","layers":[
      {"id":"card","shapes":[{"rect":[40,40]},{"fill":"#FFFFFF"}],"position":[40,40],
       "finish":[
         {"inset-shadow":25,"color":"#808080","size":25,"direction":90},
         {"outer-glow":40,"spread":0.25},
         {"inner-glow":50,"mode":"multiply","source":"center","choke":0.5},
         {"outline":5,"position":"center","color":"#000000"}]}]}"##;
    let frame = list(scene_json, 0.0);
    let grey = nakkash_raster::Color::rgba(128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0);
    let glow = nakkash_raster::Color::rgba(1.0, 1.0, 190.0 / 255.0, 1.0);
    assert_eq!(
        only_layer(&frame).finishes,
        vec![
            Finish::Inset(InsetFinish {
                source: InsetSource::Moved {
                    direction: 90.0,
                    distance: 25.0,
                },
                color: grey,
                opacity: 0.75,
                size: 25.0,
                choke: 0.0,
                noise: 0.0,
                mode: BlendMode::Multiply,
            }),
            Finish::Shadow(ShadowFinish {
                color: glow,
                opacity: 0.75,
                direction: 0.0,
                distance: 0.0,
                size: 40.0,
                spread: 0.25,
                noise: 0.0,
                mode: BlendMode::Screen,
                knockout: false,
                range: 1.0,
            }),
            Finish::Inset(InsetFinish {
                source: InsetSource::Center,
                color: glow,
                opacity: 0.75,
                size: 50.0,
                choke: 0.5,
                noise: 0.0,
                mode: BlendMode::Multiply,
            }),
            Finish::Outline(OutlineFinish {
                color: nakkash_raster::Color::rgba(0.0, 0.0, 0.0, 1.0),
                opacity: 1.0,
                size: 5.0,
                position: OutlinePosition::Center,
                mode: BlendMode::Normal,
            }),
        ]
    );
    // Drawn: the band darkens the card's rim, the glow lights the black
    // backdrop past it.
    let img = session(scene_json).render(0.0).unwrap();
    assert_eq!(img.pixel(40, 40).map(|p| p[3]), Some(255));
    let rim = img.pixel(20, 40).expect("a pixel");
    assert!(rim[0] < 40, "{rim:?}");
    let past = img.pixel(10, 40).expect("a pixel");
    assert!(past[0] > 20, "{past:?}");
}

#[test]
fn motion_blur_shutter_places_finishes_on_outer_averaged_layer() {
    let scene_json = r##"{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#FFFFFF",
      "shutter":"180 -90 4",
      "layers":[{"id":"moving","rect":"10x10","fill":"#0000FF","mblur":true,
        "anim":{"position":"20,40 -> 60,40 @0-10f"},
        "finish":[{"shadow":8,"direction":180,"size":0,"color":"#000000","opacity":1}]}]}"##;
    let frame = list(scene_json, 5.0);
    let outer = only_layer(&frame);
    assert!(outer.shutter, "{outer:?}");
    assert_eq!(outer.finishes.len(), 1);
    assert!(
        outer
            .children
            .iter()
            .all(|n| matches!(n, nakkash_raster::Node::Layer(l) if l.finishes.is_empty())),
        "inner shutter moments should not duplicate finishes"
    );
}

#[test]
fn echo_renders_collapsed_3d_comp_span_and_mix_scenes() {
    // 1. Collapsed flat shape with `echo` (`in-back` vs `in-front`, `add`, `blend`).
    let shape_echo = |op: &str| {
        format!(
            r##"{{"nakkash":1,"size":"64x64","fps":10,"dur":"1s","bg":"#000000","layers":[
              {{"id":"dot","shapes":[{{"rect":[12,12]}},{{"fill":"#FF0000"}}],
                "collapse":true,"anim":{{"position":"16,32 -> 48,32 @0-10f linear"}},
                "fx":[{{"fill":"#00FF00","anim":{{"color":"#FF0000 -> #0000FF @0-10f"}}}},
                      {{"echo":1,"time":-0.5,"operator":"{op}","intensity":1,"decay":1}}]}}]}}"##
        )
    };
    // At frame 5 (0.5s): current is at x=32 (mid-purple #800080 approx), echo at 0.0s is at x=16 (#FF0000).
    let add_img = session(&shape_echo("add")).render(5.0).unwrap();
    assert_eq!(add_img.pixel(16, 32), Some([255, 0, 0, 255]));
    assert!(add_img.pixel(32, 32).unwrap()[2] > 100);

    // Overlap check: position 16,32 -> 20,32 at 0.5s, so boxes [10..22] and [14..26] overlap at x=18.
    let overlap_echo = |op: &str| {
        format!(
            r##"{{"nakkash":1,"size":"48x48","fps":10,"dur":"1s","bg":"#000000","layers":[
              {{"id":"dot","shapes":[{{"rect":[12,12]}},{{"fill":"#FFFFFF"}}],
                "collapse":true,"opacity":1,
                "anim":{{"position":"16,24 -> 20,24 @0-5f linear"}},
                "fx":[{{"fill":"#FFFFFF","anim":{{"color":"#FF0000 -> #0000FF @0-5f"}}}},
                      {{"echo":1,"time":-0.5,"operator":"{op}","intensity":1,"decay":1}}]}}]}}"##
        )
    };
    // At frame 5 (0.5s): current is blue (#0000FF), echo1 is red (#FF0000).
    let in_back = session(&overlap_echo("in-back")).render(5.0).unwrap();
    let in_front = session(&overlap_echo("in-front")).render(5.0).unwrap();
    assert_eq!(in_back.pixel(18, 24), Some([255, 0, 0, 255]));
    assert_eq!(in_front.pixel(18, 24), Some([0, 0, 255, 255]));

    // 2. 3D shape layer parented to moving parent with `[echo, fill]` (m649 pattern).
    let shape_3d = r##"{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#000000","layers":[
      {"id":"carrier","pivot":true,"3d":true,"anim":{"position":"20,40 -> 60,40 @0-10f linear"}},
      {"id":"dot","parent":"carrier","3d":true,
       "shapes":[{"ellipse":[10,10]},{"fill":"#00FF00"}],
       "fx":[{"echo":2,"time":-0.2,"operator":"add"},{"fill":"#FF0000"}]}]}"##;
    let img_3d = session(shape_3d).render(5.0).unwrap();
    // At frame 5 (0.5s): current at x=40, echoes at x=32 (0.3s) and x=24 (0.1s), all recolored red by trailing fill.
    assert_eq!(img_3d.pixel(40, 40), Some([255, 0, 0, 255]));
    assert_eq!(img_3d.pixel(32, 40), Some([255, 0, 0, 255]));
    assert_eq!(img_3d.pixel(24, 40), Some([255, 0, 0, 255]));

    // 3. Uncollapsed comp layer with internal animation + span boundary + mix.
    let comp_echo = r##"{"nakkash":1,"size":"64x64","fps":10,"dur":"1s","bg":"#000000",
      "comps":{"inner":{"size":"64x64","fps":10,"dur":"1s","layers":[
        {"id":"bar","rect":"10x10","fill":"#00FF00","anim":{"position":"16,32 -> 48,32 @0-10f linear"}}]}},
      "layers":[
        {"id":"c","comp":"inner","anchor":[32,32],"position":[32,32],"span":"0.3s-1s",
         "fx":[{"echo":1,"time":-0.4,"operator":"blend"}]}]}"##;
    // At frame 5 (0.5s): 0.5 - 0.4 = 0.1s is outside `c`'s span 0.3s..1s -> echo sample is empty.
    // Blend divides current (green #00FF00) by 2 -> [0, 128, 0] over black.
    let img_span = session(comp_echo).render(5.0).unwrap();
    let px = img_span.pixel(32, 32).unwrap();
    assert!((i16::from(px[1]) - 128).abs() <= 1, "{px:?}");

    // At frame 8 (0.8s): 0.8 - 0.4 = 0.4s is inside span -> green box at both 0.8s (x=41.6) and 0.4s (x=28.8).
    let img_in = session(comp_echo).render(8.0).unwrap();
    assert!(img_in.pixel(29, 32).unwrap()[1] > 100);
    assert!(img_in.pixel(42, 32).unwrap()[1] > 100);
}

/// An adjusting `time-displace` draws what is below it at the moment its
/// map's luminance names: black `max-time` back, white about as far on.
#[test]
fn time_displace_draws_below_at_the_moments_its_map_names() {
    let scene_json = |fx: &str| {
        format!(
            r##"{{"nakkash":1,"size":"64x32","fps":10,"dur":"2s","bg":"#000000",
          "comps":{{"halves":{{"size":"64x32","fps":10,"dur":"2s","layers":[
            {{"id":"dark","rect":"64x32","fill":"#000000","anchor":[32,16],"position":[32,16]}},
            {{"id":"light","rect":"32x32","fill":"#FFFFFF","anchor":[16,16],"position":[48,16]}}]}}}},
          "layers":[
            {{"id":"bar","rect":"64x32","fill":"#FF0000","anchor":[32,16],"position":[32,16],
              "fx":[{{"fill":"#FF0000","anim":{{"color":"#FF0000 -> #0000FF @0-10f linear"}}}}]}},
            {{"id":"map","comp":"halves","anchor":[32,16],"position":[32,16],"hidden":true}},
            {{"id":"t","rect":"64x32","fill":"#FFFFFF","anchor":[32,16],"position":[32,16],
              "adjust":true,"fx":[{fx}]}}]}}"##
        )
    };
    let fx = r#"{"time-displace":0.5,"resolution":10,"map":"map"}"#;
    let frame = list(&scene_json(fx), 5.0);
    let effect = &frame
        .nodes
        .iter()
        .rev()
        .find_map(|node| match node {
            nakkash_raster::Node::Layer(layer) if layer.adjust => Some(layer),
            _ => None,
        })
        .expect("the adjusting layer")
        .effects[0];
    // Steps of 0.1 s, 5 either way, the middle one the current moment.
    assert_eq!(effect.echoes().len(), 11);
    assert_eq!(effect.echoes()[5], nakkash_raster::EchoSample::Current);
    // At 0.5 s the colour is midway; the dark half shows 0 s (red), the
    // light half 1 s (blue).
    let img = session(&scene_json(fx)).render(5.0).unwrap();
    assert_eq!(img.pixel(8, 16), Some([255, 0, 0, 255]));
    assert_eq!(img.pixel(56, 16), Some([0, 0, 255, 255]));
    let plain = session(&scene_json(r#"{"time-displace":0,"map":"map"}"#))
        .render(5.0)
        .unwrap();
    assert_eq!(plain.pixel(8, 16), plain.pixel(56, 16));
}

#[test]
fn path_stroke_all_masks_combines_every_layer_mask_outline() {
    let scene_json = r##"{"nakkash":1,"size":"40x40","fps":10,"dur":"1s","bg":"#000000","layers":[
      {"id":"card","rect":"40x40","fill":"#202020",
       "mask":[
         {"mask":"M4,10 L36,10","id":"top","mode":"none"},
         {"mask":"M4,30 L36,30","id":"bottom","mode":"none"}],
       "fx":[{"path-stroke":2,"along":"top","masks":"all","hardness":1,"color":"#FFFFFF","paint":"on-transparent"}]}]}"##;
    let frame = list(scene_json, 0.0);
    let outline = only_layer(&frame).effects[0]
        .outline()
        .expect("combined outline");
    let move_count = outline
        .elements()
        .iter()
        .filter(|el| matches!(el, nakkash_raster::kurbo::PathEl::MoveTo(_)))
        .count();
    assert_eq!(move_count, 2);

    let img = session(scene_json).render(0.0).unwrap();
    assert_eq!(img.pixel(20, 10), Some([255, 255, 255, 255]));
    assert_eq!(img.pixel(20, 30), Some([255, 255, 255, 255]));
}

#[test]
fn a_stroke_along_a_mask_needs_no_content_to_paint() {
    let drawn = |fx: &str| {
        let scene = format!(
            r##"{{"nakkash":1,"size":"40x40","fps":10,"dur":"1s","bg":"#000000","layers":[
              {{"id":"empty","at":"0 0","shapes":[],"mask":[{{"mask":"M4,10 L36,10","id":"top","mode":"none"}}],
                "fx":[{fx}]}}]}}"##
        );
        let image = session(&scene).render(0.0).unwrap();
        image.pixel(20, 10)
    };
    let stroke = r##"{"path-stroke":2,"along":"top","hardness":1,"color":"#FFFFFF"}"##;
    assert_eq!(drawn(stroke), Some([255, 255, 255, 255]));
    // What only changes what is drawn has nothing to change.
    assert_eq!(drawn(r##"{"fill":"#FFFFFF"}"##), Some([0, 0, 0, 255]));
}

#[test]
fn a_map_lies_on_the_canvas_under_an_adjusting_layer_that_was_moved() {
    // A white map 20 px wide, the most displacement, and a line at x 27.
    // The adjusting layer covers x 20 on; its own middle is at x 40.
    let drawn = |adjust: bool| {
        let (adjust, line) = match adjust {
            true => (r#""adjust":true,"#, true),
            false => ("", false),
        };
        let line = match line {
            true => r##"{"id":"line","rect":"1x20","fill":"#FFFFFF","at":"27.5 10"},"##,
            false => "",
        };
        let scene = format!(
            r##"{{"nakkash":1,"size":"40x20","fps":10,"dur":"1s","bg":"#000000","layers":[
              {{"id":"map","rect":"20x20","fill":"#FFFFFF","at":"10 10","hidden":true}},{line}
              {{"id":"moved","rect":"40x20","fill":"#808080","at":"40 10",{adjust}
                "fx":[{{"displacement-map":5,"map":"map","vertical":0}}]}}]}}"##
        );
        let image = session(&scene).render(0.0).unwrap();
        (0..40)
            .map(|x| image.pixel(x, 10).unwrap()[0])
            .collect::<Vec<_>>()
    };
    // Centred on the canvas the map covers x 10 to 30, so the line moves.
    let adjusted = drawn(true);
    assert_eq!((adjusted[22], adjusted[27]), (255, 0));
    // On a layer that draws, it lies on the layer's middle: x 30 to 50,
    // where the layer's left edge at 20 is not reached.
    let own = drawn(false);
    assert_eq!((own[19], own[21]), (0, 0x80));
}

#[test]
fn stacked_bounded_adjusting_layer_leaves_off_frame_pixels_unadjusted() {
    let scene_json = r##"{"nakkash":1,"size":"64x64","fps":10,"dur":"1s","bg":"#000000","layers":[
      {"id":"oversized","rect":"64x144","fill":"#00FF00","anchor":[32,72],"position":[32,32]},
      {"id":"cc","rect":"64x64","fill":"#FFFFFF","anchor":[32,32],"position":[32,32],
       "adjust":true,"fx":[{"fill":"#FF0000"}]},
      {"id":"map","rect":"64x64","fill":"#000000","anchor":[32,32],"position":[32,32],"hidden":true},
      {"id":"ctrl","rect":"64x64","fill":"#FFFFFF","anchor":[32,32],"position":[32,32],
       "adjust":true,"fx":[{"displacement-map":0,"map":"map","vertical":20,"vertical-from":"red"}]}]}"##;
    let sess = session(scene_json);
    for quality in [
        nakkash_raster::Quality::Precise,
        nakkash_raster::Quality::Fast,
    ] {
        let img = sess
            .render_with(
                0.0,
                nakkash_raster::RenderOptions {
                    quality,
                    ..nakkash_raster::RenderOptions::default()
                },
            )
            .unwrap();
        // Rows 0..19 pull raw off-frame green from y = -20..-1 (outside `cc`).
        let top = img.pixel(32, 5).unwrap();
        assert!(
            top[1] >= 253 && top[0] <= 2,
            "{quality:?} row 5 expected green, got {top:?}"
        );
        // Rows >= 20 pull `cc`-adjusted red from y >= 0.
        let lower = img.pixel(32, 25).unwrap();
        assert!(
            lower[0] >= 253 && lower[1] <= 2,
            "{quality:?} row 25 expected red, got {lower:?}"
        );
    }
}
