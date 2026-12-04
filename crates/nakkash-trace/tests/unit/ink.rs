//! Unit tests for `src/ink.rs`: ink by width, and fills under it.

use super::*;

/// A 60 × 40 picture of class 0 with a 4 px line and a 24 px block of
/// class 1.
fn line_and_block() -> Grid<u16> {
    Grid::from_fn(60, 40, |x, y| {
        let line = (4..8).contains(&y) && (2..58).contains(&x);
        let block = (12..36).contains(&y) && (20..44).contains(&x);
        u16::from(line || block)
    })
}

#[test]
fn a_thin_band_is_ink_and_a_wide_one_is_a_fill() {
    let split = split(&line_and_block(), 1, Some(8.0));
    assert!(split.ink.at(30, 5), "the line is ink");
    assert!(!split.ink.at(32, 24), "the block's middle is not");
    assert!(!split.ink.at(20, 12), "nor its corner");
    assert!(!split.ink.at(0, 0), "nor the paper");
}

#[test]
fn the_width_is_measured_when_not_given() {
    // The line is 4 px, the block 24: three times the typical line.
    let split = split(&line_and_block(), 1, None);
    assert!((split.width - 12.0).abs() <= 3.0, "{}", split.width);
    assert!(split.ink.at(30, 5) && !split.ink.at(32, 24));
}

#[test]
fn the_fills_meet_under_the_ink() {
    // Classes 0 and 2 either side of a 4 px line of class 1.
    let class = Grid::from_fn(20, 10, |x, _| match x {
        0..8 => 0u16,
        8..12 => 1,
        _ => 2,
    });
    let ink = class.map(|c| c == 1);
    let under = under(&class, &ink);
    assert_eq!(under.cells.iter().filter(|c| **c == 0).count(), 100);
    assert_eq!(under.cells.iter().filter(|c| **c == 2).count(), 100);
}

#[test]
fn the_darkest_neutral_is_the_ink() {
    let palette = [
        Lab::from_srgb([250, 250, 250]),
        Lab::from_srgb([10, 10, 12]),
        Lab::from_srgb([40, 20, 120]),
    ];
    assert_eq!(choose(&palette, Ink::Auto), Some(1));
    assert_eq!(choose(&palette, Ink::Off), None);
    assert_eq!(choose(&palette, Ink::Colour([50, 30, 130])), Some(2));
    // A saturated dark colour is never the ink by default.
    assert_eq!(choose(&palette[2..], Ink::Auto), None);
}
