//! Unit tests for `src/solid.rs`: where rays meet a solid, its walls'
//! normals, its bevel and its faces' order, against references worked out
//! by hand or by marching the ray in fine steps ([D161]).
//!
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use super::*;
use crate::list::PathDraw;
use crate::style::{Color, Paint};
use vello_cpu::kurbo::{Circle, Shape};

/// A camera at the origin looking along +Z with a zoom of 1000 onto a
/// 1000 × 1000 canvas, and a layer whose origin sits at `(x, y, z)` in its
/// space, unturned.
fn draw_at(x: f64, y: f64, z: f64, extrude: f64, bevel: f64, profile: usize) -> SolidDraw {
    SolidDraw {
        near: 0.0,
        from_camera: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [-x, -y, -z, 1.0],
        ],
        zoom: 1000.0,
        centre: [500.0, 500.0],
        from_parent: Affine::IDENTITY,
        back: Homography::IDENTITY,
        extrude,
        bevel,
        bevel_out: 0.0,
        bevel_back: 0.0,
        bevel_depth: bevel,
        profile,
        side: [0.0; 4],
        side_specular: [0.0; 4],
        side_shininess: 0.0,
    }
}

fn filled(path: BezPath) -> Node {
    Node::Path(PathDraw {
        path,
        paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

fn caster(draw: SolidDraw, shape: impl Shape) -> Caster {
    Caster::new(draw, &[filled(shape.to_path(0.01))], 0.01, Affine::IDENTITY).unwrap()
}

/// The first depth along the ray through canvas point `(x, y)` at which a
/// point is inside the solid, `inside` says, marched in steps of `step`.
fn marched(c: &Caster, x: f64, y: f64, step: f64, inside: impl Fn(Vec3) -> bool) -> Option<f64> {
    let (e, d) = c.ray(x, y);
    (0..200_000).map(|k| k as f64 * step).find(|&t| {
        let q = std::array::from_fn(|i| e[i] + t * d[i]);
        inside(q)
    })
}

#[test]
fn the_tables_are_in_step_with_the_scene_format() {
    let ours: Vec<&str> = PROFILES.iter().map(|p| p.name).collect();
    let format: Vec<&str> = nakkash_format::solid::bevel_shape_names().collect();
    assert_eq!(ours, format);
}

#[test]
fn a_cube_seen_off_its_axis_shows_its_front_and_the_wall_facing_the_camera() {
    // A 100 px cube whose front's left edge is 150 px right of the
    // camera's axis at depth 500: the front's edge lands at 500 + 1000 ·
    // 150 / 500 = 800, the back's at 500 + 1000 · 150 / 600 = 750, and
    // between them the left wall shows, facing the camera's side.
    let c = caster(
        draw_at(200.0, 0.0, 500.0, 100.0, 0.0, 0),
        Rect::new(-50.0, -50.0, 50.0, 50.0),
    );
    let front = c.cast(900.0, 500.0).unwrap();
    assert_eq!(front.face, Face::Front);
    assert!((front.depth - 500.0).abs() < 1e-9);
    let wall = c.cast(775.0, 500.0).unwrap();
    assert_eq!(wall.face, Face::Side);
    assert_eq!(wall.normal, [-1.0, 0.0, 0.0]);
    // x = 150 where 0.275 · t = 150.
    assert!((wall.depth - 150.0 / 0.275).abs() < 1e-6, "{wall:?}");
    assert!(c.cast(801.0, 500.0).unwrap().face == Face::Front);
    assert!(c.cast(749.0, 500.0).is_none());
    assert!(c.cast(1001.0, 500.0).is_none());
    // The right edge of the front, 1000 · 250 / 500 + 500 = 1000.
    assert!(c.cast(999.0, 500.0).is_some());
}

#[test]
fn a_camera_behind_sees_the_back_and_one_inside_sees_nothing() {
    let behind = caster(
        draw_at(0.0, 0.0, -600.0, 100.0, 0.0, 0),
        Rect::new(-50.0, -50.0, 50.0, 50.0),
    );
    // The layer's front is at depth -600, behind the camera; its back at
    // -500, also behind: the ray goes the other way.
    assert!(behind.cast(500.0, 500.0).is_none());
    let mut draw = draw_at(0.0, 0.0, 500.0, 100.0, 0.0, 0);
    // Turned half round about Y: its back faces the camera.
    draw.from_camera = [
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
        [0.0, 0.0, 600.0, 1.0],
    ];
    let back = caster(draw, Rect::new(-50.0, -50.0, 50.0, 50.0));
    let hit = back.cast(500.0, 500.0).unwrap();
    assert_eq!(hit.face, Face::Back);
    assert!((hit.depth - 500.0).abs() < 1e-9);
    let inside = caster(
        draw_at(0.0, 0.0, -10.0, 100.0, 0.0, 0),
        Rect::new(-50.0, -50.0, 50.0, 50.0),
    );
    assert!(inside.cast(500.0, 500.0).is_none());
}

#[test]
fn a_round_outline_gives_walls_with_the_circle_s_own_normal() {
    // A circle of radius 100 seen from its side: every wall px takes the
    // circle's normal where it is met, not a piece's.
    let c = caster(
        draw_at(300.0, 0.0, 600.0, 200.0, 0.0, 0),
        Circle::new((0.0, 0.0), 100.0),
    );
    let mut walls = 0;
    for k in 0..400 {
        let y = 400.0 + k as f64 * 0.5;
        let Some(hit) = c.cast(800.0, y) else {
            continue;
        };
        if hit.face != Face::Side {
            continue;
        }
        walls += 1;
        let [x, y, _] = hit.point;
        let r = x.hypot(y);
        assert!((r - 100.0).abs() < 0.05, "on the circle: {r}");
        let n = hit.normal;
        let error = (n[0] - x / r).hypot(n[1] - y / r);
        assert!(error < 2e-3, "normal off the circle's by {error}");
    }
    assert!(walls > 100, "{walls}");
}

#[test]
fn a_concave_outline_hides_its_inner_wall_as_a_marched_ray_finds() {
    // An L seen from up and to the left.
    let mut l = BezPath::new();
    l.move_to((0.0, 0.0));
    l.line_to((120.0, 0.0));
    l.line_to((120.0, 40.0));
    l.line_to((40.0, 40.0));
    l.line_to((40.0, 120.0));
    l.line_to((0.0, 120.0));
    l.close_path();
    let c = Caster::new(
        draw_at(-250.0, -250.0, 400.0, 80.0, 0.0, 0),
        &[filled(l)],
        0.01,
        Affine::IDENTITY,
    )
    .unwrap();
    let mut met = 0;
    for gy in 0..40 {
        for gx in 0..40 {
            // The L lands from -125 to 175 across and down.
            let (x, y) = (-160.0 + gx as f64 * 9.0, -160.0 + gy as f64 * 9.0);
            let reference = marched(&c, x, y, 0.01, |q| {
                (0.0..=80.0).contains(&q[2]) && c.walls.inside([q[0], q[1]])
            });
            let hit = c.cast(x, y).map(|h| h.depth);
            match (reference, hit) {
                (None, None) => {}
                (Some(r), Some(h)) => {
                    met += 1;
                    assert!((r - h).abs() < 0.05, "at {x},{y}: {r} marched, {h} cast");
                }
                _ => panic!("at {x},{y}: {reference:?} marched, {hit:?} cast"),
            }
        }
    }
    assert!(met > 300, "{met}");
}

#[test]
fn a_bevel_cuts_the_front_back_by_its_width_and_meets_it_where_a_march_does() {
    let square = Rect::new(-100.0, -100.0, 100.0, 100.0);
    for profile in 0..PROFILES.len() {
        let c = caster(draw_at(150.0, 0.0, 500.0, 60.0, 12.0, profile), square);
        // Head on, at 2 px in from the outline: within the bevel's width.
        let near_edge = 500.0 + 1000.0 * (150.0 - 98.0) / 500.0;
        let x = |inset: f64| 500.0 + 1000.0 * (150.0 - 100.0 + inset) / 500.0;
        assert_eq!(c.cast(x(2.0), 500.0).map(|h| h.face), Some(Face::Side));
        assert_eq!(c.cast(x(12.5), 500.0).map(|h| h.face), Some(Face::Front));
        assert!((x(2.0) - near_edge).abs() < 1e-9);
        let profile_inside = |q: Vec3| c.sdf(q).0 <= 0.0;
        let mut met = 0;
        for k in 0..60 {
            let px = x(-30.0) + k as f64 * 1.5;
            let reference = marched(&c, px, 520.0, 0.005, profile_inside);
            let hit = c.cast(px, 520.0).map(|h| h.depth);
            match (reference, hit) {
                (None, None) => {}
                (Some(r), Some(h)) => {
                    met += 1;
                    assert!(
                        (r - h).abs() < 0.05,
                        "{profile} at {px}: {r} marched, {h} cast"
                    );
                }
                _ => panic!("{profile} at {px}: {reference:?} marched, {hit:?} cast"),
            }
        }
        assert!(met > 20, "{met}");
    }
}

#[test]
fn a_round_bevel_turns_from_the_front_to_the_wall_without_a_crease() {
    let c = caster(
        draw_at(0.0, 0.0, 500.0, 60.0, 12.0, 0),
        Rect::new(-100.0, -100.0, 100.0, 100.0),
    );
    // Along the bevel's profile, from the front's inset to the wall.
    for k in 0..=12 {
        let angle = k as f64 / 12.0 * std::f64::consts::FRAC_PI_2;
        let (s, z) = (-12.0 + 12.0 * angle.sin(), 12.0 - 12.0 * angle.cos());
        let (d, n) = c.sdf([100.0 + s, 0.0, z]);
        assert!(d.abs() < 1e-9, "{d}");
        assert!((n[0] - angle.sin()).abs() < 1e-9 && (n[2] + angle.cos()).abs() < 1e-9);
    }
}

#[test]
fn an_outline_inside_another_bounds_nothing() {
    // A disc with a smaller disc drawn over it: one outline, no wall or
    // bevel round the inner one.
    let draws = [
        filled(Circle::new((0.0, 0.0), 100.0).to_path(0.01)),
        filled(Circle::new((0.0, 0.0), 40.0).to_path(0.01)),
    ];
    let c = Caster::new(
        draw_at(0.0, 0.0, 500.0, 30.0, 8.0, 0),
        &draws,
        0.01,
        Affine::IDENTITY,
    )
    .unwrap();
    // Head on at 41 px from the centre, just outside the inner disc.
    let hit = c.cast(500.0 + 1000.0 * 41.0 / 500.0, 500.0).unwrap();
    assert_eq!(hit.face, Face::Front);
    let (s, _) = c.walls.distance([41.0, 0.0]);
    assert!((s + 59.0).abs() < 0.01, "{s}");
}

#[test]
fn a_stroke_s_outline_is_its_band() {
    let ring = Node::Path(PathDraw {
        path: Circle::new((0.0, 0.0), 100.0).to_path(0.01),
        paint: Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        style: DrawStyle::Stroke(crate::style::StrokeStyle::new(20.0)),
    });
    let c = Caster::new(
        draw_at(0.0, 0.0, 500.0, 30.0, 0.0, 0),
        &[ring],
        0.01,
        Affine::IDENTITY,
    )
    .unwrap();
    let x = |r: f64| 500.0 + 1000.0 * r / 500.0;
    assert_eq!(c.cast(x(100.0), 500.0).map(|h| h.face), Some(Face::Front));
    // Head on through the hole, the inner wall is not seen.
    assert!(c.cast(x(50.0), 500.0).is_none());
    assert!(c.cast(x(111.0), 500.0).is_none());
}

#[test]
fn the_slices_of_a_solid_are_its_maps_at_even_depths() {
    let front = Homography::new([[1.0, 0.0, 10.0], [0.0, 1.0, 20.0], [0.0, 0.0, 1.0]]);
    let back = Homography::new([[1.0, 0.0, 30.0], [0.0, 1.0, 20.0], [0.0, 0.0, 2.0]]);
    let maps = slices(front, back);
    assert_eq!(maps[0], front);
    assert_eq!(maps[1], back);
    assert_eq!(maps[3].rows()[0][2], 20.0);
    assert_eq!(maps[3].rows()[2][2], 1.5);
}

/// A layer turned `degrees` about its Y axis with its origin at `(x, y,
/// z)` in the camera's space, as [`draw_at`] places an unturned one.
fn turned_at(x: f64, y: f64, z: f64, degrees: f64, extrude: f64) -> SolidDraw {
    tilted_at(x, y, z, degrees, 0.0, extrude)
}

/// As [`turned_at`], tilted `tilt` degrees about X first.
fn tilted_at(x: f64, y: f64, z: f64, degrees: f64, tilt: f64, extrude: f64) -> SolidDraw {
    let (s, c) = degrees.to_radians().sin_cos();
    let (ts, tc) = tilt.to_radians().sin_cos();
    // The layer's matrix is [R | t] with R a turn about Y after a tilt
    // about X; its inverse is [Rᵀ | −Rᵀ t].
    let ry = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
    let rx = [[1.0, 0.0, 0.0], [0.0, tc, -ts], [0.0, ts, tc]];
    let r: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| ry[i][k] * rx[k][j]).sum()));
    let t = [x, y, z];
    let back: Vec3 = std::array::from_fn(|i| -(0..3).map(|k| r[k][i] * t[k]).sum::<f64>());
    SolidDraw {
        from_camera: [
            [r[0][0], r[0][1], r[0][2], 0.0],
            [r[1][0], r[1][1], r[1][2], 0.0],
            [r[2][0], r[2][1], r[2][2], 0.0],
            [back[0], back[1], back[2], 1.0],
        ],
        ..draw_at(0.0, 0.0, 0.0, extrude, 0.0, 0)
    }
}

