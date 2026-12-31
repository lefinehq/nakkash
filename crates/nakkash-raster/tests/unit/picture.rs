//! Unit tests for `src/picture.rs`.

use super::*;
use proptest::prelude::*;
use rstest::rstest;

const HALVES: &[u8] = include_bytes!("../fixtures/halves.jpg");
const HALVES_GREY: &[u8] = include_bytes!("../fixtures/halves-grey.jpg");

/// A 2x1 image: opaque red, then white at half alpha.
fn pair() -> Image {
    Image::new(2, 1, vec![255, 0, 0, 255, 255, 255, 255, 128]).unwrap()
}

/// The premultiplied pixel at `(x, y)`.
fn premultiplied(picture: &Picture, x: usize, y: usize) -> [u8; 4] {
    let pixel = picture.levels.full.data()[y * picture.width() as usize + x];
    [pixel.r, pixel.g, pixel.b, pixel.a]
}

#[test]
fn a_png_keeps_its_size_and_alpha_premultiplied() {
    let picture = Picture::decode(&pair().to_png().unwrap()).unwrap();
    assert_eq!((picture.width(), picture.height()), (2, 1));
    assert_eq!(premultiplied(&picture, 0, 0), [255, 0, 0, 255]);
    assert_eq!(premultiplied(&picture, 1, 0), [128, 128, 128, 128]);
}

#[rstest]
#[case::colour(HALVES, [220, 30, 30], [30, 60, 220])]
#[case::grey(HALVES_GREY, [87, 87, 87], [69, 69, 69])]
fn a_jpeg_is_opaque_rgb_whatever_its_colour_model(
    #[case] bytes: &[u8],
    #[case] left: [u8; 3],
    #[case] right: [u8; 3],
) {
    let picture = Picture::decode(bytes).unwrap();
    assert_eq!((picture.width(), picture.height()), (16, 8));
    // JPEG is lossy: each half lands within a few levels of its colour.
    for (x, want) in [(2, left), (13, right)] {
        let [r, g, b, a] = premultiplied(&picture, x, 4);
        assert_eq!(a, 255);
        for (got, want) in [r, g, b].into_iter().zip(want) {
            assert!(got.abs_diff(want) <= 6, "x {x}: {got} vs {want}");
        }
    }
}

#[rstest]
#[case::empty(0, 0)]
#[case::too_wide(65_536, 1)]
fn a_picture_the_rasteriser_cannot_hold_is_out_of_range(#[case] width: u32, #[case] height: u32) {
    let image = Image::new(width, height, vec![0; width as usize * height as usize * 4]).unwrap();
    let e = Picture::from_image(&image).unwrap_err();
    assert_eq!(e.kind, Kind::OutOfRange);
    assert_eq!(e.expected.as_deref(), Some("1 to 65535 pixels a side"));
}

/// A `side` by `side` checkerboard of single black and white pixels.
fn checker(side: u32) -> Picture {
    let pixels = (0..side * side)
        .flat_map(|i| match (i % side + i / side) % 2 {
            0 => [0, 0, 0, 255],
            _ => [255, 255, 255, 255],
        })
        .collect();
    Picture::from_image(&Image::new(side, side, pixels).unwrap()).unwrap()
}

#[test]
fn each_half_averages_the_two_by_two_under_it_down_to_one_pixel() {
    // Opaque red beside transparent, then two greys: 4x2 halves to 2x1, 1x1.
    let image = Image::new(
        4,
        2,
        [
            [255, 0, 0, 255],
            [0, 0, 0, 0],
            [100, 100, 100, 255],
            [200, 200, 200, 255],
        ]
        .repeat(2)
        .concat(),
    )
    .unwrap();
    let picture = Picture::from_image(&image).unwrap();
    let halves = halves(&picture.levels.full);
    let sizes: Vec<(u16, u16)> = halves.iter().map(|p| (p.width(), p.height())).collect();
    assert_eq!(sizes, [(2, 1), (1, 1)]);
    let rgba = |p: &Pixmap, i: usize| {
        let c = p.data()[i];
        [c.r, c.g, c.b, c.a]
    };
    // Premultiplied: the transparent pixel adds alpha 0 and no colour.
    assert_eq!(rgba(&halves[0], 0), [128, 0, 0, 128]);
    assert_eq!(rgba(&halves[0], 1), [150, 150, 150, 255]);
    assert_eq!(rgba(&halves[1], 0), [139, 75, 75, 192]);
}

