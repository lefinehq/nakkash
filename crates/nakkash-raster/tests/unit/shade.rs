//! Unit tests for `src/shade.rs`: the shading function lights give every
//! lit surface, and the pass that runs it over a plane's buffer ([D159]).
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use super::*;
use crate::Homography;
use crate::list::{Frame, Layer, Node, PathDraw, Projection};
use crate::render::{Quality, RenderOptions, render_with};
use crate::style::{Color, DrawStyle, FillRule, Paint};
use rstest::rstest;
use vello_cpu::kurbo::{Rect, Shape};

/// A material that takes all of its light by angle and none else.
const MATTE: Material = Material {
    ambient: 1.0,
    diffuse: 1.0,
    specular: 0.0,
    shininess: 32.0,
    metal: 0.0,
    rim: 0.0,
    rim_power: 2.0,
    bands: 0,
    band_softness: 0.0,
    specular_color: [1.0; 3],
    two_sided: 1.0,
};

/// A white light of `kind` with no falloff, at `position`, shining along
/// `direction`.
fn light(kind: &str, position: Vec3, direction: Vec3) -> Light {
    Light {
        kind: light_index(kind).unwrap(),
        falloff: 0,
        color: [1.0; 3],
        intensity: 1.0,
        position,
        direction,
        radius: 100.0,
        cone: 90.0,
        cone_feather: 0.0,
        cone_spill: 0.0,
        shadow: 0.0,
        shadow_softness: 0.0,
        shadow_bias: 1.0,
    }
}

/// A plane at the origin facing the eye, which looks along +Z from in
/// front of it.
const POINT: Vec3 = [0.0, 0.0, 0.0];
const NORMAL: Vec3 = [0.0, 0.0, -1.0];
const EYE: Vec3 = [0.0, 0.0, -1000.0];
const GREY: Vec3 = [0.8, 0.6, 0.4];

fn close(a: Vec3, b: Vec3) {
    for c in 0..3 {
        assert!((a[c] - b[c]).abs() < 1e-9, "{a:?} is not {b:?}");
    }
}

#[test]
fn the_tables_follow_the_scene_formats_in_order() {
    let kinds: Vec<&str> = LIGHTS.iter().map(|r| r.name).collect();
    let format: Vec<&str> = nakkash_format::light::light_kind_names().collect();
    assert_eq!(kinds, format);
    let falloffs: Vec<&str> = FALLOFFS.iter().map(|r| r.name).collect();
    let format: Vec<&str> = nakkash_format::light::falloff_names().collect();
    assert_eq!(falloffs, format);
}

#[rstest]
#[case::head_on(0.0, 1.0)]
#[case::at_sixty_degrees(60.0, 0.5)]
#[case::edge_on(90.0, 0.0)]
fn a_plane_facing_a_directional_light_takes_cos_of_its_angle(
    #[case] degrees: f64,
    #[case] share: f64,
) {
    let (s, c) = degrees.to_radians().sin_cos();
    // Shining towards the plane, tilted from its normal by `degrees`.
    let sun = light("directional", POINT, [s, 0.0, c]);
    let shaded = shade(&MATTE, &[sun], POINT, NORMAL, EYE, GREY);
    close(shaded, GREY.map(|g| g * share));
}

#[test]
fn ambient_light_alone_multiplies_by_its_colour_and_the_materials_ambient() {
    let fill = Light {
        color: [0.5, 1.0, 0.25],
        intensity: 0.8,
        ..light("ambient", POINT, [0.0, 0.0, 1.0])
    };
    let material = Material {
        ambient: 0.5,
        ..MATTE
    };
    let shaded = shade(&material, &[fill], POINT, NORMAL, EYE, GREY);
    close(shaded, [0.8 * 0.5 * 0.4, 0.6 * 0.8 * 0.5, 0.4 * 0.25 * 0.4]);
}

#[test]
fn a_plane_seen_from_behind_is_lit_as_its_back() {
    let sun = light("directional", POINT, [0.0, 0.0, 1.0]);
    let front = shade(&MATTE, &[sun], POINT, NORMAL, EYE, GREY);
    let back = shade(&MATTE, &[sun], POINT, [0.0, 0.0, 1.0], EYE, GREY);
    close(front, back);
    // A light behind the plane, seen from the front, lights nothing.
    let behind = light("directional", POINT, [0.0, 0.0, -1.0]);
    close(shade(&MATTE, &[behind], POINT, NORMAL, EYE, GREY), [0.0; 3]);
}

