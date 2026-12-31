//! Unit tests for `src/distort.rs`.

use vello_cpu::kurbo::{Affine, Rect};

use crate::effect::{Effect, Input};

use super::*;

use ParamValue::{Choice, Number, Point as At};

/// A 4 by 1 layer box drawn at the frame's origin, one colour per pixel.
fn stripes() -> (Pixels, Space) {
    let mut pixels = Pixels::transparent(8, 1);
    let colours = [
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [1.0; 4],
    ];
    pixels.data_mut()[..4].copy_from_slice(&colours);
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 4.0, 1.0)),
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    (pixels, space)
}

#[test]
fn wrap_wraps_the_content_around_its_box() {
    let (mut pixels, space) = stripes();
    // The middle (2, 0.5) moves to (3, 0.5): everything one pixel right.
    wrap(&mut pixels, &[At([3.0, 0.5]), Number(0.0)], &space);
    assert_eq!(pixels.get(0, 0), [1.0; 4]);
    assert_eq!(pixels.get(1, 0), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(pixels.get(3, 0), [0.0, 0.0, 1.0, 1.0]);
}

/// A 64 by 64 box at the frame's origin whose red is its pixel's column
/// over 64 and green its row over 64, so reading between pixels reads
/// the point exactly.
fn ramps() -> (Pixels, Space) {
    let mut pixels = Pixels::transparent(64, 64);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = ((i % 64) as f32, (i / 64) as f32);
        *p = [(x + 0.5) / 64.0, (y + 0.5) / 64.0, 0.0, 1.0];
    }
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    (pixels, space)
}

/// The point of the box `ramps` reads at pixel `x`, `y`.
fn read_at(pixels: &Pixels, x: i64, y: i64) -> [f32; 2] {
    let [r, g, ..] = pixels.get(x, y);
    [r * 64.0, g * 64.0]
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
}

#[test]
fn polar_coordinates_wraps_rows_into_rings_and_back() {
    // Rect to polar: the pixel straight left of the middle, 8 px away,
    // shows the point a quarter of the way across and twice 8 down, so
    // the bottom row rings the middle at half the box's height.
    let (mut pixels, space) = ramps();
    polar_coordinates(&mut pixels, &[Number(1.0), Choice(0)], &space);
    let left = read_at(&pixels, 23, 31);
    let r = 8.5f32.hypot(0.5);
    let quarter = (8.5f32).atan2(0.5) / std::f32::consts::TAU;
    assert!(near(left, [64.0 * quarter, 2.0 * r]), "{left:?}");
    // Just left of straight below: a little short of half way across.
    let below = read_at(&pixels, 31, 40);
    let r = 0.5f32.hypot(8.5);
    let short = 0.5 - 0.5f32.atan2(8.5) / std::f32::consts::TAU;
    assert!(near(below, [64.0 * short, 2.0 * r]), "{below:?}");
    // Polar to rect: the pixel at column x and row y shows the point at
    // angle x/64 of a turn and y/2 px from the middle.
    let (mut pixels, space) = ramps();
    polar_coordinates(&mut pixels, &[Number(1.0), Choice(1)], &space);
    let at = read_at(&pixels, 16, 20);
    let (angle, radius) = (std::f32::consts::TAU * 16.5 / 64.0, 20.5 / 2.0);
    assert!(
        near(
            at,
            [32.0 - radius * angle.sin(), 32.0 - radius * angle.cos()]
        ),
        "{at:?}"
    );
    // Halfway, a pixel reads halfway between itself and the converted point.
    let (mut pixels, space) = ramps();
    polar_coordinates(&mut pixels, &[Number(0.5), Choice(1)], &space);
    let half = read_at(&pixels, 16, 20);
    assert!(
        near(half, [(16.5 + at[0]) / 2.0, (20.5 + at[1]) / 2.0]),
        "{half:?}"
    );
    // At 0 nothing moves.
    let (mut pixels, space) = ramps();
    let before = pixels.clone();
    polar_coordinates(&mut pixels, &[Number(0.0), Choice(0)], &space);
    assert_eq!(pixels, before);
}

#[test]
fn mirror_reflects_one_side_of_the_line_onto_the_other() {
    let [red, green, blue, white] = [
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [1.0; 4],
    ];
    // Upright through the middle: the right half shows the left.
    let (mut pixels, space) = stripes();
    mirror(&mut pixels, &[At([2.0, 0.5]), Number(0.0)], &space);
    let row: Vec<_> = (0..6).map(|x| pixels.get(x, 0)).collect();
    assert_eq!(row, [red, green, green, red, [0.0; 4], [0.0; 4]]);
    // Turned half a turn, the left half shows the right.
    let (mut pixels, space) = stripes();
    mirror(&mut pixels, &[At([2.0, 0.5]), Number(180.0)], &space);
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
    for (x, expected) in [white, blue, blue, white].into_iter().enumerate() {
        assert!(near(pixels.get(x as i64, 0), expected), "{x}");
    }
    // A line off the middle: what reaches the box's edge is reflected,
    // and what the layer drew outside its box does not show.
    let (mut pixels, space) = stripes();
    pixels.data_mut()[5] = white;
    mirror(&mut pixels, &[At([3.0, 0.5]), Number(0.0)], &space);
    let row: Vec<_> = (0..6).map(|x| pixels.get(x, 0)).collect();
    assert_eq!(row, [red, green, blue, blue, [0.0; 4], [0.0; 4]]);
}

#[test]
fn a_turned_page_keeps_its_flat_side_and_squeezes_the_front_of_its_curl() {
    // Turning left (270°): the fold line is upright through x = 10, the
    // page left of it lies flat and the page right of it curls.
    let plan = page_turn_plan(&[At([10.0, 0.0]), Number(270.0), Number(4.0)], None).unwrap();
    let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
    for at in [[0.0, 3.0], [9.5, -2.0], [10.0, 7.0]] {
        assert!(near(plan.source(at).unwrap(), at), "{at:?}");
    }
    // Half the radius past the line shows the arc to it, r·asin ½ = r·π/6.
    let half = plan.source([12.0, 5.0]).unwrap();
    assert!(
        near(half, [10.0 + 4.0 * std::f32::consts::FRAC_PI_6, 5.0]),
        "{half:?}"
    );
    // At the radius the page shows a quarter turn round, r·π/2 past the
    // line; beyond it the page faces away and nothing of its front shows.
    let rim = plan.source([14.0, 0.0]).unwrap();
    assert!(
        near(rim, [10.0 + 4.0 * std::f32::consts::FRAC_PI_2, 0.0]),
        "{rim:?}"
    );
    assert_eq!(plan.source([14.01, 0.0]), None);
    // Past the line the page only gathers towards the rim: every point
    // shows one further along the page than the last.
    let along: Vec<f32> = (1..=40)
        .map(|i| plan.source([10.0 + i as f32 * 0.1, 0.0]).unwrap()[0])
        .collect();
    assert!(along.windows(2).all(|w| w[1] > w[0]));
    // With no radius the curling side is gone.
    let flat = page_turn_plan(&[At([10.0, 0.0]), Number(270.0), Number(0.0)], None).unwrap();
    assert_eq!(flat.source([10.5, 0.0]), None);
    assert_eq!(flat.source([9.5, 0.0]), Some([9.5, 0.0]));

    // Corner controls pull the chosen corner towards `position`, with the fold
    // line bisecting the corner and `position`.
    let corner_plan = page_turn_plan(
        &[At([60.0, 60.0]), Number(0.0), Number(10.0), Choice(4)],
        Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
    )
    .unwrap();
    assert!(near(corner_plan.position, [80.0, 80.0]), "{corner_plan:?}");
    assert!(corner_plan.source([10.0, 10.0]).is_some());
    assert_eq!(corner_plan.source([99.0, 99.0]), None);
}

#[test]
fn a_page_turned_upwards_draws_its_top_and_the_front_of_its_curl() {
    // Turning up (0°) about a line across the second row of a 1 px wide
    // column: the first row lies flat, the second curls with a radius of
    // 1 px, and the third and fourth face away.
    let mut pixels = Pixels::transparent(1, 4);
    let colours = [
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [1.0; 4],
    ];
    pixels.data_mut().copy_from_slice(&colours);
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 1.0, 4.0)),
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    page_turn(
        &mut pixels,
        &[At([0.5, 1.0]), Number(0.0), Number(1.0)],
        &space,
    );
    assert_eq!(pixels.get(0, 0), colours[0]);
    // The second row's middle, half a radius past the line, shows the
    // page π/6 past it, a little into the third row, read between them.
    let into = std::f32::consts::FRAC_PI_6 - 0.5;
    let second = pixels.get(0, 1);
    let mixed = [0.0, 1.0 - into, into, 1.0];
    assert!(
        second.iter().zip(mixed).all(|(a, b)| (a - b).abs() < 1e-4),
        "{second:?}"
    );
    assert_eq!(pixels.get(0, 2), [0.0; 4]);
    assert_eq!(pixels.get(0, 3), [0.0; 4]);
}