#[test]
fn no_ray_slips_between_the_front_and_a_wall() {
    let c = caster(
        turned_at(0.0, 0.0, 500.0, 35.0, 100.0),
        Rect::new(-50.0, -50.0, 50.0, 50.0),
    );
    let faces: Vec<Option<Face>> = (0..4000)
        .map(|k| c.cast(400.0 + k as f64 * 0.05, 500.0).map(|h| h.face))
        .collect();
    let first = faces.iter().position(Option::is_some).unwrap();
    let last = faces.iter().rposition(Option::is_some).unwrap();
    let missed: Vec<usize> = (first..=last).filter(|&k| faces[k].is_none()).collect();
    assert!(
        missed.is_empty(),
        "{} missed, first at {:?}",
        missed.len(),
        missed.first()
    );
    assert!(faces.contains(&Some(Face::Front)) && faces.contains(&Some(Face::Side)));
}

#[test]
fn no_ray_slips_past_a_corner_where_three_faces_meet() {
    let c = caster(
        tilted_at(0.0, 0.0, 500.0, -35.0, 25.0, 100.0),
        Rect::new(-50.0, -50.0, 50.0, 50.0),
    );
    let faces: Vec<Vec<bool>> = (0..400)
        .map(|j| {
            (0..400)
                .map(|i| {
                    c.cast(380.0 + i as f64 * 0.6, 380.0 + j as f64 * 0.6)
                        .is_some()
                })
                .collect()
        })
        .collect();
    let hit = |i: usize, j: usize| faces[j][i];
    for j in 1..399 {
        for i in 1..399 {
            let around = [hit(i - 1, j), hit(i + 1, j), hit(i, j - 1), hit(i, j + 1)];
            assert!(
                hit(i, j) || !around.iter().all(|&h| h),
                "a ray slips at {},{}",
                380.0 + i as f64 * 0.6,
                380.0 + j as f64 * 0.6
            );
        }
    }
}

