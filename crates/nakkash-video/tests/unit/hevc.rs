//! Unit tests for `src/hevc.rs`, on clips x265 made for them.

use std::fs::File;

use super::*;
use crate::container;

fn track(name: &str) -> Track {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    container::read(&mut File::open(path).unwrap()).unwrap()
}

#[test]
fn a_record_says_its_lengths_layers_and_colour() {
    let track = track("hevc-hlg.mp4");
    let (_, record) = configuration(&track).unwrap();
    assert_eq!((record.length_size, record.layers), (4, 1));
    let signal = record.sps.signal.expect("a signal type");
    assert_eq!(
        (signal.full_range, signal.description),
        (false, Some([9, 18, 9]))
    );
}

#[test]
fn a_record_cut_short_or_without_its_sets_is_an_error() {
    let track = track("hevc-count.mp4");
    let (body, _) = configuration(&track).unwrap();
    for length in [0, 22, 23, 40, body.len() - 1] {
        let e = Record::parse(&body[..length]).unwrap_err();
        assert!(e.message.contains("cut-short"), "{length}: {}", e.message);
    }
    let mut none = body[..23].to_vec();
    none[22] = 0;
    let e = Record::parse(&none).unwrap_err();
    assert!(e.message.contains("no sequence parameter set"));
    let without = Track {
        extensions: Vec::new(),
        ..track.clone()
    };
    assert!(configuration(&without).is_err());
}

#[test]
fn a_sample_no_other_refers_to_is_known_by_its_type_and_layer() {
    let record = |layers| Record {
        length_size: 4,
        layers,
        sps: Sps::default(),
    };
    // One slice of `kind` in temporal layer `layer`.
    let sample = |kind: u8, layer: u8| [0, 0, 0, 3, kind << 1, layer + 1, 0x80];
    assert!(record(1).disposable(&sample(0, 0)));
    assert!(record(1).disposable(&sample(8, 0)));
    assert!(!record(1).disposable(&sample(1, 0)));
    assert!(!record(1).disposable(&sample(19, 0)));
    // A lower layer's picture may be one a higher layer refers to.
    assert!(!record(2).disposable(&sample(0, 0)));
    assert!(record(2).disposable(&sample(2, 1)));
    // A stream that does not say its layers, and a sample cut short.
    assert!(!record(0).disposable(&sample(0, 0)));
    assert!(!record(1).disposable(&sample(0, 0)[..6]));
    assert!(!record(1).disposable(&[]));
}
