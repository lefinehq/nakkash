//! Unit tests for `src/extrude.rs`.

use vello_cpu::kurbo::{Affine, Rect};

use super::*;
use crate::style::Color;

fn default_values() -> Vec<ParamValue> {
    vec![
        ParamValue::Number(0.0),                            // 0: depth
        ParamValue::Number(0.0),                            // 1: rotate-x
        ParamValue::Number(0.0),                            // 2: rotate-y
        ParamValue::Number(0.0),                            // 3: rotate-z
        ParamValue::Point([0.0, 0.0]),                      // 4: camera-offset
        ParamValue::Number(0.0),                            // 5: distance
        ParamValue::Number(0.0),                            // 6: zoom
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)), // 7: side
        ParamValue::Number(1.0),                            // 8: opacity
        ParamValue::Number(1.0),                            // 9: ambient
        ParamValue::Number(0.75),                           // 10: diffuse
        ParamValue::Number(0.0),                            // 11: specular
        ParamValue::Number(10.0),                           // 12: shininess
        ParamValue::Number(1.0),                            // 13: light-intensity
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)), // 14: light-color
        ParamValue::Point([0.0, 0.0]),                      // 15: light-offset
        ParamValue::Number(0.0),                            // 16: light-depth
        ParamValue::Choice(0),                              // 17: front (layer)
        ParamValue::Choice(0),                              // 18: side-mode (layer)
        ParamValue::Choice(0),                              // 19: back (layer)
        ParamValue::Choice(0),                              // 20: order (xyz)
        ParamValue::Choice(0),                              // 21: light-type (none)
    ]
}

fn square_scene(w: u16, h: u16, x0: u16, y0: u16, x1: u16, y1: u16) -> Pixels {
    let wi = usize::from(w);
    Pixels::made(w, h, |i| {
        let (x, y) = (i % wi, i / wi);
        if (usize::from(x0)..usize::from(x1)).contains(&x)
            && (usize::from(y0)..usize::from(y1)).contains(&y)
        {
            let fx = (x - usize::from(x0)) as f32 / f32::from((x1 - x0).max(1));
            [0.2 + 0.6 * fx, 0.4, 0.8 - 0.5 * fx, 1.0]
        } else {
            [0.0; 4]
        }
    })
}

fn ink_bbox(pixels: &Pixels) -> Option<[usize; 4]> {
    let w = usize::from(pixels.width());
    let h = usize::from(pixels.height());
    let mut b = [w, h, 0usize, 0usize];
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            if pixels.get(x as i64, y as i64)[3] > 0.1 {
                any = true;
                b[0] = b[0].min(x);
                b[1] = b[1].min(y);
                b[2] = b[2].max(x);
                b[3] = b[3].max(y);
            }
        }
    }
    any.then_some(b)
}

#[test]
fn identity_and_empty_inputs_are_noops() {
    let orig = square_scene(40, 40, 10, 10, 30, 30);
    let mut out = orig.clone();
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 40.0, 40.0)),
        ..Space::default()
    };
    extrude(&mut out, &default_values(), &space);
    assert_eq!(out.data(), orig.data());

    let mut empty = Pixels::transparent(16, 16);
    let mut vals = default_values();
    vals[0] = ParamValue::Number(10.0);
    extrude(&mut empty, &vals, &Space::default());
    assert!(empty.data().iter().all(|p| *p == [0.0; 4]));

    let mut flat = orig.clone();
    let singular = Space {
        transform: Affine::scale_non_uniform(0.0, 1.0),
        ..Space::default()
    };
    extrude(&mut flat, &vals, &singular);
    assert_eq!(flat.data(), orig.data());
}

#[test]
fn extrusion_exposes_colored_side_walls_while_preserving_gradient_caps() {
    let mut pixels = square_scene(80, 80, 25, 25, 55, 55);
    let mut vals = default_values();
    vals[0] = ParamValue::Number(24.0); // depth
    vals[1] = ParamValue::Number(25.0); // rotate-x
    vals[2] = ParamValue::Number(-30.0); // rotate-y
    vals[5] = ParamValue::Number(200.0); // distance
    vals[6] = ParamValue::Number(200.0); // zoom
    vals[7] = ParamValue::Color(Color::rgba(0.9, 0.8, 1.0, 1.0)); // lavender side
    vals[18] = ParamValue::Choice(1); // side-mode: color

    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 80.0, 80.0)),
        ..Space::default()
    };
    extrude(&mut pixels, &vals, &space);

    // Count lavender side-wall pixels vs blue/orange gradient front-cap pixels.
    let mut wall_pixels = 0usize;
    let mut cap_pixels = 0usize;
    for p in pixels.data() {
        if p[3] > 0.9 {
            if (p[0] - 0.9).abs() < 0.03 && (p[1] - 0.8).abs() < 0.03 && (p[2] - 1.0).abs() < 0.03 {
                wall_pixels += 1;
            } else if (p[1] - 0.4).abs() < 0.05 {
                cap_pixels += 1;
            }
        }
    }
    assert!(
        wall_pixels > 100,
        "expected solid lavender walls, got {wall_pixels}"
    );
    assert!(
        cap_pixels > 200,
        "expected gradient front cap, got {cap_pixels}"
    );
}

