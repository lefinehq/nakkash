//! Unit tests for `src/rate.rs`.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

const HD: VideoSpec = VideoSpec {
    width: 1920,
    height: 1080,
    fps: 30.0,
};

#[rstest]
#[case("2.5M", 2_500_000)]
#[case("800k", 800_000)]
#[case("4000000", 4_000_000)]
#[case("0.8G", 800_000_000)]
#[case("0.05M", 50_000)]
fn a_bitrate_reads_bits_a_second(#[case] text: &str, #[case] bits: u32) {
    assert_eq!(text.parse::<Bitrate>().unwrap().bits(), bits);
}

#[rstest]
#[case("")]
#[case("M")]
#[case("2.5 M")]
#[case("2.5m")]
#[case("2.5MB")]
#[case("-1M")]
#[case("fast")]
fn a_bitrate_that_is_not_one_is_refused(#[case] text: &str) {
    let why = text.parse::<Bitrate>().unwrap_err().to_string();
    assert!(why.contains("is not a bitrate"), "{why}");
    assert!(why.contains("`2.5M`"), "{why}");
}

#[rstest]
#[case("10k")]
#[case("49999")]
#[case("2G")]
fn a_bitrate_out_of_range_is_refused(#[case] text: &str) {
    let why = text.parse::<Bitrate>().unwrap_err().to_string();
    assert!(why.contains("from 50 kbit/s to 800 Mbit/s"), "{why}");
}

#[rstest]
#[case(2_500_000, "2.5 Mbit/s")]
#[case(800_000, "800 kbit/s")]
#[case(9_331_200, "9.33 Mbit/s")]
#[case(62_208_000, "62.2 Mbit/s")]
fn a_bitrate_shows_three_digits_at_most(#[case] bits: u64, #[case] shown: &str) {
    assert_eq!(Bitrate::new(bits).unwrap().to_string(), shown);
}

#[rstest]
#[case("3MB", 3_000_000)]
#[case("800KB", 800_000)]
#[case("1.5GB", 1_500_000_000)]
#[case("2000000", 2_000_000)]
#[case("512B", 512)]
fn a_file_size_reads_bytes(#[case] text: &str, #[case] bytes: u64) {
    assert_eq!(text.parse::<FileSize>().unwrap().bytes(), bytes);
}

#[rstest]
#[case("3mb")]
#[case("3 MB")]
#[case("3MiB")]
#[case("0MB")]
#[case("big")]
fn a_file_size_that_is_not_one_is_refused(#[case] text: &str) {
    let why = text.parse::<FileSize>().unwrap_err().to_string();
    assert!(why.contains("is not a file size"), "{why}");
}

#[test]
fn a_size_leaves_the_container_and_the_sound_out_of_the_bitrate() {
    // 16 s at 30 fps into 3 MB, with 192 kbit/s of sound: 384 KB.
    let size = FileSize::new(3_000_000);
    let quiet = size.bitrate(480, 30.0, 0).unwrap().bits();
    let loud = size.bitrate(480, 30.0, 384_000).unwrap().bits();
    let fill = |bits: u32| f64::from(bits) * 16.0 / 8.0;
    // What is left after the container, less the margin.
    let left = (3_000_000 - 4_096 - 12 * 480) as f64 * (1.0 - SIZE_MARGIN);
    assert!((fill(quiet) - left).abs() < 2.0, "{quiet}");
    assert!((fill(quiet) - fill(loud) - 384_000.0 * (1.0 - SIZE_MARGIN)).abs() < 2.0);
}

#[test]
fn a_size_the_sound_fills_is_refused() {
    let why = FileSize::new(100_000)
        .bitrate(300, 30.0, 99_000)
        .unwrap_err()
        .to_string();
    assert!(
        why.contains("100 KB file for 10 s of video and 99 KB of sound"),
        "{why}"
    );
    assert!(why.contains("at least 50 kbit/s"), "{why}");
}

#[rstest]
#[case(VideoQuality::Draft, 3_110_400)]
#[case(VideoQuality::Web, 9_331_200)]
#[case(VideoQuality::Master, 37_324_800)]
fn each_quality_has_a_ceiling_in_bits_a_pixel(#[case] quality: VideoQuality, #[case] bits: u32) {
    assert_eq!(quality.ceiling(HD).map(Bitrate::bits), Some(bits));
}

#[test]
fn a_ceiling_follows_the_pixels_a_second() {
    let tall = VideoSpec {
        width: 1080,
        height: 1920,
        fps: 30.0,
    };
    let small = VideoSpec {
        width: 64,
        height: 64,
        fps: 10.0,
    };
    assert_eq!(
        VideoQuality::Web.ceiling(tall),
        VideoQuality::Web.ceiling(HD)
    );
    // Never below the lowest bitrate.
    assert_eq!(
        VideoQuality::Draft.ceiling(small).map(Bitrate::bits),
        Some(MIN_BITRATE)
    );
}

#[test]
fn a_bitrate_takes_the_place_of_the_quality_and_its_ceiling() {
    let web = VideoSettings::new(Codec::Av1);
    assert_eq!(
        web.rate_control(HD),
        RateControl::Quality {
            ceiling: VideoQuality::Web.ceiling(HD)
        }
    );
    let rate = Bitrate::new(2_000_000).unwrap();
    let aimed = VideoSettings {
        bitrate: Some(rate),
        frames: Some(90),
        ..web
    };
    assert_eq!(
        aimed.rate_control(HD),
        RateControl::Average {
            bitrate: rate,
            frames: Some(90)
        }
    );
}

#[cfg(target_os = "macos")]
#[test]
fn prores_has_no_rate_control() {
    let settings = VideoSettings::new(Codec::ProRes);
    assert_eq!(
        settings.rate_control(HD),
        RateControl::Quality { ceiling: None }
    );
}

#[test]
fn a_budget_takes_bursts_and_is_overdrawn_by_noise() {
    let ceiling = Bitrate::new(3_000_000).unwrap();
    // A keyframe of half a second's bits, then frames at half the ceiling.
    let mut budget = Budget::new(ceiling, 30.0);
    budget.spend(1_500_000);
    for _ in 0..300 {
        budget.frame();
        budget.spend(50_000);
        assert!(!budget.overdrawn());
    }
    // Frames at three times the ceiling overdraw it within half a second.
    let mut noisy = Budget::new(ceiling, 30.0);
    let mut frames = 0;
    while !noisy.overdrawn() {
        noisy.frame();
        noisy.spend(300_000);
        frames += 1;
    }
    assert_eq!(frames, 15);
}

#[test]
fn a_steer_spends_what_is_left_over_the_time_left() {
    // 4 s at 1 Mbit/s; the first second spends 2 Mbit.
    let mut steer = Steer::new(Bitrate::new(1_000_000).unwrap(), 120, 30.0);
    let mut aims = Vec::new();
    for frame in 1..=120 {
        steer.spend(if frame <= 30 { 66_667 } else { 25_000 });
        if let Some(aim) = steer.frame() {
            aims.push((frame, aim));
        }
    }
    // An aim every half second, none at the last frame.
    assert_eq!(
        aims.iter().map(|(frame, _)| *frame).collect::<Vec<_>>(),
        [15, 30, 45, 60, 75, 90, 105]
    );
    // After the first second, 2 Mbit of 4 are left for 3 s.
    let (_, aim) = aims[1];
    assert!((f64::from(aim) - 2_000_000.0 / 3.0).abs() < 100.0, "{aim}");
    // Never under a quarter of the bitrate.
    assert!(aims.iter().all(|(_, aim)| *aim >= 250_000));
}
