//! `.json` animations and the `.lottie` archives that hold them ([format]):
//! layers of shapes, pictures and text, exported from a layered project.
//! [`read`] reads one into a [`File`] of what it says.
//!
//! The scene is drawn as the format's own player draws the animation: where
//! the player leaves something out that the file holds, so does the scene,
//! and the report names it.
//!
//! What a file holds that the reader does not know is in
//! [`Animation::skipped`] and [`Animation::problems`], and in the import's
//! report.
//!
//! [format]: https://lottie.github.io/lottie-spec/latest/

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

use base64::Engine as _;
use nakkash_format::{Diagnostic, Kind as Failure, Result};
use serde_json::Value as Json;
use zip::ZipArchive;

use crate::format::{EffectSpace, Embedded, Format, Layered, Opened, TextSize};
use crate::report::Report;
use crate::unpack;

mod decode;
mod kinds;
mod layers;
mod model;
mod tree;
mod value;

pub use model::{
    Animation, Animator, Asset, AssetKind, Content, Document, Effect, EffectValue, File, Font,
    Glyph, Key, Layer, Marker, Mask, Matte, Problem, Properties, Property, Raw, Selector, Shape,
    Slot, Text, Track,
};

/// The most bytes the JSON of an animation may have.
pub const MAX_BYTES: usize = 128 << 20;
/// The most bytes the pictures and sounds inside a file may have together.
const MAX_MEDIA: usize = 512 << 20;
/// What messages call a `.lottie`.
const WITHIN: &str = "archive";
/// The folders of an archive that hold its animations, by its version.
const ANIMATIONS: [&str; 2] = ["animations/", "a/"];
/// The folder of the fonts of an archive.
const FONTS: &str = "f/";

/// The `.json` animation and the `.lottie` archive.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lottie;

impl Format for Lottie {
    fn extension(&self) -> &'static str {
        ".lottie"
    }

    fn siblings(&self) -> &'static [&'static str] {
        &[".json"]
    }

    fn recognises(&self, file: &[u8]) -> bool {
        match unpack::archive(file) {
            Some(archive) => !animations(&archive).is_empty(),
            None => looks_like(file),
        }
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }
}

/// Whether `file` is the JSON of an animation, by the keys in it, so that a
/// damaged one is still told what is wrong with it. A scene of nakkash's own
/// has layers too, and says what it is.
fn looks_like(file: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(file) else {
        return false;
    };
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('{')
        && text.contains("\"layers\"")
        && ["\"op\"", "\"fr\""].iter().any(|key| text.contains(key))
        && !text.contains("\"nakkash\"")
}

/// The names of the animations of an archive, in its order: those in the
/// folder for them, or every JSON file of an archive without one.
fn animations(archive: &ZipArchive<Cursor<&[u8]>>) -> Vec<String> {
    let names = unpack::names(archive, WITHIN).unwrap_or_default();
    let mut json: Vec<String> = names
        .into_iter()
        .filter(|name| {
            unpack::ends_with(name, ".json")
                && !name.starts_with("__MACOSX/")
                && !name.rsplit('/').next().is_some_and(|n| n.starts_with('.'))
        })
        .collect();
    if json.iter().any(|name| name == MANIFEST) {
        json.retain(|name| ANIMATIONS.iter().any(|folder| name.starts_with(folder)));
    }
    json.sort();
    json
}

/// The file of an archive that lists what it holds.
const MANIFEST: &str = "manifest.json";

/// Reads a `.json` animation or a `.lottie` archive of them.
///
/// # Errors
/// An invalid diagnostic when the file is damaged or larger than
/// [`MAX_BYTES`], or an animation in it is none a player could play.
pub fn read(file: &[u8]) -> Result<File> {
    let Some(mut archive) = unpack::archive(file) else {
        let animation = parse(file, "Animation")?;
        return Ok(finish(vec![animation], None));
    };
    let limit = MAX_BYTES as u64;
    let mut names = animations(&archive);
    let manifest = unpack::entry(&mut archive, MANIFEST, limit, WITHIN)?
        .and_then(|bytes| serde_json::from_slice::<Json>(&bytes).ok());
    let listed: Vec<&str> = manifest
        .iter()
        .filter_map(|manifest| manifest.get("animations")?.as_array())
        .flatten()
        .filter_map(|animation| animation.get("id")?.as_str())
        .collect();
    let place = |name: &String| {
        let id = stem(name);
        listed.iter().position(|listed| *listed == id)
    };
    names.sort_by_key(|name| place(name).unwrap_or(usize::MAX));
    let mut read = Vec::with_capacity(names.len());
    for name in &names {
        let Some(bytes) = unpack::entry(&mut archive, name, limit, WITHIN)? else {
            continue;
        };
        // An export may keep a file of settings beside its animation.
        if names.len() > 1 && !looks_like(&bytes) {
            continue;
        }
        read.push(parse(&bytes, stem(name))?);
    }
    if read.is_empty() {
        return Err(
            Diagnostic::new(Failure::Missing, "the archive holds no animation")
                .expected("a `.lottie` file with an animation in it"),
        );
    }
    Ok(finish(read, Some(&mut archive)))
}