#[test]
fn spherize_source_share_keeps_the_middle_and_the_rim_and_swells_between() {
    assert_eq!(Spherize::source_share(0.0), 0.0);
    assert!((Spherize::source_share(1.0) - 1.0).abs() < 1e-6);
    // Half way out shows the layer a third of the way out: asin ½ is π/6.
    assert!((Spherize::source_share(0.5) - 1.0 / 3.0).abs() < 1e-6);
    // Near the middle the layer is drawn π/2 times as large.
    let small = 1e-3;
    assert!((small / Spherize::source_share(small) - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
    // It rises all the way, so no ring of the layer shows twice.
    let shares: Vec<f32> = (0..=100)
        .map(|i| Spherize::source_share(i as f32 / 100.0))
        .collect();
    assert!(shares.windows(2).all(|w| w[1] > w[0]));
    // Beyond the ends it holds at them.
    assert_eq!(Spherize::source_share(-0.5), 0.0);
    assert!((Spherize::source_share(2.0) - 1.0).abs() < 1e-6);
}

#[test]
fn spherize_reads_each_point_along_its_ray_nearer_the_centre() {
    let plan = Spherize {
        center: [32.0, 32.0],
        radius: 20.0,
    };
    // Outside the disc, and at the centre, a point shows itself.
    assert_eq!(plan.source([60.0, 32.0]), [60.0, 32.0]);
    assert_eq!(plan.source([32.0, 52.0]), [32.0, 52.0]);
    assert_eq!(plan.source([32.0, 32.0]), [32.0, 32.0]);
    // 10 px right, half the radius: a third of the radius right.
    let [x, y] = plan.source([42.0, 32.0]);
    assert!((x - (32.0 + 20.0 / 3.0)).abs() < 1e-4 && (y - 32.0).abs() < 1e-6);
    // Up and left by 6 and 8, half the radius along that ray.
    let [x, y] = plan.source([26.0, 24.0]);
    assert!((x - (32.0 - 6.0 * 2.0 / 3.0)).abs() < 1e-4, "{x}");
    assert!((y - (32.0 - 8.0 * 2.0 / 3.0)).abs() < 1e-4, "{y}");
    // No radius, no sphere.
    let flat = Spherize {
        radius: 0.0,
        ..plan
    };
    assert_eq!(flat.source([40.0, 30.0]), [40.0, 30.0]);
}

#[test]
fn spherize_draws_the_disc_from_its_sources_and_leaves_the_rest() {
    let (mut pixels, space) = ramps();
    let before = pixels.clone();
    spherize(&mut pixels, &[Number(20.0), At([32.0, 32.0])], &space);
    // Pixel (41, 31) has its centre at (41.5, 31.5): its offset from the
    // centre, (9.5, -0.5), is drawn from the source along the same ray.
    let plan = Spherize {
        center: [32.0, 32.0],
        radius: 20.0,
    };
    assert!(near(read_at(&pixels, 41, 31), plan.source([41.5, 31.5])));
    assert!(near(read_at(&pixels, 28, 37), plan.source([28.5, 37.5])));
    // Outside the disc nothing moves.
    for (x, y) in [(5, 5), (60, 32), (32, 55), (0, 63)] {
        assert!(
            near(read_at(&pixels, x, y), read_at(&before, x, y)),
            "{x} {y}"
        );
    }
    // At no radius the layer is left as it is, pixel for pixel.
    let (mut flat, space) = ramps();
    spherize(&mut flat, &[Number(0.0), At([32.0, 32.0])], &space);
    assert_eq!(flat.data(), before.data());
}

#[test]
fn spherize_plan_reads_its_values() {
    assert_eq!(
        spherize_plan(&[Number(270.0), At([12.0, -4.0])]),
        Spherize {
            center: [12.0, -4.0],
            radius: 270.0,
        }
    );
}

#[test]
fn repeat_tile_repeats_flips_or_bricks_the_box_around_it() {
    let [red, green, blue, white] = [
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [1.0; 4],
    ];
    // A 4 by 1 box at x 4 to 8 of a 12 by 3 frame, one colour per pixel.
    let drawn = || {
        let mut pixels = Pixels::transparent(12, 3);
        pixels.data_mut()[4..8].copy_from_slice(&[red, green, blue, white]);
        let space = Space {
            transform: Affine::IDENTITY,
            bounds: Some(Rect::new(4.0, 0.0, 8.0, 1.0)),
            frame: None,
            input: None,
            time: 0.0,
            sound: None,
            outline: None,
            totals: Vec::new(),
            original: None,
        };
        (pixels, space)
    };
    let tiled = |tiling: u8| {
        let (mut pixels, space) = drawn();
        let values = [
            Number(4.0),
            Number(4.0),
            Number(1.0),
            Number(0.0),
            Choice(tiling),
        ];
        repeat_tile(&mut pixels, &values, &space);
        let row = |y| (0..12).map(|x| pixels.get(x, y)).collect::<Vec<_>>();
        (row(0), row(1), row(2))
    };
    let (top, below, beyond) = tiled(0);
    assert_eq!(top, [red, green, blue, white].repeat(3));
    assert_eq!(below, top);
    // Nothing past how far the tiles reach.
    assert_eq!(beyond, [[0.0; 4]; 12]);
    // Unfolded, the columns either side of the box flip across.
    let (top, ..) = tiled(1);
    let flipped = [white, blue, green, red];
    assert_eq!(top, [flipped, [red, green, blue, white], flipped].concat());
    // Bricked, the row below shifts by half a tile.
    let (top, below, _) = tiled(2);
    assert_eq!(top, [red, green, blue, white].repeat(3));
    assert_eq!(below, [blue, white, red, green].repeat(3));
    // With none, the box alone.
    let (top, below, _) = tiled(3);
    let empty = [[0.0; 4]; 4];
    assert_eq!(top, [empty, [red, green, blue, white], empty].concat());
    assert_eq!(below, [[0.0; 4]; 12]);
}

#[test]
fn motion_tile_repeats_the_box_beyond_itself() {
    let (mut pixels, space) = stripes();
    let values = [
        At([2.0, 0.5]),
        Number(1.0),
        Number(1.0),
        Number(2.0),
        Number(1.0),
        Number(0.0),
        Choice(0),
        Choice(0),
    ];
    motion_tile(&mut pixels, &values, &space);
    // Twice as wide about the middle: from -2 to 6, the box repeated.
    assert_eq!(pixels.get(4, 0), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(pixels.get(5, 0), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(pixels.get(6, 0), [0.0; 4]);
    let (mut mirrored, space) = stripes();
    let mut values = values;
    values[6] = Choice(1);
    motion_tile(&mut mirrored, &values, &space);
    // The next tile flips: white first.
    assert_eq!(mirrored.get(4, 0), [1.0; 4]);
}

#[test]
fn turbulent_displacement_moves_pixels_but_keeps_pinned_edges() {
    let mut pixels = Pixels::transparent(64, 64);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let v = (i % 64) as f32 / 63.0;
        *p = [v, v, v, 1.0];
    }
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    let before = pixels.clone();
    let values = [
        Number(50.0),
        Number(16.0),
        At([0.0, 0.0]),
        Number(2.0),
        Number(0.0),
        Number(0.0),
        Choice(0),
        Choice(0),
    ];
    turbulent_displace(&mut pixels, &values, &space);
    assert_ne!(pixels, before);
    // At the edges the displacement fades to nearly nothing: half a pixel
    // in, it is 1/32 of what it is a cell in.
    let (edge, was) = (pixels.get(0, 31), before.get(0, 31));
    assert!(
        edge.iter().zip(&was).all(|(a, b)| (a - b).abs() < 0.05),
        "{edge:?}"
    );
    let none = [
        Number(0.0),
        Number(16.0),
        At([0.0, 0.0]),
        Number(2.0),
        Number(0.0),
        Number(0.0),
        Choice(0),
        Choice(3),
    ];
    let mut still = before.clone();
    turbulent_displace(&mut still, &none, &space);
    assert!(
        still
            .data()
            .iter()
            .zip(before.data())
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-5)
    );
}

/// `displacement-map` with mid grey at rest and no zoom.
fn displaced(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let none = ParamValue::Point([0.0, 0.0]);
    let rest = [Number(0.5), Number(0.5), Number(0.0), none];
    let values = [&values[..2], &rest, &values[2..], &[Choice(0)]].concat();
    displacement_map(pixels, &values, space);
}

/// The stripes under a map of one level all over, half as strong as it is
/// clear, that moves by its red, with the other values from `more`.
fn under(level: [f32; 4], most: f32, more: [ParamValue; 5]) -> Pixels {
    let (mut pixels, mut space) = stripes();
    let mut map = Pixels::transparent(8, 1);
    map.data_mut().fill(level);
    space.input = Some(Input::new(map, Some(Rect::new(0.0, 0.0, 4.0, 1.0))));
    let most = [Number(most), Number(0.0)];
    let values = [&most, &more[..4], &[Choice(0); 4], &more[4..]].concat();
    displacement_map(&mut pixels, &values, &space);
    pixels
}

#[test]
fn a_level_at_rest_moves_nothing_and_a_clear_map_is_at_it() {
    let still = |rest: f32| {
        let none = ParamValue::Point([0.0, 0.0]);
        [Number(rest), Number(0.5), Number(0.0), none, Choice(0)]
    };
    let (plain, _) = stripes();
    assert_eq!(under([0.0, 0.0, 0.0, 1.0], 2.0, still(0.0)), plain);
    assert_eq!(under([0.0; 4], 2.0, still(0.0)), plain);
    // Twice the most for each 1 away from it: red moves 1 px of 0.5.
    let moved = under([1.0, 0.0, 0.0, 1.0], 0.5, still(0.0));
    assert_eq!(moved.get(0, 0), plain.get(1, 0));
    // A map half clear moves half as far as it would.
    let half = under([0.5, 0.0, 0.0, 0.5], 1.0, still(0.0));
    assert_eq!(half.get(0, 0), plain.get(1, 0));
}

#[test]
fn a_zoom_reads_nearer_to_its_centre_as_the_map_is_light() {
    let zoom = |share: f32| {
        let end = ParamValue::Point([3.5, 0.5]);
        [Number(0.5), Number(0.5), Number(share), end, Choice(0)]
    };
    let (plain, _) = stripes();
    // The first px is 3 px from the centre: a third nearer is the second.
    let near = under([1.0; 4], 0.0, zoom(1.0 / 3.0));
    let [r, g, b, _] = near.get(0, 0);
    let [wr, wg, wb, _] = plain.get(1, 0);
    assert!((r - wr).abs() + (g - wg).abs() + (b - wb).abs() < 1e-5);
    assert_eq!(near.get(3, 0), plain.get(3, 0));
    assert_eq!(under([0.0, 0.0, 0.0, 1.0], 0.0, zoom(1.0)), plain);
}

#[test]
fn a_displacement_map_moves_pixels_by_its_levels() {
    let (mut pixels, mut space) = stripes();
    // A map all red: the most to the right. Green at 0.5: nothing down.
    let mut map = Pixels::transparent(8, 1);
    map.data_mut().fill([1.0, 0.5, 0.0, 1.0]);
    space.input = Some(Input::new(map, Some(Rect::new(0.0, 0.0, 4.0, 1.0))));
    let values = [
        Number(1.0),
        Number(1.0),
        Choice(0),
        Choice(0),
        Choice(0),
        Choice(1),
    ];
    displaced(&mut pixels, &values, &space);
    // Each pixel reads the one to its right; with `wrap`, the last the first.
    assert_eq!(pixels.get(0, 0), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(pixels.get(2, 0), [1.0; 4]);
    assert_eq!(pixels.get(3, 0), [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn past_the_box_a_map_may_read_its_edge() {
    let (mut pixels, space) = stripes();
    let before = pixels.clone();
    let values = [
        Number(6.0),
        Number(0.0),
        Choice(8),
        Choice(0),
        Choice(0),
        Choice(2),
    ];
    displaced(&mut pixels, &values, &space);
    // All of the box reads 6 px to the right of it, where its last px is.
    for x in 0..4 {
        assert_eq!(pixels.get(x, 0), before.get(3, 0), "{x}");
    }
}

#[test]
fn a_map_centred_on_a_wider_layer_moves_only_what_it_reaches() {
    let (mut pixels, mut space) = stripes();
    // A map 2 px wide, all red, centred on the 4 px layer: it reaches
    // x 1 to 3. As m820's wide noise on its tall glitch layers, the
    // reference moves nothing outside it, where the map has no colour.
    let mut map = Pixels::transparent(8, 1);
    map.data_mut()[..2].fill([1.0, 0.5, 0.0, 1.0]);
    space.input = Some(Input::new(map, Some(Rect::new(0.0, 0.0, 2.0, 1.0))));
    let values = [
        Number(1.0),
        Number(1.0),
        Choice(0),
        Choice(0),
        Choice(0),
        Choice(0),
    ];
    displaced(&mut pixels, &values, &space);
    // Inside, each pixel reads the one to its right; outside, each keeps
    // its own, where reading the map's clear black moved them 1 px left.
    assert_eq!(pixels.get(0, 0), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(pixels.get(1, 0), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(pixels.get(2, 0), [1.0; 4]);
    assert_eq!(pixels.get(3, 0), [1.0; 4]);
}

#[test]
fn a_map_laid_on_the_canvas_still_wraps_round_the_layers_own_box() {
    // The layer's box is the left half of an 8 px canvas; the map, 2 px
    // wide, lies centred on the canvas, so it reaches x 3 to 5, and there
    // every pixel is read from 2 px further on.
    let mut drawn = Pixels::transparent(8, 1);
    for (x, pixel) in drawn.data_mut().iter_mut().enumerate() {
        *pixel = [x as f32 / 8.0, 0.0, 0.0, 1.0];
    }
    let mut map = Pixels::transparent(8, 1);
    map.data_mut().fill([1.0, 0.5, 0.0, 1.0]);
    let values = [
        Number(2.0),
        Number(0.0),
        Choice(0),
        Choice(1),
        Choice(0),
        Choice(1),
    ];
    let read = |on| {
        let (_, mut space) = stripes();
        space.transform = Affine::IDENTITY;
        space.bounds = Some(Rect::new(0.0, 0.0, 4.0, 1.0));
        space.input = Some(Input {
            drawn: crate::effect::Drawing::Cpu(map.clone()),
            bounds: Some(Rect::new(0.0, 0.0, 2.0, 1.0)),
            origin: [0.0, 0.0],
            on,
        });
        let mut pixels = drawn.clone();
        displaced(&mut pixels, &values, &space);
        [0, 1, 2, 3].map(|x| (pixels.data()[x][0] * 8.0).round() as u32)
    };
    // On the layer's own middle it reaches x 1 to 3.
    assert_eq!(read(None), [0, 3, 0, 3]);
    // On the canvas's, x 3 alone, and 5 wraps round the box to 1.
    let canvas = Rect::new(0.0, 0.0, 8.0, 1.0);
    assert_eq!(read(Some(canvas)), [0, 1, 2, 1]);
}

#[test]
fn a_shifted_oversized_map_samples_past_the_frame_edge_using_origin() {
    let (mut pixels, mut space) = stripes();
    // Layer shifted right by +6 px on an 8 px canvas, reading an 8 px wide map
    // whose unclipped buffer starts at grid x = 6 (origin = [6, 0]).
    let mut map = Pixels::transparent(8, 1);
    map.data_mut().fill([1.0, 0.5, 0.0, 1.0]);
    space.transform = Affine::translate((6.0, 0.0));
    space.bounds = Some(Rect::new(0.0, 0.0, 4.0, 1.0));
    space.input = Some(Input {
        drawn: crate::effect::Drawing::Cpu(map),
        bounds: Some(Rect::new(0.0, 0.0, 8.0, 1.0)),
        origin: [6.0, 0.0],
        on: None,
    });
    // Put a stripe pattern at grid x = 6..8 (layer x = 0..2).
    pixels.data_mut().fill([0.0; 4]);
    pixels.data_mut()[6] = [1.0, 0.0, 0.0, 1.0];
    pixels.data_mut()[7] = [0.0, 1.0, 0.0, 1.0];
    let values = [
        Number(1.0),
        Number(1.0),
        Choice(0),
        Choice(0),
        Choice(0),
        Choice(0),
    ];
    displaced(&mut pixels, &values, &space);
    // Grid x = 6 maps to layer x = 0 -> map x = 2 -> grid x = 8 - origin 6 = 2 (in-bounds red -> reads x = 7 green).
    assert_eq!(pixels.get(6, 0), [0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn a_map_reaches_its_centred_box_the_stretched_layer_or_everywhere_tiled() {
    let layer = Rect::new(0.0, 0.0, 1080.0, 1920.0);
    let map = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    assert_eq!(
        Lay::Center.reach(layer, map),
        Some(Rect::new(-420.0, 420.0, 1500.0, 1500.0))
    );
    assert_eq!(Lay::Stretch.reach(layer, map), Some(layer));
    assert_eq!(Lay::Tile.reach(layer, map), None);
    // An empty map tiles nothing: it lies, and reaches, as a centred one.
    let empty = Rect::new(10.0, 10.0, 10.0, 30.0);
    assert_eq!(
        Lay::Tile.reach(layer, empty),
        Some(Rect::new(540.0, 950.0, 540.0, 970.0))
    );
}

#[test]
fn a_tiled_displacement_map_starts_at_the_top_left_corner() {
    let target = Rect::new(0.0, 0.0, 4.0, 2.0);
    let map_box = Rect::new(0.0, 0.0, 2.0, 1.0);
    assert_eq!(Lay::Tile.point(target, map_box, [0.5, 0.5]), [0.5, 0.5]);
    assert_eq!(Lay::Tile.point(target, map_box, [1.5, 0.5]), [1.5, 0.5]);
    assert_eq!(Lay::Tile.point(target, map_box, [2.5, 1.5]), [0.5, 0.5]);
    let shifted_map = Rect::new(1.0, 2.0, 3.0, 3.0);
    assert_eq!(Lay::Tile.point(target, shifted_map, [0.5, 0.5]), [1.5, 2.5]);

    // Four distinct columns across two rows; centered tiling on 4 vs 2 would
    // swap columns 0/1 with 1/0 on every pixel.
    let mut pixels = Pixels::transparent(4, 2);
    for y in 0..2 {
        for x in 0..4 {
            pixels.data_mut()[y * 4 + x] = [x as f32 / 4.0, 0.0, 0.0, 1.0];
        }
    }
    // Map column 0 pushes +1 px, column 1 pushes -1 px.
    let mut map = Pixels::transparent(2, 1);
    map.data_mut()[0] = [1.0, 0.5, 0.0, 1.0];
    map.data_mut()[1] = [0.0, 0.5, 0.0, 1.0];
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(target),
        frame: None,
        input: Some(Input::new(map, Some(map_box))),
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    let values = [
        Number(1.0),
        Number(0.0),
        Number(0.5),
        Number(0.5),
        Number(0.0),
        ParamValue::Point([0.0, 0.0]),
        Choice(0),
        Choice(1),
        Choice(2),
        Choice(1),
        Choice(0),
    ];
    displacement_map(&mut pixels, &values, &space);
    for y in 0..2 {
        let row: [u32; 4] =
            std::array::from_fn(|x| (pixels.data()[y * 4 + x][0] * 4.0).round() as u32);
        // x=0 (+1)->1, x=1 (-1)->0, x=2 (+1)->3, x=3 (-1)->2
        assert_eq!(row, [1, 0, 3, 2], "row {y}");
    }
}

#[test]
fn a_tiled_displacement_map_on_a_canvas_starts_at_the_canvas_origin() {
    let mut pixels = Pixels::transparent(8, 4);
    for y in 0..4 {
        for x in 0..8 {
            pixels.data_mut()[y * 8 + x] = [x as f32 / 8.0, 0.0, 0.0, 1.0];
        }
    }
    // Only (0, 0) pushes +2 px; every other map pixel leaves x unchanged.
    let mut map = Pixels::transparent(3, 2);
    map.data_mut().fill([0.5, 0.5, 0.0, 1.0]);
    map.data_mut()[0] = [1.0, 0.5, 0.0, 1.0];
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 8.0, 4.0)),
        frame: None,
        input: Some(Input {
            drawn: crate::effect::Drawing::Cpu(map),
            bounds: Some(Rect::new(0.0, 0.0, 3.0, 2.0)),
            origin: [0.0, 0.0],
            on: Some(Rect::new(2.0, -1.0, 6.0, 5.0)),
        }),
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    let values = [
        Number(2.0),
        Number(0.0),
        Number(0.5),
        Number(0.5),
        Number(0.0),
        ParamValue::Point([0.0, 0.0]),
        Choice(0),
        Choice(1),
        Choice(2),
        Choice(1),
        Choice(0),
    ];
    displacement_map(&mut pixels, &values, &space);
    let row = |y: usize| -> [u32; 8] {
        std::array::from_fn(|x| (pixels.data()[y * 8 + x][0] * 8.0).round() as u32)
    };
    // y=0,2 have (y - (-1)) % 2 == 1 -> unchanged.
    // y=1,3 have (y - (-1)) % 2 == 0 -> map x=0 hits layer x = 2 + 3k (2 and 5).
    assert_eq!(row(0), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(row(1), [0, 1, 4, 3, 4, 7, 6, 7]);
    assert_eq!(row(2), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(row(3), [0, 1, 4, 3, 4, 7, 6, 7]);
}

/// The values of a lens of `degrees` about `center`, removing the lens
/// or adding it, over a `field` (0 width, 1 height, 2 diagonal), growing
/// as `grow` says (0 off, 1 twice, 2 four times).
fn lens(degrees: f32, center: [f32; 2], remove: bool, field: u8, grow: u8) -> [ParamValue; 5] {
    [
        Number(degrees),
        At(center),
        Choice(u8::from(remove)),
        Choice(field),
        Choice(grow),
    ]
}

#[test]
fn a_lens_of_no_field_bends_nothing() {
    let (mut pixels, space) = ramps();
    let before = pixels.clone();
    lens_distortion(&mut pixels, &lens(0.0, [32.0, 32.0], true, 0, 0), &space);
    assert_eq!(pixels, before);
}

#[test]
fn removing_a_lens_reads_each_point_nearer_its_axis() {
    // A 90° field across the 64 px width puts the focal length at 32 px:
    // the point 32 px out on the axis's row reads the point 32/√2 out.
    let (mut pixels, space) = ramps();
    lens_distortion(&mut pixels, &lens(90.0, [32.0, 32.5], true, 0, 0), &space);
    let focal = 32.0f32;
    for x in [40, 50, 63] {
        let r = x as f32 + 0.5 - 32.0;
        let expected = 32.0 + r / (1.0 + (r / focal).powi(2)).sqrt();
        let read = read_at(&pixels, x, 32);
        assert!(near(read, [expected, 32.5]), "{x}: {read:?} {expected}");
    }
    // The axis itself stays put.
    assert!(near(read_at(&pixels, 31, 32), [31.5, 32.5]));
}

#[test]
fn adding_a_lens_reads_each_point_farther_out_and_nothing_past_its_focal_length() {
    // A 90° field across the 64 px box's diagonal: the focal length is
    // half the diagonal, 32√2 px, over tan 45°.
    let (mut pixels, space) = ramps();
    lens_distortion(&mut pixels, &lens(90.0, [0.0, 0.0], false, 2, 0), &space);
    let focal = 64.0f32.hypot(64.0) / 2.0;
    let at = [10.5f32, 20.5];
    let r = at[0].hypot(at[1]);
    let k = 1.0 / (1.0 - (r / focal).powi(2)).sqrt();
    assert!(near(read_at(&pixels, 10, 20), [at[0] * k, at[1] * k]));
    // The far corner lies past the focal length, and points just inside it
    // read beyond the box: both clear.
    assert_eq!(pixels.get(63, 63), [0.0; 4]);
    assert_eq!(pixels.get(40, 0), [0.0; 4]);
}

#[test]
fn a_lens_grows_the_box_only_as_far_as_its_cap() {
    let bounds = Rect::new(0.0, 0.0, 64.0, 32.0);
    // Off, or adding a lens about the middle, keeps the box.
    assert_eq!(
        lens_box(bounds, &lens(120.0, [32.0, 16.0], true, 0, 0)),
        bounds
    );
    assert_eq!(
        lens_box(bounds, &lens(120.0, [32.0, 16.0], false, 0, 1)),
        bounds
    );
    // Removing a lens whose field reaches the corners' right angle grows
    // the box to its cap: twice its size about its middle.
    let capped = lens_box(bounds, &lens(120.0, [32.0, 16.0], true, 0, 1));
    let cap = Rect::new(-32.0, -16.0, 96.0, 48.0);
    assert!(
        (capped.x0 - cap.x0).abs() < 1e-9
            && (capped.y0 - cap.y0).abs() < 1e-9
            && (capped.x1 - cap.x1).abs() < 1e-9
            && (capped.y1 - cap.y1).abs() < 1e-9,
        "{capped:?}"
    );
    // A narrow one grows it to where its corners go, under the cap.
    let grown = lens_box(bounds, &lens(40.0, [32.0, 16.0], true, 0, 2));
    let focal = 32.0 / 20f64.to_radians().tan();
    let r = 32f64.hypot(16.0);
    let k = 1.0 / (1.0 - (r / focal).powi(2)).sqrt();
    assert!((grown.x1 - (32.0 + 32.0 * k)).abs() < 1e-9, "{grown:?}");
    assert!((grown.y0 - (16.0 - 16.0 * k)).abs() < 1e-9, "{grown:?}");
}

#[test]
fn a_grown_lens_draws_in_the_grown_box() {
    // A 32 px box in a 64 px grid: removing a wide lens draws past the box.
    let (mut pixels, mut space) = ramps();
    space.bounds = Some(Rect::new(16.0, 16.0, 48.0, 48.0));
    let values = lens(120.0, [32.0, 32.0], true, 0, 1);
    let mut kept = pixels.clone();
    lens_distortion(&mut pixels, &values, &space);
    assert_ne!(pixels.get(8, 32), [0.0; 4]);
    lens_distortion(&mut kept, &lens(120.0, [32.0, 32.0], true, 0, 0), &space);
    assert_eq!(kept.get(8, 32), [0.0; 4]);
}

/// A 96 by 96 grid with a 64 px box from (16, 16), whose red is the
/// layer point's x over 96 and green its y over 96, clear around it.
fn framed() -> (Pixels, Space) {
    let mut pixels = Pixels::transparent(96, 96);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = ((i % 96) as f32 + 0.5, (i / 96) as f32 + 0.5);
        if (16.0..80.0).contains(&x) && (16.0..80.0).contains(&y) {
            *p = [x / 96.0, y / 96.0, 0.0, 1.0];
        }
    }
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(16.0, 16.0, 80.0, 80.0)),
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    (pixels, space)
}

/// The layer point `framed` shows at pixel `x`, `y`.
fn framed_at(pixels: &Pixels, x: i64, y: i64) -> [f32; 2] {
    let [r, g, ..] = pixels.get(x, y);
    [r * 96.0, g * 96.0]
}

/// The values of a warp moving each of its twelve points by `moves`.
fn warp(moves: [[f32; 2]; 12]) -> [ParamValue; 12] {
    moves.map(At)
}

#[test]
fn a_warp_at_rest_keeps_the_layer() {
    let (mut pixels, space) = framed();
    let before = pixels.clone();
    bezier_warp(&mut pixels, &warp([[0.0; 2]; 12]), &space);
    for (after, before) in pixels.data().iter().zip(before.data()) {
        assert!(
            after.iter().zip(before).all(|(a, b)| (a - b).abs() < 1e-4),
            "{after:?} {before:?}"
        );
    }
}

#[test]
fn a_warp_moving_every_point_alike_moves_the_layer() {
    let (mut pixels, space) = framed();
    bezier_warp(&mut pixels, &warp([[8.0, 4.0]; 12]), &space);
    assert!(near(framed_at(&pixels, 40, 40), [32.5, 36.5]));
    assert_eq!(pixels.get(18, 40), [0.0; 4]);
}

#[test]
fn a_warp_bends_a_side_through_its_handles() {
    // Both handles of the top side 12 px up: its middle rises 9 px, to
    // y 7, and the box's top row shows there.
    let (mut pixels, space) = framed();
    let mut moves = [[0.0; 2]; 12];
    moves[1] = [0.0, -12.0];
    moves[2] = [0.0, -12.0];
    bezier_warp(&mut pixels, &warp(moves), &space);
    let [r, g, _, a] = pixels.get(47, 7);
    assert!(a > 0.99, "{a}");
    assert!((r / a * 96.0 - 47.5).abs() < 0.05 && (g / a * 96.0 - 16.5).abs() < 0.05);
    assert_eq!(pixels.get(47, 5), [0.0; 4]);
    // Handles moved up and down move no point across.
    let [r, _, _, a] = pixels.get(16, 50);
    assert!((r / a * 96.0 - 16.5).abs() < 1e-3, "{}", r / a * 96.0);
}

#[test]
fn round_lens_share_follows_quadratic_convergence_curve() {
    for i in 0..=20 {
        let s = i as f32 / 20.0;
        assert!((RoundLens::source_share(s, 1.0) - s * (1.0 - s * s)).abs() < 1e-6);
        assert!((RoundLens::source_share(s, -2.0) - s * (1.0 + 2.0 * s * s)).abs() < 1e-6);
        // None bends nothing.
        assert_eq!(RoundLens::source_share(s, 0.0), s);
    }
    // At convergence 1 the rim converges to the centre; at -2 it gathers three radii in.
    assert_eq!(RoundLens::source_share(1.0, 1.0), 0.0);
    assert!((RoundLens::source_share(1.0, -2.0) - 3.0).abs() < 1e-6);
}

#[test]
fn round_lens_keeps_the_middle_at_the_layers_size_whatever_its_convergence() {
    // The `.aep` lens at Size 500 over the Gradient Backgrounds
    // element leaves the frame as it was (D156): near its centre a lens
    // draws the layer at its own size, so a large lens barely moves it.
    let small = 1e-3;
    for convergence in [-2.0, -1.5, -1.0, -0.3, 0.0, 0.4, 1.0] {
        assert_eq!(RoundLens::source_share(0.0, convergence), 0.0);
        let slope = RoundLens::source_share(small, convergence) / small;
        assert!((slope - 1.0).abs() < 1e-3, "{convergence}: {slope}");
    }
}

#[test]
fn round_lens_share_is_monotonic_for_gathering_and_clamps_input_share() {
    for convergence in [-2.0, -1.0, -0.4, 0.0, 0.3] {
        let shares: Vec<f32> = (0..=200)
            .map(|i| RoundLens::source_share(i as f32 / 200.0, convergence))
            .collect();
        assert!(
            shares.windows(2).all(|w| w[1] > w[0]),
            "{convergence} folds"
        );
    }
    for convergence in [-2.0, -1.0, 0.0, 0.5, 1.0] {
        // Out of range shares hold at the ends.
        assert_eq!(RoundLens::source_share(-1.0, convergence), 0.0);
        assert_eq!(
            RoundLens::source_share(2.0, convergence),
            RoundLens::source_share(1.0, convergence)
        );
    }
    // Positive convergence 1 peaks inside the disc and returns to 0 at the rim.
    assert_eq!(RoundLens::source_share(1.0, 1.0), 0.0);
}

#[test]
fn round_lens_gathers_below_zero_and_swells_above_by_its_strength() {
    let half = |c: f32| RoundLens::source_share(0.5, c);
    // Below 0 a point reads farther out (more of the layer gathered into the
    // disc); above 0 it reads nearer (middle swelled outward).
    assert!(half(-2.0) > half(-1.0) && half(-1.0) > half(-0.5) && half(-0.5) > half(0.0));
    assert!(half(1.0) < half(0.5) && half(0.5) < half(0.0));
    assert!((half(1.0) - 0.375).abs() < 1e-6);
    assert!((half(0.5) - 0.4375).abs() < 1e-6);
    assert!((half(-1.0) - 0.625).abs() < 1e-6);
    assert!((half(-2.0) - 0.75).abs() < 1e-6);
}

#[test]
fn round_lens_reads_along_each_ray_and_nothing_outside_its_disc() {
    let plan = RoundLens {
        center: [32.0, 32.0],
        radius: 20.0,
        convergence: 1.0,
    };
    // 10 px right, half the radius: 0.5 * (1 - 0.25) = 0.375 radii right.
    let [x, y] = plan.source([42.0, 32.0]).unwrap();
    let want = 32.0 + 20.0 * 0.375;
    assert!(
        (x - want).abs() < 1e-4 && (y - 32.0).abs() < 1e-6,
        "{x} {y}"
    );
    // Up and left by 6 and 8, along the same ray.
    let [x, y] = plan.source([26.0, 24.0]).unwrap();
    let scale = 0.375 / 0.5;
    assert!((x - (32.0 - 6.0 * scale)).abs() < 1e-4, "{x}");
    assert!((y - (32.0 - 8.0 * scale)).abs() < 1e-4, "{y}");
    // Negative convergence -2 gathers 0.5 * (1 + 2 * 0.25) = 0.75 radii out.
    let gather = RoundLens {
        convergence: -2.0,
        ..plan
    };
    let [gx, gy] = gather.source([42.0, 32.0]).unwrap();
    assert!((gx - (32.0 + 20.0 * 0.75)).abs() < 1e-4 && (gy - 32.0).abs() < 1e-6);
    assert_eq!(plan.source([32.0, 32.0]), Some([32.0, 32.0]));
    // On and beyond the rim, nothing.
    assert_eq!(plan.source([52.0, 32.0]), None);
    assert_eq!(plan.source([60.0, 60.0]), None);
    // No radius, no lens and nothing at all.
    let gone = RoundLens {
        radius: 0.0,
        ..plan
    };
    assert_eq!(gone.source([32.0, 32.0]), None);
}

#[test]
fn round_lens_draws_its_disc_and_clears_the_rest() {
    let (mut pixels, space) = ramps();
    round_lens(
        &mut pixels,
        &[Number(16.0), At([32.0, 32.0]), Number(1.0)],
        &space,
    );
    let plan = RoundLens {
        center: [32.0, 32.0],
        radius: 16.0,
        convergence: 1.0,
    };
    assert!(near(
        read_at(&pixels, 40, 30),
        plan.source([40.5, 30.5]).unwrap()
    ));
    assert!(near(
        read_at(&pixels, 25, 36),
        plan.source([25.5, 36.5]).unwrap()
    ));
    for (x, y) in [(0, 0), (50, 32), (32, 50), (63, 63)] {
        assert_eq!(pixels.get(x, y), [0.0; 4], "{x} {y}");
    }
    // At no convergence the disc is the layer as it was.
    let (mut flat, space) = ramps();
    let before = flat.clone();
    round_lens(
        &mut flat,
        &[Number(16.0), At([32.0, 32.0]), Number(0.0)],
        &space,
    );
    assert_eq!(flat.get(36, 30), before.get(36, 30));
}

#[test]
fn round_lens_plan_reads_its_radius_in_px_whatever_the_grid() {
    // The radius is the layer's px the import worked out, not a share of
    // the grid it runs on: the same on a grid of any size.
    assert_eq!(
        round_lens_plan(&[Number(7680.0), At([12.0, -4.0]), Number(-1.5)]),
        RoundLens {
            center: [12.0, -4.0],
            radius: 7680.0,
            convergence: -1.5,
        }
    );
    // The defaults: no radius, so nothing shows, bending as a ball.
    let effect = Effect::new("lens", &[]).unwrap();
    assert_eq!(effect.values()[0], Number(0.0));
    assert_eq!(effect.values()[2], Number(1.0));
}

#[test]
fn a_size_500_lens_leaves_no_clear_px_in_a_layer_that_fills_the_frame() {
    // Size 500 on a 3,840 px wide `.aep` layer: a radius of 9,600
    // px, its centre low and off to the side, over an opaque layer that
    // fills the 96 by 54 grid seen at a fortieth of its size. The lens
    // gathers the layer from up to some px past the grid; it reads the
    // grid's edge there, so every px stays opaque (D156).
    let mut pixels = Pixels::made(96, 54, |i| {
        let x = (i % 96) as f32 / 96.0;
        [x, 0.5, 1.0 - x, 1.0]
    });
    let space = Space {
        transform: Affine::scale(1.0 / 40.0),
        bounds: None,
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    round_lens(
        &mut pixels,
        &[Number(9600.0), At([3034.0, 1833.0]), Number(1.0)],
        &space,
    );
    let clear = pixels.data().iter().filter(|p| p[3] < 1.0 - 1e-6).count();
    assert_eq!(clear, 0, "{clear} px are not opaque");
    // Linear in the radius: at a fifth of it, Size 100, the disc no
    // longer covers the far corner, and that corner is cleared.
    let mut small = Pixels::made(96, 54, |_| [0.5, 0.5, 0.5, 1.0]);
    round_lens(
        &mut small,
        &[Number(1920.0), At([3034.0, 1833.0]), Number(1.0)],
        &space,
    );
    assert_eq!(small.get(0, 0), [0.0; 4]);
    assert_eq!(small.get(95, 53)[3], 1.0);
}

#[test]
fn wave_warp_zero_height_leaves_pixels_unchanged() {
    let mut pixels = Pixels::made(16, 16, |i| {
        let x = (i % 16) as f32 / 15.0;
        let y = (i / 16) as f32 / 15.0;
        [x, y, 0.5, 1.0]
    });
    let before = pixels.clone();
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
        frame: None,
        input: None,
        time: 0.25,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    wave_warp(
        &mut pixels,
        &[
            Number(0.0),
            Number(10.0),
            Number(90.0),
            Number(1.0),
            Number(0.0),
            Choice(0),
            Choice(0),
        ],
        &space,
    );
    assert_eq!(pixels.data(), before.data());
}

#[test]
fn wave_warp_sine_shifts_vertically_at_default_direction_and_advances_with_time() {
    // Horizontal bar across y = 16; direction = 90 sends waves along x and shifts y.
    let mut pixels = Pixels::made(32, 32, |i| {
        let y = i / 32;
        if y == 16 { [1.0; 4] } else { [0.0; 4] }
    });
    let mut space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    // width = 16, height = 8 (half = 4 px), center = 16 -> at x = 20 (along = +4, cycle = +0.25), sin = +1,
    // backward maps y from y - 4, so the bar at y = 16 appears at y = 20.
    let mut at_t0 = pixels.clone();
    wave_warp(
        &mut at_t0,
        &[
            Number(8.0),
            Number(16.0),
            Number(90.0),
            Number(1.0),
            Number(0.0),
            Choice(0),
            Choice(0),
        ],
        &space,
    );
    assert!(at_t0.get(20, 20)[0] > 0.9);
    assert!(at_t0.get(12, 12)[0] > 0.9);

    // Advancing time by 0.5 cycles (speed = 1, time = 0.5) flips the wave sign.
    space.time = 0.5;
    wave_warp(
        &mut pixels,
        &[
            Number(8.0),
            Number(16.0),
            Number(90.0),
            Number(1.0),
            Number(0.0),
            Choice(0),
            Choice(0),
        ],
        &space,
    );
    assert!(pixels.get(20, 12)[0] > 0.9);
    assert!(pixels.get(12, 20)[0] > 0.9);
    assert!(crate::effect::READS_TIME.contains(&"wave-warp"));
}

#[test]
fn wave_warp_pinning_keeps_pinned_edges_fixed() {
    let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert_eq!(WavePinning::None.weight([0.0, 0.0], bounds, 20.0), 1.0);
    assert_eq!(WavePinning::All.weight([0.0, 50.0], bounds, 20.0), 0.0);
    assert_eq!(WavePinning::All.weight([50.0, 0.0], bounds, 20.0), 0.0);
    assert_eq!(WavePinning::All.weight([50.0, 50.0], bounds, 20.0), 1.0);
    assert_eq!(WavePinning::Left.weight([0.0, 50.0], bounds, 20.0), 0.0);
    assert_eq!(WavePinning::Left.weight([99.5, 50.0], bounds, 20.0), 1.0);
    assert_eq!(WavePinning::Right.weight([100.0, 50.0], bounds, 20.0), 0.0);
    assert_eq!(WavePinning::Top.weight([50.0, 0.0], bounds, 20.0), 0.0);
    assert_eq!(WavePinning::Bottom.weight([50.0, 100.0], bounds, 20.0), 0.0);
    assert_eq!(
        WavePinning::LeftRight.weight([50.0, 0.0], bounds, 20.0),
        1.0
    );
    assert_eq!(
        WavePinning::LeftRight.weight([0.0, 50.0], bounds, 20.0),
        0.0
    );
    assert_eq!(
        WavePinning::TopBottom.weight([0.0, 50.0], bounds, 20.0),
        1.0
    );
    assert_eq!(
        WavePinning::TopBottom.weight([50.0, 0.0], bounds, 20.0),
        0.0
    );
}

#[test]
fn wave_warp_shapes_are_bounded_and_deterministic() {
    let shapes = [
        WaveShape::Sine,
        WaveShape::Square,
        WaveShape::Triangle,
        WaveShape::Sawtooth,
        WaveShape::Circle,
        WaveShape::Semicircle,
        WaveShape::Unpinned,
        WaveShape::Noise,
        WaveShape::SmoothNoise,
    ];
    for shape in shapes {
        for step in -10..=20 {
            let c = step as f32 * 0.13;
            let v1 = shape.sample(c);
            let v2 = shape.sample(c);
            assert_eq!(v1, v2);
            assert!(
                (-1.0001..=1.0001).contains(&v1),
                "{shape:?} at {c} produced {v1}"
            );
        }
    }
    assert_eq!(WaveShape::Square.sample(0.25), 1.0);
    assert_eq!(WaveShape::Square.sample(0.75), -1.0);
    assert!((WaveShape::Triangle.sample(0.25) - 1.0).abs() < 1e-6);
    assert!((WaveShape::Triangle.sample(0.75) + 1.0).abs() < 1e-6);
}

#[test]
fn a_layer_without_a_box_meets_the_canvas_it_sits_on_not_the_grid() {
    // A shape layer moved 3 px across inside a 100 px composition that
    // lands 40 px across: its box is the composition's canvas, seen from
    // the layer, wherever the grid the effect runs on lies.
    let space = Space {
        transform: Affine::translate((43.0, 0.0)),
        frame: Some(Rect::new(-3.0, 0.0, 97.0, 50.0)),
        ..Space::default()
    };
    assert_eq!(
        distortion_box(&space, 200, 50),
        Rect::new(-3.0, 0.0, 97.0, 50.0)
    );
    // Its own box comes first; with neither, the grid seen from the layer.
    let boxed = Space {
        bounds: Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
        ..space.clone()
    };
    assert_eq!(
        distortion_box(&boxed, 200, 50),
        Rect::new(0.0, 0.0, 10.0, 10.0)
    );
    let bare = Space {
        frame: None,
        ..space
    };
    assert_eq!(
        distortion_box(&bare, 200, 50),
        Rect::new(-43.0, 0.0, 157.0, 50.0)
    );
}

#[test]
fn ripple_zero_radius_is_noop_and_positive_radius_displaces_with_time() {
    assert!(crate::effect::READS_TIME.contains(&"ripple"));
    let base = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        let c = if (x / 8 + y / 8) % 2 == 0 { 0.9 } else { 0.1 };
        [c, c, c, 1.0]
    });
    let space0 = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        time: 0.0,
        ..Space::default()
    };
    let space1 = Space {
        time: 0.25,
        ..space0.clone()
    };
    // Radius 0 leaves pixels bit-identical.
    let mut noop = base.clone();
    ripple(
        &mut noop,
        &[
            ParamValue::Number(0.0),
            ParamValue::Point([32.0, 32.0]),
            ParamValue::Number(2.0),
            ParamValue::Number(12.0),
            ParamValue::Number(30.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(0),
        ],
        &space0,
    );
    assert_eq!(noop, base);

    for mode in [0u8, 1u8] {
        let mut a = base.clone();
        let mut b = base.clone();
        let vals = [
            ParamValue::Number(80.0),
            ParamValue::Point([32.0, 32.0]),
            ParamValue::Number(2.0),
            ParamValue::Number(12.0),
            ParamValue::Number(30.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(mode),
        ];
        ripple(&mut a, &vals, &space0);
        ripple(&mut b, &vals, &space1);
        assert_ne!(a, base, "mode {mode} should displace");
        assert_ne!(a, b, "mode {mode} should animate over time");
    }
}

#[test]
fn scatter_zero_is_noop_and_positive_amount_scatters_deterministically() {
    assert!(crate::effect::READS_TIME.contains(&"pixel-scatter"));
    let base = Pixels::made(48, 48, |i| {
        let (x, y) = (i % 48, i / 48);
        let c = if x < 24 && y < 24 { 1.0 } else { 0.0 };
        [c, c, c, 1.0]
    });
    let space0 = Space {
        bounds: Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
        time: 0.0,
        ..Space::default()
    };
    let space1 = Space {
        time: 0.5,
        ..space0.clone()
    };
    let mut noop = base.clone();
    scatter(
        &mut noop,
        &[
            ParamValue::Number(0.0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &space0,
    );
    assert_eq!(noop, base);

    let mut fixed0 = base.clone();
    let mut fixed1 = base.clone();
    let vals_fixed = [
        ParamValue::Number(10.0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
    ];
    scatter(&mut fixed0, &vals_fixed, &space0);
    scatter(&mut fixed1, &vals_fixed, &space1);
    assert_ne!(fixed0, base);
    assert_eq!(fixed0, fixed1, "randomize=off must stay fixed across time");

    let mut rand0 = base.clone();
    let mut rand1 = base.clone();
    let vals_rand = [
        ParamValue::Number(10.0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
    ];
    scatter(&mut rand0, &vals_rand, &space0);
    scatter(&mut rand1, &vals_rand, &space1);
    assert_ne!(rand0, rand1, "randomize=on must change with time");
    // Edge pixels stay opaque (clamped inside the layer box, never pulling transparent outside).
    assert!(fixed0.data().iter().all(|p| p[3] > 0.99));
}

#[test]
fn twirl_zero_angle_is_noop_and_positive_angle_twists_interior_only() {
    let base = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        let c = if x < 32 { 0.9 } else { 0.1 };
        [c, if y < 32 { 0.8 } else { 0.2 }, 0.5, 1.0]
    });
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let mut noop = base.clone();
    twirl(
        &mut noop,
        &[
            ParamValue::Number(0.0),
            ParamValue::Number(50.0),
            ParamValue::Point([32.0, 32.0]),
        ],
        &space,
    );
    assert_eq!(noop, base);

    let mut twisted = base.clone();
    twirl(
        &mut twisted,
        &[
            ParamValue::Number(90.0),
            ParamValue::Number(40.0),
            ParamValue::Point([32.0, 32.0]),
        ],
        &space,
    );
    assert_ne!(twisted, base);
    // Corner pixel (0, 0) lies outside radius 40% and must stay unchanged.
    assert_eq!(twisted.data()[0], base.data()[0]);
}

#[test]
fn twirl_radius_uses_longer_side_and_raised_cosine_falloff() {
    // Non-square wide layer (100x40): radius 40% gives max_r = 40 px from the
    // longer side (whereas half-diagonal was 0.40 * 0.5 * hypot(100, 40) = 21.54 px).
    let wide_base = Pixels::made(100, 40, |i| {
        let (x, y) = (i % 100, i / 100);
        [(x as f32 + 0.5) / 100.0, (y as f32 + 0.5) / 40.0, 0.5, 1.0]
    });
    let wide_space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 100.0, 40.0)),
        ..Space::default()
    };
    let mut wide = wide_base.clone();
    twirl(
        &mut wide,
        &[
            ParamValue::Number(90.0),
            ParamValue::Number(40.0),
            ParamValue::Point([50.5, 20.5]),
        ],
        &wide_space,
    );
    // Pixel (80, 20) sits at dx = 30.0 (< 40.0, > 21.54) and must be rotated.
    assert_ne!(wide.data()[20 * 100 + 80], wide_base.data()[20 * 100 + 80]);
    // Pixel (92, 20) sits at dx = 42.0 (>= 40.0) and must stay unchanged.
    assert_eq!(wide.data()[20 * 100 + 92], wide_base.data()[20 * 100 + 92]);

    // Tall layer (40x100): radius 40% gives max_r = 40 px from height.
    let tall_base = Pixels::made(40, 100, |i| {
        let (x, y) = (i % 40, i / 40);
        [(x as f32 + 0.5) / 40.0, (y as f32 + 0.5) / 100.0, 0.5, 1.0]
    });
    let tall_space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 40.0, 100.0)),
        ..Space::default()
    };
    let mut tall = tall_base.clone();
    twirl(
        &mut tall,
        &[
            ParamValue::Number(90.0),
            ParamValue::Number(40.0),
            ParamValue::Point([20.5, 50.5]),
        ],
        &tall_space,
    );
    assert_ne!(tall.data()[80 * 40 + 20], tall_base.data()[80 * 40 + 20]);
    assert_eq!(tall.data()[92 * 40 + 20], tall_base.data()[92 * 40 + 20]);

    // Raised-cosine falloff check on 128x128, radius 50% (max_r = 64 px), angle 90°.
    let sq_base = Pixels::made(128, 128, |i| {
        let (x, y) = (i % 128, i / 128);
        [(x as f32 + 0.5) / 128.0, (y as f32 + 0.5) / 128.0, 0.0, 1.0]
    });
    let sq_space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 128.0, 128.0)),
        ..Space::default()
    };
    let mut pos = sq_base.clone();
    twirl(
        &mut pos,
        &[
            ParamValue::Number(90.0),
            ParamValue::Number(50.0),
            ParamValue::Point([64.5, 64.5]),
        ],
        &sq_space,
    );
    for (dx, u) in [(32.0_f32, 0.5_f32), (16.0_f32, 0.25_f32)] {
        let falloff = 0.5 * (1.0 + (std::f32::consts::PI * u).cos());
        let theta = -90.0_f32.to_radians() * falloff;
        let (s, c) = theta.sin_cos();
        let expected = sq_base.sample(64.5 + f64::from(dx * c), 64.5 + f64::from(dx * s));
        let got = pos.data()[64 * 128 + (64 + dx as usize)];
        for ch in 0..4 {
            assert!(
                (got[ch] - expected[ch]).abs() < 1e-3,
                "u={u} ch={ch}: got {} expected {}",
                got[ch],
                expected[ch]
            );
        }
    }

    // Opposite sign rotates symmetrically in the opposite direction.
    let mut neg = sq_base.clone();
    twirl(
        &mut neg,
        &[
            ParamValue::Number(-90.0),
            ParamValue::Number(50.0),
            ParamValue::Point([64.5, 64.5]),
        ],
        &sq_space,
    );
    let p_pos = pos.data()[64 * 128 + 96];
    let p_neg = neg.data()[64 * 128 + 96];
    assert!((p_pos[0] - p_neg[0]).abs() < 1e-3);
    assert!(p_pos[1] < 0.5 && p_neg[1] > 0.5);

    // Non-positive radius is a no-op.
    for r in [0.0_f32, -10.0_f32] {
        let mut noop = sq_base.clone();
        twirl(
            &mut noop,
            &[
                ParamValue::Number(90.0),
                ParamValue::Number(r),
                ParamValue::Point([64.5, 64.5]),
            ],
            &sq_space,
        );
        assert_eq!(noop, sq_base);
    }
}

#[test]
fn scale_wipe_zero_is_noop_and_positive_stretch_leaves_behind_half_unchanged() {
    let base = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        [x as f32 / 63.0, y as f32 / 63.0, 0.5, 1.0]
    });
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let mut noop = base.clone();
    scale_wipe(
        &mut noop,
        &[
            ParamValue::Number(0.0),
            ParamValue::Point([32.0, 32.0]),
            ParamValue::Number(90.0),
        ],
        &space,
    );
    assert_eq!(noop, base);

    // Direction 90 deg = right (+x): pixels with x <= 32 stay unchanged, x > 32 stretch.
    let mut wiped = base.clone();
    scale_wipe(
        &mut wiped,
        &[
            ParamValue::Number(4.0),
            ParamValue::Point([32.0, 32.0]),
            ParamValue::Number(90.0),
        ],
        &space,
    );
    assert_eq!(wiped.data()[32 * 64 + 10], base.data()[32 * 64 + 10]);
    assert_ne!(wiped.data()[32 * 64 + 55], base.data()[32 * 64 + 55]);
}