#[rstest]
#[case::full_size(1.0, 64)]
#[case::just_over_half(0.6, 64)]
#[case::under_half(0.4, 32)]
#[case::a_tenth(0.1, 8)]
#[case::past_the_last_level(1e-9, 1)]
#[case::degenerate(0.0, 64)]
fn a_picture_drawn_small_is_sampled_from_the_copy_its_size_needs(
    #[case] step: f64,
    #[case] side: u32,
) {
    let (_, width, height) = checker(64).paint(step);
    assert_eq!((width, height), (side, side));
}

#[test]
fn a_fine_pattern_drawn_small_averages_instead_of_aliasing() {
    use crate::{Frame, ImageDraw, Node, RenderOptions, render_with};
    use vello_cpu::kurbo::Rect;
    let frame = Frame {
        nodes: vec![Node::Image(ImageDraw {
            picture: checker(64),
            rect: Rect::new(0.0, 0.0, 8.0, 8.0),
        })],
        ..Frame::default()
    };
    let image = render_with(&frame, 8, 8, RenderOptions::GOLDEN).unwrap();
    for pixel in image.pixels().chunks_exact(4) {
        assert!(pixel[0].abs_diff(128) <= 2, "{pixel:?}");
    }
}

/// `grid`'s premultiplied pixels, row by row.
fn grid_pixels(grid: &OnGrid) -> Vec<[u8; 4]> {
    let ImageSource::Pixmap(pixels) = &grid.paint.image else {
        panic!("a pixmap");
    };
    pixels.data().iter().map(|p| [p.r, p.g, p.b, p.a]).collect()
}

#[rstest]
#[case::turned(Affine::rotate(0.3).then_scale(0.5))]
#[case::full_size(Affine::translate((2.0, 3.0)))]
#[case::drawn_larger(Affine::scale(2.0))]
#[case::flat(Affine::scale_non_uniform(0.5, 0.0))]
fn only_a_picture_drawn_small_without_a_turn_goes_on_the_grid(#[case] placed: Affine) {
    assert!(checker(8).on_grid(placed, (64, 64)).is_none());
}

#[test]
fn a_picture_halved_on_the_grid_is_the_tent_mean_of_its_pixels() {
    // A 4x1 row, white, black, white, black, halved onto target x 2..4:
    // each target pixel's tent reaches two picture pixels either side of
    // its centre, weighing the four nearest 1/8, 3/8, 3/8, 1/8, of which
    // three are the picture's.
    let row = Image::new(
        4,
        1,
        [[255, 255, 255, 255], [0, 0, 0, 255]].repeat(2).concat(),
    );
    let picture = Picture::from_image(&row.unwrap()).unwrap();
    let placed = Affine::translate((2.0, 0.0)) * Affine::scale_non_uniform(0.5, 1.0);
    let grid = picture.on_grid(placed, (8, 1)).unwrap();
    assert_eq!((grid.x, grid.y, grid.width, grid.height), (2, 0, 2, 1));
    // 3/8 + 1/8 white of the 7/8 on the picture, then 3/8 of 7/8.
    assert_eq!(
        grid_pixels(&grid),
        [[146, 146, 146, 255], [109, 109, 109, 255]]
    );
}