#[test]
fn rotation_order_and_back_view_match_reference_wall_directions() {
    // Reproduces the rotated extrusion angles measured on the template frames:
    // Case A (62.5s): rx=29.29, ry=163.98, rz=36.15 -> wall shifts down & right (+dx, +dy, dy > dx > 0).
    // Case B (97.5s): rx=18.74, ry=163.67, rz=38.31 -> wall shifts nearly straight down (small dx, +dy).
    let run_case = |rx: f32, ry: f32, rz: f32| {
        let mut pixels = square_scene(120, 120, 40, 40, 80, 80);
        let mut vals = default_values();
        vals[0] = ParamValue::Number(28.0);
        vals[1] = ParamValue::Number(rx);
        vals[2] = ParamValue::Number(ry);
        vals[3] = ParamValue::Number(rz);
        vals[5] = ParamValue::Number(300.0);
        vals[6] = ParamValue::Number(255.0);
        vals[7] = ParamValue::Color(Color::rgba(0.0, 1.0, 0.0, 1.0)); // green walls
        vals[18] = ParamValue::Choice(1); // side-mode: color

        let space = Space {
            bounds: Some(Rect::new(0.0, 0.0, 120.0, 120.0)),
            ..Space::default()
        };
        extrude(&mut pixels, &vals, &space);

        // Compute centroids of cap pixels (non-green) vs green side wall pixels.
        let mut cap = [0.0_f64; 3];
        let mut wall = [0.0_f64; 3];
        let w = 120usize;
        for (i, p) in pixels.data().iter().enumerate() {
            if p[3] < 0.9 {
                continue;
            }
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            if p[1] > 0.8 && p[0] < 0.2 && p[2] < 0.2 {
                wall[0] += x;
                wall[1] += y;
                wall[2] += 1.0;
            } else {
                cap[0] += x;
                cap[1] += y;
                cap[2] += 1.0;
            }
        }
        assert!(wall[2] > 50.0 && cap[2] > 200.0);
        let dx = wall[0] / wall[2] - cap[0] / cap[2];
        let dy = wall[1] / wall[2] - cap[1] / cap[2];
        (dx, dy)
    };

    let (dx_a, dy_a) = run_case(29.29, 163.98, 36.15);
    assert!(
        dx_a > 1.0 && dy_a > dx_a,
        "expected (+dx, +dy) with dy > dx > 0 for 62.5s angles, got ({dx_a:.2}, {dy_a:.2})"
    );

    let (dx_b, dy_b) = run_case(18.74, 163.67, 38.31);
    assert!(
        dy_b > 5.0 && dx_b.abs() < dx_a.abs(),
        "expected nearly vertical wall shift for 97.5s angles, got ({dx_b:.2}, {dy_b:.2})"
    );
}

