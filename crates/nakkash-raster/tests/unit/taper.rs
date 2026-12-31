use vello_cpu::kurbo::{self, Affine, BezPath, PathEl, Point, Rect, Shape};

use super::*;
use crate::style::{Cap, Dashes, Join, StrokeStyle};

/// A taper of a start ramp only, `length` long, narrowing to `width`.
fn start(length: f64, width: f64, ease: f64) -> Taper {
    Taper {
        start: TaperEnd {
            length,
            width,
            ease,
        },
        ..Taper::default()
    }
}

/// A wave alone.
fn wave(amount: f64, wavelength: f64, units: WaveUnits, phase: f64) -> Taper {
    Taper {
        wave: Wave {
            amount,
            wavelength,
            units,
            phase,
        },
        ..Taper::default()
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn line(from: (f64, f64), to: (f64, f64)) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(from);
    path.line_to(to);
    path
}

/// Whether `point` is inside the outline under the `nonzero` rule.
fn inside(outline: &BezPath, x: f64, y: f64) -> bool {
    outline.winding(Point::new(x, y)) != 0
}

/// The signed areas of each closed piece of an outline.
fn piece_areas(outline: &BezPath) -> Vec<f64> {
    let mut areas = Vec::new();
    let mut piece = BezPath::new();
    for el in outline.elements() {
        piece.push(*el);
        if let PathEl::ClosePath = el {
            areas.push(piece.area());
            piece = BezPath::new();
        }
    }
    areas
}

#[test]
fn a_straight_ramp_runs_from_0_to_1_in_step() {
    for i in 0..=10 {
        let u = f64::from(i) / 10.0;
        assert!(close(ramp(u, 0.0), u), "{u}");
    }
}

#[test]
fn every_ramp_starts_at_0_ends_at_1_and_never_falls() {
    for ease in [-1.0, -0.6, -0.2, 0.0, 0.3, 0.7, 1.0] {
        assert!(close(ramp(0.0, ease), 0.0), "{ease}");
        assert!(close(ramp(1.0, ease), 1.0), "{ease}");
        let mut last = 0.0;
        for i in 0..=1000 {
            let r = ramp(f64::from(i) / 1000.0, ease);
            assert!(r >= last - 1e-12, "ease {ease} falls at {i}");
            last = r;
        }
    }
}

#[test]
fn a_positive_ease_rounds_the_ramp_and_a_negative_one_points_it() {
    for u in [0.1, 0.3, 0.5, 0.8] {
        assert!(ramp(u, 0.5) > ramp(u, 0.0));
        assert!(ramp(u, 1.0) > ramp(u, 0.5));
        assert!(ramp(u, -0.5) < ramp(u, 0.0));
        assert!(ramp(u, -1.0) < ramp(u, -0.5));
    }
    // The fully rounded ramp is a quarter circle.
    assert!(close(ramp(0.5, 1.0), 0.75_f64.sqrt()));
    assert!(close(ramp(0.5, -1.0), 1.0 - 0.75_f64.sqrt()));
}

#[test]
fn an_ease_past_its_range_counts_as_its_end() {
    assert_eq!(ramp(0.4, 3.0), ramp(0.4, 1.0));
    assert_eq!(ramp(0.4, -3.0), ramp(0.4, -1.0));
    assert_eq!(ramp(-1.0, 0.0), 0.0);
    assert_eq!(ramp(2.0, 0.0), 1.0);
}

#[test]
fn a_start_ramp_narrows_the_start_to_its_width() {
    let taper = start(0.4, 0.25, 0.0);
    assert!(close(taper.share(0.0, 100.0), 0.25));
    assert!(close(taper.share(20.0, 100.0), 0.625));
    assert!(close(taper.share(40.0, 100.0), 1.0));
    assert!(close(taper.share(100.0, 100.0), 1.0));
}

#[test]
fn an_end_ramp_counts_back_from_the_end() {
    let taper = Taper {
        end: TaperEnd {
            length: 0.5,
            width: 0.0,
            ease: 0.0,
        },
        ..Taper::default()
    };
    assert!(close(taper.share(100.0, 100.0), 0.0));
    assert!(close(taper.share(75.0, 100.0), 0.5));
    assert!(close(taper.share(50.0, 100.0), 1.0));
    assert!(close(taper.share(0.0, 100.0), 1.0));
}

#[test]
fn overlapping_ramps_take_the_narrower_so_the_line_never_reaches_full_width() {
    let mut taper = start(1.0, 0.0, 0.0);
    taper.end = TaperEnd {
        length: 1.0,
        width: 0.0,
        ease: 0.0,
    };
    assert!(close(taper.share(50.0, 100.0), 0.5));
    assert!(close(taper.share(25.0, 100.0), 0.25));
    assert!(close(taper.share(75.0, 100.0), 0.25));
    let most = (0..=100)
        .map(|s| taper.share(f64::from(s), 100.0))
        .fold(0.0, f64::max);
    assert!(close(most, 0.5));
}

#[test]
fn a_ramp_in_px_keeps_its_length_whatever_the_line_s() {
    let mut taper = start(10.0, 0.0, 0.0);
    taper.units = TaperUnits::Px;
    assert!(close(taper.share(5.0, 100.0), 0.5));
    assert!(close(taper.share(5.0, 1000.0), 0.5));
    // A line shorter than the ramp never reaches its full width.
    assert!(close(taper.share(4.0, 4.0), 0.4));
}

#[test]
fn a_line_of_no_length_takes_the_narrower_end() {
    // In shares, ramps of no length leave the full width.
    let mut taper = start(0.5, 0.2, 0.0);
    assert!(close(taper.share(0.0, 0.0), 1.0));
    // In px, both ends lie on it.
    taper.units = TaperUnits::Px;
    taper.end = TaperEnd {
        length: 5.0,
        width: 0.6,
        ease: 0.0,
    };
    assert!(close(taper.share(0.0, 0.0), 0.2));
}

#[test]
fn widths_and_lengths_past_their_ranges_are_held_to_them() {
    let taper = start(3.0, 2.0, 0.0);
    assert!(close(taper.share(0.0, 100.0), 1.0));
    let taper = start(3.0, -1.0, 0.0);
    // The ramp reaches the whole line, from 0.
    assert!(close(taper.share(0.0, 100.0), 0.0));
    assert!(close(taper.share(50.0, 100.0), 0.5));
}

#[test]
fn a_wave_runs_from_a_crest_to_a_trough_of_its_amount() {
    let taper = wave(0.4, 20.0, WaveUnits::Px, 0.0);
    assert!(close(taper.share(0.0, 100.0), 1.0));
    assert!(close(taper.share(10.0, 100.0), 0.6));
    assert!(close(taper.share(20.0, 100.0), 1.0));
    assert!(close(taper.share(5.0, 100.0), 0.8));
}

#[test]
fn a_wave_in_cycles_fits_that_many_waves_in_the_line() {
    let taper = wave(1.0, 4.0, WaveUnits::Cycles, 0.0);
    // Four waves on 100 px: a trough every 25 px, half way.
    assert!(close(taper.share(12.5, 100.0), 0.0));
    assert!(close(taper.share(25.0, 100.0), 1.0));
    assert!(close(taper.share(25.0, 200.0), 0.0));
}

#[test]
fn a_growing_phase_moves_the_crests_back_towards_the_start() {
    let taper = wave(1.0, 40.0, WaveUnits::Px, 90.0);
    // A quarter wave on: the crest that was at 40 px is at 30 px.
    assert!(close(taper.share(30.0, 100.0), 1.0));
    assert!(close(taper.share(10.0, 100.0), 0.0));
}

#[test]
fn a_wave_multiplies_the_ramps() {
    let mut taper = start(0.5, 0.0, 0.0);
    taper.wave = wave(0.5, 20.0, WaveUnits::Px, 0.0).wave;
    assert!(close(taper.share(10.0, 100.0), 0.2 * 0.5));
}

#[test]
fn a_taper_changes_a_line_only_when_a_ramp_narrows_it_or_a_wave_moves_it() {
    assert!(!Taper::default().changes());
    assert!(!start(0.5, 1.0, 0.0).changes());
    assert!(!start(0.0, 0.0, 0.0).changes());
    assert!(start(0.5, 0.0, 0.0).changes());
    assert!(!wave(0.5, 0.0, WaveUnits::Px, 0.0).changes());
    assert!(!wave(0.0, 10.0, WaveUnits::Px, 0.0).changes());
    assert!(wave(0.5, 10.0, WaveUnits::Px, 0.0).changes());
    assert!(wave(0.5, 3.0, WaveUnits::Cycles, 0.0).changes());
}

#[test]
fn units_are_named_as_the_scene_names_them() {
    assert_eq!(TaperUnits::named("share").unwrap(), TaperUnits::Share);
    assert_eq!(TaperUnits::named("px").unwrap(), TaperUnits::Px);
    assert_eq!(WaveUnits::named("cycles").unwrap(), WaveUnits::Cycles);
    assert_eq!(WaveUnits::Px.name(), "px");
    assert!(TaperUnits::named("percent").is_err());
}

#[test]
fn the_tolerance_is_the_rasteriser_s_in_the_outline_s_units() {
    assert!(close(tolerance(Affine::IDENTITY), DEVICE_TOLERANCE));
    assert!(close(tolerance(Affine::scale(4.0)), DEVICE_TOLERANCE / 4.0));
    assert!(close(
        tolerance(Affine::scale_non_uniform(1.0, 8.0)),
        DEVICE_TOLERANCE / 8.0
    ));
    assert!(close(
        tolerance(Affine::rotate(0.7) * Affine::scale(2.0)),
        DEVICE_TOLERANCE / 2.0
    ));
    // Never coarser than the device tolerance in the outline's units.
    assert!(close(tolerance(Affine::scale(0.25)), DEVICE_TOLERANCE));
}

#[test]
fn a_tapered_line_is_as_wide_as_its_profile_along_it() {
    let style = StrokeStyle::new(20.0);
    let taper = start(0.5, 0.0, 0.0);
    let outline = outline(&line((0.0, 0.0), (100.0, 0.0)), &style, &taper, 0.01);
    for s in [5.0, 20.0, 40.0, 60.0, 90.0] {
        let half = 10.0 * taper.share(s, 100.0);
        assert!(inside(&outline, s, half - 0.05), "{s} inside");
        assert!(inside(&outline, s, -(half - 0.05)), "{s} inside below");
        assert!(!inside(&outline, s, half + 0.05), "{s} outside");
    }
    // Butt caps: nothing past the ends.
    assert!(!inside(&outline, 100.5, 0.0));
    assert!(!inside(&outline, -0.5, 0.0));
}

#[test]
fn every_piece_winds_the_same_way() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.curve_to((60.0, -80.0), (-60.0, -80.0), (5.0, 3.0));
    path.line_to((40.0, 40.0));
    let mut style = StrokeStyle::new(30.0);
    style.join = Join::Miter;
    style.cap = Cap::Round;
    let mut taper = start(0.3, 0.1, 0.5);
    taper.wave = wave(0.3, 15.0, WaveUnits::Px, 30.0).wave;
    let outline = outline(&path, &style, &taper, 0.05);
    let areas = piece_areas(&outline);
    assert!(areas.len() > 10);
    assert!(areas.iter().all(|&a| a > 0.0), "every piece is positive");
}