#[test]
fn tiler_repeats_layer_at_half_scale() {
    let base = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        if x < 32 && y < 32 {
            [1.0, 0.0, 0.0, 1.0]
        } else {
            [0.0, 0.0, 1.0, 1.0]
        }
    });
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let mut noop = base.clone();
    tiler(
        &mut noop,
        &[
            ParamValue::Number(1.0),
            ParamValue::Point([32.0, 32.0]),
            ParamValue::Number(0.0),
        ],
        &space,
    );
    assert_eq!(noop, base);

    let mut tiled = base.clone();
    tiler(
        &mut tiled,
        &[
            ParamValue::Number(0.5),
            ParamValue::Point([0.0, 0.0]),
            ParamValue::Number(0.0),
        ],
        &space,
    );
    // At scale 0.5 about (0, 0), quadrant (32..48, 32..48) wraps into (0..32, 0..32) red!
    assert!(tiled.data()[38 * 64 + 38][0] > 0.9);
}

#[test]
fn sphere_map_projects_inside_radius_and_clears_outside() {
    let base = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        [x as f32 / 63.0, y as f32 / 63.0, 0.8, 1.0]
    });
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let mut cleared = base.clone();
    let zero_vals = [
        ParamValue::Number(0.0),
        ParamValue::Point([32.0, 32.0]),
        ParamValue::Number(0.0),
        ParamValue::Number(0.0),
        ParamValue::Number(0.0),
        ParamValue::Number(1.0),
        ParamValue::Color(crate::Color::WHITE),
        ParamValue::Number(45.0),
        ParamValue::Number(0.0),
        ParamValue::Number(0.2),
        ParamValue::Number(0.8),
        ParamValue::Number(0.0),
        ParamValue::Number(0.5),
        ParamValue::Number(0.5),
        ParamValue::Choice(0),
    ];
    sphere_map(&mut cleared, &zero_vals, &space);
    assert!(cleared.data().iter().all(|p| p[3] == 0.0));

    let mut lit = base.clone();
    let mut vals = zero_vals;
    vals[0] = ParamValue::Number(20.0);
    sphere_map(&mut lit, &vals, &space);
    // Corner (0, 0) lies outside radius 20 and becomes transparent; centre (32, 32) is opaque and lit.
    assert_eq!(lit.data()[0][3], 0.0);
    assert!(lit.data()[32 * 64 + 32][3] > 0.99);
    assert!(lit.data()[32 * 64 + 32][2] > 0.1);

    let mut rotated = base.clone();
    vals[3] = ParamValue::Number(90.0);
    sphere_map(&mut rotated, &vals, &space);
    assert_ne!(rotated, lit);
}

