//! Unit tests for `src/toolbox.rs`.

use pretty_assertions::assert_eq;

use super::*;
use crate::colour::to_planes;

const SPEC: VideoSpec = VideoSpec {
    width: 320,
    height: 180,
    fps: 30.0,
};

/// Frame `n` of a bar moving over a gradient, with `noise` levels of noise
/// that changes every frame, as film grain does.
fn frame(n: u32, noise: u32) -> Frame {
    let (w, h) = (SPEC.width, SPEC.height);
    let mut seed = n.wrapping_mul(2_654_435_761).wrapping_add(1);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let grain = if noise == 0 {
                0
            } else {
                (seed % (2 * noise)) as i32 - noise as i32
            };
            let bar = (x + w - (n * 8) % w) % w < 40;
            let base = if bar { 230 } else { 40 + (x + y) as i32 / 4 };
            let v = (base + grain).clamp(0, 255) as u8;
            rgba.extend_from_slice(&[v, v, v / 2 + 60, 255]);
        }
    }
    Frame::Yuv420(to_planes(&rgba, w, h))
}

/// Every packet of `count` frames through `rate`, and the configuration.
fn encode(rate: RateControl, count: u32, noise: u32) -> (Vec<Packet>, DecoderConfig) {
    let mut toolbox = Toolbox::new(SPEC, System::H264, VideoQuality::Web, rate, 240).unwrap();
    let mut packets = Vec::new();
    for n in 0..count {
        packets.extend(toolbox.encode(&frame(n, noise)).unwrap());
    }
    packets.extend(toolbox.finish().unwrap());
    (packets, toolbox.config())
}

fn bytes(packets: &[Packet]) -> usize {
    packets.iter().map(|p| p.data.len()).sum()
}

#[test]
fn a_ceiling_never_reached_leaves_the_quality_alone() {
    // The system's encoders may write other bits from one run to the next,
    // so what is held is that the quality's one session took every frame.
    let high = Bitrate::new(100_000_000).unwrap();
    let rate = RateControl::Quality {
        ceiling: Some(high),
    };
    let mut toolbox = Toolbox::new(SPEC, System::H264, VideoQuality::Web, rate, 240).unwrap();
    let mut packets = Vec::new();
    for n in 0..60 {
        packets.extend(toolbox.encode(&frame(n, 0)).unwrap());
    }
    packets.extend(toolbox.finish().unwrap());
    assert_eq!((toolbox.offset, toolbox.frames), (0, 60));
    assert!(
        toolbox
            .ceiling
            .is_some_and(|(budget, _)| !budget.overdrawn())
    );
    assert_eq!(toolbox.settings.average_bitrate, None);
    assert_eq!(packets.len(), 60);
}

#[test]
fn noise_over_the_ceiling_goes_on_at_the_ceiling_in_one_stream() {
    let ceiling = Bitrate::new(600_000).unwrap();
    let (free, _) = encode(RateControl::Quality { ceiling: None }, 90, 60);
    let (held, config) = encode(
        RateControl::Quality {
            ceiling: Some(ceiling),
        },
        90,
        60,
    );
    // Every frame once, in order, starting with a keyframe.
    assert_eq!(
        held.iter().map(|p| p.frame).collect::<Vec<_>>(),
        (0..90).collect::<Vec<u64>>()
    );
    assert!(held[0].keyframe);
    // The second session starts with a keyframe of its own, and the stream
    // keeps the first session's configuration.
    let switched = held
        .iter()
        .skip(1)
        .position(|p| p.keyframe)
        .expect("a second keyframe");
    assert!(switched < 30, "switched at frame {}", switched + 1);
    assert!(matches!(config, DecoderConfig::Avc { ref record } if !record.is_empty()));
    // The frames after it keep near the ceiling, far under the quality's.
    let after = &held[switched + 1..];
    let rate = bytes(after) as f64 * 8.0 * SPEC.fps / after.len() as f64;
    // The system's encoders run over a low aim at first, then settle.
    assert!(rate < 2.0 * 600_000.0, "{rate} bit/s after the switch");
    assert!(
        bytes(&held) * 2 < bytes(&free),
        "{} vs {}",
        bytes(&held),
        bytes(&free)
    );
}

#[test]
fn a_known_length_lands_near_its_bitrate() {
    let bitrate = Bitrate::new(500_000).unwrap();
    let (packets, _) = encode(
        RateControl::Average {
            bitrate,
            frames: Some(90),
        },
        90,
        30,
    );
    let aimed = 500_000.0 * 3.0 / 8.0;
    let ratio = bytes(&packets) as f64 / aimed;
    // Within a fifth alone; other sessions on the system's encoder at the
    // same time, as in a whole test run, push it further over.
    assert!((0.6..1.5).contains(&ratio), "{ratio} of the bits aimed at");
}

#[test]
fn of_two_records_that_differ_in_level_alone_the_higher_is_kept() {
    // High profile, level 1.3 in the head and in the set, then level 2.
    let low = [
        1, 0x64, 0, 0x0d, 0xff, 0xe1, 0, 4, 0x27, 0x64, 0, 0x0d, 1, 0, 1, 0x28,
    ];
    let mut high = low;
    high[3] = 0x14;
    high[11] = 0x14;
    assert_eq!(higher_level(&low, &high), Some(high.to_vec()));
    assert_eq!(higher_level(&high, &low), Some(high.to_vec()));
    // Any other difference, or a head and set that disagree, is not joined.
    let mut other = high;
    other[13] = 9;
    assert_eq!(higher_level(&low, &other), None);
    let mut split = high;
    split[11] = 0x0d;
    assert_eq!(higher_level(&low, &split), None);
}

#[test]
fn a_switch_at_a_size_whose_level_follows_the_rate_keeps_one_stream() {
    // At 320x180 the system sets a lower level for the quality than for a
    // bitrate over a megabit: the stream keeps the higher.
    let ceiling = Bitrate::new(1_100_000).unwrap();
    let mut toolbox = Toolbox::new(
        SPEC,
        System::H264,
        VideoQuality::Master,
        RateControl::Quality {
            ceiling: Some(ceiling),
        },
        240,
    )
    .unwrap();
    let mut packets = Vec::new();
    for n in 0..60 {
        packets.extend(toolbox.encode(&frame(n, 60)).unwrap());
    }
    packets.extend(toolbox.finish().unwrap());
    assert!(packets.iter().skip(1).any(|p| p.keyframe), "no switch");
    let DecoderConfig::Avc { record } = toolbox.config() else {
        panic!("not H.264");
    };
    assert_eq!(record[3], record[11]);
}
