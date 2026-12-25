//! Unit tests for `src/stills.rs`. The files are written here, byte by byte
//! where a format's own layout is what is tested.

use super::*;
use rstest::rstest;

const HALVES: &[u8] = include_bytes!("../fixtures/halves.jpg");

/// Four pixels in two rows, the second row unlike the first.
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

fn four() -> Vec<u8> {
    [RED, GREEN, BLUE, WHITE].concat()
}

/// A little-endian TIFF two pixels wide and high of `samples`, each of
/// `bits` bits: `photometric` says what they are, `extra` what the channel
/// past the colours is and `planar` 2 that each channel is a plane.
fn a_tiff(
    channels: u16,
    bits: u16,
    photometric: u16,
    extra: Option<u16>,
    planar: u16,
    samples: &[u8],
) -> Vec<u8> {
    let mut out = b"II*\0".to_vec();
    // The samples, then a list of the bits a channel, the places and the
    // lengths of the planes, then the tags.
    out.extend((8 + samples.len() as u32 + 40).to_le_bytes());
    out.extend(samples);
    let bits_at = out.len() as u32;
    for _ in 0..4 {
        out.extend(bits.to_le_bytes());
    }
    let planes = if planar == 2 { u32::from(channels) } else { 1 };
    let long = samples.len() as u32 / planes;
    let at: Vec<u32> = (0..planes).map(|plane| 8 + plane * long).collect();
    let places_at = out.len() as u32;
    for plane in 0..4usize {
        out.extend(at.get(plane).unwrap_or(&0).to_le_bytes());
    }
    let lengths_at = out.len() as u32;
    for _ in 0..4 {
        out.extend(long.to_le_bytes());
    }
    let (short, wide) = (3u16, 4u16);
    let bits_value = match channels {
        1 => u32::from(bits),
        2 => u32::from(bits) << 16 | u32::from(bits),
        _ => bits_at,
    };
    let (places, lengths) = match planes {
        1 => (8, long),
        _ => (places_at, lengths_at),
    };
    let mut tags = vec![
        (256u16, short, 1, 2u32),
        (257, short, 1, 2),
        (258, short, u32::from(channels), bits_value),
        (259, short, 1, 1),
        (262, short, 1, u32::from(photometric)),
        (273, wide, planes, places),
        (277, short, 1, u32::from(channels)),
        (278, short, 1, 2),
        (279, wide, planes, lengths),
        (284, short, 1, u32::from(planar)),
    ];
    if let Some(kind) = extra {
        tags.push((338, short, 1, u32::from(kind)));
    }
    out.extend((tags.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in tags {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(value.to_le_bytes());
    }
    out.extend([0; 4]);
    out
}

/// `pixels` two wide and high as a lossless WebP file.
fn a_webp(pixels: &[u8], colours: image_webp::ColorType) -> Vec<u8> {
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(pixels, 2, 2, colours)
        .unwrap();
    out
}

#[rstest]
#[case::rgb(a_tiff(3, 8, 2, None, 1, &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]), four())]
#[case::planes(a_tiff(3, 8, 2, None, 2, &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255]), four())]
#[case::deep(a_tiff(1, 16, 1, None, 1, &[0, 0, 0xFF, 0xFF, 0x80, 0x80, 0x01, 0x40]), [
    [0, 0, 0, 255], WHITE, [128, 128, 128, 255], [64, 64, 64, 255],
].concat())]
#[case::white_is_zero(a_tiff(1, 8, 0, None, 1, &[0, 255, 55, 0]), [
    WHITE, [0, 0, 0, 255], [200, 200, 200, 255], WHITE,
].concat())]
#[case::alpha(
    a_tiff(4, 8, 2, Some(2), 1, &[200, 100, 0, 128, 0, 0, 0, 0, 255, 0, 0, 255, 0, 255, 0, 1]),
    vec![200, 100, 0, 128, 0, 0, 0, 0, 255, 0, 0, 255, 0, 255, 0, 1],
)]
#[case::multiplied_alpha(
    a_tiff(4, 8, 2, Some(1), 1, &[100, 50, 0, 128, 0, 0, 0, 0, 255, 0, 0, 255, 0, 51, 0, 51]),
    vec![199, 100, 0, 128, 0, 0, 0, 0, 255, 0, 0, 255, 0, 255, 0, 51],
)]
#[case::a_channel_that_is_no_alpha(
    a_tiff(4, 8, 2, Some(0), 1, &[255, 0, 0, 0, 0, 255, 0, 9, 0, 0, 255, 0, 255, 255, 255, 0]),
    four(),
)]
#[case::grey_and_alpha(a_tiff(2, 8, 1, Some(2), 1, &[9, 255, 80, 128, 0, 0, 255, 255]), [
    [9, 9, 9, 255], [80, 80, 80, 128], [0, 0, 0, 0], WHITE,
].concat())]
fn a_tiff_is_read_as_its_tags_say(#[case] bytes: Vec<u8>, #[case] want: Vec<u8>) {
    let image = decode_image(&bytes).unwrap();
    assert_eq!((image.width(), image.height()), (2, 2));
    assert_eq!(image.pixels(), want);
}

#[test]
fn a_tiff_of_inks_is_an_error_not_a_wrong_picture() {
    let e = decode_image(&a_tiff(4, 8, 5, None, 1, &[0; 16])).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert_eq!(e.message, "TIFF: pixels of CMYK(8)");
}

#[test]
fn a_webp_keeps_its_alpha() {
    let clear = [[9, 8, 7, 255], [200, 100, 0, 128], RED, WHITE].concat();
    let image = decode_image(&a_webp(&clear, image_webp::ColorType::Rgba8)).unwrap();
    assert_eq!(image.pixels(), clear);
    let solid = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
    let image = decode_image(&a_webp(&solid, image_webp::ColorType::Rgb8)).unwrap();
    assert_eq!(image.pixels(), four());
}

#[rstest]
#[case::empty(b"")]
#[case::text(b"not a picture")]
#[case::gif(b"GIF89a\x01\x00\x01\x00")]
#[case::two_letters(b"BM is how this text starts, no more")]
#[case::sound(b"RIFF\x04\0\0\0WAVE")]
fn bytes_of_no_format_are_told_the_formats(#[case] bytes: &[u8]) {
    let e = decode_image(bytes).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert_eq!(
        e.expected.as_deref(),
        Some("a PNG, JPEG, TIFF, WebP or BMP file")
    );
}

#[rstest]
#[case::png(Image::new(2, 2, four()).unwrap().to_png().unwrap(), "a PNG")]
#[case::jpeg(HALVES.to_vec(), "a JPEG")]
#[case::tiff(a_tiff(1, 8, 1, None, 1, &[0; 4]), "a TIFF")]
#[case::webp(a_webp(&four(), image_webp::ColorType::Rgba8), "a WebP")]
#[case::bmp([&b"BM"[..], &[0; 12], &[40, 0, 0, 0], &[0; 42]].concat(), "a BMP")]
fn a_cut_file_is_its_decoders_error(#[case] whole: Vec<u8>, #[case] expected: &str) {
    let cut = &whole[..whole.len() / 2];
    let e = decode_image(cut).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert_eq!(e.expected.as_deref(), Some(expected));
}