#[test]
fn a_tight_curve_wider_than_its_radius_leaves_no_hole() {
    // A circle of radius 5 stroked 30 wide covers the disc of radius 20,
    // its centre too, where a parallel outline crosses itself.
    let circle = vello_cpu::kurbo::Circle::new((0.0, 0.0), 5.0).to_path(1e-3);
    let style = StrokeStyle {
        join: Join::Round,
        ..StrokeStyle::new(30.0)
    };
    let taper = wave(0.0001, 1000.0, WaveUnits::Px, 0.0);
    let outline = outline(&circle, &style, &taper, 0.01);
    for i in 0..=40 {
        for j in 0..=40 {
            // Off the grid of the circle's own points, which lie on the
            // pieces' shared edges, where a winding is not defined.
            let (x, y) = (f64::from(i) - 20.13, f64::from(j) - 19.89);
            let r = x.hypot(y);
            if r < 19.8 {
                assert!(inside(&outline, x, y), "hole at {x}, {y}");
            }
            if r > 20.2 {
                assert!(!inside(&outline, x, y), "outside at {x}, {y}");
            }
            assert!(outline.winding(Point::new(x, y)) >= 0);
        }
    }
}

#[test]
fn a_closed_outline_tapers_from_its_first_point_around_back_to_it() {
    let mut square = BezPath::new();
    square.move_to((0.0, 0.0));
    square.line_to((100.0, 0.0));
    square.line_to((100.0, 100.0));
    square.line_to((0.0, 100.0));
    square.close_path();
    let mut taper = start(0.25, 0.0, 0.0);
    taper.end = taper.start;
    let style = StrokeStyle {
        cap: Cap::Square,
        ..StrokeStyle::new(20.0)
    };
    let outline = outline(&square, &style, &taper, 0.01);
    // Pinched at the first point, full on the far corner, and no cap at
    // the seam though the stroke has square caps.
    assert!(!inside(&outline, 1.0, 2.0));
    assert!(!inside(&outline, 2.0, 1.0));
    assert!(!inside(&outline, -1.0, 0.0));
    assert!(inside(&outline, 100.0, 109.0));
    // Halfway along the first side: a quarter of the way round, half width.
    assert!(inside(&outline, 50.0, 4.9));
    assert!(!inside(&outline, 50.0, 5.1));
}

