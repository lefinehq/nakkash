//! A place on the canvas read as a draft says it.

use nakkash_raster::kurbo::Vec2;
use rstest::rstest;

use super::*;

fn at(place: Affine) -> Sample {
    Sample {
        place,
        opacity: 1.0,
        bounds: Rect::ZERO,
        frame: 0.0,
        seconds: 0.0,
        words: None,
    }
}

fn turned(degrees: f64) -> Affine {
    Affine::rotate(degrees.to_radians())
}

#[test]
fn a_turn_past_half_goes_on_without_a_jump() {
    let samples: Vec<Sample> = (0..80).map(|i| at(turned(f64::from(i) * 10.0))).collect();
    let samples: Vec<&Sample> = samples.iter().collect();
    let (poses, _) = poses(&samples, Point::ZERO).unwrap();
    assert!((poses[79].turn - 790.0).abs() < 1e-6, "{}", poses[79].turn);
}

#[rstest]
#[case::slanted(Affine::skew(0.2, 0.0))]
#[case::grown_after_its_turn(Affine::scale_non_uniform(2.0, 1.0) * turned(30.0))]
fn what_is_slanted_has_no_pose(#[case] place: Affine) {
    assert!(poses(&[&at(place)], Point::ZERO).is_none());
}

#[test]
fn a_mirrored_picture_is_flipped_before_its_turn() {
    let place = Affine::translate(Vec2::new(10.0, 20.0))
        * turned(30.0)
        * Affine::scale_non_uniform(2.0, -3.0);
    let (poses, mirrored) = poses(&[&at(place)], Point::ZERO).unwrap();
    assert!(mirrored);
    assert_eq!(poses[0].centre, Point::new(10.0, 20.0));
    assert!((poses[0].scale[0] - 2.0).abs() < 1e-9 && (poses[0].scale[1] - 3.0).abs() < 1e-9);
    assert!((poses[0].turn - 30.0).abs() < 1e-9);
}

#[test]
fn a_picture_of_no_size_keeps_its_turn() {
    let places = [turned(40.0), turned(40.0) * Affine::scale(0.0)];
    let samples = places.map(at);
    let (poses, _) = poses(&[&samples[0], &samples[1]], Point::ZERO).unwrap();
    assert!((poses[1].turn - 40.0).abs() < 1e-9);
}

#[test]
fn a_run_ends_where_a_frame_is_missing() {
    let shown = Some(at(Affine::IDENTITY));
    let samples = [None, shown.clone(), shown.clone(), None, shown];
    assert_eq!(runs(&samples), [1..3, 4..5]);
}
