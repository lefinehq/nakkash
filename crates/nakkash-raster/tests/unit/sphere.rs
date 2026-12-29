//! Unit tests for `src/sphere.rs`: a sphere drawn per px from the camera's
//! rays, its outline, coverage, shading and depth ([D160]).
//!
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md

use super::*;
use crate::list::{Frame, Layer, Node};
use crate::render::{Quality, RenderOptions, render_with};
use crate::shade::{Light, Material, light_index};
use rstest::rstest;

/// The canvas the tests draw on, and its camera's zoom.
const SIDE: u16 = 200;
const ZOOM: f64 = 400.0;

/// A sphere of radius `r` whose centre sits at `c` in the camera's space,
/// with no turn, white and unlit.
fn sphere(c: Vec3, r: f64) -> SphereDraw {
    SphereDraw {
        from_camera: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [-c[0], -c[1], -c[2], 1.0],
        ],
        radius: r,
        sweep: None,
        zoom: ZOOM,
        centre: [f64::from(SIDE) / 2.0; 2],
        color: [1.0; 4],
        lighting: None,
    }
}

/// The share of each px of the canvas the ray through it hits the sphere,
/// from 16 × 16 points across it.
fn supersampled(s: &SphereDraw) -> Vec<f64> {
    let n = 16;
    let side = usize::from(SIDE);
    (0..side * side)
        .map(|i| {
            let (x, y) = ((i % side) as f64, (i / side) as f64);
            let mut hit = 0;
            for sy in 0..n {
                for sx in 0..n {
                    let at = (
                        x + (sx as f64 + 0.5) / n as f64,
                        y + (sy as f64 + 0.5) / n as f64,
                    );
                    hit += usize::from(s.cast(at.0, at.1).is_some_and(|c| c.inside >= 0.0));
                }
            }
            hit as f64 / (n * n) as f64
        })
        .collect()
}

fn coverage(s: &SphereDraw) -> Vec<f64> {
    s.draw(Affine::IDENTITY, SIDE, SIDE)
        .data()
        .iter()
        .map(|p| f64::from(p[3]))
        .collect()
}

fn area(cover: &[f64]) -> f64 {
    cover.iter().sum()
}

/// The analytic coverage's area is within 0.5 % of the supersampled one,
/// and no px is off by more than a quarter.
fn matches_supersampling(s: &SphereDraw) {
    let (exact, sampled) = (coverage(s), supersampled(s));
    let (a, b) = (area(&exact), area(&sampled));
    assert!((a - b).abs() / b < 0.005, "area {a} against {b}");
    let worst = exact
        .iter()
        .zip(&sampled)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max);
    assert!(worst < 0.25, "a px is off by {worst}");
}

#[test]
fn on_the_axis_the_outline_is_a_circle_of_the_projected_radius() {
    let (z, r) = (800.0, 150.0);
    let s = sphere([0.0, 0.0, z], r);
    let shown = r * ZOOM / (z * z - r * r).sqrt();
    let cover = coverage(&s);
    let expected = std::f64::consts::PI * shown * shown;
    assert!(
        (area(&cover) - expected).abs() / expected < 0.005,
        "{} against {expected}",
        area(&cover)
    );
    // The edge crosses the middle row where the circle does.
    let side = usize::from(SIDE);
    let row = &cover[side * side / 2..side * side / 2 + side];
    let across: f64 = row.iter().sum();
    assert!(
        (across - 2.0 * shown).abs() < 0.1,
        "{across} against {}",
        2.0 * shown
    );
    matches_supersampling(&s);
}

#[test]
fn off_the_axis_the_outline_is_the_ellipse_the_rays_touch() {
    let s = sphere([180.0, -90.0, 500.0], 60.0);
    matches_supersampling(&s);
    // Stretched away from the axis: wider than tall, as the cone's
    // section is.
    let bounds = s.bounds().unwrap();
    assert!(bounds.width() > bounds.height() + 1.0, "{bounds:?}");
    // Nothing is drawn outside the box.
    let side = usize::from(SIDE);
    let outside = coverage(&s).iter().enumerate().any(|(i, &c)| {
        let (x, y) = ((i % side) as f64 + 0.5, (i / side) as f64 + 0.5);
        c > 0.0 && !bounds.inflate(1.0, 1.0).contains(kurbo::Point::new(x, y))
    });
    assert!(!outside);
}

