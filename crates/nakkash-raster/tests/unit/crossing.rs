//! Unit tests for `src/crossing.rs`: planes composited px by px, the
//! farthest first, ties in the group's order, smoothed where they meet.

use super::*;

const W: u16 = 8;
const H: u16 = 2;

/// A plane covering the whole grid in `colour`, opaque, its nearness
/// `n[0]·x + n[1]·y + n[2]`.
fn plane(colour: [f32; 3], nearness: [f64; 3]) -> Plane {
    let [r, g, b] = colour;
    Plane {
        pixels: Pixels::from_data(W, H, vec![[r, g, b, 1.0]; usize::from(W) * usize::from(H)]),
        opacity: 1.0,
        nearness: Nearness::Flat(nearness),
    }
}

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

fn at(p: &Pixels, x: usize) -> Pixel {
    p.data()[x]
}

#[test]
fn where_planes_cross_each_hides_the_other_on_its_own_side() {
    // Red comes nearer from left to right, blue holds: they meet at x = 4.
    let planes = [plane(RED, [0.1, 0.0, 0.1]), plane(BLUE, [0.0, 0.0, 0.5])];
    let out = composite(&planes, W, H);
    assert_eq!(at(&out, 1), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(at(&out, 6), [1.0, 0.0, 0.0, 1.0]);
    // The px the line runs along the edge of, x = 4, is red from 4 on; the
    // px before it is blue.
    assert_eq!(at(&out, 3), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(at(&out, 4), [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_px_the_meeting_line_runs_through_is_the_mean_of_its_points() {
    // They meet at x = 4.5, through the middle of px 4.
    let planes = [plane(RED, [0.1, 0.0, 0.05]), plane(BLUE, [0.0, 0.0, 0.5])];
    let out = composite(&planes, W, H);
    let [r, _, b, a] = at(&out, 4);
    assert_eq!(a, 1.0);
    assert!((r - 0.5).abs() < 1e-6 && (b - 0.5).abs() < 1e-6, "{r} {b}");
}

#[test]
fn planes_at_one_depth_keep_the_group_s_order() {
    // Within a millionth: one depth, so the later is laid over the earlier,
    // whichever is nearer by rounding.
    let near = 0.5;
    let planes = [
        plane(RED, [0.0, 0.0, near * (1.0 + 1e-8)]),
        plane(BLUE, [0.0, 0.0, near]),
    ];
    assert_eq!(at(&composite(&planes, W, H), 0), [0.0, 0.0, 1.0, 1.0]);
    // A ten-thousandth apart is two depths: the nearer shows.
    let planes = [
        plane(BLUE, [0.0, 0.0, near]),
        plane(RED, [0.0, 0.0, near * (1.0 - 1e-4)]),
    ];
    assert_eq!(at(&composite(&planes, W, H), 0), [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn a_plane_is_laid_at_its_opacity_and_a_clear_px_lets_the_one_behind_show() {
    let mut front = plane(RED, [0.0, 0.0, 1.0]);
    front.opacity = 0.5;
    front.pixels.data_mut()[2] = [0.0; 4];
    let planes = [plane(BLUE, [0.0, 0.0, 0.5]), front];
    let out = composite(&planes, W, H);
    assert_eq!(at(&out, 0), [0.5, 0.0, 0.5, 1.0]);
    assert_eq!(at(&out, 2), [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn nothing_drawn_is_clear() {
    let mut empty = plane(RED, [0.0, 0.0, 1.0]);
    empty.pixels = Pixels::transparent(W, H);
    assert_eq!(at(&composite(&[empty], W, H), 0), [0.0; 4]);
}
