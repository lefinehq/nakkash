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
    let open = profiles.kern(0, &face, 'T', 'o', 100.0);
    let stems = profiles.kern(0, &face, 'H', 'I', 100.0);
    assert!(open < stems, "To {open} HI {stems}");
    assert!(open < 0.0, "To {open}");
}

#[test]
fn a_space_keeps_its_advance() {
    let face = inter();
    let mut profiles = Profiles::default();
    assert_eq!(profiles.kern(0, &face, 'A', ' ', 100.0), 0.0);
    assert_eq!(profiles.kern(0, &face, ' ', 'A', 100.0), 0.0);
}

#[test]
fn a_pair_with_a_missing_or_empty_glyph_keeps_its_advance() {
    let face = inter();
    let mut profiles = Profiles::default();
    assert_eq!(profiles.kern(0, &face, 'A', '\u{10FFFD}', 100.0), 0.0);
    // A zero-width joiner neither draws nor advances.
    assert_eq!(profiles.kern(0, &face, 'A', '\u{200D}', 100.0), 0.0);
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
    // Every band is 0.55, capped at 0.4.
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
    let oo = lo_t / LOWER_SHARE;
    let kern_oo = profiles.kern(0, &face, 'o', 'o', 100.0);
    assert!((kern_oo - PULL * (lo_t - oo)).abs() < 1e-12, "oo {kern_oo}");
    let upper_oo = hi_t / UPPER_SHARE;
    let kern_upper_oo = profiles.kern(0, &face, 'O', 'O', 100.0);
    assert!(
        (kern_upper_oo - PULL * (hi_t - upper_oo)).abs() < 1e-12,
        "OO {kern_upper_oo}"
    );
    // Mixed pair interpolates linearly between lower and upper targets.
    let po = profiles.profile(0, &face, 'o').unwrap();
    let p_cap = profiles.profile(0, &face, 'O').unwrap();
    let mid_target = targets.for_pair('O', &p_cap, 'o', &po, 100.0);
    assert!((mid_target - 0.5 * (lo_t + hi_t)).abs() < 1e-12);
}

#[test]
fn wide_overhang_pair_closes_past_two_tenths_em() {
    let a = Profile {
        left: [Some(0.0); BANDS],
        right: [Some(0.16); BANDS],
        top: 1.0,
    };
    let b = Profile {
        left: [Some(0.16); BANDS],
        right: [Some(0.0); BANDS],
        top: 1.0,
    };
    // 0.32 em is below CAP (0.4), so it is preserved rather than clipped to 0.2.
    assert!((pair(&a, &b).unwrap() - 0.32).abs() < 1e-12);

    let face = inter();
    let mut profiles = Profiles::default();
    let targets = profiles.targets(0, &face);
    let (_, hi_t) = targets.upper.expect("Inter has 'O'");
    let at = profiles.kern(0, &face, 'A', 'T', 100.0);
    let hi = profiles.kern(0, &face, 'H', 'I', 100.0);
    let old_capped_at = -PULL * (0.2 - hi_t);
    assert!(at < old_capped_at, "AT {at} old_cap {old_capped_at}");
    assert!(at < hi, "AT {at} HI {hi}");
}

#[test]
fn lowercase_ascender_interpolates_below_capital_target() {
    let face = inter();
    let mut profiles = Profiles::default();
    let targets = profiles.targets(0, &face);
    let (_, lo_t) = targets.lower.expect("Inter has 'o'");
    let (_, hi_t) = targets.upper.expect("Inter has 'O'");
    let po = profiles.profile(0, &face, 'o').unwrap();
    let ph = profiles.profile(0, &face, 'h').unwrap();
    let pk = profiles.profile(0, &face, 'k').unwrap();
    let ho = targets.for_pair('h', &ph, 'o', &po, 100.0);
    let kh = targets.for_pair('k', &pk, 'h', &ph, 100.0);
    let expected_ho = lo_t + 0.5 * ASCENDER_BLEND * (hi_t - lo_t);
    let expected_kh = lo_t + ASCENDER_BLEND * (hi_t - lo_t);
    assert!((ho - expected_ho).abs() < 1e-12, "ho {ho} != {expected_ho}");
    assert!((kh - expected_kh).abs() < 1e-12, "kh {kh} != {expected_kh}");
    assert!(kh < hi_t, "kh {kh} should be below capital target {hi_t}");
}

#[test]
fn punctuation_inherits_neighbour_target() {
    let face = inter();
    let mut profiles = Profiles::default();
    let targets = profiles.targets(0, &face);
    let (lo_h, lo_t) = targets.lower.expect("Inter has 'o'");
    let (hi_h, hi_t) = targets.upper.expect("Inter has 'O'");
    let pt = profiles.profile(0, &face, 'T').unwrap();
    let pc = profiles.profile(0, &face, 'C').unwrap();
    let po = profiles.profile(0, &face, 'o').unwrap();
    let pdot = profiles.profile(0, &face, '.').unwrap();
    assert!((targets.for_pair('T', &pt, '.', &pdot, 100.0) - hi_t).abs() < 1e-12);
    assert!((targets.for_pair('.', &pdot, 'C', &pc, 100.0) - hi_t).abs() < 1e-12);
    assert!((targets.for_pair('o', &po, '.', &pdot, 100.0) - lo_t).abs() < 1e-12);
    let span = hi_h - lo_h;
    let fallback_t = if span.abs() <= 1e-6 {
        0.5
    } else {
        ((pdot.top - lo_h) / span).clamp(0.0, 1.0)
    };
    let expected_dots = lo_t + fallback_t * (hi_t - lo_t);
    assert!((targets.for_pair('.', &pdot, '.', &pdot, 100.0) - expected_dots).abs() < 1e-12);
}

#[test]
fn small_size_lift_loosens_small_text_and_saturates_at_display_size() {
    let face = inter();
    let mut profiles = Profiles::default();
    let k24 = profiles.kern(0, &face, 'H', 'I', 24.0);
    let k72 = profiles.kern(0, &face, 'H', 'I', 72.0);
    let k200 = profiles.kern(0, &face, 'H', 'I', 200.0);
    let expected_delta = PULL * (1.0 / 24.0 - 1.0 / 72.0);
    assert!(
        ((k24 - k72) - expected_delta).abs() < 1e-12,
        "delta {} != {expected_delta}",
        k24 - k72
    );
    assert!((k72 - k200).abs() < 1e-12, "k72 {k72} != k200 {k200}");
    let k0 = profiles.kern(0, &face, 'H', 'I', 0.0);
    let knan = profiles.kern(0, &face, 'H', 'I', f64::NAN);
    assert!(k0.is_finite());
    assert!(knan.is_finite());
    assert!((knan - k72).abs() < 1e-12);
}