#[test]
fn each_dash_tapers_along_its_own_length() {
    let style = StrokeStyle {
        dashes: Some(Dashes {
            offset: 0.0,
            pattern: vec![20.0, 10.0],
        }),
        ..StrokeStyle::new(10.0)
    };
    let taper = start(0.5, 0.0, 0.0);
    let outline = outline(&line((0.0, 0.0), (90.0, 0.0)), &style, &taper, 0.01);
    for dash in [0.0, 30.0, 60.0] {
        // Half way into its ramp, half wide; past it, whole.
        assert!(inside(&outline, dash + 5.0, 2.4), "{dash}");
        assert!(!inside(&outline, dash + 5.0, 2.6), "{dash}");
        assert!(inside(&outline, dash + 15.0, 4.9), "{dash}");
        // The gap after it.
        assert!(!inside(&outline, dash + 25.0, 0.0), "{dash}");
    }
}

#[test]
fn caps_take_the_width_at_their_end() {
    let style = StrokeStyle {
        cap: Cap::Round,
        ..StrokeStyle::new(20.0)
    };
    let taper = Taper {
        end: TaperEnd {
            length: 0.5,
            width: 0.5,
            ease: 0.0,
        },
        ..Taper::default()
    };
    let outline = outline(&line((0.0, 0.0), (100.0, 0.0)), &style, &taper, 0.01);
    // A full round cap at the start, a half one at the end.
    assert!(inside(&outline, -9.9, 0.0));
    assert!(inside(&outline, 104.9, 0.0));
    assert!(!inside(&outline, 105.1, 0.0));
}

#[test]
fn a_point_draws_a_dot_only_with_a_cap_that_has_one() {
    let mut point = BezPath::new();
    point.move_to((10.0, 10.0));
    point.line_to((10.0, 10.0));
    let mut taper = start(5.0, 0.5, 0.0);
    taper.units = TaperUnits::Px;
    for (cap, corner, edge) in [
        (Cap::Butt, false, false),
        (Cap::Round, false, true),
        (Cap::Square, true, true),
    ] {
        let style = StrokeStyle {
            cap,
            ..StrokeStyle::new(20.0)
        };
        let outline = outline(&point, &style, &taper, 0.01);
        // Half of 20 wide: a radius of 5.
        assert_eq!(inside(&outline, 14.9, 10.0), edge, "{cap:?}");
        assert_eq!(inside(&outline, 14.5, 14.5), corner, "{cap:?}");
        assert!(!inside(&outline, 15.1, 10.0), "{cap:?}");
    }
}

