//! Unit tests for `src/quantize.rs`: what the palette keeps and joins.

use super::*;

/// A grid of the given colours, `count` pixels each, all opaque.
fn picture(colours: &[([u8; 3], usize)]) -> (Grid<Lab>, Grid<bool>) {
    let cells: Vec<Lab> = colours
        .iter()
        .flat_map(|(c, n)| std::iter::repeat_n(Lab::from_srgb(*c), *n))
        .collect();
    let width = cells.len();
    (
        Grid {
            width,
            height: 1,
            cells,
        },
        Grid::filled(width, 1, true),
    )
}

#[test]
fn a_rare_distinct_colour_gets_its_own_entry() {
    let (lab, opaque) = picture(&[
        ([120, 120, 130], 20_000),
        ([250, 250, 250], 10_000),
        ([138, 28, 170], 40),
    ]);
    let palette = palette(&lab, &opaque, 8.0, None, 3);
    let violet = Lab::from_srgb([138, 28, 170]);
    assert_eq!(palette.len(), 3, "{palette:?}");
    assert!(
        palette.iter().any(|c| delta_e_2000(*c, violet) < 1.0),
        "{palette:?}"
    );
}

#[test]
fn colours_closer_than_the_merge_distance_are_one() {
    let (lab, opaque) = picture(&[
        ([120, 120, 130], 5_000),
        ([123, 121, 131], 5_000),
        ([20, 20, 20], 3_000),
    ]);
    assert_eq!(palette(&lab, &opaque, 8.0, None, 3).len(), 2);
}

#[test]
fn the_most_colours_asked_for_is_held() {
    let (lab, opaque) = picture(&[
        ([255, 0, 0], 1_000),
        ([0, 255, 0], 1_000),
        ([0, 0, 255], 1_000),
        ([255, 255, 255], 1_000),
    ]);
    assert_eq!(palette(&lab, &opaque, 8.0, Some(2), 3).len(), 2);
    assert_eq!(palette(&lab, &opaque, 8.0, None, 3).len(), 4);
}

#[test]
fn colours_under_the_floor_seed_nothing() {
    let (lab, opaque) = picture(&[([200, 200, 200], 5_000), ([0, 0, 255], 2)]);
    assert_eq!(palette(&lab, &opaque, 8.0, None, 3).len(), 1);
}

#[test]
fn transparent_pixels_take_no_colour() {
    let (lab, mut opaque) = picture(&[([10, 10, 10], 4)]);
    opaque.cells[1] = false;
    let classes = assign(&lab, &opaque, &[Lab::from_srgb([0, 0, 0])]);
    assert_eq!(classes.cells, vec![0, TRANSPARENT, 0, 0]);
}
