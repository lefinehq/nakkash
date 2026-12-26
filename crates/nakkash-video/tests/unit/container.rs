//! Unit tests for `src/container.rs`, on clips made for them.

use super::*;
use std::fs::File;

fn track(name: &str) -> Track {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    read(&mut File::open(path).unwrap()).unwrap()
}

#[test]
fn a_quicktime_track_gives_its_codec_size_and_samples() {
    let t = track("argb.mov");
    assert_eq!(
        (t.codec, t.width, t.height, t.depth),
        (*b"rle ", 32, 16, 32)
    );
    assert_eq!(t.samples.len(), 10);
    assert!((t.seconds() - 1.0).abs() < 1e-9, "{}", t.seconds());
    // Frames follow each other in the file and in time.
    for pair in t.samples.windows(2) {
        assert_eq!(pair[1].decode - pair[0].decode, i64::from(pair[0].duration));
        assert!(pair[1].offset >= pair[0].offset + u64::from(pair[0].size));
    }
    let sync: Vec<usize> = (0..10).filter(|&i| t.samples[i].sync).collect();
    assert_eq!(sync, [0, 4, 8]);
    assert_eq!(
        (t.sync_before(3), t.sync_before(4), t.sync_before(9)),
        (0, 4, 8)
    );
}

#[test]
fn an_mp4_track_shows_its_frames_in_order_through_its_edit_list() {
    let t = track("bframes.mp4");
    assert_eq!(&t.codec, b"avc1");
    assert!(t.extensions.iter().any(|(kind, _)| kind == b"avcC"));
    // B-frames decode out of the order they show in.
    assert!(t.samples.windows(2).any(|p| p[1].show < p[0].show));
    // On the clip's own time the shown frames start at 0 and step a frame.
    let mut shown: Vec<i64> = t.samples.iter().map(|s| s.show + t.shift).collect();
    shown.sort_unstable();
    let frame = i64::from(t.timescale) / 10;
    assert_eq!(shown, (0..10).map(|i| i * frame).collect::<Vec<_>>());
    assert!((t.seconds() - 1.0).abs() < 1e-9, "{}", t.seconds());
    let sync: Vec<usize> = (0..10).filter(|&i| t.samples[i].sync).collect();
    assert_eq!(sync, [0, 5]);
}

#[test]
fn without_an_edit_list_the_first_frame_shows_at_0() {
    // Its composition offsets start at two frames, as an encoder that
    // reorders frames writes them, and nothing shifts them back.
    let t = track("h264-count-noedit.mp4");
    assert!(t.samples.iter().all(|s| s.show >= 2002));
    assert_eq!(t.shift, -2002);
    let mut shown: Vec<i64> = t.samples.iter().map(|s| s.show + t.shift).collect();
    shown.sort_unstable();
    assert_eq!(shown, (0..20).map(|i| i * 1001).collect::<Vec<_>>());
    // With an edit list, the list says the same.
    assert_eq!(track("h264-count.mp4").shift, -2002);
}

#[test]
fn decoding_a_leading_picture_starts_from_the_group_before() {
    let t = track("h264-opengop.mp4");
    let samples = &t.samples;
    // A sync sample after the first, with pictures decoded after it that
    // show before it.
    let sync = (1..samples.len()).find(|&i| samples[i].sync).unwrap();
    let leading = (sync + 1..samples.len())
        .find(|&i| samples[i].show < samples[sync].show)
        .expect("a leading picture");
    let after = (leading + 1..samples.len())
        .find(|&i| samples[i].show > samples[sync].show)
        .expect("a picture after the sync sample");
    assert_eq!(t.start_for(sync), sync);
    // Both the leading picture and a later one decoded after it go back.
    assert_eq!(t.start_for(leading), t.sync_before(sync - 1));
    assert_eq!(t.start_for(after), t.sync_before(sync - 1));
    // In a closed group, every picture starts from its own sync sample.
    let t = track("h264-count.mp4");
    assert!((0..20).all(|i| t.start_for(i) == t.sync_before(i)));
}

#[test]
fn a_file_that_is_not_a_clip_says_so() {
    let mut bytes = std::io::Cursor::new(b"\x00\x00\x00\x08free".to_vec());
    let e = read(&mut bytes).unwrap_err();
    assert!(e.message.contains("no movie box"), "{}", e.message);
    let mut bytes = std::io::Cursor::new(b"\x00\x00\x01\x00moov".to_vec());
    let e = read(&mut bytes).unwrap_err();
    assert!(e.message.contains("runs past the end"), "{}", e.message);
}

