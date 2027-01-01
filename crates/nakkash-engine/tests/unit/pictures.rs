//! Unit tests for `src/pictures.rs`.

use std::fs;

use nakkash_format::Kind;
use nakkash_raster::{Image, Picture};

use super::*;

/// A fresh scratch folder for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-engine-pictures-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create a scratch folder");
    dir
}

/// A 3x2 opaque PNG.
fn png() -> Vec<u8> {
    Image::new(3, 2, [10, 20, 30, 255].repeat(6))
        .unwrap()
        .to_png()
        .unwrap()
}

/// The raster picture `still` holds.
fn raster(still: Still) -> Picture {
    match still {
        Still::Picture(picture) => picture,
        Still::Drawing(drawing) => panic!("a picture, not {drawing:?}"),
    }
}

/// A one-page PDF, 30 by 10 points, with a red square.
fn pdf() -> Vec<u8> {
    crate::test_support::pdf(30, 10, "", "", "1 0 0 rg 0 0 10 10 re f")
}

#[test]
fn a_picture_is_read_and_decoded_once() {
    let path = scratch("once").join("a.png");
    fs::write(&path, png()).unwrap();
    let pictures = Pictures::default();
    let first = raster(pictures.get(&path, MediaAlpha::Straight).unwrap());
    assert_eq!((first.width(), first.height()), (3, 2));
    // Gone from the disk, it is still drawn from what was decoded.
    fs::remove_file(&path).unwrap();
    assert_eq!(
        raster(pictures.get(&path, MediaAlpha::Straight).unwrap()),
        first
    );
}

#[test]
fn vector_footage_is_known_by_its_first_bytes_whatever_its_name() {
    let path = scratch("vector").join("logo.png");
    fs::write(&path, pdf()).unwrap();
    let Still::Drawing(drawing) = Pictures::default()
        .get(&path, MediaAlpha::Straight)
        .unwrap()
    else {
        panic!("a drawing");
    };
    assert_eq!(drawing.format(), "PDF");
    assert_eq!((drawing.size().width, drawing.size().height), (30.0, 10.0));
}

#[test]
fn vector_footage_that_cannot_be_read_names_its_path() {
    let path = scratch("broken").join("logo.ai");
    fs::write(&path, "%PDF-1.7\nno objects").unwrap();
    let e = Pictures::default()
        .get(&path, MediaAlpha::Straight)
        .unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert!(e.message.contains(&path.display().to_string()), "{e}");
}

#[test]
fn a_missing_file_names_its_path_and_what_was_expected() {
    let path = scratch("missing").join("nowhere.jpg");
    let e = Pictures::default()
        .get(&path, MediaAlpha::Straight)
        .unwrap_err();
    assert_eq!(e.kind, Kind::Io);
    assert!(e.message.contains(&path.display().to_string()), "{e}");
    assert_eq!(
        e.expected.as_deref(),
        Some("a PNG, JPEG, TIFF, WebP, BMP or PDF file, relative to the scene file's folder")
    );
}

#[test]
fn a_file_that_is_not_a_picture_names_its_path_and_the_formats() {
    let path = scratch("text").join("notes.png");
    fs::write(&path, "not a picture").unwrap();
    let e = Pictures::default()
        .get(&path, MediaAlpha::Straight)
        .unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert!(e.message.contains(&path.display().to_string()), "{e}");
    assert_eq!(
        e.expected.as_deref(),
        Some("a PNG, JPEG, TIFF, WebP, BMP or PDF file")
    );
}

#[test]
fn a_sequence_plays_a_file_a_frame_at_its_rate_and_ends() {
    let folder = scratch("sequence");
    for (number, red) in [(8, 80), (9, 160), (10, 240)] {
        let picture = Image::new(2, 2, [red, 0, 0, 255].repeat(4)).unwrap();
        fs::write(
            folder.join(format!("s_{number:02}.png")),
            picture.to_png().unwrap(),
        )
        .unwrap();
    }
    let path = folder.join("s_[08-10].png");
    let session = |rate: &str| -> crate::Session {
        format!(
            r##"{{"nakkash":1,"size":"2x2","fps":10,"dur":"1s","bg":"#000000","layers":[{{"id":"s","video":{path:?}{rate},"box":[2,2],"at":"1 1"}}]}}"##
        )
        .parse()
        .unwrap()
    };
    let reds = |session: &crate::Session| -> Vec<u8> {
        (0..8)
            .map(|frame| session.render(f64::from(frame)).unwrap().pixels()[0])
            .collect()
    };
    assert_eq!(
        reds(&session(r#","frame-rate":5"#)),
        [80, 80, 160, 160, 240, 240, 0, 0]
    );
    // 30 a second when it does not say: the last of three is over at 0.1 s.
    assert_eq!(reds(&session(""))[..2], [80, 0]);

    fs::remove_file(folder.join("s_09.png")).unwrap();
    let e = session(r#","frame-rate":10"#).render(1.0).unwrap_err();
    assert_eq!(e.kind, Kind::Io);
    assert!(e.message.contains("s_09.png"), "{e}");
}

#[test]
fn only_the_last_pictures_of_sequences_are_kept() {
    let folder = scratch("sequence-kept");
    let sequences = Sequences::default();
    for number in 0..=KEPT {
        let path = folder.join(format!("{number}.png"));
        fs::write(&path, png()).unwrap();
        sequences.get(&path, MediaAlpha::Straight).unwrap();
    }
    fs::remove_dir_all(&folder).unwrap();
    assert!(
        sequences
            .get(&folder.join("0.png"), MediaAlpha::Straight)
            .is_err()
    );
    assert!(
        sequences
            .get(&folder.join(format!("{KEPT}.png")), MediaAlpha::Straight)
            .is_ok()
    );
}

#[test]
fn the_same_picture_with_different_alpha_modes_caches_separately() {
    let path = scratch("alpha-modes").join("semi.png");
    let img = Image::new(2, 1, vec![100, 0, 0, 128, 200, 50, 25, 0]).unwrap();
    fs::write(&path, img.to_png().unwrap()).unwrap();
    let scene = format!(
        r##"{{"nakkash":1,"size":"6x1","fps":30,"dur":"1s","bg":"#000000","layers":[
            {{"id":"s","image":{path:?},"box":[2,1],"at":"1 0.5"}},
            {{"id":"p","image":{path:?},"box":[2,1],"at":"3 0.5","alpha":"premultiplied"}},
            {{"id":"i","image":{path:?},"box":[2,1],"at":"5 0.5","alpha":"ignore"}}
        ]}}"##
    );
    let session: crate::Session = scene.parse().unwrap();
    let out = session
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    // Straight premultiplies 100 * 128/255 ≈ 50; premultiplied keeps 100; ignore keeps 200 even at a=0.
    assert!(
        out.pixel(0, 0).unwrap()[0].abs_diff(50) <= 1,
        "{:?}",
        out.pixel(0, 0)
    );
    assert!(
        out.pixel(2, 0).unwrap()[0].abs_diff(100) <= 1,
        "{:?}",
        out.pixel(2, 0)
    );
    assert_eq!(out.pixel(5, 0).unwrap(), [200, 50, 25, 255]);
}