#[test]
fn joins_fill_the_outer_side_of_a_corner_as_the_stroke_s_join() {
    let mut corner = BezPath::new();
    corner.move_to((0.0, 0.0));
    corner.line_to((50.0, 0.0));
    corner.line_to((50.0, 50.0));
    let taper = wave(0.0001, 1000.0, WaveUnits::Px, 0.0);
    for (join, miter_corner, round_edge) in [
        (Join::Miter, true, true),
        (Join::Round, false, true),
        (Join::Bevel, false, false),
    ] {
        let style = StrokeStyle {
            join,
            ..StrokeStyle::new(20.0)
        };
        let outline = outline(&corner, &style, &taper, 0.01);
        assert_eq!(inside(&outline, 59.5, -9.5), miter_corner, "{join:?}");
        assert_eq!(inside(&outline, 56.9, -6.9), round_edge, "{join:?}");
        // The inner side is covered as the two sides cover it.
        assert!(inside(&outline, 45.0, 5.0), "{join:?}");
    }
    // A miter past its limit is bevelled.
    let style = StrokeStyle {
        join: Join::Miter,
        miter_limit: 1.2,
        ..StrokeStyle::new(20.0)
    };
    let outline = outline(&corner, &style, &taper, 0.01);
    assert!(!inside(&outline, 59.5, -9.5));
}

#[test]
fn a_stroke_of_no_width_draws_nothing() {
    let outline = outline(
        &line((0.0, 0.0), (10.0, 0.0)),
        &StrokeStyle::new(0.0),
        &start(0.5, 0.0, 0.0),
        0.01,
    );
    assert!(outline.elements().is_empty());
}

#[test]
fn a_line_after_a_close_starts_where_the_closed_one_did() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((10.0, 0.0));
    path.line_to((10.0, 10.0));
    path.close_path();
    path.line_to((0.0, 50.0));
    let found = lines(&path, 0.1, &Cull::new(View::EVERYTHING, 1.0));
    assert_eq!(found.len(), 2);
    assert!(found[0].closed);
    assert_eq!(found[0].stretches.len(), 3);
    assert_eq!(
        found[1],
        Line {
            points: vec![Point::ZERO, Point::new(0.0, 50.0)],
            stretches: vec![Stretch {
                length: 50.0,
                hidden: false
            }],
            closed: false
        }
    );
}

/// An ellipse `width` wide and of no height around the origin.
fn flat_ellipse(width: f64) -> BezPath {
    kurbo::Ellipse::new(Point::ZERO, (width / 2.0, 0.0), 0.0).to_path(0.1)
}

/// A taper that narrows the end of a line over its last px.
fn end_taper() -> Taper {
    Taper {
        end: TaperEnd {
            length: 1.0,
            ..TaperEnd::default()
        },
        units: TaperUnits::Px,
        ..Taper::default()
    }
}

#[test]
fn a_view_that_magnifies_a_curve_past_any_frame_samples_only_what_it_bounds() {
    // The scene fuzzer's capacity overflow (D194): a repeater scaled a
    // tapered ellipse of no height some 10^77 times, and sampling all of it
    // to the frame's tolerance asked for more points than memory holds.
    let transform = Affine::scale(1e77);
    let view = View {
        transform,
        window: Rect::new(0.0, 0.0, 214.0, 158.0),
    };
    let style = StrokeStyle::new(2.0);
    let path = flat_ellipse(27.0);
    let outline = outline_in(&path, &style, &end_taper(), tolerance(transform), view);
    assert!(
        outline.elements().len() < 50_000_000,
        "{}",
        outline.elements().len()
    );
}

#[test]
fn a_view_that_holds_the_whole_outline_changes_nothing() {
    let circle = kurbo::Circle::new((100.0, 100.0), 60.0).to_path(0.1);
    let style = StrokeStyle::new(10.0);
    let taper = start(0.5, 0.0, 0.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 200.0, 200.0),
    };
    assert_eq!(
        outline_in(&circle, &style, &taper, 0.01, view),
        outline(&circle, &style, &taper, 0.01)
    );
}

#[test]
fn what_a_view_hides_still_counts_towards_the_taper_s_length() {
    // The circle's left half lies outside the window; the ramp runs along
    // all of it, so the right half tapers as it would with all drawn.
    let circle = kurbo::Circle::new((0.0, 0.0), 100.0).to_path(0.1);
    let style = StrokeStyle::new(20.0);
    let taper = start(0.5, 0.0, 0.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(60.0, -150.0, 300.0, 150.0),
    };
    let seen = outline_in(&circle, &style, &taper, 0.01, view);
    let all = outline(&circle, &style, &taper, 0.01);
    assert!(seen.elements().len() < all.elements().len());
    let mut differ = 0;
    for i in 0..=48 {
        for j in 0..=60 {
            let (x, y) = (60.3 + 5.0 * f64::from(i), -150.3 + 5.0 * f64::from(j));
            if inside(&seen, x, y) != inside(&all, x, y) {
                differ += 1;
            }
        }
    }
    assert_eq!(differ, 0);
}

