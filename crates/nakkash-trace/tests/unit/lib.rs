//! Unit tests for `src/lib.rs`: the steps between the modules.

use super::*;

#[test]
fn runs_split_a_ring_where_it_is_false() {
    assert_eq!(
        runs(&[true, false, true, true, false]),
        vec![vec![2, 3], vec![0]]
    );
    assert_eq!(runs(&[true, true]), vec![vec![0, 1]]);
    assert!(runs(&[false, false]).is_empty());
}

#[test]
fn a_boundary_deep_in_the_ink_is_covered() {
    let ink = Grid::from_fn(6, 6, |x, _| (1..5).contains(&x));
    assert!(under_ink(&ink, &[[3, 1], [3, 2], [3, 3]]));
    assert!(!under_ink(&ink, &[[1, 1], [1, 2]]), "at the ink's edge");
}

#[test]
fn the_background_is_what_most_of_the_border_is() {
    let class = Grid::from_fn(5, 5, |x, y| {
        u16::from(x == 2 && y == 2) + u16::from(x == 0) * 2
    });
    assert_eq!(background_of(&class), Some(0));
}

#[test]
fn options_out_of_range_are_refused() {
    let bad = [
        Options {
            tolerance: 0.0,
            ..Options::default()
        },
        Options {
            colors: Some(0),
            ..Options::default()
        },
        Options {
            corner: 200.0,
            ..Options::default()
        },
        Options {
            palette: Some(Vec::new()),
            ..Options::default()
        },
        Options {
            ink_width: Some(0.5),
            ..Options::default()
        },
    ];
    for options in bad {
        let e = check(&options).unwrap_err();
        assert_eq!(e.kind, Kind::OutOfRange, "{e}");
    }
    assert!(check(&Options::default()).is_ok());
}

#[test]
fn a_picture_over_the_budget_is_refused() {
    assert_eq!(
        within_budget(100, 100, BYTES_PER_PIXEL, 1 << 30).unwrap(),
        100 * 100 * BYTES_PER_PIXEL
    );
    let e = within_budget(4000, 4000, BYTES_PER_PIXEL, 1 << 30).unwrap_err();
    assert_eq!(e.kind, Kind::OutOfRange, "{e}");
}
