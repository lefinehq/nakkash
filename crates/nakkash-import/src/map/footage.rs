//! Footage files: which ones a scene draws as image layers ([D41]) or
//! video layers, or plays as audio layers, and why it draws the others as
//! nothing. Finding a file on
//! disk and reading which codec a clip is in are the caller's job, since
//! the import reads no files; it hands over what it found in
//! [`Options::footage`](super::Options::footage),
//! [`Options::videos`](super::Options::videos),
//! [`Options::sounds`](super::Options::sounds) and
//! [`Options::vectors`](super::Options::vectors).
//!
//! [D41]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D041-image-layers-name-their-file-and-carry-their-box.md

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::report::{MediaKind, MediaReport};
use super::{Sound, Vector, Video};
use crate::model::{Footage, Source};

/// The file extensions of the still pictures an image layer draws.
pub const STILL_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"];

/// The file extensions of formats that hold one picture, whether an image
/// layer draws them or not.
const PICTURE_EXTENSIONS: [&str; 13] = [
    "png", "jpg", "jpeg", "tif", "tiff", "webp", "exr", "tga", "dpx", "bmp", "psd", "hdr", "gif",
];

/// Whether the file at `stored` holds one picture, by its extension: what
/// lasts in a project that names it is then the time it is shown for, or a
/// sequence it is the first file of.
pub(crate) fn holds_one_picture(stored: &str) -> bool {
    has_extension(stored, &PICTURE_EXTENSIONS)
}