/// A square solid 200 px wide and 60 deep, its walls 10 px outside it past a
/// flat bevel 20 deep, whose back edge is bevelled `back` deep.
fn widened(back: f64, near: f64) -> Caster {
    let draw = SolidDraw {
        bevel_out: 10.0,
        bevel_depth: 20.0,
        bevel_back: back,
        near,
        ..draw_at(0.0, 0.0, 500.0, 60.0, 0.0, 1)
    };
    caster(draw, Rect::new(-100.0, -100.0, 100.0, 100.0))
}

#[test]
fn a_bevel_outward_leaves_the_front_as_it_is_drawn() {
    let c = widened(0.0, 0.0);
    let x = |px: f64| 500.0 + 1000.0 * px / 500.0;
    assert_eq!(c.cast(x(99.0), 500.0).map(|h| h.face), Some(Face::Front));
    // Halfway out it is halfway down, 10 px, at 105 px from the middle.
    let hit = c.cast(500.0 + 1000.0 * 105.0 / 510.0, 500.0).unwrap();
    assert_eq!(hit.face, Face::Side);
    assert!((hit.point[2] - 10.0).abs() < 0.05, "{hit:?}");
    // Its slope: 20 px deep over 10 px out.
    let steep = 5.0_f64.sqrt();
    assert!((hit.normal[0] - 2.0 / steep).abs() < 1e-6, "{hit:?}");
    assert!((hit.normal[2] + 1.0 / steep).abs() < 1e-6, "{hit:?}");
}

