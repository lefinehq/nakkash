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
fn a_space_is_white_across_its_advance() {
    let face = inter();
    let mut profiles = Profiles::default();
    // Every band beside a space is capped, so the pair closes as far as the
    // deepest open side and a space reads the same on either side of `A`.
    let target = profiles.target(0, &face);
    let after = profiles.kern(0, &face, 'A', ' ');
    let before = profiles.kern(0, &face, ' ', 'A');
    assert!((after - PULL * (target - CAP)).abs() < 1e-12, "A␣ {after}");
    assert!((before - after).abs() < 1e-12, "␣A {before}");
    assert!(after < profiles.kern(0, &face, 'H', 'I'));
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
fn the_gap_is_the_mean_of_capped_bands_with_open_bands_at_the_widest() {
    let mut a = Profile {
        left: [Some(0.0); BANDS],
        right: [Some(0.05); BANDS],
    };
    let b = Profile {
        left: [Some(0.5); BANDS],
        right: [Some(0.0); BANDS],
    };
    // Every band is 0.55, capped at 0.2.
    assert!((pair(&a, &b).unwrap() - CAP).abs() < 1e-12);
    let narrow = Profile {
        left: [Some(0.01); BANDS],
        right: [Some(0.0); BANDS],
    };
    // Half the bands have no ink on `a`'s side: they take the widest, 0.06.
    a.right[..BANDS / 2].fill(None);
    a.right[BANDS / 2] = Some(0.05);
    assert!((pair(&a, &narrow).unwrap() - 0.06).abs() < 1e-12);
    a.right.fill(None);
    assert_eq!(pair(&a, &narrow), None);
}

#[test]
fn two_os_keep_the_spacing_their_face_gives_them() {
    let face = inter();
    let mut profiles = Profiles::default();
    // A share of the face's own `oo` gap is the target, so `oo` closes a
    // little and other pairs move toward the same target.
    let target = profiles.target(0, &face);
    assert!((0.0..CAP).contains(&target), "target {target}");
    let oo = target / OO_SHARE;
    let kern = profiles.kern(0, &face, 'o', 'o');
    assert!((kern - PULL * (target - oo)).abs() < 1e-12, "oo {kern}");
}