#[rstest]
#[case::none("none", [1.0, 1.0, 1.0])]
#[case::smooth("smooth", [1.0, 0.5625, 0.0])]
#[case::inverse_square("inverse-square", [1.0, 0.8, 0.5])]
fn a_point_light_fades_by_its_falloff(#[case] falloff: &str, #[case] at: [f64; 3]) {
    for (distance, expected) in [0.0, 0.5, 1.0].into_iter().zip(at) {
        let lamp = Light {
            falloff: falloff_index(falloff).unwrap(),
            ..light("point", [0.0, 0.0, -100.0 * distance], [0.0, 0.0, 1.0])
        };
        let incident = (LIGHTS[lamp.kind].incident)(&lamp, POINT, NORMAL);
        assert!(
            (incident.amount - expected).abs() < 1e-12,
            "{falloff} at {distance}: {}",
            incident.amount
        );
        // Straight above the plane, it falls head on.
        assert_eq!(incident.direction, Some([0.0, 0.0, -1.0]));
    }
}

#[rstest]
#[case::inside_the_cone(10.0, 0.0, 1.0)]
#[case::outside_the_cone(25.0, 0.0, 0.0)]
#[case::halfway_through_the_feather(15.0, 10.0, 0.5)]
#[case::past_the_feather(5.0, 10.0, 1.0)]
fn a_spot_lights_within_its_cone_softened_by_its_feather(
    #[case] degrees: f64,
    #[case] feather: f64,
    #[case] expected: f64,
) {
    // A cone of 40°: an edge at 20° from its axis.
    let spot = Light {
        cone: 40.0,
        cone_feather: feather,
        cone_spill: 0.0,
        shadow: 0.0,
        shadow_softness: 0.0,
        shadow_bias: 1.0,
        ..light("spot", [0.0, 0.0, -100.0], [0.0, 0.0, 1.0])
    };
    let x = 100.0 * degrees.to_radians().tan();
    let incident = (LIGHTS[spot.kind].incident)(&spot, [x, 0.0, 0.0], NORMAL);
    assert!(
        (incident.amount - expected).abs() < 1e-9,
        "{degrees}°: {}",
        incident.amount
    );
}

#[test]
fn the_highlight_peaks_at_the_mirror_direction_and_metal_tints_it() {
    let material = Material {
        ambient: 0.0,
        diffuse: 0.0,
        specular: 1.0,
        shininess: 50.0,
        ..MATTE
    };
    // A light behind the eye mirrors straight back to it: h is the normal.
    let sun = light("directional", POINT, [0.0, 0.0, 1.0]);
    close(shade(&material, &[sun], POINT, NORMAL, EYE, GREY), [1.0; 3]);
    let metal = Material {
        metal: 1.0,
        ..material
    };
    close(shade(&metal, &[sun], POINT, NORMAL, EYE, GREY), GREY);
    // Off the mirror direction, the highlight falls away: 30° off, the
    // halfway vector is 15° from the normal.
    let s = 30_f64.to_radians();
    let aside = light("directional", POINT, [s.sin(), 0.0, s.cos()]);
    let off = shade(&material, &[aside], POINT, NORMAL, EYE, GREY);
    close(off, [15_f64.to_radians().cos().powf(50.0); 3]);
}

#[test]
fn the_rim_is_nothing_facing_the_eye_and_full_at_grazing_from_behind() {
    let material = Material {
        ambient: 0.0,
        diffuse: 0.0,
        rim: 1.0,
        ..MATTE
    };
    // A light from behind the surface, shining towards the eye.
    let back = light("directional", POINT, [0.0, 0.0, -1.0]);
    close(
        shade(&material, &[back], POINT, NORMAL, EYE, GREY),
        [0.0; 3],
    );
    // Seen edge-on, the normal across the line of sight: the whole rim.
    let edge_on = [1.0, 0.0, 0.0];
    close(
        shade(&material, &[back], POINT, edge_on, EYE, GREY),
        [1.0; 3],
    );
}

#[test]
fn three_bands_give_three_levels_and_softness_blends_their_edges() {
    let mut levels: Vec<f64> = (1..=1000)
        .map(|i| banded(f64::from(i) / 1000.0, 3, 0.0))
        .collect();
    levels.dedup();
    assert_eq!(levels, [1.0 / 3.0, 2.0 / 3.0, 1.0]);
    assert_eq!(banded(0.0, 3, 0.0), 0.0);
    assert_eq!(banded(0.42, 0, 0.0), 0.42);
    // Soft, a step's edge eases in over its share of the step above it.
    let soft = banded(1.0 / 3.0 + 0.5 / 6.0, 3, 0.5);
    assert!((soft - 0.5).abs() < 1e-12, "{soft}");
    assert_eq!(banded(0.5, 3, 0.5), 2.0 / 3.0);
}

