use super::*;
use crate::FontSet;

fn inter() -> Face {
    FontSet::builtin()
        .named("InterVariable-Bold")
        .expect("Inter ships built in")
        .clone()
}

#[test]
fn open_sides_close_more_than_straight_stems() {
    let face = inter();
    let mut profiles = Profiles::default();
    // `T` beside `o` leaves its arm's space open, so the pair closes
    // further than two straight stems, which already stand close.
    let open = profiles.kern(0, &face, 'T', 'o');
    let stems = profiles.kern(0, &face, 'H', 'I');
    assert!(open < stems, "To {open} HI {stems}");
    assert!(open < 0.0, "To {open}");
}

#[test]
fn a_space_keeps_its_advance() {
    let face = inter();
    let mut profiles = Profiles::default();
    assert_eq!(profiles.kern(0, &face, 'A', ' '), 0.0);
    assert_eq!(profiles.kern(0, &face, ' ', 'A'), 0.0);
}

#[test]
fn a_pair_with_a_missing_or_empty_glyph_keeps_its_advance() {
    let face = inter();
    let mut profiles = Profiles::default();
    assert_eq!(profiles.kern(0, &face, 'A', '\u{10FFFD}'), 0.0);
    // A zero-width joiner neither draws nor advances.
    assert_eq!(profiles.kern(0, &face, 'A', '\u{200D}'), 0.0);
}

#[test]
fn the_gap_is_the_soft_minimum_over_overlapping_inked_bands() {
    let mut a = Profile {
        left: [Some(0.0); BANDS],
        right: [Some(0.05); BANDS],
        top: 1.0,
    };
    let b = Profile {
        left: [Some(0.5); BANDS],
        right: [Some(0.0); BANDS],
        top: 1.0,
    };
    // Every band is 0.55, capped at 0.2.
    assert!((pair(&a, &b).unwrap() - CAP).abs() < 1e-12);
    let mut narrow = Profile {
        left: [Some(0.01); BANDS],
        right: [Some(0.0); BANDS],
        top: 1.0,
    };
    // Half the bands have no ink on `a`'s side and are skipped; only
    // overlapping inked bands contribute to the shifted Log-Sum-Exp.
    a.right[..BANDS / 2].fill(None);
    a.right[BANDS / 2] = Some(0.01);
    let expected_gap = {
        let lo = 0.02_f64;
        let hi = 0.06_f64;
        let n = (BANDS / 2) as f64;
        let avg = (1.0 + (n - 1.0) * ((lo - hi) / SOFTNESS).exp()) / n;
        lo - SOFTNESS * avg.ln()
    };
    assert!((pair(&a, &narrow).unwrap() - expected_gap).abs() < 1e-12);
    // Inkless overlap returns `None`.
    narrow.left[BANDS / 2..].fill(None);
    assert_eq!(pair(&a, &narrow), None);
}

#[test]
fn target_interpolates_by_height_between_lowercase_o_and_capital_o() {
    let face = inter();
    let mut profiles = Profiles::default();
    let targets = profiles.targets(0, &face);
    let (lo_h, lo_t) = targets.lower.expect("Inter has 'o'");
    let (hi_h, hi_t) = targets.upper.expect("Inter has 'O'");
    assert!(hi_h > lo_h, "cap height {hi_h} > x-height {lo_h}");
    assert!((0.0..CAP).contains(&lo_t) && (0.0..CAP).contains(&hi_t));
    // Pure lower-case `oo` uses `lo_t`; pure capital `OO` uses `hi_t`.
    let oo = lo_t / OO_SHARE;
    let kern_oo = profiles.kern(0, &face, 'o', 'o');
    assert!((kern_oo - PULL * (lo_t - oo)).abs() < 1e-12, "oo {kern_oo}");
    let upper_oo = hi_t / OO_SHARE;
    let kern_upper_oo = profiles.kern(0, &face, 'O', 'O');
    assert!(
        (kern_upper_oo - PULL * (hi_t - upper_oo)).abs() < 1e-12,
        "OO {kern_upper_oo}"
    );
    // Mixed pair interpolates linearly between lower and upper targets.
    let po = profiles.profile(0, &face, 'o').unwrap();
    let p_cap = profiles.profile(0, &face, 'O').unwrap();
    let mid_target = targets.for_pair(&p_cap, &po);
    assert!((mid_target - 0.5 * (lo_t + hi_t)).abs() < 1e-12);
}