/// What one footage file becomes.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Media<'a> {
    /// A still picture, found at this path for the scene's `image`.
    Still(&'a str),
    /// Vector footage that was read, found at this path for the scene's
    /// `image` ([D70]).
    ///
    /// [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md
    Vector(&'a str, &'a Vector),
    /// A clip in a codec with a decoder, found at this path for the
    /// scene's `video`.
    Clip(&'a str),
    /// The pictures of a sequence, all found, as the one path that names
    /// them for the scene's `video` ([D426]).
    ///
    /// [D426]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md
    Sequence(&'a str),
    /// A sound in a format with a decoder, found at this path for the
    /// scene's `audio`.
    Sound(&'a str),
    /// Something the scene cannot draw or play yet, and why, as the report
    /// says it.
    Unusable(Cow<'static, str>),
}

impl<'a> Media<'a> {
    /// Footage the scene cannot use because of the format or codec, `name`,
    /// it is in: `what` it is.
    fn unread(what: &str, name: &str) -> Self {
        Media::Unusable(format!("{what} {name}").into())
    }

    /// The path the scene names the file by, when it uses it.
    pub(super) fn file(&self) -> Option<&'a str> {
        match self {
            Media::Still(path)
            | Media::Vector(path, _)
            | Media::Clip(path)
            | Media::Sequence(path)
            | Media::Sound(path) => Some(path),
            Media::Unusable(_) => None,
        }
    }

    /// Why the scene cannot use it, when it cannot.
    pub(super) fn why(&self) -> Option<String> {
        match self {
            Media::Unusable(why) => Some(why.to_string()),
            _ => None,
        }
    }
}

/// What makes two footage items one file in the report.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum MediaKey {
    /// The same stored path, read as the same kind and size.
    File(String, MediaKind, Option<[u32; 2]>),
    /// An item that names no file, by its id.
    Item(u32),
}

/// What the report says of the footage called `name`, which became `file`;
/// no layer is on it yet.
pub(super) fn report(name: &str, footage: &Footage, file: &Media<'_>) -> MediaReport {
    let path = match &footage.source {
        Source::File { path } => path.clone(),
        Source::Sequence { path } => Some(path.clone()),
        _ => None,
    };
    let lasts = footage.duration > 0.0;
    let kind = match (footage.has_picture(), lasts) {
        (false, _) => MediaKind::Audio,
        (true, true) if path.as_deref().is_some_and(is_still) => MediaKind::Sequence,
        (true, true) => MediaKind::Video,
        (true, false) => MediaKind::Image,
    };
    MediaReport {
        name: name.to_owned(),
        path,
        kind,
        size: footage
            .has_picture()
            .then_some([footage.width, footage.height]),
        frame_rate: (footage.frame_rate > 0.0).then_some(footage.frame_rate),
        duration: lasts.then_some(footage.duration),
        file: file.file().map(str::to_owned),
        why: file.why(),
        at: Vec::new(),
    }
}

/// Whether the file at `stored` is a still picture an image layer draws, by
/// its extension.
fn is_still(stored: &str) -> bool {
    has_extension(stored, &STILL_EXTENSIONS)
}

/// Whether the file at `stored` has one of `extensions`, in any case.
fn has_extension(stored: &str, extensions: &[&str]) -> bool {
    extension(stored).is_some_and(|extension| {
        extensions
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// The footage files found on disk, by the path the project stores, and
/// what the caller read of the clips and sounds among them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Files<'a> {
    /// The path a layer names for each file found.
    pub found: &'a BTreeMap<String, String>,
    /// What each found clip is.
    pub videos: &'a BTreeMap<String, Video>,
    /// What each found sound is.
    pub sounds: &'a BTreeMap<String, Sound>,
    /// What each found vector footage file is.
    pub vectors: &'a BTreeMap<String, Vector>,
}

/// What the footage `footage`, stored at `stored`, becomes, given the
/// `files` found.
pub(super) fn media<'a>(footage: &Footage, stored: &str, files: Files<'a>) -> Media<'a> {
    let Files {
        found,
        videos,
        sounds,
        vectors,
    } = files;
    // Vector footage is known by what the caller read, whatever its name.
    if let (Some(path), Some(vector), false) = (
        found.get(stored),
        vectors.get(stored),
        footage.duration > 0.0,
    ) {
        return match vector.reads {
            true => Media::Vector(path, vector),
            false => Media::Unusable(
                format!("vector footage in {} it cannot read", vector.format).into(),
            ),
        };
    }
    if matches!(footage.source, Source::Sequence { .. }) {
        return found.get(stored).map_or(
            Media::Unusable("an image sequence it cannot find all files of".into()),
            |path| Media::Sequence(path),
        );
    }
    let still = is_still(stored);
    // Stills last no time; anything that does is a clip or a sequence.
    match (!footage.has_picture(), footage.duration > 0.0, still) {
        // Footage without a picture is a sound.
        (true, _, _) => match (found.get(stored), sounds.get(stored)) {
            (None, _) => Media::Unusable("audio footage it cannot find".into()),
            (Some(path), Some(sound)) if sound.decodes => Media::Sound(path),
            (Some(_), Some(sound)) => Media::unread("audio footage in", &sound.format),
            (Some(_), None) => Media::Unusable("audio footage in a format it cannot read".into()),
        },
        (false, true, true) => Media::Unusable("image sequences".into()),
        (false, true, false) => match (found.get(stored), videos.get(stored)) {
            (None, _) => Media::Unusable("video footage it cannot find".into()),
            (Some(path), Some(video)) if video.decodes => Media::Clip(path),
            (Some(_), Some(video)) => Media::unread("video footage in", &video.codec),
            (Some(_), None) => Media::Unusable("video footage".into()),
        },
        (false, false, false) => Media::Unusable("footage in a format it cannot read".into()),
        (false, false, true) => match found.get(stored) {
            Some(path) => Media::Still(path),
            None => Media::Unusable("image footage it cannot find".into()),
        },
    }
}

/// The part of vector footage's page an image layer shows over a box the
/// footage's size, `[x, y, width, height]`: the page, or its art bounds,
/// whichever, rounded out to whole units, is that size ([D70]). `None` when
/// it is the page exactly, which the scene shows by default; an error when
/// neither is, and the page is stretched over the box.
///
/// [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md
pub(super) fn vector_region(footage: &Footage, vector: &Vector) -> Result<Option<[f64; 4]>, ()> {
    let size = [f64::from(footage.width), f64::from(footage.height)];
    let [width, height] = vector.page;
    let page = [0.0, 0.0, width, height];
    let rounded_out = |[x, y, w, h]: [f64; 4]| {
        let (x0, y0) = (x.floor(), y.floor());
        let (x1, y1) = ((x + w).ceil(), (y + h).ceil());
        [x0, y0, x1 - x0, y1 - y0]
    };
    let fits = |[_, _, w, h]: [f64; 4]| (w - size[0]).abs() < 0.5 && (h - size[1]).abs() < 0.5;
    if fits(page) && page.iter().all(|v| v.fract() == 0.0) {
        return Ok(None);
    }
    [Some(page), vector.art]
        .into_iter()
        .flatten()
        .map(rounded_out)
        .find(|&region| fits(region))
        .map(Some)
        .ok_or(())
}

/// The last part of a stored path, whichever separator the machine that
/// stored it used.
pub fn file_name(stored: &str) -> &str {
    stored.rsplit(['/', '\\']).next().unwrap_or(stored)
}

/// The extension of a stored path's file name, without its dot.
fn extension(stored: &str) -> Option<&str> {
    file_name(stored)
        .rsplit_once('.')
        .map(|(_, extension)| extension)
}

#[cfg(test)]
#[path = "../../tests/unit/map/footage.rs"]
mod tests;