#[test]
fn a_long_waved_line_crossing_a_view_clips_to_the_window_and_matches_inside() {
    let style = StrokeStyle::new(16.0);
    let taper = wave(1.0, 40.0, WaveUnits::Px, 0.0);
    let long = line((-5000.0, 50.0), (5000.0, 50.0));
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 200.0, 100.0),
    };
    let clipped = outline_in(&long, &style, &taper, 0.05, view);
    let full = outline(&long, &style, &taper, 0.05);
    assert!(
        clipped.elements().len() < full.elements().len(),
        "expected clipped ({}) < full ({})",
        clipped.elements().len(),
        full.elements().len()
    );
    for col in 0..=39 {
        let x = 2.5 + 5.0 * f64::from(col);
        for row in 0..=19 {
            let y = 2.5 + 5.0 * f64::from(row);
            assert_eq!(
                inside(&clipped, x, y),
                inside(&full, x, y),
                "mismatch at ({x}, {y})"
            );
        }
    }
    let extreme = line((-1e46, 50.0), (1e46, 50.0));
    let extreme_out = outline_in(
        &extreme,
        &style,
        &wave(1.0, 50.0, WaveUnits::Px, 0.0),
        0.25,
        view,
    );
    assert!(!extreme_out.elements().is_empty());
    assert!(extreme_out.elements().len() < 100_000);
    assert!(inside(&extreme_out, 100.0, 50.0));
}

#[test]
fn a_closed_outline_clips_its_closing_edge_to_the_view() {
    let mut rect = BezPath::new();
    rect.move_to((-1e20, 0.0));
    rect.line_to((1e20, 0.0));
    rect.line_to((1e20, 1000.0));
    rect.line_to((-1e20, 1000.0));
    rect.close_path();
    let style = StrokeStyle::new(10.0);
    let taper = wave(1.0, 50.0, WaveUnits::Px, 0.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 200.0, 100.0),
    };
    let built = outline_in(&rect, &style, &taper, 0.25, view);
    assert!(!built.elements().is_empty());
    assert!(built.elements().len() < 100_000);
    assert!(inside(&built, 100.0, 0.0));
    let closing = lines(
        &rect,
        0.25,
        &Cull::new(
            View {
                transform: Affine::IDENTITY,
                window: Rect::new(0.0, 2000.0, 200.0, 2200.0),
            },
            10.0,
        ),
    );
    assert_eq!(closing.len(), 1);
    assert!(closing[0].stretches.iter().all(|s| s.hidden));
}

#[test]
fn a_huge_waved_curve_and_unbounded_wave_stay_bounded() {
    let style = StrokeStyle::new(2.0);
    let px_wave = wave(1.0, 50.0, WaveUnits::Px, 0.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 214.0, 158.0),
    };
    let huge_curve = kurbo::Ellipse::new(Point::ZERO, (1e20, 10.0), 0.0).to_path(0.1);
    let curve_out = outline_in(&huge_curve, &style, &px_wave, 0.25, view);
    assert!(curve_out.elements().len() < 1_000_000);

    let unbounded = outline(&line((0.0, 0.0), (1e20, 0.0)), &style, &px_wave, 0.25);
    assert!(unbounded.elements().len() < 1_000_000);

    let transform = Affine::scale(1e77);
    let scaled_view = View {
        transform,
        window: Rect::new(0.0, 0.0, 214.0, 158.0),
    };
    let path = flat_ellipse(27.0);
    let scaled_px = outline_in(&path, &style, &px_wave, tolerance(transform), scaled_view);
    assert!(scaled_px.elements().len() < 1_000_000);

    let cycles_wave = wave(1.0, 1e6, WaveUnits::Cycles, 0.0);
    let scaled_cycles = outline_in(
        &path,
        &style,
        &cycles_wave,
        tolerance(transform),
        scaled_view,
    );
    assert!(scaled_cycles.elements().len() < 1_000_000);
}

#[test]
fn stretch_handles_extreme_and_non_finite_transforms_without_nan() {
    let huge = stretch(Affine::scale(1e200));
    assert!(huge.is_finite());
    assert!((huge - 1e200).abs() / 1e200 < 1e-12);
    assert_eq!(stretch(Affine::scale(f64::INFINITY)), f64::INFINITY);

    let style = StrokeStyle::new(4.0);
    let taper = wave(1.0, 20.0, WaveUnits::Px, 0.0);
    let bad_view = View {
        transform: Affine::scale(f64::INFINITY),
        window: Rect::new(0.0, 0.0, 100.0, 100.0),
    };
    assert!(
        outline_in(
            &line((0.0, 0.0), (10.0, 0.0)),
            &style,
            &taper,
            0.25,
            bad_view
        )
        .elements()
        .is_empty()
    );
    let bad_path = line((0.0, 0.0), (f64::NAN, 10.0));
    assert!(
        outline_in(&bad_path, &style, &taper, 0.25, View::EVERYTHING)
            .elements()
            .is_empty()
    );
}

/// Renders `path` stroked with `style` under `transform` directly with
/// `vello_cpu` onto a `width x height` RGBA8 buffer, without view culling.
fn raster_raw(
    path: &BezPath,
    style: &StrokeStyle,
    transform: Affine,
    width: u16,
    height: u16,
) -> Vec<u8> {
    let mut ctx = vello_cpu::RenderContext::new(width, height);
    ctx.set_transform(transform);
    ctx.set_paint(vello_cpu::color::AlphaColor::<vello_cpu::color::Srgb>::WHITE);
    ctx.set_stroke(style.to_vello());
    ctx.stroke_path(path);
    ctx.flush();
    let mut pixmap = vello_cpu::Pixmap::new(width, height);
    let mut resources = vello_cpu::Resources::new();
    ctx.render_with(
        &mut pixmap,
        &mut resources,
        vello_cpu::RasterizerSettings::default(),
    );
    pixmap.data_as_u8_slice().to_vec()
}