#[test]
fn a_back_edge_is_bevelled_as_the_front_is() {
    let (sharp, cut) = (widened(0.0, 0.0), widened(20.0, 0.0));
    // The same on the walls, and as far in at the back as at the front.
    for q in [[109.0, 0.0, 30.0], [111.0, 0.0, 30.0], [104.0, 3.0, 6.0]] {
        assert_eq!(sharp.sdf(q), cut.sdf(q));
        let mirrored = [q[0], q[1], 60.0 - q[2]];
        let ((d, n), (e, m)) = (cut.sdf(q), cut.sdf(mirrored));
        assert!((d - e).abs() < 1e-9, "{d} {e}");
        assert!((n[2] + m[2]).abs() < 1e-9 && (n[0] - m[0]).abs() < 1e-9);
    }
    assert!(sharp.sdf([108.0, 0.0, 59.0]).0 < 0.0);
    assert!(cut.sdf([108.0, 0.0, 59.0]).0 > 0.0);
}

#[test]
fn a_ray_cut_within_a_solid_meets_its_inside() {
    // The camera's near side lies 30 px deep in it.
    let c = widened(20.0, 530.0);
    let wall = c.cast(500.0 + 1000.0 * 110.0 / 535.0, 500.0).unwrap();
    assert!(wall.within && (wall.point[0] - 110.0).abs() < 1e-6);
    assert!((wall.normal[0] - 1.0).abs() < 1e-9, "outward: {wall:?}");
    // Past 40 px its back narrows: 105 px from the middle at 50 px deep.
    let bevel = c.cast(500.0 + 1000.0 * 105.0 / 550.0, 500.0).unwrap();
    assert!(bevel.within && bevel.normal[2] > 0.0, "{bevel:?}");
    assert!((bevel.point[2] - 50.0).abs() < 0.1, "{bevel:?}");
    // Straight on it leaves by the back, which shows nothing from inside.
    assert!(c.cast(500.0, 500.0).is_none());
}

