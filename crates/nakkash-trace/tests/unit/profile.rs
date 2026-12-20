//! Unit tests for `src/profile.rs`: tapers fitted to widths, and dips.

use super::*;

/// Widths every half pixel along a line `length` long drawn by `profile`.
fn drawn(profile: &Profile, length: f64) -> Vec<(f64, f64)> {
    (0..=(2.0 * length) as usize)
        .map(|k| {
            let s = k as f64 / 2.0;
            (s, profile.at(s, length))
        })
        .collect()
}

#[test]
fn a_constant_width_fits_without_a_taper() {
    let samples: Vec<(f64, f64)> = (0..40).map(|k| (f64::from(k), 3.0)).collect();
    let fitted = fit(&samples, 39.0);
    assert!((fitted.width - 3.0).abs() < 0.02, "{fitted:?}");
    assert!(!fitted.taper.changes(), "{fitted:?}");
}

#[test]
fn a_tapered_line_is_fitted_back_to_its_taper() {
    let mut truth = Profile::constant(5.0);
    truth.taper.start = TaperEnd {
        length: 12.0,
        width: 0.2,
        ease: 0.5,
    };
    truth.taper.end = TaperEnd {
        length: 20.0,
        width: 0.0,
        ease: -0.5,
    };
    let samples = drawn(&truth, 60.0);
    let fitted = fit(&samples, 60.0);
    assert!(fitted.worst(&samples, 60.0) < 0.1, "{fitted:?}");
    assert!((fitted.width - 5.0).abs() < 0.1, "{fitted:?}");
}

#[test]
fn a_dip_between_two_swells_is_a_valley() {
    let widths: Vec<f64> = (0..41)
        .map(|k| 2.0 + 2.0 * (f64::from(k) * std::f64::consts::PI / 20.0).sin().abs())
        .collect();
    let at = valley(&widths, 3).expect("a valley");
    assert_eq!(at, 20);
    assert_eq!(valley(&[1.0, 2.0, 3.0, 2.0, 1.0], 1), None, "one swell");
}
