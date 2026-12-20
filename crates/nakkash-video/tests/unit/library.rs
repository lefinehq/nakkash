//! Unit tests for `src/library.rs`, on the test clips of `lib.rs`'s H.264
//! tests, through the OpenH264 library the test machine keeps in the store
//! `NAKKASH_CACHE` names. A test never downloads it; without it these pass
//! without checking anything.

use std::fs::File;
use std::path::{Path, PathBuf};

use nakkash_encode::h264::{codec_store, h264_library_here};

use crate::container;
use crate::{Clip, Frame, h264};

/// The kept library for this platform, when there is one.
fn kept_library() -> Option<PathBuf> {
    let root = std::env::var_os("NAKKASH_CACHE")?;
    let pinned = h264_library_here()?;
    codec_store(Path::new(&root))
        .checked_path(&pinned.hash())
        .ok()
        .flatten()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
}

/// The clip `name`, decoding through the library at `library`.
fn through(library: &Path, name: &str) -> Clip {
    let path = fixture(name);
    let mut file = File::open(&path).unwrap();
    let track = container::read(&mut file).unwrap();
    let decoder = h264::through_library(&track, library).unwrap();
    Clip::with(&path, file, track, decoder)
}

/// Every H.264 test clip.
#[cfg(target_os = "macos")]
const CLIPS: &[&str] = &[
    "bframes.mp4",
    "h264-box-wins.mp4",
    "h264-bt601.mp4",
    "h264-bt709.mp4",
    "h264-count-noedit.mp4",
    "h264-count.mp4",
    "h264-full.mp4",
    "h264-long.mp4",
    "h264-opengop.mp4",
    "h264-untagged-hd.mp4",
    "h264-untagged-sd.mp4",
];

/// The grey level of the middle of `frame`'s top-left quarter.
fn grey(frame: &Frame) -> u8 {
    frame.pixels[4 * (frame.width as usize * 8 + 16)]
}

/// The frame number a counting clip's picture shows, luma 16 + `step` `n`.
fn number(frame: &Frame, frames: usize, step: usize) -> usize {
    let level = |n: usize| ((step * n) as f64 * 255.0 / 219.0).round() as u8;
    let n = (0..frames)
        .min_by_key(|&n| level(n).abs_diff(grey(frame)))
        .unwrap();
    assert!(level(n).abs_diff(grey(frame)) <= 2, "grey {}", grey(frame));
    n
}

#[test]
fn each_sample_gives_its_own_picture_in_a_pass_and_after_any_seek() {
    let Some(library) = kept_library() else {
        return;
    };
    for (name, frames, step) in [
        ("h264-count.mp4", 20, 10),
        ("h264-opengop.mp4", 20, 10),
        ("h264-long.mp4", 40, 5),
    ] {
        let c = through(&library, name);
        assert_eq!(c.frames(), frames, "{name}");
        for n in 0..frames {
            assert_eq!(
                number(&c.frame(n).unwrap(), frames, step),
                n,
                "{name}: pass, {n}"
            );
        }
        let c = through(&library, name);
        for n in [
            19, 3, 12, 0, 7, 7, 15, 1, 8, 18, 5, 6, 4, 39, 20, 38, 17, 30,
        ] {
            if n < frames {
                assert_eq!(
                    number(&c.frame(n).unwrap(), frames, step),
                    n,
                    "{name}: seek, {n}"
                );
            }
        }
        // Each frame from a clip opened for it alone.
        for n in 0..frames {
            let c = through(&library, name);
            assert_eq!(
                number(&c.frame(n).unwrap(), frames, step),
                n,
                "{name}: alone, {n}"
            );
        }
    }
}

/// Both are conforming decoders of the same samples, converted by the same
/// code: the frames are the same.
#[cfg(target_os = "macos")]
#[test]
fn every_frame_is_the_system_decoder_s() {
    let Some(library) = kept_library() else {
        return;
    };
    for name in CLIPS {
        let ours = through(&library, name);
        let system = Clip::open(&fixture(name)).unwrap();
        assert_eq!(ours.frames(), system.frames(), "{name}");
        for n in 0..ours.frames() {
            let (a, b) = (ours.frame(n).unwrap(), system.frame(n).unwrap());
            assert_eq!((a.width, a.height), (b.width, b.height), "{name} frame {n}");
            let worst = a
                .pixels
                .iter()
                .zip(&b.pixels)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap();
            assert_eq!(worst, 0, "{name} frame {n}: off by {worst}");
        }
    }
}

#[test]
fn a_library_that_does_not_load_fails_the_opening() {
    let path = fixture("h264-count.mp4");
    let track = container::read(&mut File::open(&path).unwrap()).unwrap();
    let e = h264::through_library(&track, Path::new("/nonexistent/libopenh264.so"))
        .err()
        .unwrap();
    assert!(e.message.contains("does not load"), "{}", e.message);
}