#[test]
fn an_inner_corner_moved_past_a_short_side_crosses_itself_inside() {
    // A notch from below whose top is 2 px wide, in a block.
    let mut path = BezPath::new();
    path.move_to((-100.0, 100.0));
    for at in [
        (-100.0, -100.0),
        (100.0, -100.0),
        (100.0, 100.0),
        (30.0, 100.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (-30.0, 100.0),
    ] {
        path.line_to(at);
    }
    path.close_path();
    let outline = Outline::of(outline(&[filled(path)], Affine::IDENTITY, 0.01), 0.01);
    let still = Lining::of(&outline, 0.01, 0.0);
    assert_eq!(still.pieces.len(), 8);
    assert!(still.pieces.iter().all(|e| {
        let n = lerp_normal(e, 0.5);
        let mid = [(e.a[0] + e.b[0]) / 2.0, (e.a[1] + e.b[1]) / 2.0];
        !outline.inside([mid[0] + n[0] * 0.1, mid[1] + n[1] * 0.1])
    }));
    let moved = Lining::of(&outline, 0.01, 10.0);
    // The sides of the notch move into it, each past the middle at its top.
    let top = moved.pieces.iter().find(|e| {
        let n = lerp_normal(e, 0.5);
        n[1] > 0.99 && (e.b[0] - e.a[0]).abs() < 50.0 && e.a[1] < 50.0
    });
    let top = top.expect("the top of the notch");
    assert!((top.a[1] - 10.0).abs() < 1e-9 && (top.b[1] - 10.0).abs() < 1e-9);
    let was = still.pieces.iter().find(|e| e.a[1] == 0.0 && e.b[1] == 0.0);
    let was = was.expect("the top as it was");
    let turned = (top.b[0] - top.a[0]) * (was.b[0] - was.a[0]);
    assert!(turned < 0.0, "{top:?} {was:?}");
    // The outside of the block stands 10 px out.
    assert!(
        moved
            .pieces
            .iter()
            .any(|e| e.a[0] == 110.0 && e.b[0] == 110.0)
    );
}

#[test]
fn a_side_that_runs_through_another_outline_bounds_what_is_past_it() {
    // An upright whose right side runs through a bar that lies over its
    // middle, as in letters of overlapping parts.
    let draws = [
        filled(Rect::new(-60.0, -100.0, -20.0, 100.0).to_path(0.01)),
        filled(Rect::new(-40.0, -30.0, 60.0, 30.0).to_path(0.01)),
    ];
    let c = Caster::new(
        draw_at(150.0, 0.0, 500.0, 60.0, 0.0, 0),
        &draws,
        0.01,
        Affine::IDENTITY,
    )
    .unwrap();
    let right: Vec<&Edge> = c
        .walls
        .boundary
        .iter()
        .filter(|e| e.a[0] == -20.0 && e.b[0] == -20.0)
        .collect();
    let mut lengths: Vec<f64> = right.iter().map(|e| (e.b[1] - e.a[1]).abs()).collect();
    lengths.sort_by(f64::total_cmp);
    assert_eq!(lengths.len(), 2, "{right:?}");
    assert!(
        lengths.iter().all(|l| (l - 70.0).abs() < 1e-9),
        "{lengths:?}"
    );
}