/// The bytes of each sample of the fixture `name`, when each shows on the
/// clip's own time, how long, and whether decoding can start at it.
fn told(name: &str) -> Vec<(Vec<u8>, i64, u32, bool)> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let file = std::fs::read(path).unwrap();
    let t = read(&mut std::io::Cursor::new(&file)).unwrap();
    let samples = t.samples.iter();
    samples
        .map(|s| {
            let start = usize::try_from(s.offset).unwrap();
            let bytes = file[start..start + s.size as usize].to_vec();
            (bytes, s.show + t.shift, s.duration, s.sync)
        })
        .collect()
}

/// `h264-count.mp4` written in fragments, with every way a fragment has to
/// say where its data starts:
///
/// ```text
/// C="ffmpeg -i h264-count.mp4 -c copy"
/// $C -movflags +frag_keyframe+empty_moov+default_base_moof h264-frag.mp4
/// $C -movflags +frag_keyframe h264-frag-after.mp4
/// ffmpeg -i h264-count.mp4 -f lavfi -i "sine=440:d=0.9" -c:v copy -c:a aac -b:a 32k \
///   -map 0 -map 1 -movflags +frag_keyframe+empty_moov+omit_tfhd_offset \
///   h264-frag-sound.mp4
/// ```
#[test]
fn a_clip_in_fragments_has_the_samples_of_the_same_clip_whole() {
    let whole = told("h264-count.mp4");
    assert_eq!(whole.len(), 20);
    for name in [
        "h264-frag.mp4",
        "h264-frag-after.mp4",
        "h264-frag-sound.mp4",
    ] {
        assert!(told(name) == whole, "{name}");
    }
}

/// The file `bytes` with the first `from` replaced by `to`, as long.
fn with(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let at = bytes.windows(from.len()).position(|w| w == from).unwrap();
    let mut out = bytes.to_vec();
    out[at..at + to.len()].copy_from_slice(to);
    out
}

#[test]
fn a_clip_without_a_frame_is_an_error_rather_than_nothing() {
    let path = format!(
        "{}/tests/fixtures/h264-frag.mp4",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut file = std::fs::read(path).unwrap();
    // Its fragments hidden, all that is left is the empty movie box.
    while file.windows(4).any(|w| w == b"moof") {
        file = with(&file, b"moof", b"free");
    }
    let e = read(&mut std::io::Cursor::new(&file)).unwrap_err();
    assert_eq!(e.message, "a video track with no frames");
}

#[test]
fn a_damaged_fragment_is_an_error() {
    let path = format!(
        "{}/tests/fixtures/h264-frag.mp4",
        env!("CARGO_MANIFEST_DIR")
    );
    let file = std::fs::read(path).unwrap();
    let e = |file: &[u8]| read(&mut std::io::Cursor::new(file)).unwrap_err().message;
    let trun = file.windows(4).position(|w| w == b"trun").unwrap() + 4;
    // More samples than the run has fields for, then data far past the file.
    let mut many = file.clone();
    many[trun + 4..trun + 8].copy_from_slice(&[0xff; 4]);
    assert_eq!(e(&many), "a box shorter than its fields");
    let mut far = file.clone();
    far[trun + 8..trun + 12].copy_from_slice(&[0x7f, 0xff, 0xff, 0xff]);
    assert!(e(&far).contains("past the end of the file"), "{}", e(&far));
}

#[test]
fn a_header_matrix_turns_by_quarters_and_mirrors() {
    let turn = |[a, b, c, d]: [f64; 4]| {
        let mut tkhd = vec![0u8; 84];
        for (i, v) in [a, b, 0.0, c, d].into_iter().enumerate() {
            let fixed = (v * 65536.0) as i32;
            tkhd[40 + 4 * i..44 + 4 * i].copy_from_slice(&fixed.to_be_bytes());
        }
        Turn::of(&tkhd).unwrap()
    };
    let is = |swapped, across, down| Turn {
        swapped,
        across,
        down,
    };
    assert_eq!(turn([1.0, 0.0, 0.0, 1.0]), is(false, false, false));
    assert_eq!(turn([-1.0, 0.0, 0.0, -1.0]), is(false, true, true));
    assert_eq!(turn([-1.0, 0.0, 0.0, 1.0]), is(false, true, false));
    assert_eq!(turn([0.0, 1.0, -1.0, 0.0]), is(true, true, false));
    assert_eq!(turn([0.0, -1.0, 1.0, 0.0]), is(true, false, true));
    // No quarter turn, and no matrix at all.
    assert_eq!(turn([0.7, 0.7, -0.7, 0.7]), is(false, false, false));
    assert_eq!(turn([0.0; 4]), is(false, false, false));
    assert!(Turn::of(&[0; 30]).is_err());
}
