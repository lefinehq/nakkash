//! The pictures a scene's image layers draw (step `picture`): each file
//! read and decoded once per session, when a frame first needs it, however
//! many frames and threads draw it. A file no frame shows is never read.
//!
//! A file is a raster picture (PNG, JPEG, TIFF, WebP, BMP) or vector footage (PDF, and the
//! `.ai` files that are PDF inside, [D70]), told apart by how it starts.
//! Vector footage is read into a [`Drawing`] once; the pictures drawn of it
//! at each size are kept with it.
//!
//! [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use nakkash_format::{Diagnostic, Kind, MediaAlpha, Result};
use nakkash_raster::Picture;
use nakkash_vector::Drawing;

use crate::stage::stage;

/// What an image layer's file holds.
#[derive(Debug, Clone)]
pub(crate) enum Still {
    /// Pixels.
    Picture(Picture),
    /// Vector footage, drawn at the size each frame asks for.
    Drawing(Arc<Drawing>),
}

/// Which decoded picture a cache slot holds: its path and alpha interpretation.
type PictureKey = (PathBuf, MediaAlpha);

/// A decoded still, made once by the first thread to ask.
type DecodedStill = Arc<OnceLock<Result<Still>>>;

/// Decoded pictures by file and alpha interpretation, each decoded at most
/// once: the first thread to ask decodes it, and any other asking meanwhile
/// waits for that result.
#[derive(Debug, Default)]
pub(crate) struct Pictures {
    decoded: Mutex<HashMap<PictureKey, DecodedStill>>,
}

impl Pictures {
    /// The picture in the file at `path`, read and decoded on first use with
    /// `alpha` interpretation. A failure is kept too, so a missing file is
    /// reported once.
    ///
    /// # Errors
    /// A [`Kind::Io`](nakkash_format::Kind::Io) diagnostic naming the file
    /// when it cannot be read, or the decoder's when it is not a picture,
    /// with the file in its message.
    pub(crate) fn get(&self, path: &Path, alpha: MediaAlpha) -> Result<Still> {
        let cell = Arc::clone(
            self.decoded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry((path.to_path_buf(), alpha))
                .or_default(),
        );
        // Decoded outside the lock, so other files decode at the same time.
        cell.get_or_init(|| stage("picture", || read(path, alpha)))
            .clone()
    }
}

/// A picture of a sequence, decoded once by the first thread to ask.
type Shown = Arc<OnceLock<Result<Picture>>>;

/// How many pictures of sequences are kept, so layers that show the same
/// one, and render workers near the same frame, decode it once.
const KEPT: usize = 8;

/// The pictures of the sequences a scene's video layers play ([D426]), each
/// decoded when a frame shows it. Only the last ones are kept: a sequence
/// may be thousands of pictures long.
///
/// [D426]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md
#[derive(Debug, Default)]
pub(crate) struct Sequences {
    /// The pictures shown last, the oldest first.
    kept: Mutex<VecDeque<(PictureKey, Shown)>>,
}

impl Sequences {
    /// The picture in the file at `path`, one of a sequence, decoded with
    /// `alpha` interpretation.
    ///
    /// # Errors
    /// As [`Pictures::get`], and for vector footage, which no sequence is
    /// made of.
    pub(crate) fn get(&self, path: &Path, alpha: MediaAlpha) -> Result<Picture> {
        let key = (path.to_path_buf(), alpha);
        let cell = {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = match kept.iter().position(|(k, _)| *k == key) {
                Some(at) => kept.remove(at).expect("just found"),
                None => (key, Arc::default()),
            };
            let cell = Arc::clone(&entry.1);
            kept.push_back(entry);
            if kept.len() > KEPT {
                kept.pop_front();
            }
            cell
        };
        // Decoded outside the lock, so other files decode at the same time.
        cell.get_or_init(|| {
            stage("picture", || match read(path, alpha)? {
                Still::Picture(picture) => Ok(picture),
                Still::Drawing(_) => Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("`{}` is vector footage", path.display()),
                )
                .expected("a PNG, JPEG, TIFF, WebP or BMP file for each frame of a sequence")),
            })
        })
        .clone()
    }
}

/// Reads and decodes the picture file at `path`: vector footage when it
/// starts as a vector format does, else a raster picture decoded with `alpha`.
fn read(path: &Path, alpha: MediaAlpha) -> Result<Still> {
    let bytes = fs::read(path).map_err(|e| {
        Diagnostic::io("read", path, &e).expected(
            "a PNG, JPEG, TIFF, WebP, BMP or PDF file, relative to the scene file's folder",
        )
    })?;
    let still = match nakkash_vector::recognise(&bytes) {
        Some(format) => (format.read)(&bytes).map(|drawing| Still::Drawing(Arc::new(drawing))),
        None => Picture::decode_with_alpha(&bytes, alpha)
            .map(Still::Picture)
            .map_err(|d| {
                match d.message == "a file of no picture format" {
                    // Vector formats are pictures too.
                    true => d.expected("a PNG, JPEG, TIFF, WebP, BMP or PDF file"),
                    false => d,
                }
            }),
    };
    still.map_err(|d| Diagnostic {
        message: format!("`{}` is not a picture: {}", path.display(), d.message),
        ..d
    })
}

#[cfg(test)]
#[path = "../tests/unit/pictures.rs"]
mod tests;
