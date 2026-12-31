//! Unit tests for `src/nodes/chance.rs`: each rule against numbers of its
//! published form.

use super::*;

fn close(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 1e-6, "{found} for {wanted}");
}

#[test]
fn the_twister_draws_its_published_numbers() {
    let mut twister = Twister::new(13 + 23_567 * 5);
    for wanted in [0.118_486, 0.650_222, 0.410_995_6] {
        close(twister.draw(), wanted);
    }
    // Past its first turn.
    let last = (3..630).map(|_| twister.draw()).last();
    close(last.unwrap(), 0.259_730);
}

#[test]
fn the_four_parts_draw_as_the_script_language_does() {
    for (seed, wanted) in [
        (0.0, [0.794_206_3, 0.698_852_5, 0.590_103_7]),
        (26_024.0, [0.775_151, 0.543_030_6, 0.150_830_4]),
    ] {
        let mut drawn = Tausworthe::new(seed);
        for wanted in wanted {
            close(drawn.draw(), wanted);
        }
    }
}

#[test]
fn a_wobble_is_the_noise_along_a_line() {
    for (x, wanted) in [
        (0.0, 0.0),
        (0.37, 0.255_697),
        (17.29, 0.562_889),
        (-4.6, 0.223_224),
        (1300.21, -0.162_753),
    ] {
        close(wobble(x, 1.0), wanted);
    }
    close(wobble(0.413, 2.5), 0.117_394);
    close(wobble(0.37, 0.0), 0.0);
}