#[test]
fn a_camera_moving_round_keeps_the_outline_exact() {
    // The same ball seen from all round at one distance: the camera turns
    // about the ball, so the ball's own space turns in the camera's.
    let (d, r) = (700.0, 120.0);
    let reference = area(&coverage(&sphere([0.0, 0.0, d], r)));
    for degrees in [0.0_f64, 35.0, 90.0, 160.0, 250.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        // Camera → own space: turned about Y, the centre `d` ahead.
        let s = SphereDraw {
            from_camera: [
                [cos, 0.0, -sin, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [sin, 0.0, cos, 0.0],
                [-d * sin, 0.0, -d * cos, 1.0],
            ],
            ..sphere([0.0, 0.0, d], r)
        };
        let a = area(&coverage(&s));
        assert!((a - reference).abs() / reference < 1e-6, "{degrees}°: {a}");
    }
}

#[test]
fn the_surface_is_met_where_the_ray_first_hits_it() {
    let (z, r) = (600.0, 100.0);
    let s = sphere([0.0, 0.0, z], r);
    let middle = f64::from(SIDE) / 2.0;
    let cast = s.cast(middle, middle).unwrap();
    assert!((cast.depth - (z - r)).abs() < 1e-9);
    assert!((s.nearness(middle, middle) - 1.0 / (z - r)).abs() < 1e-12);
    for (c, want) in cast.point.iter().zip([0.0, 0.0, -r]) {
        assert!((c - want).abs() < 1e-9, "{:?}", cast.point);
    }
    // Far outside, nothing is cast that covers.
    assert!(s.cast(0.0, 0.0).is_none_or(|c| c.inside < 0.0));
}

#[test]
fn the_camera_inside_or_behind_the_sphere_sees_nothing() {
    let middle = f64::from(SIDE) / 2.0;
    assert!(
        sphere([0.0, 0.0, 50.0], 100.0)
            .cast(middle, middle)
            .is_none()
    );
    assert!(
        sphere([0.0, 0.0, -500.0], 100.0)
            .cast(middle, middle)
            .is_none()
    );
    assert_eq!(area(&coverage(&sphere([0.0, 0.0, -500.0], 100.0))), 0.0);
}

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

/// A white sun shining along `direction` in space.
fn sun(direction: Vec3) -> Light {
    Light {
        kind: light_index("directional").unwrap(),
        falloff: 0,
        color: [1.0; 3],
        intensity: 1.0,
        position: [0.0; 3],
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

/// The sphere of `sphere([0, 0, z], r)` in a space that is the camera's,
/// lit by `lights` with `material`.
fn lit(z: f64, r: f64, lights: Vec<Light>, material: Material) -> SphereDraw {
    SphereDraw {
        lighting: Some(Arc::new(Lighting {
            depths: None,
            casters: [].into(),
            own: None,
            world: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, z, 1.0],
            ],
            eye: [0.0; 3],
            lights: lights.into(),
            material,
        })),
        ..sphere([0.0, 0.0, z], r)
    }
}

#[test]
fn each_px_is_shaded_by_the_function_planes_take_on_its_own_normal() {
    let (z, r) = (600.0, 100.0);
    let s45 = std::f64::consts::FRAC_1_SQRT_2;
    let light = sun([s45, 0.0, s45]);
    let s = SphereDraw {
        color: [0.8, 0.6, 0.4, 1.0],
        ..lit(z, r, vec![light], MATTE)
    };
    let drawn = s.draw(Affine::IDENTITY, SIDE, SIDE);
    let side = usize::from(SIDE);
    for (x, y) in [(100, 100), (80, 110), (120, 90), (95, 70)] {
        let at = (x as f64 + 0.5, y as f64 + 0.5);
        let cast = s.cast(at.0, at.1).unwrap();
        assert!(cast.inside > 1.0, "({x}, {y}) is inside");
        let point = [cast.point[0], cast.point[1], cast.point[2] + z];
        let normal = scale(cast.point, 1.0 / r);
        let want = shade::shade(&MATTE, &[light], point, normal, [0.0; 3], [0.8, 0.6, 0.4]);
        let got = drawn.data()[y * side + x];
        for c in 0..3 {
            assert!((f64::from(got[c]) - want[c]).abs() < 1e-6, "({x}, {y}) {c}");
        }
    }
    // Shining right and away from the camera, so from its left: the left
    // of the middle row is lit, the right in shadow.
    let row = |x: usize| drawn.data()[side * 100 + x][0];
    assert!(row(80) > row(120), "{} {}", row(80), row(120));
}

#[test]
fn a_stretched_sphere_is_shaded_by_its_carried_normal() {
    // Flattened to half its depth: an ellipsoid. On the camera's axis its
    // normal still faces the camera.
    let (z, r) = (600.0, 100.0);
    let s = SphereDraw {
        from_camera: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 2.0, 0.0],
            [0.0, 0.0, -2.0 * z, 1.0],
        ],
        lighting: Some(Arc::new(Lighting {
            depths: None,
            casters: [].into(),
            own: None,
            world: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 0.5, 0.0],
                [0.0, 0.0, z, 1.0],
            ],
            eye: [0.0; 3],
            lights: vec![sun([0.0, 0.0, 1.0])].into(),
            material: MATTE,
        })),
        ..sphere([0.0, 0.0, z], r)
    };
    let middle = f64::from(SIDE) / 2.0;
    let cast = s.cast(middle, middle).unwrap();
    assert!((cast.depth - (z - r / 2.0)).abs() < 1e-9);
    let drawn = s.draw(Affine::IDENTITY, SIDE, SIDE);
    // Full light straight on.
    let p = drawn.data()[usize::from(SIDE) * 100 + 100];
    assert!((p[0] - 1.0).abs() < 1e-4, "{p:?}");
}

