//! Unit tests for `src/mask.rs`: combining masks into one coverage.

use vello_cpu::kurbo::{Affine, Rect, Shape};

use super::*;

/// A mask of `mode` over the unit square, every value at its default.
fn mask(mode: MaskMode) -> LayerMask {
    LayerMask {
        path: Rect::new(0.0, 0.0, 1.0, 1.0).to_path(0.1),
        mode,
        inverted: false,
        opacity: 1.0,
        feather: [0.0; 2],
        expand: 0.0,
        layer: None,
    }
}

/// The coverage of `masks` on a one-pixel frame, each mask covering what
/// `covers` gives for it, in order.
fn one_pixel(masks: &[LayerMask], covers: &[f32]) -> Option<f32> {
    let next = std::cell::Cell::new(0);
    coverage(masks, Affine::IDENTITY, 1, 1, |_| {
        let i = next.get();
        next.set(i + 1);
        vec![covers[i]]
    })
    .map(|c| c[0])
}

#[test]
fn each_mode_combines_as_its_formula_says() {
    let cases = [
        (MaskMode::Add, 0.4 + 0.5 - 0.2),
        (MaskMode::Subtract, 0.4 * 0.5),
        (MaskMode::Intersect, 0.2),
        (MaskMode::Lighten, 0.5),
        (MaskMode::Darken, 0.4),
        (MaskMode::Difference, 0.1),
        (MaskMode::None, 0.4),
    ];
    for (mode, want) in cases {
        let got = one_pixel(&[mask(MaskMode::Add), mask(mode)], &[0.4, 0.5]).unwrap();
        assert!((got - want).abs() < 1e-6, "{mode:?}: {got} for {want}");
    }
}

#[test]
fn the_first_mask_that_cuts_decides_where_the_coverage_starts() {
    // Adding starts from nothing; subtracting and intersecting from all.
    assert_eq!(one_pixel(&[mask(MaskMode::Add)], &[0.25]), Some(0.25));
    assert_eq!(one_pixel(&[mask(MaskMode::Subtract)], &[0.25]), Some(0.75));
    assert_eq!(one_pixel(&[mask(MaskMode::Intersect)], &[0.25]), Some(0.25));
    // A mask left out is skipped; only left-out masks cut nothing.
    let none = mask(MaskMode::None);
    assert_eq!(
        one_pixel(&[none.clone(), mask(MaskMode::Subtract)], &[0.25]),
        Some(0.75)
    );
    assert_eq!(one_pixel(&[none], &[]), None);
}

#[test]
fn keeping_the_outside_and_opacity_change_what_a_mask_covers() {
    let outside = LayerMask {
        inverted: true,
        opacity: 0.5,
        ..mask(MaskMode::Add)
    };
    assert_eq!(one_pixel(&[outside], &[0.2]), Some(0.4));
}