/// The name of an archive's entry without its folder and `.json`.
fn stem(name: &str) -> &str {
    let file = name.rsplit('/').next().unwrap_or(name);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The animation whose JSON is `bytes`, called `name` where it does not say.
///
/// # Errors
/// An invalid diagnostic when it is too large, is not JSON or is no
/// animation.
fn parse(bytes: &[u8], name: &str) -> Result<Animation> {
    if bytes.len() > MAX_BYTES {
        return Err(Diagnostic::new(
            Failure::Invalid,
            format!("the animation is larger than {MAX_BYTES} bytes"),
        )
        .expected("a smaller animation"));
    }
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    let json: Json = serde_json::from_slice(bytes).map_err(|e| {
        Diagnostic::new(
            Failure::Invalid,
            format!("the animation's JSON does not read: {e}"),
        )
        .expected("a whole file, not one cut short")
    })?;
    decode::animation(&json, name)
}

/// The file of `animations`, with the pictures and sounds they keep inside
/// them or in `archive` taken out, each named by its asset.
fn finish(
    mut animations: Vec<Animation>,
    mut archive: Option<&mut ZipArchive<Cursor<&[u8]>>>,
) -> File {
    let entries = archive
        .as_ref()
        .and_then(|archive| unpack::names(archive, WITHIN).ok())
        .unwrap_or_default();
    let mut inside = Inside::default();
    for animation in &mut animations {
        for asset in &mut animation.assets {
            let AssetKind::File { path, .. } = &mut asset.kind else {
                continue;
            };
            let found = match path.strip_prefix("data:") {
                Some(data) => data_url(data).map(|(kind, bytes)| {
                    let name = format!("{}.{kind}", asset.id);
                    (name, bytes)
                }),
                None => archive.as_deref_mut().and_then(|archive| {
                    let entry = kept(&entries, path)?;
                    let bytes = unpack::entry(archive, entry, MAX_MEDIA as u64, WITHIN);
                    Some((entry.to_owned(), bytes.ok()??))
                }),
            };
            match found {
                Some((name, bytes)) => match inside.add(&name, bytes, false) {
                    Some(name) => *path = name,
                    None => animation.problems.push(Problem {
                        at: asset.id.clone(),
                        what: format!("media past {MAX_MEDIA} bytes in one file (left out)"),
                    }),
                },
                None if path.starts_with("data:") => {
                    animation.problems.push(Problem {
                        at: asset.id.clone(),
                        what: "data in the file that does not read (left out)".into(),
                    });
                    *path = asset.id.clone();
                }
                None => {}
            }
        }
    }
    if let Some(archive) = archive {
        let fonts = entries.iter().filter(|name| name.starts_with(FONTS));
        for name in fonts.filter(|name| !name.ends_with('/')) {
            if let Ok(Some(bytes)) = unpack::entry(archive, name, MAX_MEDIA as u64, WITHIN) {
                inside.add(name, bytes, true);
            }
        }
        for (folder, what) in [
            ("t/", "themes, which change an animation's slots (left out)"),
            (
                "s/",
                "state machines, which play animations by rules (left out)",
            ),
            (
                "states/",
                "state machines, which play animations by rules (left out)",
            ),
        ] {
            if entries.iter().any(|name| name.starts_with(folder))
                && let Some(first) = animations.first_mut()
            {
                first.problems.push(Problem {
                    at: "archive".into(),
                    what: what.into(),
                });
            }
        }
    }
    File {
        animations,
        embedded: inside.files,
    }
}

/// The entry of an archive that holds the file an asset names by `path`:
/// the one there, or else the one of that name in any folder.
fn kept<'e>(entries: &'e [String], path: &str) -> Option<&'e str> {
    let path = path.trim_start_matches('/');
    let file = path.rsplit('/').next()?;
    let exact = entries.iter().find(|entry| *entry == path);
    let named = || {
        entries
            .iter()
            .find(|entry| !file.is_empty() && entry.rsplit('/').next() == Some(file))
    };
    exact.or_else(named).map(String::as_str)
}

/// The extension and the bytes of a data URL, without its `data:`.
fn data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let (head, data) = url.split_once(',')?;
    let bytes = match head.strip_suffix(";base64") {
        Some(_) => {
            let tight: String = data.split_ascii_whitespace().collect();
            let engine = base64::engine::general_purpose::STANDARD;
            let loose = base64::engine::general_purpose::STANDARD_NO_PAD;
            engine
                .decode(&tight)
                .or_else(|_| loose.decode(tight.trim_end_matches('=')))
                .ok()?
        }
        None => unescaped(data),
    };
    let kind = head.split(';').next().unwrap_or_default();
    let kind = kind.rsplit('/').next().unwrap_or_default();
    Some((
        match kind {
            "jpeg" => "jpg",
            "svg+xml" => "svg",
            "mpeg" => "mp3",
            "" => "png",
            other => other,
        }
        .to_owned(),
        bytes,
    ))
}

