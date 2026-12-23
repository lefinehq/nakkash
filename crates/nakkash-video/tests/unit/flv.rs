//! Unit tests for `src/flv.rs`, on FLV files made here.

use std::io::Cursor;

use super::*;
use crate::container;

/// A boolean encoder, the inverse of the decoder VP6 headers are read
/// with, for writing the coded part of a key frame's header.
struct Bools {
    low: u32,
    range: u32,
    count: i32,
    out: Vec<u8>,
}

impl Bools {
    fn new() -> Bools {
        Bools {
            low: 0,
            range: 255,
            count: -24,
            out: Vec::new(),
        }
    }

    fn bit(&mut self, bit: bool) {
        let split = 1 + (((self.range - 1) * 128) >> 8);
        if bit {
            self.low += split;
            self.range -= split;
        } else {
            self.range = split;
        }
        let mut shift = self.range.leading_zeros() as i32 - 24;
        self.range <<= shift;
        self.count += shift;
        if self.count >= 0 {
            let offset = shift - self.count;
            if (self.low << (offset - 1)) & 0x8000_0000 != 0 {
                let mut at = self.out.len();
                while at > 0 && self.out[at - 1] == 0xff {
                    self.out[at - 1] = 0;
                    at -= 1;
                }
                self.out[at - 1] += 1;
            }
            self.out.push((self.low >> (24 - offset)) as u8);
            self.low = (self.low << offset) & 0x00ff_ffff;
            shift = self.count;
            self.count -= 8;
        }
        self.low <<= shift;
    }

    fn bits(&mut self, value: u32, n: u32) {
        (0..n).rev().for_each(|i| self.bit(value >> i & 1 == 1));
    }

    fn finish(mut self) -> Vec<u8> {
        (0..32).for_each(|_| self.bit(false));
        self.out
    }
}

/// A VP6 key frame's header, advanced profile, `mb` macroblocks wide and
/// high, after the byte of how much it is cropped by.
fn key_frame(crop: u8, mb: (u8, u8)) -> Vec<u8> {
    // Intra, quantiser 20, one stream; version 8, advanced profile.
    let mut frame = vec![crop, 20 << 1, (8 << 3) | (3 << 1)];
    let mut coded = Bools::new();
    for value in [mb.1, mb.0, mb.1, mb.0] {
        coded.bits(u32::from(value), 8);
    }
    coded.bits(0, 2);
    frame.extend(coded.finish());
    frame
}

/// An FLV file of these tags: type, time in ms, data.
fn flv(tags: &[(u8, u32, Vec<u8>)]) -> Vec<u8> {
    let mut file = b"FLV\x01\x01\0\0\0\x09\0\0\0\0".to_vec();
    for (kind, time, data) in tags {
        let size = u32::try_from(data.len()).unwrap();
        file.push(*kind);
        file.extend(&size.to_be_bytes()[1..]);
        file.extend(&time.to_be_bytes()[1..]);
        file.push((time >> 24) as u8);
        file.extend([0, 0, 0]);
        file.extend(data);
        file.extend((size + 11).to_be_bytes());
    }
    file
}

/// A video tag's data: kind (1 key, 2 inter) and codec, then `rest`.
fn video(kind: u8, codec: u8, rest: &[u8]) -> Vec<u8> {
    let mut data = vec![(kind << 4) | codec];
    data.extend(rest);
    data
}

#[test]
fn an_flv_track_holds_its_video_tags_as_samples() {
    let key = key_frame(0x21, (4, 3));
    let file = flv(&[
        (18, 0, b"\x02\0\x0aonMetaData".to_vec()),
        (9, 0, video(1, 4, &key)),
        (8, 0, vec![0x2a, 1, 2, 3]),
        (9, 40, video(2, 4, &[0x21, 0x80, 1, 2, 3])),
        (9, 80, video(2, 4, &[0x21, 0x80, 4, 5, 6, 7])),
    ]);
    let track = container::read(&mut Cursor::new(&file)).unwrap();
    // 4 by 3 macroblocks, cropped 2 px on the right and 1 at the bottom.
    assert_eq!((track.codec, track.width, track.height), (*b"VP6F", 62, 47));
    assert_eq!((track.timescale, track.shift), (1000, 0));
    let samples = &track.samples;
    assert_eq!(samples.len(), 3);
    assert_eq!(
        samples
            .iter()
            .map(|s| (s.show, s.duration, s.sync))
            .collect::<Vec<_>>(),
        [(0, 40, true), (40, 40, false), (80, 40, false)]
    );
    // A sample is the tag's data after its first byte.
    let first = &samples[0];
    assert_eq!(
        &file[first.offset as usize..][..first.size as usize],
        key.as_slice()
    );
    assert_eq!(samples[2].size, 6);
    assert!((track.seconds() - 0.12).abs() < 1e-9, "{}", track.seconds());
}

#[test]
fn an_flv_track_with_alpha_is_vp6a_and_reads_its_size_past_the_offset() {
    let mut key = key_frame(0, (2, 2));
    // Three bytes before the frame say where its alpha frame starts.
    key.splice(1..1, [0, 0, 9]);
    let file = flv(&[(9, 0, video(1, 5, &key))]);
    let track = container::read(&mut Cursor::new(&file)).unwrap();
    assert_eq!((track.codec, track.width, track.height), (*b"VP6A", 32, 32));
}

#[test]
fn an_flv_file_names_a_codec_it_cannot_decode() {
    let file = flv(&[(9, 0, video(1, 2, &[1, 2, 3, 4]))]);
    let error = container::read(&mut Cursor::new(&file)).unwrap_err();
    assert!(error.message.contains("codec 2"), "{}", error.message);
}

#[test]
fn an_flv_file_without_video_or_a_sized_key_frame_is_refused() {
    let audio = flv(&[(8, 0, vec![0x2a, 1, 2])]);
    assert!(container::read(&mut Cursor::new(&audio)).is_err());
    // Too short to hold a header: refused, not read past its end.
    let short = flv(&[(9, 0, video(1, 4, &[0, 0, 0, 0]))]);
    assert!(container::read(&mut Cursor::new(&short)).is_err());
    assert_eq!(vp6::size(&[0, 1, 2, 3], false), None);
}
