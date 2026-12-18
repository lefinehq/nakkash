//! Unit tests for `src/model.rs`.

use serde::Serialize;
use strum::IntoEnumIterator;

use super::*;

/// The name `--json` gives `value`: a string, or the object of a variant with data.
fn json_name(value: &impl Serialize) -> String {
    match serde_json::to_value(value).unwrap() {
        serde_json::Value::String(name) => name,
        other => other.to_string(),
    }
}

/// Every variant of `E` prints as `--json` names it.
fn prints_as_json<E: IntoEnumIterator + Serialize + std::fmt::Display>() {
    for variant in E::iter() {
        assert_eq!(variant.to_string(), json_name(&variant));
    }
}

#[test]
fn names_are_the_json_names() {
    prints_as_json::<Reason>();
    prints_as_json::<LayerKind>();
    prints_as_json::<BlendMode>();
    prints_as_json::<TrackMatte>();
    prints_as_json::<Interpolation>();
    assert_eq!(LayerKind::from(6).to_string(), r#"{"other":6}"#);
    assert_eq!(ItemKind::Folder.to_string(), "folder");
}

/// A composition `duration` long whose markers are `regions`, each a
/// start and a length, the protected ones marked so.
fn with_regions(duration: f64, regions: &[(f64, f64, bool)]) -> Composition {
    Composition {
        markers: regions
            .iter()
            .map(|&(time, duration, protected_region)| CompMarker {
                time,
                marker: Marker {
                    duration,
                    protected_region,
                    ..Marker::default()
                },
            })
            .collect(),
        ..crate::test_support::build::comp(vec![], duration)
    }
}

/// A stretched composition plays its protected regions at their speed and
/// spreads the rest of its stretched length evenly over the time between
/// them (D223): 6 s with regions at 0–1 s and 3–4 s, stretched by 1.5 to
/// 9 s, leaves 7 s for the 4 s outside the regions, 1.75 times as long.
#[test]
fn a_stretch_plays_protected_regions_at_their_speed() {
    let comp = with_regions(
        6.0,
        &[(3.0, 1.0, true), (0.0, 1.0, true), (5.0, 0.5, false)],
    );
    let knots = comp.protected_time(1.5).expect("it has protected regions");
    let expected = [[0.0, 0.0], [1.0, 1.0], [4.5, 3.0], [5.5, 4.0], [9.0, 6.0]];
    assert_eq!(knots.len(), expected.len());
    for (knot, want) in knots.iter().zip(expected) {
        assert!((knot[0] - want[0]).abs() < 1e-9 && (knot[1] - want[1]).abs() < 1e-9);
    }
    // Inside a region a second of the layer is a second of the composition.
    assert!((along(&knots, 5.0) - 3.5).abs() < 1e-9);
    // Between regions it moves slower than the stretch alone would say.
    assert!((along(&knots, 2.75) - 2.0).abs() < 1e-9);
    // Held at the ends.
    assert_eq!(along(&knots, -1.0), 0.0);
    assert_eq!(along(&knots, 10.0), 6.0);
}

/// Overlapping regions count once, and a region past the end is cut there.
#[test]
fn protected_regions_merge_and_stop_at_the_end() {
    let comp = with_regions(4.0, &[(1.0, 1.0, true), (1.5, 1.0, true), (3.5, 2.0, true)]);
    let knots = comp.protected_time(2.0).expect("it has protected regions");
    // 2 s protected (1–2.5 s and 3.5–4 s), 2 s free over 8 − 2 = 6 s.
    let expected = [[0.0, 0.0], [3.0, 1.0], [4.5, 2.5], [7.5, 3.5], [8.0, 4.0]];
    assert_eq!(knots.len(), expected.len());
    for (knot, want) in knots.iter().zip(expected) {
        assert!((knot[0] - want[0]).abs() < 1e-9 && (knot[1] - want[1]).abs() < 1e-9);
    }
}

/// The stretch stays uniform without a protected region, at a stretch of
/// 1, on a layer running backwards, when the regions fill the composition,
/// or when the stretched length is too short to play them at their speed.
#[test]
fn a_stretch_stays_uniform_without_room_for_protected_regions() {
    let comp = with_regions(6.0, &[(0.0, 1.0, true), (3.0, 1.0, true)]);
    assert!(comp.protected_time(1.0).is_none());
    assert!(comp.protected_time(-1.5).is_none());
    assert!(comp.protected_time(2.0 / 6.0).is_none());
    assert!(comp.protected_time(0.5).is_some());
    assert!(
        with_regions(6.0, &[(0.0, 1.0, false)])
            .protected_time(1.5)
            .is_none()
    );
    assert!(
        with_regions(2.0, &[(0.0, 2.0, true)])
            .protected_time(1.5)
            .is_none()
    );
}