#[test]
fn expanding_grows_and_shrinks_by_whole_pixels() {
    let mut line = vec![0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    spread(&mut line, 6, 1, 1.0);
    assert_eq!(line, [0.0, 1.0, 1.0, 1.0, 0.0, 0.0]);
    spread(&mut line, 6, 1, -1.0);
    assert_eq!(line, [0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    // Coverage reaching the frame's edge is not eaten from there.
    let mut full = vec![1.0; 4];
    spread(&mut full, 2, 2, -1.0);
    assert_eq!(full, [1.0; 4]);
}

#[test]
fn feather_fades_an_edge_about_it() {
    let mut half = vec![0.0f32; 40];
    half[..20].fill(1.0);
    let faded = feathered(half, 40, 1, [10.0 * SIGMA_PER_FEATHER, 0.0]);
    assert!((faded[19] + faded[20] - 1.0).abs() < 0.05);
    assert!(faded[14] > 0.9 && faded[25] < 0.1);
}

/// The coverage of the pixel-aligned rectangle `rect` over the window
/// `[left, top, w, h]` of frame px, as the rasteriser's RGBA bytes.
fn drawn_rect(rect: Rect, [left, top, w, h]: [i32; 4]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for y in top..top + h {
        for x in left..left + w {
            let inside = rect.contains(vello_cpu::kurbo::Point::new(
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
            ));
            let v = if inside { 255 } else { 0 };
            bytes.extend_from_slice(&[v, v, v, v]);
        }
    }
    bytes
}

/// Combining a mask drawn only on the window round its box gives what
/// combining it drawn on the whole frame gives, for every mode, inverted
/// or not, grown and feathered, and for a mask past the frame.
#[rstest::rstest]
fn a_mask_drawn_on_its_window_combines_as_one_drawn_on_the_frame(
    #[values(
        MaskMode::Add,
        MaskMode::Subtract,
        MaskMode::Intersect,
        MaskMode::Lighten,
        MaskMode::Darken,
        MaskMode::Difference
    )]
    mode: MaskMode,
    #[values(false, true)] inverted: bool,
    #[values(
        Rect::new(10.0, 12.0, 22.0, 20.0),
        Rect::new(-30.0, -30.0, -12.0, -12.0),
        Rect::new(30.0, 5.0, 60.0, 15.0)
    )]
    rect: Rect,
    #[values((0.0, [0.0, 0.0]), (2.0, [0.0, 0.0]), (0.0, [1.5, 1.5]))] shape: (f32, [f32; 2]),
) {
    let (width, height) = (40u16, 32u16);
    let step = MaskStep {
        grow: shape.0,
        sigma: shape.1,
        inverted,
        opacity: 0.8,
        mode,
    };
    let layer_mask = LayerMask {
        path: rect.to_path(0.1),
        ..mask(mode)
    };
    let start: Vec<f32> = (0..usize::from(width) * usize::from(height))
        .map(|i| (i % 7) as f32 / 6.0)
        .collect();
    // On the whole frame, padded by the reach as the painter used to.
    let reach = super::reach(&step);
    let r = i32::from(reach);
    let padded = [-r, -r, i32::from(width) + 2 * r, i32::from(height) + 2 * r];
    let frame_bytes = drawn_rect(rect, padded);
    let own: Vec<f32> = frame_bytes
        .chunks_exact(4)
        .map(|p| f32::from(p[3]) / 255.0)
        .collect();
    let own = shaped(own, &step, padded[2] as u16, padded[3] as u16);
    let mut whole = start.clone();
    let cropped: Vec<f32> = (0..i32::from(height))
        .flat_map(|y| {
            let row = ((y + r) * padded[2] + r) as usize;
            own[row..row + usize::from(width)].to_vec()
        })
        .collect();
    mix(&mut whole, &cropped, &step);
    // On its window alone.
    let mut windowed = start;
    match outline_window(&layer_mask, Affine::IDENTITY, reach, width, height) {
        Some(at) => {
            let bytes = drawn_rect(rect, at);
            let coverage = MaskCoverage {
                drawn: &bytes,
                step,
            };
            combine_window_on_cpu(&mut windowed, Some((&coverage, at)), &step, width, height);
        }
        None => combine_window_on_cpu(&mut windowed, None, &step, width, height),
    }
    for (i, (w, f)) in windowed.iter().zip(&whole).enumerate() {
        assert!(
            (w - f).abs() < 1e-5,
            "px {i}: {w} windowed, {f} on the frame"
        );
    }
}

/// A mask far past the frame has no window, and a mask round a small box
/// has one only that big.
#[test]
fn a_mask_window_is_its_box_widened_by_its_reach() {
    let small = LayerMask {
        path: Rect::new(10.0, 10.0, 14.0, 12.0).to_path(0.1),
        ..mask(MaskMode::Add)
    };
    assert_eq!(
        outline_window(&small, Affine::IDENTITY, 3, 100, 100),
        Some([5, 5, 14, 12])
    );
    let far = LayerMask {
        path: Rect::new(-500.0, -500.0, -400.0, -400.0).to_path(0.1),
        ..mask(MaskMode::Add)
    };
    assert_eq!(outline_window(&far, Affine::IDENTITY, 3, 100, 100), None);
}

#[test]
fn a_feathered_edge_fades_from_90_to_10_percent_over_its_feather() {
    // A straight edge at 100 feathered by 40: the original's feather is the
    // whole width the edge fades over, not two thirds of it (D317).
    let mut half = vec![0.0f32; 200];
    half[..100].fill(1.0);
    let faded = feathered(half, 200, 1, [40.0 * SIGMA_PER_FEATHER, 0.0]);
    // From the middle of the covered half: the frame's own edge fades too.
    let first_below = |level: f32| {
        50 + faded[50..]
            .iter()
            .position(|&c| c < level)
            .expect("it fades")
    };
    let width = first_below(0.1) - first_below(0.9);
    assert!((36..=40).contains(&width), "fades over {width} px");
}