/// Renders `cull_stroke(path, style, view)` with `vello_cpu` onto `width x height`.
fn raster_culled(
    path: &BezPath,
    style: &StrokeStyle,
    transform: Affine,
    width: u16,
    height: u16,
) -> Vec<u8> {
    let view = View {
        transform,
        window: Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
    };
    let mut ctx = vello_cpu::RenderContext::new(width, height);
    ctx.set_transform(transform);
    ctx.set_paint(vello_cpu::color::AlphaColor::<vello_cpu::color::Srgb>::WHITE);
    match cull_stroke(path, style, view) {
        SeenStroke::Empty => {}
        SeenStroke::Original => {
            ctx.set_stroke(style.to_vello());
            ctx.stroke_path(path);
        }
        SeenStroke::Culled { path, dashed } => {
            ctx.set_stroke(if dashed {
                style.to_vello_undashed()
            } else {
                style.to_vello()
            });
            ctx.stroke_path(&path);
        }
    }
    ctx.flush();
    let mut pixmap = vello_cpu::Pixmap::new(width, height);
    let mut resources = vello_cpu::Resources::new();
    ctx.render_with(
        &mut pixmap,
        &mut resources,
        vello_cpu::RasterizerSettings::default(),
    );
    pixmap.data_as_u8_slice().to_vec()
}

/// Renders `path` expanded with `kurbo::stroke` at fine `tolerance` and filled
/// via `vello_cpu`, isolating geometric equivalence from coarse stroke tolerance.
fn raster_exact(
    path: &BezPath,
    style: &StrokeStyle,
    transform: Affine,
    width: u16,
    height: u16,
    dashed: bool,
) -> Vec<u8> {
    let stroke = if dashed {
        style.to_vello_undashed()
    } else {
        style.to_vello()
    };
    let expanded = kurbo::stroke(path.iter(), &stroke, &kurbo::StrokeOpts::default(), 0.01);
    let mut flat = BezPath::new();
    kurbo::flatten(expanded.iter(), 0.01, |el| flat.push(el));
    let mut ctx = vello_cpu::RenderContext::new(width, height);
    ctx.set_transform(transform);
    ctx.set_paint(vello_cpu::color::AlphaColor::<vello_cpu::color::Srgb>::WHITE);
    ctx.fill_path(&flat);
    ctx.flush();
    let mut pixmap = vello_cpu::Pixmap::new(width, height);
    let mut resources = vello_cpu::Resources::new();
    ctx.render_with(
        &mut pixmap,
        &mut resources,
        vello_cpu::RasterizerSettings::default(),
    );
    pixmap.data_as_u8_slice().to_vec()
}

/// Largest per-channel byte difference between two equal-length RGBA8 buffers.
fn max_byte_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[test]
fn cull_stroke_returns_original_for_in_view_and_empty_for_off_view_paths() {
    let style = StrokeStyle::new(6.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 200.0, 100.0),
    };
    let inside_path = Rect::new(20.0, 20.0, 180.0, 80.0).to_path(0.1);
    assert_eq!(
        cull_stroke(&inside_path, &style, view),
        SeenStroke::Original
    );

    let outside_path = Rect::new(500.0, 500.0, 700.0, 600.0).to_path(0.1);
    assert_eq!(cull_stroke(&outside_path, &style, view), SeenStroke::Empty);

    let zero_width = StrokeStyle::new(0.0);
    assert_eq!(
        cull_stroke(&inside_path, &zero_width, view),
        SeenStroke::Empty
    );
}