#[test]
fn a_mapped_grid_draws_the_sphere_where_it_lands() {
    let s = sphere([0.0, 0.0, 800.0], 150.0);
    let half = s.draw(Affine::scale(0.5), SIDE, SIDE);
    let whole = coverage(&s);
    let quarter: f64 = half.data().iter().map(|p| f64::from(p[3])).sum();
    assert!((quarter * 4.0 - area(&whole)).abs() / area(&whole) < 0.01);
}

#[rstest]
#[case::precise(Quality::Precise)]
#[case::fast(Quality::Fast)]
fn a_sphere_node_draws_at_either_quality(#[case] quality: Quality) {
    let s = SphereDraw {
        color: [0.2, 0.4, 0.9, 1.0],
        ..sphere([0.0, 0.0, 800.0], 150.0)
    };
    let frame = Frame {
        nodes: vec![Node::Layer(Layer::new(vec![Node::Sphere(s)]))],
        ..Frame::default()
    };
    let options = RenderOptions {
        quality,
        ..RenderOptions::GOLDEN
    };
    let drawn = render_with(&frame, u32::from(SIDE), u32::from(SIDE), options).unwrap();
    let [r, g, b, a] = drawn.pixel(100, 100).unwrap();
    assert_eq!(a, 255);
    assert!(
        (i32::from(b) - 230).abs() <= 1 && r < g && g < b,
        "{r} {g} {b}"
    );
    assert_eq!(drawn.pixel(2, 2).unwrap()[3], 0);
}

#[test]
fn a_swept_sphere_shows_its_inside_where_its_front_is_gone() {
    let whole = lit(600.0, 100.0, vec![sun([0.0, 0.0, 1.0])], MATTE);
    let back = SphereDraw {
        sweep: Sweep::of(180.0, 360.0),
        ..whole.clone()
    };
    let (x, y) = (100.5, 100.5);
    let (near, far) = (whole.px(x, y, 1.0).unwrap(), back.px(x, y, 1.0).unwrap());
    assert!((near.1 - 500.0).abs() < 1.0, "{}", near.1);
    assert!((far.1 - 700.0).abs() < 1.0, "{}", far.1);
    // The light falls on the inside, lit as a front unless it is one-sided:
    // then as the outside behind it, which is turned away.
    assert!(far.0[0] > 0.9, "{:?}", far.0);
    let material = Material {
        two_sided: 0.0,
        ..MATTE
    };
    let dark = SphereDraw {
        sweep: back.sweep,
        ..lit(600.0, 100.0, vec![sun([0.0, 0.0, 1.0])], material)
    };
    let (px, _) = dark.px(x, y, 1.0).unwrap();
    assert_eq!(px, [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_quarter_of_a_sphere_is_cut_down_its_middle_with_a_soft_edge() {
    // From the right to the front: the right half of what is seen.
    let quarter = SphereDraw {
        sweep: Sweep::of(0.0, 90.0),
        ..sphere([0.0, 0.0, 600.0], 100.0)
    };
    let drawn = quarter.draw(Affine::translate((0.3, 0.0)), SIDE, SIDE);
    let alpha = |x: usize| drawn.data()[usize::from(SIDE) * 100 + x][3];
    assert_eq!(alpha(110), 1.0);
    assert_eq!(alpha(90), 0.0);
    let edge = alpha(100);
    assert!((edge - 0.7).abs() < 0.07, "{edge}");
}

#[test]
fn all_the_way_round_is_no_sweep() {
    assert_eq!(Sweep::of(0.0, 360.0), None);
    assert_eq!(Sweep::of(-90.0, 300.0), None);
    let none = Sweep::of(40.0, 40.0).unwrap();
    assert!(!none.holds([1.0, 0.0, 0.0]) && !none.holds([0.0, 0.0, -1.0]));
}
