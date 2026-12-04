//! Unit tests for `src/colour.rs`: the Lab conversion and CIEDE2000.

use rstest::rstest;

use super::*;

/// Pairs from Sharma, Wu and Dalal's CIEDE2000 test data, with their
/// published differences.
#[rstest]
#[case([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425)]
#[case([50.0, 0.0, 0.0], [50.0, -1.0, 2.0], 2.3669)]
#[case([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492)]
#[case([60.2574, -34.0099, 36.2677], [60.4626, -34.1751, 39.4387], 1.2644)]
#[case([2.0776, 0.0795, -1.1350], [0.9033, -0.0636, -0.5514], 0.9082)]
fn ciede2000_matches_the_published_pairs(
    #[case] one: [f32; 3],
    #[case] two: [f32; 3],
    #[case] expected: f64,
) {
    let lab = |c: [f32; 3]| Lab {
        l: c[0],
        a: c[1],
        b: c[2],
    };
    let d = delta_e_2000(lab(one), lab(two));
    assert!((d - expected).abs() < 2e-4, "{d} against {expected}");
    assert!(
        (delta_e_2000(lab(two), lab(one)) - d).abs() < 1e-9,
        "symmetric"
    );
}

#[test]
fn every_grey_and_primary_survives_the_round_trip() {
    let mut colours: Vec<[u8; 3]> = (0..=255u8).map(|v| [v, v, v]).collect();
    colours.extend([
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [138, 28, 170],
        [18, 2, 28],
        [250, 250, 249],
    ]);
    for c in colours {
        assert_eq!(Lab::from_srgb(c).to_srgb(), c, "{c:?}");
    }
}

#[test]
fn white_and_black_sit_at_the_ends_of_lightness() {
    let white = Lab::from_srgb([255, 255, 255]);
    let black = Lab::from_srgb([0, 0, 0]);
    assert!(
        (white.l - 100.0).abs() < 0.01 && white.chroma() < 0.01,
        "{white:?}"
    );
    assert!(black.l.abs() < 0.01, "{black:?}");
    assert_eq!(hex([255, 8, 170]), "#FF08AA");
}