#[test]
fn shape_warp_bulge_expands_positive_pinches_negative_and_keeps_corners_fixed() {
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    // Positive bend keeps corners fixed and bows mid-edges outward beyond the box.
    let solid = Pixels::made(64, 64, |_| [0.8, 0.4, 0.2, 1.0]);
    let mut positive = solid.clone();
    shape_warp(
        &mut positive,
        &[
            ParamValue::Number(1.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(4), // bulge
            ParamValue::Choice(0), // horizontal
        ],
        &space,
    );
    assert!(positive.get(0, 0)[3] > 0.99);
    assert!(positive.get(32, 32)[3] > 0.99);
    // Negative bend keeps corners fixed and pinches mid-edges inward (transparent at top middle).
    let mut negative = solid.clone();
    shape_warp(
        &mut negative,
        &[
            ParamValue::Number(-1.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(4), // bulge
            ParamValue::Choice(0), // horizontal
        ],
        &space,
    );
    // Negative bend keeps corners fixed (pixel centre 0.5 px in maps 0.22 px in,
    // softly covered by the box edge; pixel (1, 1) stays fully opaque) and
    // pinches mid-edges inward (transparent at top middle).
    assert!(
        negative.get(0, 0)[3] > 0.4,
        "corner alpha={}",
        negative.get(0, 0)[3]
    );
    assert!(
        negative.get(1, 1)[3] > 0.99,
        "inner corner alpha={}",
        negative.get(1, 1)[3]
    );
    assert_eq!(negative.get(32, 0)[3], 0.0);
    // Zero bend leaves pixels unchanged.
    let mut flat = solid.clone();
    shape_warp(
        &mut flat,
        &[
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(4),
            ParamValue::Choice(0),
        ],
        &space,
    );
    assert_eq!(flat, solid);
}

#[test]
fn shape_warp_bulge_scales_center_axially_and_laterally_for_both_axes() {
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 200.0, 200.0)),
        ..Space::default()
    };
    let make_ramp = || {
        Pixels::made(200, 200, |i| {
            let x = ((i % 200) as f32 + 0.5) / 200.0;
            let y = ((i / 200) as f32 + 0.5) / 200.0;
            [x, y, 0.0, 1.0]
        })
    };
    let mut horiz = make_ramp();
    let mut vert = make_ramp();
    // Horizontal bulge bend=1.0: pixel (115, 100) has centre (115.5, 100.5) => u=0.155, v=0.005.
    // Axial scale is ≈ 1.4946 (u_src ≈ 0.10371), lateral scale is ≈ 1.55645 (v_src ≈ 0.00321).
    shape_warp(
        &mut horiz,
        &[
            ParamValue::Number(1.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(4),
            ParamValue::Choice(0),
        ],
        &space,
    );
    let [hx, hy, _, ha] = horiz.get(115, 100);
    let src_hx = (hx / ha) * 200.0 - 100.0;
    let src_hy = (hy / ha) * 200.0 - 100.0;
    let want_u = invert_bulge_axis(0.155, 1.0) * 100.0;
    let want_v = 0.5 / (1.0 + 0.5625 * (1.0 - (want_u / 100.0).powi(2)));
    assert!((src_hx - want_u).abs() < 0.05, "hx={src_hx} want={want_u}");
    assert!((src_hy - want_v).abs() < 0.05, "hy={src_hy} want={want_v}");
    // Vertical bulge bend=1.0 swaps warp axis (u=y, v=x).
    shape_warp(
        &mut vert,
        &[
            ParamValue::Number(1.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(4),
            ParamValue::Choice(1),
        ],
        &space,
    );
    let [vx, vy, _, va] = vert.get(100, 115);
    let src_vx = (vx / va) * 200.0 - 100.0;
    let src_vy = (vy / va) * 200.0 - 100.0;
    assert!((src_vy - want_u).abs() < 0.05, "vy={src_vy} want={want_u}");
    assert!((src_vx - want_v).abs() < 0.05, "vx={src_vx} want={want_v}");
    // Negative bend=-1.0 shrinks centre axially (0.5) and laterally (0.4375).
    let mut pinched = make_ramp();
    shape_warp(
        &mut pinched,
        &[
            ParamValue::Number(-1.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(4),
            ParamValue::Choice(0),
        ],
        &space,
    );
    let [px, py, _, pa] = pinched.get(105, 100);
    let src_px = (px / pa) * 200.0 - 100.0;
    let src_py = (py / pa) * 200.0 - 100.0;
    let want_pu = invert_bulge_axis(0.055, -1.0) * 100.0;
    let want_pv = 0.5 / (1.0 - 0.5625 * (1.0 - (want_pu / 100.0).powi(2)));
    assert!(
        (src_px - want_pu).abs() < 0.05,
        "px={src_px} want={want_pu}"
    );
    assert!(
        (src_py - want_pv).abs() < 0.05,
        "py={src_py} want={want_pv}"
    );
    // Boundary round-trip across bend in [-1, 1].
    for bend in [-1.0_f32, -0.5, 0.0, 0.5, 1.0] {
        for i in -10..=10 {
            let u_s = i as f32 / 10.0;
            let u_d = u_s * (1.0 + 0.5 * bend * (1.0 - u_s * u_s));
            assert!(
                (invert_bulge_axis(u_d, bend) - u_s).abs() < 1e-5,
                "bend={bend} u_s={u_s}"
            );
        }
    }
}

#[test]
fn pixel_polly_passes_through_before_start_time_and_scatters_after() {
    let base = Pixels::made(64, 64, |_| [0.3, 0.6, 0.9, 1.0]);
    let vals = [
        ParamValue::Number(80.0),
        ParamValue::Number(1.0),
        ParamValue::Number(90.0),
        ParamValue::Point([32.0, 32.0]),
        ParamValue::Number(0.2),
        ParamValue::Number(0.2),
        ParamValue::Number(16.0),
        ParamValue::Number(0.5),
        ParamValue::Choice(0),
    ];
    let before = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        time: 0.4,
        ..Space::default()
    };
    let mut intact = base.clone();
    pixel_polly(&mut intact, &vals, &before);
    assert_eq!(intact, base);

    let after = Space {
        time: 0.55,
        ..before
    };
    let mut shattered = base.clone();
    pixel_polly(&mut shattered, &vals, &after);
    assert_ne!(shattered, base);
    // Some pixels opened up between flying shards, while shards remain visible.
    let transparent = shattered.data().iter().filter(|p| p[3] == 0.0).count();
    let opaque = shattered.data().iter().filter(|p| p[3] > 0.5).count();
    assert!(
        transparent > 100 && opaque > 100,
        "t={transparent} o={opaque}"
    );
}

/// The column `ramps` shows at row `y`'s middle pixel after a marilyn bender
/// up the column x = 32 from `base_y` to `top_y`, minus the column's own.
fn marilyn_shift(amount: f32, base_y: f32, top_y: f32, proportional: u8, y: i64) -> f32 {
    let (mut pixels, space) = ramps();
    let values = [
        Number(amount),
        At([32.0, top_y]),
        At([32.0, base_y]),
        Choice(1),
        Choice(proportional),
    ];
    bender(&mut pixels, &values, &space);
    32.5 - read_at(&pixels, 32, y)[0]
}

#[test]
fn a_marilyn_bender_lifts_the_middle_of_its_spine_ten_px_a_unit_and_rests_at_its_ends() {
    // Spine from y 60 up to y 10: row 35 (its middle at 35.5) is the most
    // bent, sin²(π · 0.49) of 0.5 · 10 px.
    let middle = marilyn_shift(0.5, 60.0, 10.0, 0, 35);
    assert!(
        (middle - 5.0 * (std::f32::consts::PI * 0.49).sin().powi(2)).abs() < 1e-3,
        "{middle}"
    );
    // A quarter of the way up (row 47, its middle at 47.5) the row moves
    // half as far: sin²(π/4) = 1/2.
    let quarter = marilyn_shift(0.5, 60.0, 10.0, 0, 47);
    assert!((quarter - 2.5).abs() < 1e-3, "{quarter}");
    // Next to either end and past them the rows stay where they are.
    assert!(marilyn_shift(0.5, 60.0, 10.0, 0, 59).abs() < 0.05);
    assert!(marilyn_shift(0.5, 60.0, 10.0, 0, 62).abs() < 1e-4);
    assert!(marilyn_shift(0.5, 60.0, 10.0, 0, 5).abs() < 1e-4);
}

#[test]
fn a_bender_moves_as_far_on_a_short_spine_unless_it_is_proportional() {
    // A spine 20 px long bends its middle as far as one 50 px long.
    let short = marilyn_shift(0.5, 45.0, 25.0, 0, 35);
    assert!(
        (short - 5.0 * (std::f32::consts::PI * 0.475).sin().powi(2)).abs() < 1e-3,
        "{short}"
    );
    // Proportional, it scales by the spine's length over 100 px.
    let scaled = marilyn_shift(0.5, 45.0, 25.0, 1, 35);
    assert!((scaled - short * 0.2).abs() < 1e-3, "{scaled}");
}

#[test]
fn card_wipe_camera_distance_scales_and_yaw_foreshortens_in_perspective() {
    let base = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        [x as f32 / 63.0, y as f32 / 63.0, 0.5, 1.0]
    });
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let make_vals = |completion: f32, dist: f32, rx: f32, ry: f32, rz: f32| {
        [
            ParamValue::Number(completion),
            ParamValue::Number(0.5),
            ParamValue::Number(4.0),
            ParamValue::Number(4.0),
            ParamValue::Number(1.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Number(dist),
            ParamValue::Number(rx),
            ParamValue::Number(ry),
            ParamValue::Number(rz),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ]
    };

    // Identity camera at completion 0 is bit-identical.
    let mut noop = base.clone();
    card_wipe(&mut noop, &make_vals(0.0, 2.0, 0.0, 0.0, 0.0), &space);
    assert_eq!(noop, base);

    // Camera distance 4 (2x focal length 2) shrinks the card plane to half size about the center.
    let mut zoomed = base.clone();
    card_wipe(&mut zoomed, &make_vals(0.0, 4.0, 0.0, 0.0, 0.0), &space);
    assert_eq!(zoomed.get(8, 32)[3], 0.0);
    assert_eq!(zoomed.get(55, 32)[3], 0.0);
    assert!(zoomed.get(32, 32)[3] > 0.99);
    assert!(zoomed.get(20, 32)[3] > 0.99);
    assert!(zoomed.get(44, 32)[3] > 0.99);

    // Negative Y camera rotation orbits left, making the left side closer (taller) than the right.
    let mut yawed = base.clone();
    card_wipe(&mut yawed, &make_vals(0.0, 2.5, 0.0, -30.0, 0.0), &space);
    let col_height = |x: i64| -> usize { (0..64).filter(|&y| yawed.get(x, y)[3] > 0.5).count() };
    let left_h = col_height(18);
    let right_h = col_height(46);
    assert!(
        left_h > right_h && right_h > 0,
        "expected left height ({left_h}) > right height ({right_h}) under negative camera Y yaw"
    );
}