/// A picture ends where a rectangle of its size would: a pixel it covers in
/// part shows that part of it, and nothing past its sides shows at all,
/// whichever way it is flipped.
#[rstest]
#[case::on_the_grid(2.0, 0.5, &[(2, 255), (3, 255)])]
#[case::between_pixels(2.25, 0.5, &[(2, 191), (3, 255), (4, 64)])]
#[case::flipped(4.25, -0.5, &[(2, 191), (3, 255), (4, 64)])]
#[case::thinner_than_a_pixel(2.25, 0.1, &[(2, 102)])]
fn a_small_picture_covers_its_edge_pixels_as_a_rectangle_does(
    #[case] x: f64,
    #[case] scale: f64,
    #[case] covers: &[(i64, u8)],
) {
    let white = Image::new(4, 1, vec![255; 16]).unwrap();
    let placed = Affine::translate((x, 0.0)) * Affine::scale_non_uniform(scale, 1.0);
    let picture = Picture::from_image(&white).unwrap();
    let grid = picture.on_grid(placed, (8, 1)).unwrap();
    let drawn: Vec<(i64, [u8; 4])> = (grid.x..).zip(grid_pixels(&grid)).collect();
    let expected: Vec<(i64, [u8; 4])> = covers.iter().map(|&(x, a)| (x, [a; 4])).collect();
    assert_eq!(drawn, expected);
}

#[test]
fn a_fine_pattern_on_the_grid_averages_and_keeps_an_edge_sharp() {
    // A 64x64 checker drawn at 8x8 is mid grey inside its edge pixels.
    let grid = checker(64).on_grid(Affine::scale(0.125), (8, 8)).unwrap();
    assert_eq!((grid.x, grid.y, grid.width, grid.height), (0, 0, 8, 8));
    let pixels = grid_pixels(&grid);
    for y in 1..7 {
        for x in 1..7 {
            let pixel = pixels[y * 8 + x];
            assert!(pixel[0].abs_diff(128) <= 1 && pixel[3] == 255, "{pixel:?}");
        }
    }
    // A hard black-to-white edge on a target pixel boundary, quartered:
    // the pixels either side read only an eighth across it.
    let pixels = (0..256u32)
        .flat_map(|i| {
            if i % 16 < 8 {
                [0, 0, 0, 255]
            } else {
                [255, 255, 255, 255]
            }
        })
        .collect();
    let edge = Picture::from_image(&Image::new(16, 16, pixels).unwrap()).unwrap();
    let grid = edge.on_grid(Affine::scale(0.25), (4, 4)).unwrap();
    let row: Vec<[u8; 4]> = grid_pixels(&grid)[4..8].to_vec();
    assert_eq!(
        row,
        [
            [0, 0, 0, 255],
            [32, 32, 32, 255],
            [223, 223, 223, 255],
            [255, 255, 255, 255]
        ]
    );
}

#[test]
fn only_the_target_pixels_are_made() {
    // Half of a 64x64 picture drawn small hangs past the target's left side.
    let grid = checker(64)
        .on_grid(Affine::translate((-16.0, 0.0)) * Affine::scale(0.5), (8, 8))
        .unwrap();
    assert_eq!((grid.x, grid.y, grid.width, grid.height), (0, 0, 8, 8));
    let none = checker(64).on_grid(Affine::translate((100.0, 0.0)) * Affine::scale(0.5), (8, 8));
    assert!(none.is_none());
}

#[test]
fn pictures_are_equal_by_their_pixels_and_debug_by_their_size() {
    let a = Picture::from_image(&pair()).unwrap();
    let b = Picture::from_image(&pair()).unwrap();
    let other = Picture::from_image(&Image::new(2, 1, vec![0; 8]).unwrap()).unwrap();
    assert_eq!(a, a.clone());
    assert_eq!(a, b);
    assert_ne!(a, other);
    assert_eq!(format!("{a:?}"), "Picture(2x1)");
}