#[test]
fn distant_and_point_lights_shade_walls_and_ambient_scales_cleanly() {
    let base = square_scene(80, 80, 25, 25, 55, 55);
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 80.0, 80.0)),
        ..Space::default()
    };

    // Ambient-only (light-type: none) with ambient = 0.5 halves brightness cleanly.
    let mut amb = base.clone();
    let mut vals = default_values();
    vals[9] = ParamValue::Number(0.5);
    extrude(&mut amb, &vals, &space);
    let p_orig = base.get(40, 40);
    let p_amb = amb.get(40, 40);
    assert!((p_amb[0] - p_orig[0] * 0.5).abs() < 0.02);
    assert!((p_amb[3] - p_orig[3]).abs() < 1e-5);

    // Distant light from the right lights the right-facing wall (exposed at rotate-y = +35),
    // while rotate-y = -35 faces its left wall away from the right light.
    let mut lit = base.clone();
    vals[0] = ParamValue::Number(24.0);
    vals[2] = ParamValue::Number(35.0); // exposes right wall (+1, 0, 0) rotated toward camera
    vals[5] = ParamValue::Number(200.0);
    vals[6] = ParamValue::Number(200.0);
    vals[7] = ParamValue::Color(Color::rgba(0.6, 0.6, 0.6, 1.0));
    vals[9] = ParamValue::Number(0.2); // low ambient
    vals[10] = ParamValue::Number(0.9); // strong diffuse
    vals[11] = ParamValue::Number(0.5); // specular highlight
    vals[12] = ParamValue::Number(16.0);
    vals[15] = ParamValue::Point([150.0, 0.0]);
    vals[16] = ParamValue::Number(100.0);
    vals[18] = ParamValue::Choice(1); // side-mode: color
    vals[21] = ParamValue::Choice(2); // distant light
    extrude(&mut lit, &vals, &space);

    let mut max_lit_wall = 0.0_f32;
    for p in lit.data() {
        if p[3] > 0.9 && (p[0] - p[1]).abs() < 0.05 && (p[1] - p[2]).abs() < 0.05 {
            max_lit_wall = max_lit_wall.max(p[0]);
        }
    }
    assert!(
        max_lit_wall > 0.35,
        "expected directional light to brighten right wall above 0.12 ambient floor, got {max_lit_wall}"
    );

    // Opposite rotation (-35) exposes the left wall facing away from the right light.
    let mut shadow_side = base.clone();
    vals[2] = ParamValue::Number(-35.0);
    extrude(&mut shadow_side, &vals, &space);
    let mut max_shadow_wall = 0.0_f32;
    for p in shadow_side.data() {
        if p[3] > 0.9 && (p[0] - p[1]).abs() < 0.05 && (p[1] - p[2]).abs() < 0.05 {
            max_shadow_wall = max_shadow_wall.max(p[0]);
        }
    }
    assert!(
        max_shadow_wall < 0.20,
        "expected shadowed left wall to remain near 0.12 ambient floor, got {max_shadow_wall}"
    );

    // Point light from the left illuminates the exposed left wall cleanly.
    let mut pt_lit = base;
    vals[15] = ParamValue::Point([-150.0, 0.0]);
    vals[21] = ParamValue::Choice(1); // point light
    extrude(&mut pt_lit, &vals, &space);
    assert!(ink_bbox(&pt_lit).is_some());
}

#[test]
fn face_modes_and_transform_orders_work_and_inside_camera_draws_nothing() {
    let base = square_scene(64, 64, 18, 18, 46, 46);
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };

    // Tinted + opacity mode scales color by `side` and alpha by `opacity`.
    let mut tinted = base.clone();
    let mut vals = default_values();
    vals[7] = ParamValue::Color(Color::rgba(1.0, 0.5, 0.25, 1.0));
    vals[8] = ParamValue::Number(0.5);
    vals[17] = ParamValue::Choice(5); // front: tinted-opacity
    extrude(&mut tinted, &vals, &space);
    let po = base.get(32, 32);
    let pt = tinted.get(32, 32);
    assert!((pt[3] - 0.5).abs() < 0.02);
    assert!((pt[0] - po[0] * 1.0 * 0.5).abs() < 0.03);
    assert!((pt[1] - po[1] * 0.5 * 0.5).abs() < 0.03);

    // Every transform order produces a valid rotated render; pos-first differs from rot-first when offset != 0.
    let mut rot_first = base.clone();
    vals = default_values();
    vals[0] = ParamValue::Number(16.0);
    vals[2] = ParamValue::Number(30.0);
    vals[4] = ParamValue::Point([10.0, 0.0]);
    vals[5] = ParamValue::Number(160.0);
    vals[6] = ParamValue::Number(160.0);
    vals[20] = ParamValue::Choice(0); // xyz
    extrude(&mut rot_first, &vals, &space);

    let mut pos_first = base.clone();
    vals[20] = ParamValue::Choice(6); // pos-xyz
    extrude(&mut pos_first, &vals, &space);
    assert_ne!(rot_first.data(), pos_first.data());

    for order in 0..12 {
        let mut p = base.clone();
        vals[20] = ParamValue::Choice(order);
        extrude(&mut p, &vals, &space);
        assert!(ink_bbox(&p).is_some(), "order {order} drew nothing");
    }

    // Camera positioned strictly inside the solid slab draws nothing.
    let mut inside = base.clone();
    vals = default_values();
    vals[0] = ParamValue::Number(40.0);
    vals[5] = ParamValue::Number(5.0); // distance 5 < half_depth 20 -> eye inside solid
    vals[6] = ParamValue::Number(100.0);
    extrude(&mut inside, &vals, &space);
    assert!(inside.data().iter().all(|p| *p == [0.0; 4]));

    // Scaled space.transform preserves extrusion geometry consistently and expands extrude_box.
    let mut scaled = square_scene(80, 80, 20, 20, 60, 60);
    let mut scale_vals = default_values();
    scale_vals[0] = ParamValue::Number(16.0);
    scale_vals[2] = ParamValue::Number(45.0);
    scale_vals[5] = ParamValue::Number(100.0);
    scale_vals[6] = ParamValue::Number(100.0);
    let grown = extrude_box(Rect::new(10.0, 10.0, 30.0, 30.0), &scale_vals);
    assert!(grown.width() >= 20.0);
    let scaled_space = Space {
        transform: Affine::scale(2.0),
        bounds: Some(Rect::new(10.0, 10.0, 30.0, 30.0)),
        ..Space::default()
    };
    extrude(&mut scaled, &scale_vals, &scaled_space);
    assert!(ink_bbox(&scaled).is_some());
}