/// Where [`uniform`] finds a mask of `path` on a 40 × 30 grid the same
/// everywhere, and what it covers.
fn alike(path: vello_cpu::kurbo::BezPath, transform: Affine) -> Option<f32> {
    let mask = LayerMask {
        path,
        ..mask(MaskMode::Add)
    };
    let (_, steps) = steps(std::slice::from_ref(&mask), transform).unwrap();
    uniform(&mask, &steps[0].1, transform, 40, 30)
}

#[test]
fn a_mask_whose_edge_misses_the_grid_covers_it_alike() {
    use vello_cpu::kurbo::Circle;
    let rect = |x0, y0, x1, y1| Rect::new(x0, y0, x1, y1).to_path(0.1);
    let at = Affine::IDENTITY;
    // On the grid's own border, past it, and wound the other way.
    assert_eq!(alike(rect(0.0, 0.0, 40.0, 30.0), at), Some(1.0));
    assert_eq!(alike(rect(-5.0, -5.0, 99.0, 99.0), at), Some(1.0));
    let flipped = Affine::new([-1.0, 0.0, 0.0, 1.0, 40.0, 0.0]);
    assert_eq!(alike(rect(0.0, 0.0, 40.0, 30.0), flipped), Some(1.0));
    // A circle round the grid whose curves miss it.
    let round = Circle::new((20.0, 15.0), 200.0).to_path(0.1);
    assert_eq!(alike(round, at), Some(1.0));
    // Beside the grid, and round it without holding it.
    assert_eq!(alike(rect(40.0, 0.0, 60.0, 30.0), at), Some(0.0));
    let mut ring = rect(-20.0, -20.0, 60.0, 50.0);
    ring.extend(rect(-10.0, 40.0, 50.0, -10.0).reverse_subpaths());
    assert!(matches!(alike(ring, at), Some(c) if c == 0.0 || c == 1.0));
    // An edge a hair inside, and one through the middle.
    assert_eq!(alike(rect(1e-9, 0.0, 40.0, 30.0), at), None);
    assert_eq!(alike(rect(0.0, 0.0, 40.0, 15.0), at), None);
}

#[test]
fn a_part_left_open_is_closed_as_a_fill_closes_it() {
    let mut open = vello_cpu::kurbo::BezPath::new();
    open.move_to((-1.0, -1.0));
    open.line_to((90.0, -1.0));
    open.line_to((90.0, 80.0));
    // Closed by a line through the grid.
    assert_eq!(alike(open.clone(), Affine::IDENTITY), None);
    open.line_to((-1.0, 80.0));
    assert_eq!(alike(open, Affine::IDENTITY), Some(1.0));
}

#[test]
fn uniform_masks_combine_as_one_number() {
    let whole = LayerMask {
        path: Rect::new(0.0, 0.0, 40.0, 30.0).to_path(0.1),
        ..mask(MaskMode::Add)
    };
    let faint = LayerMask {
        opacity: 0.3,
        inverted: true,
        mode: MaskMode::Subtract,
        path: Rect::new(50.0, 0.0, 60.0, 9.0).to_path(0.1),
        ..whole.clone()
    };
    let half = LayerMask {
        path: Rect::new(0.0, 0.0, 20.0, 30.0).to_path(0.1),
        mode: MaskMode::Intersect,
        ..whole.clone()
    };
    let soft = LayerMask {
        feather: [2.0; 2],
        ..whole.clone()
    };
    let past = |masks: &[LayerMask]| {
        let (start, all) = steps(masks, Affine::IDENTITY).unwrap();
        let (start, left) = past_uniform(start, all, Affine::IDENTITY, 40, 30);
        (start, left.len())
    };
    assert_eq!(past(std::slice::from_ref(&whole)), (1.0, 0));
    assert_eq!(past(&[whole.clone(), faint.clone()]), (1.0 - 0.3, 0));
    assert_eq!(past(&[whole.clone(), half.clone(), faint]), (1.0, 2));
    // A feather brings the edge in from outside the grid.
    assert_eq!(past(&[soft]), (0.0, 1));
}
