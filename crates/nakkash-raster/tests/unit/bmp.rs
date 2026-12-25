//! Unit tests for `src/bmp.rs`, on files written here byte by byte.

use super::*;
use proptest::prelude::*;
use rstest::rstest;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// Red, green, blue and white, as a palette.
const COLOURS: [u8; 16] = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];

/// A bottom-up BMP two pixels wide and high with a 40-byte header: `rows`
/// are its bytes as stored, after `before` (a palette or masks).
pub(crate) fn a_bmp(
    bits: u16,
    compression: u32,
    colours: u32,
    before: &[u8],
    rows: &[u8],
) -> Vec<u8> {
    let at = 54 + before.len() as u32;
    let mut out = b"BM".to_vec();
    out.extend((at + rows.len() as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(at.to_le_bytes());
    for v in [40u32, 2, 2] {
        out.extend(v.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes());
    out.extend(bits.to_le_bytes());
    for v in [compression, rows.len() as u32, 2835, 2835, colours, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend(before);
    out.extend(rows);
    out
}

/// The 16 bytes of four masks.
fn masks(masks: [u32; 4]) -> Vec<u8> {
    masks.iter().flat_map(|mask| mask.to_le_bytes()).collect()
}

// Every file is red and green over blue and white; rows are stored from the
// bottom, so blue comes first, and are padded to four bytes.
#[rstest]
#[case::three_bytes(a_bmp(24, 0, 0, &[], &[
    255, 0, 0, 255, 255, 255, 0, 0,
    0, 0, 255, 0, 255, 0, 0, 0,
]))]
// The fourth byte is no alpha without a mask that says so.
#[case::four_bytes(a_bmp(32, 0, 0, &[], &[
    255, 0, 0, 0, 255, 255, 255, 0,
    0, 0, 255, 0, 0, 255, 0, 0,
]))]
#[case::fifteen_bits(a_bmp(16, 0, 0, &[], &[
    0x1F, 0, 0xFF, 0x7F,
    0, 0x7C, 0xE0, 0x03,
]))]
#[case::masks(a_bmp(16, 3, 0, &masks([0xF800, 0x07E0, 0x001F, 0])[..12], &[
    0x1F, 0, 0xFF, 0xFF,
    0, 0xF8, 0xE0, 0x07,
]))]
#[case::bytes(a_bmp(8, 0, 4, &COLOURS, &[2, 3, 0, 0, 0, 1, 0, 0]))]
#[case::nibbles(a_bmp(4, 0, 4, &COLOURS, &[0x23, 0, 0, 0, 0x01, 0, 0, 0]))]
// Two of one index, a row's end; indices as they are; the picture's end.
#[case::byte_runs(a_bmp(8, 1, 4, &COLOURS, &[1, 2, 1, 3, 0, 0, 1, 0, 1, 1, 0, 1]))]
#[case::nibble_runs(a_bmp(4, 2, 4, &COLOURS, &[2, 0x23, 0, 0, 2, 0x01, 0, 1]))]
fn a_picture_is_read_whatever_its_depth(#[case] file: Vec<u8>) {
    let image = decode(&file).unwrap();
    assert_eq!((image.width(), image.height()), (2, 2));
    assert_eq!(image.pixels(), [RED, GREEN, BLUE, WHITE].concat());
}

#[test]
fn a_negative_height_is_stored_from_the_top() {
    let mut file = a_bmp(8, 0, 4, &COLOURS, &[0, 1, 0, 0, 2, 3, 0, 0]);
    file[22..26].copy_from_slice(&(-2i32).to_le_bytes());
    let image = decode(&file).unwrap();
    assert_eq!(image.pixels(), [RED, GREEN, BLUE, WHITE].concat());
}

#[test]
fn a_mask_for_alpha_is_kept() {
    let four = masks([0xFF, 0xFF00, 0x00FF_0000, 0xFF00_0000]);
    let rows = [
        9, 8, 7, 255, 1, 2, 3, 0, 200, 100, 0, 128, 255, 255, 255, 255,
    ];
    let image = decode(&a_bmp(32, 6, 0, &four, &rows)).unwrap();
    let want = [[200, 100, 0, 128], WHITE, [9, 8, 7, 255], [1, 2, 3, 0]];
    assert_eq!(image.pixels(), want.concat());
}

#[test]
fn indices_written_whole_and_skipped_ones_mix_in_runs() {
    // Three indices as they are (padded), then two pixels on and a row up.
    let mut file = a_bmp(
        8,
        1,
        4,
        &COLOURS,
        &[0, 3, 0, 1, 2, 0, 0, 2, 0, 1, 1, 3, 0, 1],
    );
    file[18..22].copy_from_slice(&4i32.to_le_bytes());
    let image = decode(&file).unwrap();
    let clear = [0; 4];
    let want = [clear, clear, clear, WHITE, RED, GREEN, BLUE, clear];
    assert_eq!(image.pixels(), want.concat());
}

#[test]
fn the_first_header_has_three_byte_colours() {
    let mut file = b"BM".to_vec();
    file.extend([0; 8]);
    file.extend(32u32.to_le_bytes());
    file.extend(12u32.to_le_bytes());
    for v in [2u16, 1, 1, 1] {
        file.extend(v.to_le_bytes());
    }
    // Red and white, then one row whose high bits are the two pixels.
    file.extend([0, 0, 255, 255, 255, 255, 0b0100_0000, 0, 0, 0]);
    let image = decode(&file).unwrap();
    assert_eq!(image.pixels(), [RED, WHITE].concat());
}

#[rstest]
#[case::cut(a_bmp(24, 0, 0, &[], &[0; 9]), "the file ends early")]
#[case::jpeg_inside(a_bmp(0, 4, 0, &[], &[0; 16]), "0 bits a pixel packed as 4")]
fn a_file_that_cannot_be_read_says_why(#[case] file: Vec<u8>, #[case] why: &str) {
    assert_eq!(decode(&file).unwrap_err(), why);
}

#[test]
fn a_size_the_file_cannot_fill_is_refused_before_any_memory_is_taken() {
    for (bits, packing) in [(32, 0), (8, 1)] {
        let mut file = a_bmp(bits, packing, 4, &COLOURS, &[0; 16]);
        file[18..22].copy_from_slice(&65_535i32.to_le_bytes());
        file[22..26].copy_from_slice(&65_535i32.to_le_bytes());
        assert_eq!(decode(&file).unwrap_err(), "the file ends early");
    }
}

proptest! {
    /// Whatever bytes follow the letters, reading ends in a picture or a
    /// reason.
    #[test]
    fn no_file_breaks_the_reader(
        bits in prop::sample::select(vec![1u16, 4, 8, 16, 24, 32]),
        packing in 0u32..7,
        colours in 0u32..300,
        size in (-9i32..40, -9i32..40),
        body in prop::collection::vec(any::<u8>(), 0..400),
    ) {
        let mut file = a_bmp(bits, packing, colours, &COLOURS, &body);
        file[18..22].copy_from_slice(&size.0.to_le_bytes());
        file[22..26].copy_from_slice(&size.1.to_le_bytes());
        if let Ok(image) = decode(&file) {
            prop_assert_eq!(image.width() as i32, size.0);
            prop_assert_eq!(image.height() as i32, size.1.abs());
        }
    }
}