#[test]
fn non_rectangular_alpha_silhouette_extrudes_its_contour_not_its_bounding_box() {
    let (w, h) = (80_u16, 80_u16);
    let mut pixels = Pixels::transparent(w, h);
    for y in 0..h {
        for x in 0..w {
            let d = (x as i32 - 40).abs() + (y as i32 - 40).abs();
            if d <= 20 {
                let off = usize::from(y) * usize::from(w) + usize::from(x);
                pixels.data_mut()[off] = [0.2, 0.5, 0.9, 1.0];
            }
        }
    }
    let mut vals = default_values();
    vals[0] = ParamValue::Number(16.0);
    vals[1] = ParamValue::Number(-25.0);
    vals[2] = ParamValue::Number(25.0);
    vals[5] = ParamValue::Number(240.0);
    vals[6] = ParamValue::Number(240.0);
    vals[7] = ParamValue::Color(Color::rgba(0.9, 0.8, 1.0, 1.0));
    vals[18] = ParamValue::Choice(1); // side-mode: color

    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 80.0, 80.0)),
        ..Space::default()
    };
    extrude(&mut pixels, &vals, &space);

    // Corners of the ink bounding box ([20..60] x [20..60]) stay completely empty
    // rather than extruding as bounding-box walls, while sloped wall pixels exist near center-left.
    assert_eq!(pixels.get(21, 21)[3], 0.0);
    assert_eq!(pixels.get(59, 21)[3], 0.0);
    assert_eq!(pixels.get(21, 59)[3], 0.0);
    assert_eq!(pixels.get(59, 59)[3], 0.0);

    let wall_count = pixels
        .data()
        .iter()
        .filter(|p| p[3] > 0.5 && p[2] > 0.7 && p[0] > 0.7)
        .count();
    assert!(
        wall_count > 30,
        "expected sloped side wall pixels, got {wall_count}"
    );
}

/// A layer with no box of its own (text) meets the canvas it sits on
/// (D305): drawn 3 px across and 2 down on a grid that cuts its ink, its
/// solid moves with it, as the camera looks at the canvas, not at the ink
/// the grid left.
#[test]
fn a_layer_without_a_box_is_seen_from_its_canvas_not_its_cut_ink() {
    let (w, h) = (80_u16, 60_u16);
    let mut vals = default_values();
    vals[0] = ParamValue::Number(6.0); // depth
    vals[1] = ParamValue::Number(20.0); // rotate-x
    vals[2] = ParamValue::Number(-25.0); // rotate-y
    vals[18] = ParamValue::Choice(1); // side-mode: color
    let drawn = |dx: u16, dy: u16| {
        let mut pixels = square_scene(w, h, 30 + dx, 15 + dy, 95 + dx, 45 + dy);
        let space = Space {
            transform: Affine::translate((f64::from(dx), f64::from(dy))),
            bounds: None,
            frame: Some(Rect::new(0.0, 0.0, f64::from(w), f64::from(h))),
            ..Space::default()
        };
        extrude(&mut pixels, &vals, &space);
        pixels
    };
    let still = drawn(0, 0);
    let moved = drawn(3, 2);
    let mut most = 0.0_f32;
    for y in 8..50 {
        for x in 8..60 {
            let a = still.get(x, y);
            let b = moved.get(x + 3, y + 2);
            for (p, q) in a.iter().zip(b) {
                most = most.max((p - q).abs());
            }
        }
    }
    assert!(most <= 1.0 / 255.0, "moved by {most}");
}