/// The bytes of `text`, where `%` starts two digits that stand for one.
fn unescaped(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let digits = bytes
            .get(at + 1..at + 3)
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match (byte, digits) {
            (b'%', Some(value)) => {
                out.push(value);
                at += 3;
            }
            _ => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

/// The files taken out of a file.
#[derive(Debug, Default)]
struct Inside {
    files: Vec<Embedded>,
    taken: HashSet<String>,
    size: usize,
}

impl Inside {
    /// Keeps `bytes` under a name like `name`, which no other has, and gives
    /// that; none when they are too many.
    fn add(&mut self, name: &str, bytes: Vec<u8>, font: bool) -> Option<String> {
        if let Some(same) = self.files.iter().find(|file| file.bytes == bytes) {
            return Some(same.name.clone());
        }
        self.size = self.size.saturating_add(bytes.len());
        if self.size > MAX_MEDIA {
            return None;
        }
        let file = name.rsplit(['/', '\\']).next().unwrap_or_default();
        let mut clean: String = file
            .chars()
            .map(
                |c| match c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    true => c,
                    false => '_',
                },
            )
            .take(80)
            .collect();
        if clean.trim_matches('.').is_empty() {
            clean = "file".into();
        }
        let clean = clean.trim_start_matches('.').to_owned();
        let (stem, extension) = match clean.rsplit_once('.') {
            Some((stem, extension)) => (stem.to_owned(), format!(".{extension}")),
            None => (clean, String::new()),
        };
        let mut given = format!("{stem}{extension}");
        let mut n = 2;
        while !self.taken.insert(given.to_lowercase()) {
            given = format!("{stem}-{n}{extension}");
            n += 1;
        }
        self.files.push(Embedded {
            name: given.clone(),
            bytes,
            font,
        });
        Some(given)
    }
}

impl Opened for File {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        File::report(self)
    }

    fn layered(&self) -> Layered<'_> {
        let lowered = layers::lower(self);
        let mut embedded = self.embedded.clone();
        embedded.extend(lowered.fonts);
        Layered {
            project: Cow::Owned(lowered.project),
            panel: Cow::Owned(Vec::new()),
            panels: lowered.panels,
            notes: lowered.notes,
            expressions: Vec::new(),
            stores_lines: false,
            text_size: TextSize::Em,
            embedded: Cow::Owned(embedded),
            effects: EffectSpace::Own,
            texts: Vec::new(),
        }
    }
}

impl File {
    /// What the file holds, counted: its assets and layers by kind, its
    /// effects by name, and the keys the reader does not know.
    pub fn report(&self) -> Report {
        let mut report = Report::default();
        for animation in &self.animations {
            count(&mut report.items, "animation");
            for (key, times) in &animation.skipped {
                *report.skipped.entry(key.clone()).or_default() += times;
            }
            for asset in &animation.assets {
                let kind = match &asset.kind {
                    AssetKind::Layers(_) => "composition",
                    AssetKind::File { .. } => "file",
                };
                count(&mut report.items, kind);
            }
            for layer in animation.all() {
                count(&mut report.layers, layer.content.name());
                for effect in &layer.effects {
                    let name = effect.match_name.as_deref().unwrap_or(&effect.name);
                    count(&mut report.effects, name);
                }
            }
        }
        report
    }
}

impl Animation {
    /// Every layer, of the animation and then of each composition.
    fn all(&self) -> impl Iterator<Item = &Layer> {
        let inner = self.assets.iter().flat_map(|asset| match &asset.kind {
            AssetKind::Layers(layers) => layers.as_slice(),
            AssetKind::File { .. } => &[],
        });
        self.layers.iter().chain(inner)
    }
}

impl Content {
    /// What people call it.
    fn name(&self) -> &'static str {
        match self {
            Content::Composition { .. } => "composition",
            Content::Solid { .. } => "solid",
            Content::Image { .. } => "image",
            Content::Sound { .. } => "sound",
            Content::Null => "null",
            Content::Shapes(_) => "shapes",
            Content::Text(_) => "text",
            Content::Other(CAMERA) => "camera",
            Content::Other(_) => "unknown",
        }
    }
}

/// The code of a camera, which the player does not look through.
const CAMERA: i64 = 13;

/// Counts one more `name`.
fn count(counts: &mut BTreeMap<String, usize>, name: &str) {
    *counts.entry(name.to_owned()).or_default() += 1;
}

#[cfg(test)]
#[path = "../tests/unit/lottie/support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "../tests/unit/lottie.rs"]
mod tests;