#[test]
fn cull_stroke_clips_huge_solid_curves_and_lines_and_preserves_closed_seams() {
    let (w, h) = (160_u16, 120_u16);
    // Straight lines, quad, cubic, and a closed shape whose start seam lies
    // inside the window while its far edge lies far off-window.
    let mut seam_rect = BezPath::new();
    seam_rect.move_to((60.0, 40.0));
    seam_rect.line_to((60.0, 4000.0));
    seam_rect.line_to((4000.0, 4000.0));
    seam_rect.line_to((4000.0, 40.0));
    seam_rect.close_path();

    let mut quad_path = BezPath::new();
    quad_path.move_to((-1500.0, 60.0));
    quad_path.quad_to((80.0, -400.0), (1600.0, 180.0));

    let mut cubic_path = BezPath::new();
    cubic_path.move_to((-2000.0, -50.0));
    cubic_path.curve_to((20.0, 300.0), (140.0, -180.0), (2200.0, 260.0));

    let long_line = line((-5000.0, 60.0), (5000.0, 60.0));

    let transforms = [
        Affine::IDENTITY,
        Affine::rotate_about(0.35, Point::new(80.0, 60.0)),
        Affine::scale_non_uniform(1.4, 0.7).then_translate(Vec2::new(10.0, 20.0)),
    ];
    let caps = [Cap::Butt, Cap::Round, Cap::Square];
    let joins = [Join::Miter, Join::Round, Join::Bevel];

    for (name, path) in [
        ("seam_rect", &seam_rect),
        ("quad", &quad_path),
        ("cubic", &cubic_path),
        ("line", &long_line),
    ] {
        for &transform in &transforms {
            for (&cap, &join) in caps.iter().zip(&joins) {
                let style = StrokeStyle {
                    width: 14.0,
                    cap,
                    join,
                    miter_limit: 4.0,
                    ..StrokeStyle::new(14.0)
                };
                let raw = raster_raw(path, &style, transform, w, h);
                let culled = raster_culled(path, &style, transform, w, h);
                let diff = max_byte_diff(&raw, &culled);
                if matches!(name, "seam_rect" | "line") {
                    assert!(
                        diff <= 1,
                        "{name} cap={cap:?} join={join:?} diff={diff} > 1"
                    );
                } else {
                    // For long Bezier curves, splitting changes where kurbo's
                    // 0.25 px stroke flattener places segments; compare exact
                    // (0.01 px) stroke expansion to verify geometric equivalence.
                    let view = View {
                        transform,
                        window: Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
                    };
                    let exact_raw = raster_exact(path, &style, transform, w, h, false);
                    let exact_culled = match cull_stroke(path, &style, view) {
                        SeenStroke::Empty => vec![0; exact_raw.len()],
                        SeenStroke::Original => exact_raw.clone(),
                        SeenStroke::Culled { path: cp, dashed } => {
                            raster_exact(&cp, &style, transform, w, h, dashed)
                        }
                    };
                    let exact_diff = max_byte_diff(&exact_raw, &exact_culled);
                    assert!(
                        exact_diff <= 2,
                        "{name} cap={cap:?} join={join:?} exact_diff={exact_diff} (coarse={diff})"
                    );
                }
            }
        }
    }

    // Confirm a giant closed shape whose seam is inside produces no bogus chord.
    let mut far_rect = BezPath::new();
    far_rect.move_to((-5000.0, 40.0));
    far_rect.line_to((5000.0, 40.0));
    far_rect.line_to((5000.0, 5000.0));
    far_rect.line_to((-5000.0, 5000.0));
    far_rect.close_path();
    let style = StrokeStyle::new(8.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 160.0, 120.0),
    };
    let culled = cull_stroke(&far_rect, &style, view);
    let SeenStroke::Culled { path, dashed } = culled else {
        panic!("expected Culled, got {culled:?}");
    };
    assert!(!dashed);
    assert!(
        !path.iter().any(|el| matches!(el, PathEl::ClosePath)),
        "partially culled closed subpath must not emit ClosePath"
    );
    let raw = raster_raw(&far_rect, &style, Affine::IDENTITY, w, h);
    let got = raster_culled(&far_rect, &style, Affine::IDENTITY, w, h);
    assert_eq!(max_byte_diff(&raw, &got), 0);
}

#[test]
fn cull_stroke_skips_off_view_dashes_with_exact_phase() {
    let (w, h) = (180_u16, 120_u16);
    let long_line = line((-1000.0, 60.0), (1200.0, 60.0));
    let ellipse = kurbo::Ellipse::new((90.0, 60.0), (900.0, 55.0), 0.2).to_path(0.1);
    let mut closed_poly = BezPath::new();
    closed_poly.move_to((-500.0, 60.0));
    closed_poly.line_to((700.0, 60.0));
    closed_poly.line_to((700.0, 900.0));
    closed_poly.line_to((-500.0, 900.0));
    closed_poly.close_path();

    let offsets = [0.0, 7.3, -7.3, 123.4, -123.4];
    let patterns: &[(&[f64], Cap)] = &[
        (&[10.0, 6.0], Cap::Butt),
        (&[10.0], Cap::Butt),
        (&[10.0, 4.0, 2.0], Cap::Square),
        (&[0.01, 12.0], Cap::Round),
    ];

    for (name, path) in [
        ("line", &long_line),
        ("ellipse", &ellipse),
        ("closed_poly", &closed_poly),
    ] {
        for &(pattern, cap) in patterns {
            for &offset in &offsets {
                let style = StrokeStyle {
                    width: 8.0,
                    cap,
                    dashes: Some(Dashes {
                        offset,
                        pattern: pattern.to_vec(),
                    }),
                    ..StrokeStyle::new(8.0)
                };
                let raw = raster_raw(path, &style, Affine::IDENTITY, w, h);
                let culled = raster_culled(path, &style, Affine::IDENTITY, w, h);
                let diff = max_byte_diff(&raw, &culled);
                assert!(
                    diff <= 2,
                    "{name} pattern={pattern:?} offset={offset} cap={cap:?} diff={diff}"
                );
            }
        }
    }

    // Zero-length dot pattern: kurbo::stroke_undashed skips exact p1 == p0, so
    // verify culled dash coordinates directly match the 12-unit period grid.
    let dot_style = StrokeStyle {
        width: 8.0,
        cap: Cap::Round,
        dashes: Some(Dashes {
            offset: 0.0,
            pattern: vec![0.0, 12.0],
        }),
        ..StrokeStyle::new(8.0)
    };
    let dot_view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
    };
    let SeenStroke::Culled {
        path: dot_path,
        dashed: true,
    } = cull_stroke(&long_line, &dot_style, dot_view)
    else {
        panic!("expected Culled dashed dot path");
    };
    let dot_xs: Vec<f64> = dot_path
        .iter()
        .filter_map(|el| match el {
            PathEl::MoveTo(p) => Some(p.x),
            _ => None,
        })
        .filter(|&x| (0.0..=f64::from(w)).contains(&x))
        .collect();
    let expected_xs: Vec<f64> = (0..15).map(|i| 8.0 + 12.0 * f64::from(i)).collect();
    assert_eq!(dot_xs.len(), expected_xs.len());
    for (got, want) in dot_xs.iter().zip(&expected_xs) {
        assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
    }

    // A 2,000,000-unit wide ellipse with dash 1.5 stays bounded to the window.
    let huge = kurbo::Ellipse::new((0.0, 0.0), (990_000.0, 2.0), 0.0).to_path(0.1);
    let style = StrokeStyle {
        width: 2.0,
        dashes: Some(Dashes {
            offset: 0.0,
            pattern: vec![1.5],
        }),
        ..StrokeStyle::new(2.0)
    };
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(-960.0, -540.0, 960.0, 540.0),
    };
    let SeenStroke::Culled { path, dashed } = cull_stroke(&huge, &style, view) else {
        panic!("expected Culled");
    };
    assert!(dashed);
    assert!(
        path.elements().len() < 20_000,
        "expected < 20_000 elements, got {}",
        path.elements().len()
    );
}

