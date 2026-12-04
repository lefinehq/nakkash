//! Unit tests for `src/regions.rs`: labelling, fringes and specks.

use super::*;

/// A grid from rows of digits, one class a digit.
fn classes(rows: &[&str]) -> Grid<u16> {
    let width = rows[0].len();
    let cells = rows
        .iter()
        .flat_map(|r| r.bytes().map(|b| u16::from(b - b'0')))
        .collect();
    Grid {
        width,
        height: rows.len(),
        cells,
    }
}

#[test]
fn regions_are_4_connected() {
    let regions = label(&classes(&["0101", "1010", "0000"]));
    // The 1s touch only at corners: four regions, and the 0s are three.
    assert_eq!(regions.count, 7);
    let pairs = adjacency(&regions);
    assert!(pairs.iter().all(|(a, b, n)| a < b && *n > 0), "{pairs:?}");
}

#[test]
fn specks_join_their_closest_neighbour_and_distinct_ones_stay() {
    // 0 grey, 1 a darker grey speck, 2 a violet speck, both 4 px.
    let mut grid = classes(&[
        "00000000", "01100000", "01100000", "00000000", "00000220", "00000220", "00000000",
    ]);
    let palette = [
        Lab::from_srgb([128, 128, 128]),
        Lab::from_srgb([96, 96, 96]),
        Lab::from_srgb([138, 28, 170]),
    ];
    let colours: Vec<[u8; 3]> = palette.iter().map(|c| c.to_srgb()).collect();
    despeckle(
        &mut grid,
        &palette,
        &colours,
        Despeckle {
            min_area: 16,
            keep: crate::KEEP,
        },
    );
    assert!(!grid.cells.contains(&1), "the grey speck joined");
    assert_eq!(
        grid.cells.iter().filter(|c| **c == 2).count(),
        4,
        "the violet one stayed"
    );
    assert_eq!(keep_floor(16), 3);
    assert_eq!(keep_floor(80), 10);
}

#[test]
fn a_speck_under_the_floor_joins_however_distinct() {
    let mut grid = classes(&["0000", "0200", "0000"]);
    let palette = [
        Lab::from_srgb([128, 128, 128]),
        Lab::default(),
        Lab::from_srgb([138, 28, 170]),
    ];
    let colours: Vec<[u8; 3]> = palette.iter().map(|c| c.to_srgb()).collect();
    despeckle(
        &mut grid,
        &palette,
        &colours,
        Despeckle {
            min_area: 16,
            keep: crate::KEEP,
        },
    );
    assert!(grid.cells.iter().all(|c| *c == 0));
}

#[test]
fn a_rim_of_mixed_colour_goes_to_the_two_it_mixes() {
    // White (0) | a grey rim (1) one pixel wide | black (2).
    let mut grid = classes(&["00001222", "00001222", "00001222", "00001222"]);
    let colours = [[255, 255, 255], [120, 120, 120], [0, 0, 0]];
    let rgb = Grid::from_fn(8, 4, |x, _| match x {
        0..4 => [255, 255, 255],
        4 => [100, 100, 100],
        _ => [0, 0, 0],
    });
    dissolve_fringes(&mut grid, &rgb, &colours);
    assert!(!grid.cells.contains(&1), "{:?}", grid.cells);
    // Closer to black than to white: the rim's pixels went to black.
    assert_eq!(grid.at(4, 0), 2);
}

#[test]
fn a_thin_line_of_its_own_colour_is_not_a_rim() {
    // A red line one pixel wide on white: red is no mix of white.
    let mut grid = classes(&["00000", "11111", "00000"]);
    let rgb = Grid::from_fn(5, 3, |_, y| {
        if y == 1 {
            [220, 20, 20]
        } else {
            [255, 255, 255]
        }
    });
    dissolve_fringes(&mut grid, &rgb, &[[255, 255, 255], [220, 20, 20]]);
    assert_eq!(grid.cells.iter().filter(|c| **c == 1).count(), 5);
}

#[test]
fn a_small_mix_of_two_neighbours_is_never_distinct() {
    // A 4 px region of mid grey between white (0) and black (2), thicker
    // than a fringe, distinct from both by far.
    let mut grid = classes(&["000222", "011222", "011222", "000222"]);
    let palette = [
        Lab::from_srgb([255, 255, 255]),
        Lab::from_srgb([128, 128, 128]),
        Lab::from_srgb([0, 0, 0]),
    ];
    let colours: Vec<[u8; 3]> = palette.iter().map(|c| c.to_srgb()).collect();
    despeckle(
        &mut grid,
        &palette,
        &colours,
        Despeckle {
            min_area: 16,
            keep: crate::KEEP,
        },
    );
    assert!(!grid.cells.contains(&1), "{:?}", grid.cells);
}