/// A 40 by 40 grey square laid head on at the canvas's top left, lit by
/// `lights`, drawn at `quality`.
fn lit_square(lights: Option<&[Light]>, quality: Quality) -> crate::Image {
    let square = Rect::new(0.0, 0.0, 40.0, 40.0);
    let grey = Color::rgba(0.8, 0.6, 0.4, 1.0);
    let lighting = lights.map(|lights| {
        std::sync::Arc::new(Lighting {
            depths: None,
            casters: [].into(),
            own: None,
            world: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            eye: [20.0, 20.0, -1000.0],
            lights: lights.into(),
            material: MATTE,
        })
    });
    let layer = Layer {
        bounds: Some(square),
        projection: Some(Projection {
            lighting,
            ..Projection::new(Homography::IDENTITY)
        }),
        ..Layer::new(vec![Node::Path(PathDraw {
            path: square.to_path(0.1),
            paint: Paint::Solid(grey),
            style: DrawStyle::Fill(FillRule::NonZero),
        })])
    };
    let frame = Frame {
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    };
    let options = RenderOptions {
        quality,
        ..RenderOptions::GOLDEN
    };
    render_with(&frame, 48, 48, options).unwrap()
}

#[rstest]
#[case::precise(Quality::Precise)]
#[case::fast(Quality::Fast)]
fn a_plane_is_shaded_before_it_is_laid(#[case] quality: Quality) {
    let unlit = lit_square(None, quality);
    // A white ambient light the material takes whole changes nothing.
    let fill = light("ambient", POINT, [0.0, 0.0, 1.0]);
    assert_eq!(lit_square(Some(&[fill]), quality), unlit);
    // A white sun at 60° halves its colour and keeps its alpha.
    let s = 60_f64.to_radians();
    let sun = light("directional", POINT, [s.sin(), 0.0, s.cos()]);
    let lit = lit_square(Some(&[sun]), quality);
    let [r, g, b, a] = lit.pixel(20, 20).unwrap();
    let [ur, ug, ub, ua] = unlit.pixel(20, 20).unwrap();
    for (lit, unlit) in [(r, ur), (g, ug), (b, ub)] {
        assert!(
            (f64::from(lit) - f64::from(unlit) / 2.0).abs() <= 1.0,
            "{lit} is not half of {unlit}"
        );
    }
    assert_eq!(a, ua);
    // Outside the square nothing is drawn.
    assert_eq!(lit.pixel(44, 44).unwrap()[3], 0);
}

#[test]
fn a_point_light_shades_a_plane_px_by_px() {
    let lamp = Light {
        falloff: falloff_index("smooth").unwrap(),
        radius: 30.0,
        ..light("point", [0.0, 20.0, -1.0], [0.0, 0.0, 1.0])
    };
    let lit = lit_square(Some(&[lamp]), Quality::Precise);
    let red = |x: u32| lit.pixel(x, 20).unwrap()[0];
    // Brightest by the light, fading away from it, dark past its radius.
    assert!(
        red(1) > red(10) && red(10) > red(25),
        "{} {} {}",
        red(1),
        red(10),
        red(25)
    );
    assert_eq!(red(35), 0);
}

/// A plan measured from the eye shades each px as the CPU's pass does:
/// the same point, normal and lights, moved together.
#[test]
fn a_plan_from_the_eye_shades_as_the_pass_does() {
    let lighting = Lighting {
        depths: None,
        casters: [].into(),
        own: None,
        world: [
            [0.8, 0.0, -0.6, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.6, 0.0, 0.8, 0.0],
            [3000.0, 2000.0, 400.0, 1.0],
        ],
        eye: [3100.0, 2050.0, -2000.0],
        lights: vec![
            Light {
                falloff: falloff_index("inverse-square").unwrap(),
                ..light("point", [3050.0, 1980.0, -300.0], [0.0, 0.0, 1.0])
            },
            light("directional", POINT, [0.3, 0.2, 1.0]),
        ]
        .into(),
        material: Material {
            specular: 0.7,
            ..MATTE
        },
    };
    let local = Affine::new([0.5, 0.1, -0.05, 0.5, 3.0, 4.0]);
    let mut pixels = Pixels::from_data(4, 3, vec![[0.4, 0.3, 0.2, 0.5]; 12]);
    shade_pixels(&mut pixels, &lighting, local);
    let plan = ShadePlan::new(&lighting, local).unwrap();
    for (i, p) in pixels.data().iter().enumerate() {
        let (x, y) = ((i % 4) as f64 + 0.5, (i / 4) as f64 + 0.5);
        let point = std::array::from_fn(|r| x * plan.across[r] + y * plan.down[r] + plan.offset[r]);
        let shaded = shade(
            &plan.material,
            &plan.lights,
            point,
            plan.normal,
            [0.0; 3],
            [0.8, 0.6, 0.4],
        );
        for c in 0..3 {
            assert!(
                (f64::from(p[c]) - shaded[c] * 0.5).abs() < 1e-6,
                "{p:?} {shaded:?}"
            );
        }
    }
    // A plane seen edge on has no plan, and the pass leaves it.
    let edge_on = Lighting {
        world: [
            [1.0, 0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0, 0.0],
            [0.0; 4],
            [0.0, 0.0, 0.0, 1.0],
        ],
        ..lighting
    };
    assert_eq!(ShadePlan::new(&edge_on, local), None);
}
