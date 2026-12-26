//! Unit tests for `src/hdr.rs`.

use super::*;

const HLG: Hdr = Hdr {
    transfer: Transfer::Hlg,
    primaries: Primaries::Bt2020,
};
const PQ: Hdr = Hdr {
    transfer: Transfer::Pq,
    primaries: Primaries::Bt2020,
};

/// `rgb`, levels from 0 to 1, as shown.
fn shown(hdr: Hdr, rgb: [f64; 3]) -> [u8; 3] {
    let level = |v: f64| (v * f64::from(TOP)).round() as usize;
    hdr.light().show(rgb.map(level))
}

#[test]
fn the_curves_have_the_values_the_standard_gives() {
    // ITU-R BT.2408: a reference white of 203 nits is HLG 75 % and PQ 58 %.
    let hlg = PEAK * hlg_scene(0.75).powf(1.2);
    assert!((hlg - 203.0).abs() < 1.0, "{hlg}");
    assert!((pq_level(203.0) - 0.58).abs() < 0.002);
    assert!((pq_nits(1.0) - 10_000.0).abs() < 1e-6);
    for nits in [0.01, 1.0, 100.0, 4000.0] {
        assert!((pq_nits(pq_level(nits)) / nits - 1.0).abs() < 1e-9);
    }
}

#[test]
fn light_rolls_off_from_the_knee_to_white_without_a_step() {
    assert_eq!(rolled_off(50.0), 50.0);
    assert!((rolled_off(PEAK) - WHITE).abs() < 1e-6);
    assert!((rolled_off(4000.0) - WHITE).abs() < 1e-6);
    let mut before = 0.0;
    for nits in 1..=1000 {
        let now = rolled_off(f64::from(nits));
        assert!(now > before && now - before <= 1.0 + 1e-6, "{nits}: {now}");
        before = now;
    }
}

/// Greys in steps of a twentieth, as macOS 26 shows a PQ clip of them when
/// it converts it to standard range, measured with its own converter.
#[test]
fn pq_greys_are_shown_as_the_system_shows_them() {
    let system = [
        0, 8, 17, 28, 41, 56, 73, 94, 120, 149, 185, 217, 238, 249, 254, 254, 254,
    ];
    for (i, system) in system.into_iter().enumerate() {
        let [r, g, b] = shown(PQ, [i as f64 / 20.0; 3]);
        assert!(r.abs_diff(g) <= 1 && b.abs_diff(g) <= 1, "{r} {g} {b}");
        assert!(g.abs_diff(system) <= 2, "{i}: {g} for {system}");
    }
}

/// The same steps of grey, and patches of colour, of an HLG clip.
#[test]
fn hlg_is_shown_as_the_system_shows_it() {
    let greys = [
        0, 8, 22, 34, 44, 55, 64, 73, 82, 90, 98, 107, 116, 128, 141, 155, 171, 190, 208, 232, 254,
    ];
    for (i, system) in greys.into_iter().enumerate() {
        let [r, g, b] = shown(HLG, [i as f64 / 20.0; 3]);
        assert!(r.abs_diff(g) <= 1 && b.abs_diff(g) <= 1, "{r} {g} {b}");
        assert!(g.abs_diff(system) <= 3, "{i}: {g} for {system}");
    }
    let patches = [
        ([0.11, 0.73, 0.58], [0, 158, 100]),
        ([0.18, 0.25, 0.06], [23, 55, 0]),
        ([0.31, 0.34, 0.50], [52, 68, 101]),
        ([0.33, 0.40, 0.24], [58, 82, 42]),
        ([0.54, 0.66, 0.64], [73, 133, 123]),
        ([0.64, 0.69, 0.51], [113, 139, 86]),
        ([0.82, 0.94, 0.13], [127, 233, 0]),
        ([0.84, 0.14, 0.17], [236, 0, 6]),
        ([0.89, 0.82, 0.94], [216, 166, 235]),
        ([0.93, 0.50, 0.95], [251, 4, 245]),
    ];
    for (levels, system) in patches {
        let ours = shown(HLG, levels);
        let off = (0..3).map(|i| ours[i].abs_diff(system[i])).max();
        assert!(off <= Some(7), "{levels:?}: {ours:?} for {system:?}");
    }
}

#[test]
fn standard_primaries_in_high_range_keep_their_channels() {
    let red = |primaries| shown(Hdr { primaries, ..PQ }, [0.5, 0.0, 0.0]);
    let [r, g, b] = red(Primaries::Bt709);
    assert!(r > 100 && g == 0 && b == 0);
    // The wider a primary, the more of BT.709's red it takes to show it.
    assert!(red(Primaries::P3)[0] > r && red(Primaries::Bt2020)[0] > red(Primaries::P3)[0]);
}