#[test]
fn stereo_3d_pixel_and_percent_units_swap_sign_and_anaglyph_alpha() {
    // White vertical stripe at x = 30..34 on a transparent 64x64 canvas.
    let stripe = Pixels::made(64, 64, |i| {
        let x = i % 64;
        if (30..34).contains(&x) {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.0; 4]
        }
    });
    let space = Space {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };

    // Pixel units, convergence = 4, swap = on: left/red samples x - 4 (shifts +4 px right),
    // right/cyan samples x + 4 (shifts -4 px left), total separation 8 px.
    let mut swapped = stripe.clone();
    stereo_3d(
        &mut swapped,
        &[
            Number(4.0),
            Number(0.0),
            Number(0.0),
            Choice(8), // balanced-colored-red-blue
            Choice(1), // swap = on
            Choice(1), // units = pixels
        ],
        &space,
    );
    // At x = 27 (cyan only: l transparent, r opaque white): alpha is 0.5 and cyan is clamped to 0.5.
    assert_eq!(swapped.get(27, 32), [0.0, 0.5, 0.5, 0.5]);
    // At x = 35 (red only: l opaque white, r transparent): alpha is 0.5 and red is clamped to 0.5.
    assert_eq!(swapped.get(35, 32), [0.5, 0.0, 0.0, 0.5]);

    // Pixel units, swap = off, vertical = 6: horizontal direction flips (red left, cyan right),
    // and right/cyan samples y + 6 (shifted -6 px up relative to red).
    let box_px = Pixels::made(64, 64, |i| {
        let (x, y) = (i % 64, i / 64);
        if (28..36).contains(&x) && (28..36).contains(&y) {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.0; 4]
        }
    });
    let mut unswapped = box_px.clone();
    stereo_3d(
        &mut unswapped,
        &[
            Number(4.0),
            Number(6.0),
            Number(0.0),
            Choice(8),
            Choice(0), // swap = off
            Choice(1), // units = pixels
        ],
        &space,
    );
    // Left eye samples x + 4 (red shifted -4 px left -> visible at x = 24..32, y = 28..36).
    assert_eq!(unswapped.get(25, 32), [0.5, 0.0, 0.0, 0.5]);
    // Right eye samples (x - 4, y + 6) (cyan shifted +4 px right, -6 px up -> visible at x = 32..40, y = 22..30).
    assert_eq!(unswapped.get(37, 25), [0.0, 0.5, 0.5, 0.5]);
    // Outside both eyes remains transparent.
    assert_eq!(unswapped.get(37, 34), [0.0; 4]);

    // Percent units: convergence = 0.0625 on width 64 equals 4.0 px per eye (8 px separation).
    let mut pct = stripe.clone();
    stereo_3d(
        &mut pct,
        &[
            Number(0.0625),
            Number(0.0),
            Number(0.0),
            Choice(8),
            Choice(1), // swap = on
            Choice(0), // units = percent
        ],
        &space,
    );
    assert_eq!(pct, swapped);
}