#[test]
fn media_alpha_interprets_straight_premultiplied_and_ignored_pixels() {
    use crate::{Color, Frame, ImageDraw, Node, RenderOptions, render_with};
    use vello_cpu::kurbo::Rect;

    // 1) Black-matted premultiplied avoids double premultiplication, preserves
    //    low alpha, and clamps RGB above alpha.
    let img = Image::new(
        3,
        1,
        vec![
            100, 50, 25, 128, // premultiplied over black
            10, 10, 10, 10, // low alpha
            200, 50, 10, 80, // RGB > A clamps to A
        ],
    )
    .unwrap();
    let straight = Picture::from_image_with_alpha(&img, MediaAlpha::Straight).unwrap();
    let premul =
        Picture::from_image_with_alpha(&img, MediaAlpha::Premultiplied([0, 0, 0])).unwrap();
    let ignored = Picture::from_image_with_alpha(&img, MediaAlpha::Ignore).unwrap();

    assert_eq!(premultiplied(&premul, 0, 0), [100, 50, 25, 128]);
    assert_eq!(premultiplied(&premul, 1, 0), [10, 10, 10, 10]);
    assert_eq!(premultiplied(&premul, 2, 0), [80, 50, 10, 80]);
    assert_ne!(straight.content_id(), premul.content_id());
    assert_ne!(premul.content_id(), ignored.content_id());
    assert_ne!(straight.content_id(), ignored.content_id());

    // Render straight vs premultiplied over opaque blue background [0, 0, 200].
    let render_over_blue = |picture: Picture, w: u32| {
        let frame = Frame {
            background: Some(Color::rgba(0.0, 0.0, 200.0 / 255.0, 1.0)),
            nodes: vec![Node::Image(ImageDraw {
                picture,
                rect: Rect::new(0.0, 0.0, f64::from(w), 1.0),
            })],
            ..Frame::default()
        };
        render_with(&frame, w, 1, RenderOptions::GOLDEN).unwrap()
    };
    let s_out = render_over_blue(straight, 3);
    let p_out = render_over_blue(premul, 3);
    // For pixel 0 ([100, 50, 25, 128]), premul keeps R=100 while straight doubles down to ~50.
    assert!(
        p_out.pixel(0, 0).unwrap()[0].abs_diff(100) <= 1,
        "{p_out:?}"
    );
    assert!(s_out.pixel(0, 0).unwrap()[0].abs_diff(50) <= 1, "{s_out:?}");
    // Low-alpha pixel keeps R=10 rather than being crushed near 0.
    assert!(p_out.pixel(1, 0).unwrap()[0].abs_diff(10) <= 1, "{p_out:?}");
    assert!(s_out.pixel(1, 0).unwrap()[0] <= 1, "{s_out:?}");

    // 2) White-matted premultiplied un-mattes cleanly, and a=0 clears to zero.
    let white_img = Image::new(2, 1, vec![255, 127, 127, 128, 255, 255, 255, 0]).unwrap();
    let white_premul =
        Picture::from_image_with_alpha(&white_img, MediaAlpha::Premultiplied([255, 255, 255]))
            .unwrap();
    assert_eq!(premultiplied(&white_premul, 0, 0), [128, 0, 0, 128]);
    assert_eq!(premultiplied(&white_premul, 1, 0), [0, 0, 0, 0]);

    // 3) Ignore treats every pixel as opaque.
    let transparent = Image::new(1, 1, vec![200, 100, 50, 0]).unwrap();
    let opaque = Picture::from_image_with_alpha(&transparent, MediaAlpha::Ignore).unwrap();
    assert_eq!(premultiplied(&opaque, 0, 0), [200, 100, 50, 255]);
}

proptest! {
    #[test]
    fn decoding_never_panics(
        format in prop::sample::select(vec![&b""[..], b"\x89PNG\r\n\x1a\n", &[0xFF, 0xD8, 0xFF]]),
        rest in prop::collection::vec(any::<u8>(), 0..256),
    ) {
        let bytes = [format, &rest[..]].concat();
        let _ = Picture::decode(&bytes);
    }
}