#[test]
fn outline_in_culls_dashes_before_dashing_for_tapered_strokes() {
    let long_line = line((-600.0, 50.0), (800.0, 50.0));
    let style = StrokeStyle {
        width: 14.0,
        dashes: Some(Dashes {
            offset: 5.0,
            pattern: vec![40.0, 20.0],
        }),
        ..StrokeStyle::new(14.0)
    };
    let taper = start(0.5, 0.0, 0.0);
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 200.0, 100.0),
    };
    let clipped = outline_in(&long_line, &style, &taper, 0.05, view);
    let full = outline(&long_line, &style, &taper, 0.05);
    assert!(
        clipped.elements().len() < full.elements().len(),
        "expected clipped ({}) < full ({})",
        clipped.elements().len(),
        full.elements().len()
    );
    let mut differ = 0;
    for col in 0..=39 {
        let x = 2.5 + 5.0 * f64::from(col);
        for row in 0..=19 {
            let y = 2.5 + 5.0 * f64::from(row);
            if inside(&clipped, x, y) != inside(&full, x, y) {
                differ += 1;
            }
        }
    }
    assert_eq!(differ, 0, "tapered dash ramp shifted across window edge");

    let huge = kurbo::Ellipse::new((0.0, 0.0), (990_000.0, 2.0), 0.0).to_path(0.1);
    let fine = StrokeStyle {
        width: 2.0,
        dashes: Some(Dashes {
            offset: 0.0,
            pattern: vec![1.5],
        }),
        ..StrokeStyle::new(2.0)
    };
    let huge_view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(-960.0, -540.0, 960.0, 540.0),
    };
    let built = outline_in(&huge, &fine, &taper, 0.25, huge_view);
    assert!(
        built.elements().len() < 50_000,
        "expected < 50_000 elements, got {}",
        built.elements().len()
    );
}

#[test]
fn cull_stroke_handles_non_finite_and_astronomical_paths_safely() {
    let view = View {
        transform: Affine::IDENTITY,
        window: Rect::new(0.0, 0.0, 1920.0, 1080.0),
    };
    // 100-point star scaled 1e11 vertically across the viewport.
    let mut star = BezPath::new();
    for i in 0..200 {
        let angle = std::f64::consts::TAU * f64::from(i) / 200.0;
        let r = if i % 2 == 0 { 100.0 } else { 50.0 };
        let p = Point::new(angle.cos() * r, angle.sin() * r * 1e11);
        if i == 0 {
            star.move_to(p);
        } else {
            star.line_to(p);
        }
    }
    star.close_path();
    let style = StrokeStyle::new(2.0);
    let SeenStroke::Culled { path, dashed } = cull_stroke(&star, &style, view) else {
        panic!("expected Culled star");
    };
    assert!(!dashed);
    assert!(path.elements().len() <= 600, "{}", path.elements().len());

    let extreme_line = line((-1e46, 540.0), (1e46, 540.0));
    assert!(matches!(
        cull_stroke(&extreme_line, &style, view),
        SeenStroke::Culled { .. }
    ));

    let bad_path = line((0.0, 0.0), (f64::NAN, 10.0));
    assert_eq!(cull_stroke(&bad_path, &style, view), SeenStroke::Empty);

    let bad_view = View {
        transform: Affine::scale(f64::INFINITY),
        window: Rect::new(0.0, 0.0, 100.0, 100.0),
    };
    assert_eq!(cull_stroke(&star, &style, bad_view), SeenStroke::Empty);

    let zero_period = StrokeStyle {
        dashes: Some(Dashes {
            offset: 0.0,
            pattern: vec![0.0, 0.0],
        }),
        ..StrokeStyle::new(4.0)
    };
    assert_eq!(
        cull_stroke(&extreme_line, &zero_period, view),
        SeenStroke::Empty
    );

    // Exhausts MOST_STROKE_SPLITS on a huge curve with an oversized stroke width.
    let huge_curve = kurbo::Ellipse::new((0.0, 0.0), (1e10, 1e10), 0.0).to_path(0.1);
    let giant_width = StrokeStyle::new(1e308);
    let bounded = cull_stroke(&huge_curve, &giant_width, view);
    if let SeenStroke::Culled { path, .. } = bounded {
        assert!(path.elements().len() < 100_000, "{}", path.elements().len());
    }
}