#[test]
fn displacement_map_blends_colour_levels_toward_neutral_by_alpha() {
    // Transparent map inside the layer box: colour channels yield neutral 0.5 (no shift),
    // while alpha yields 0.0 (-most shift).
    let (mut red_px, mut space) = stripes();
    let clear = Pixels::transparent(8, 1);
    space.input = Some(Input::new(
        clear.clone(),
        Some(Rect::new(0.0, 0.0, 4.0, 1.0)),
    ));
    let before = red_px.clone();
    displaced(
        &mut red_px,
        &[
            Number(1.0),
            Number(1.0),
            Choice(0), // red
            Choice(4), // luminance
            Choice(0), // center
            Choice(0), // clear (no wrap so outside the 4 px box stays untouched)
        ],
        &space,
    );
    assert_eq!(red_px, before);

    let mut alpha_px = before.clone();
    displaced(
        &mut alpha_px,
        &[
            Number(1.0),
            Number(0.0),
            Choice(3), // alpha
            Choice(3), // alpha
            Choice(0), // center
            Choice(1), // wrap
        ],
        &space,
    );
    // Alpha 0 -> shift -1 px (pixel 0 reads wrapped pixel 3 white).
    assert_eq!(alpha_px.get(0, 0), [1.0; 4]);

    // Half-alpha straight red (premultiplied [0.5, 0, 0, 0.5]) gives level 0.5 + (1 - 0.5) * 0.5 = 0.75,
    // which shifts by +0.5 * most = +1.0 px when most = 2.0.
    let (mut half_px, mut half_space) = stripes();
    let mut half_map = Pixels::transparent(8, 1);
    half_map.data_mut().fill([0.5, 0.0, 0.0, 0.5]);
    half_space.input = Some(Input::new(half_map, Some(Rect::new(0.0, 0.0, 4.0, 1.0))));
    displaced(
        &mut half_px,
        &[
            Number(2.0),
            Number(0.0),
            Choice(0),  // red
            Choice(10), // off
            Choice(0),  // center
            Choice(1),  // wrap
        ],
        &half_space,
    );
    // Each pixel reads one pixel to its right.
    assert_eq!(half_px.get(0, 0), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(half_px.get(2, 0), [1.0; 4]);
    assert_eq!(half_px.get(3, 0), [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn repeat_tile_on_half_pixel_edge_is_invariant_under_integer_translation() {
    let make = |dx: i64, dy: i64, tiling: u8| {
        let mut pixels = Pixels::transparent(314, 230);
        for y in [114 + dy, 115 + dy] {
            for x in (88 + dx)..(226 + dx) {
                pixels.data_mut()[(y * 314 + x) as usize] = [0.5, 0.5, 0.5, 0.5];
            }
        }
        let tx = 157.0 + dx as f64 - (-0.44) * 156.5;
        let ty = 114.5 + dy as f64;
        let space = Space {
            transform: Affine::new([-0.44, 0.0, 0.0, 1.0, tx, ty]),
            bounds: Some(Rect::new(0.0, 0.0, 313.0, 1.0)),
            frame: None,
            input: None,
            time: 0.0,
            sound: None,
            outline: None,
            totals: Vec::new(),
            original: None,
        };
        let values = [
            Number(100.0),
            Number(100.0),
            Number(100.0),
            Number(100.0),
            Choice(tiling),
        ];
        repeat_tile(&mut pixels, &values, &space);
        pixels
    };
    for tiling in 0..4 {
        let base = make(0, 0, tiling);
        let shifted = make(3, 2, tiling);
        for y in 32..(230 - 34) {
            for x in 32..(314 - 35) {
                assert_eq!(
                    base.get(x, y),
                    shifted.get(x + 3, y + 2),
                    "tiling {tiling} at ({x}, {y})"
                );
            }
        }
    }
}
