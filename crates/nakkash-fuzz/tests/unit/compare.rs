use nakkash_engine::Image;
use pretty_assertions::assert_eq;

use super::{Distance, View, distance, distance_premultiplied};

/// An image of `w` × `h` whose pixel at (x, y) is `f(x, y)`, the same in
/// every channel.
fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Image {
    let f = &f;
    let pixels = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| [f(x, y); 4]))
        .collect();
    Image::new(w, h, pixels).unwrap()
}

#[test]
fn the_same_frame_is_no_distance_away() {
    let a = image(4, 3, |x, y| (x * 10 + y) as u8);
    let d = distance(&a, &a, View::Same, 0);
    assert_eq!(
        d,
        Distance {
            largest: 0,
            mean: 0.0,
            past: 0.0,
            channels: 48
        }
    );
}

#[test]
fn a_difference_counts_its_largest_mean_and_share_past_the_level() {
    let a = image(2, 1, |_, _| 10);
    let b = image(2, 1, |x, _| if x == 0 { 13 } else { 10 });
    let d = distance(&a, &b, View::Same, 2);
    assert_eq!(d.largest, 3);
    assert_eq!(d.mean, 1.5);
    assert_eq!(d.past, 0.5);
}

#[test]
fn a_shifted_frame_lines_up_with_its_shift_inside_the_margin() {
    let a = image(10, 10, |x, y| (x + 10 * y) as u8);
    // What `a` shows at (x, y), `b` shows at (x + 3, y + 2).
    let b = image(10, 10, |x, y| ((x as i32 - 3) + 10 * (y as i32 - 2)) as u8);
    let d = distance(
        &a,
        &b,
        View::Shift {
            dx: 3,
            dy: 2,
            margin: 3,
        },
        0,
    );
    assert_eq!(d.largest, 0, "{d:?}");
    assert!(d.channels > 0 && d.channels < 400);
    // Without the shift, they differ.
    assert!(distance(&a, &b, View::Same, 0).largest > 0);
}

#[test]
fn a_frame_twice_the_size_is_averaged_over_its_blocks() {
    let small = image(2, 2, |x, _| if x == 0 { 100 } else { 50 });
    let large = image(4, 4, |x, _| match x {
        0 => 98,
        1 => 102,
        _ => 50,
    });
    assert_eq!(distance(&small, &large, View::Half, 0).largest, 0);
}

#[test]
fn frames_that_do_not_line_up_are_as_far_as_can_be() {
    let a = image(2, 2, |_, _| 0);
    let b = image(3, 2, |_, _| 0);
    for view in [
        View::Same,
        View::Half,
        View::Shift {
            dx: 1,
            dy: 0,
            margin: 0,
        },
    ] {
        assert_eq!(distance(&a, &b, view, 0).largest, 255);
    }
}

#[test]
fn the_worst_of_frames_weighs_means_by_channels_and_keeps_the_largest() {
    let a = Distance {
        largest: 3,
        mean: 1.0,
        past: 0.5,
        channels: 100,
    };
    let b = Distance {
        largest: 9,
        mean: 4.0,
        past: 0.0,
        channels: 300,
    };
    let w = a.worst(b);
    assert_eq!(
        (w.largest, w.mean, w.past, w.channels),
        (9, 3.25, 0.125, 400)
    );
    let f = a.worst_of(b);
    assert_eq!((f.largest, f.mean, f.past), (9, 4.0, 0.5));
}

#[test]
fn premultiplied_distance_matches_opaque_and_bounds_faint_alpha_unpremultiply() {
    // Opaque pixels compare identically to straight `distance`.
    let opaque_a = Image::new(1, 1, vec![120, 80, 40, 255]).unwrap();
    let opaque_b = Image::new(1, 1, vec![123, 80, 38, 255]).unwrap();
    assert_eq!(
        distance_premultiplied(&opaque_a, &opaque_b, View::Same, 2),
        distance(&opaque_a, &opaque_b, View::Same, 2),
    );

    // At alpha 3/255, premultiplied red 2 vs 3 unpremultiplies to 170 vs 255 (85
    // straight levels) yet differs by only 1 premultiplied level (D364).
    let faint_a = Image::new(1, 1, vec![170, 170, 85, 3]).unwrap();
    let faint_b = Image::new(1, 1, vec![255, 170, 85, 3]).unwrap();
    assert_eq!(distance(&faint_a, &faint_b, View::Same, 2).largest, 85);
    assert_eq!(
        distance_premultiplied(&faint_a, &faint_b, View::Same, 2).largest,
        1
    );

    // Visible colour or alpha bugs on translucent pixels still report full error.
    let bad_color_a = Image::new(1, 1, vec![255, 0, 0, 200]).unwrap();
    let bad_color_b = Image::new(1, 1, vec![0, 0, 0, 200]).unwrap();
    assert_eq!(
        distance_premultiplied(&bad_color_a, &bad_color_b, View::Same, 2).largest,
        200
    );
    let bad_alpha_a = Image::new(1, 1, vec![100, 100, 100, 10]).unwrap();
    let bad_alpha_b = Image::new(1, 1, vec![100, 100, 100, 100]).unwrap();
    assert_eq!(
        distance_premultiplied(&bad_alpha_a, &bad_alpha_b, View::Same, 2).largest,
        90
    );
}
