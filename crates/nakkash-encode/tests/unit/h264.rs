//! Unit tests for `src/h264.rs`.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::colour::to_planes;

#[test]
fn every_pin_parses_and_names_one_platform() {
    let mut platforms: Vec<_> = H264_LIBRARIES.iter().map(|p| p.platform).collect();
    for pinned in H264_LIBRARIES {
        assert_eq!(pinned.hash().to_string(), pinned.sha256);
        assert!(pinned.url.starts_with("https://"), "{}", pinned.url);
        assert!(pinned.url.ends_with(".bz2"), "{}", pinned.url);
    }
    platforms.dedup();
    assert_eq!(platforms.len(), H264_LIBRARIES.len());
}

#[rstest]
#[case::four(&[0, 0, 0, 1, 0x65, 9], &[0x65, 9])]
#[case::three(&[0, 0, 1, 0x41, 7], &[0x41, 7])]
#[case::none(&[0x41, 7], &[0x41, 7])]
fn a_start_code_is_taken_off(#[case] unit: &[u8], #[case] bare: &[u8]) {
    assert_eq!(strip_start_code(unit), bare);
}

#[test]
fn a_sample_keeps_the_first_parameter_sets_apart_and_prefixes_the_rest() {
    let mut sample = Sample::default();
    sample.add(&[0, 0, 0, 1, 0x67, 66, 0xc0, 40, 1]);
    sample.add(&[0, 0, 0, 1, 0x68, 2]);
    sample.add(&[0, 0, 0, 1, 0x67, 99]);
    sample.add(&[0, 0, 0, 1, 0x65, 3, 4, 5]);
    sample.add(&[0, 0, 0, 1]);
    assert_eq!(sample.sps.as_deref(), Some(&[0x67, 66, 0xc0, 40, 1][..]));
    assert_eq!(sample.pps.as_deref(), Some(&[0x68, 2][..]));
    assert_eq!(sample.data, [0, 0, 0, 4, 0x65, 3, 4, 5]);
}

#[test]
fn the_record_carries_profile_level_and_both_sets() {
    let record = avc_record(&[0x67, 66, 0xc0, 40, 1], &[0x68, 2]);
    assert_eq!(
        record,
        [
            1, 66, 0xc0, 40, 0xff, 0xe1, 0, 5, 0x67, 66, 0xc0, 40, 1, 1, 0, 2, 0x68, 2
        ]
    );
}

#[test]
fn an_odd_size_is_refused_before_the_library_is_loaded() {
    let spec = VideoSpec {
        width: 33,
        height: 32,
        fps: 30.0,
    };
    let err = LoadedH264::new(spec, VideoQuality::Web, Path::new("/nowhere"))
        .err()
        .unwrap();
    assert!(err.message.contains("33x32"), "{}", err.message);
}

#[test]
fn a_library_that_is_not_pinned_does_not_load() {
    let spec = VideoSpec {
        width: 32,
        height: 32,
        fps: 30.0,
    };
    let err = LoadedH264::new(spec, VideoQuality::Web, Path::new("/nowhere"))
        .err()
        .unwrap();
    assert!(err.message.contains("does not load"), "{}", err.message);
}

/// The pinned library for this platform, when the test machine keeps it in
/// the store `NAKKASH_CACHE` names: it is never downloaded by a test.
fn kept_library() -> Option<PathBuf> {
    let root = std::env::var_os("NAKKASH_CACHE")?;
    let pinned = h264_library_here()?;
    codec_store(Path::new(&root))
        .checked_path(&pinned.hash())
        .ok()
        .flatten()
}

/// Encodes `count` frames of a moving bar.
fn encode(library: &Path, count: u32) -> (Vec<Packet>, DecoderConfig) {
    let (w, h) = (64u32, 48u32);
    let spec = VideoSpec {
        width: w,
        height: h,
        fps: 30.0,
    };
    let mut encoder = LoadedH264::new(spec, VideoQuality::Web, library).unwrap();
    let mut packets = Vec::new();
    for frame in 0..count {
        let mut rgba = [20, 20, 60, 255].repeat((w * h) as usize);
        for y in 0..h {
            let x = ((frame * 4 + y) % w) as usize;
            rgba[(y as usize * w as usize + x) * 4..][..4].copy_from_slice(&[250, 200, 40, 255]);
        }
        packets.extend(
            encoder
                .encode(&Frame::Yuv420(to_planes(&rgba, w, h)))
                .unwrap(),
        );
    }
    packets.extend(encoder.finish().unwrap());
    (packets, encoder.config())
}

#[test]
fn the_kept_library_encodes_the_same_bytes_twice() {
    let Some(library) = kept_library() else {
        eprintln!("skipped: no H.264 library kept under NAKKASH_CACHE");
        return;
    };
    let (packets, config) = encode(&library, 12);
    assert_eq!(packets.len(), 12);
    assert!(packets[0].keyframe);
    assert!(packets[1..].iter().all(|p| !p.keyframe));
    assert_eq!(
        packets.iter().map(|p| p.frame).collect::<Vec<_>>(),
        (0..12).collect::<Vec<_>>()
    );
    let DecoderConfig::Avc { record } = &config else {
        panic!("{config:?}");
    };
    assert_eq!(record[0], 1);
    assert_eq!(encode(&library, 12), (packets, config));
}
