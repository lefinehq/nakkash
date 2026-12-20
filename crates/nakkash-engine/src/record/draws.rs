//! Frames of a recorded or prepared sample drawn again and kept
//! (`nakkash frames --record OUT`, `nakkash.FrameDraws.1`): so that a run
//! can take some of a sample's frames from its record and the others from
//! frames drawn since, each read only against what names it.
//!
//! The folder `OUT` holds, for each frame drawn, the pixel files a record
//! keeps ([`write_frame`]), and `draws.json`, a [`FrameDraws`]: the
//! identities of the lists each frame drew, the content hashes of its
//! pixels and masks and its draw times, the scene and replay it was drawn
//! from, by the content hashes of their bytes, and what the process cost
//! ([`Cost`]). Drawing begins by removing `draws.json`, then the frame
//! files before it ([`begin_draws`]), and writes `draws.json` last, whole,
//! so a folder holds it only beside the frames it names.
//!
//! `OUT` is never the sample's own folder, nor any record's or prepared
//! sample's: beginning would remove their frame files.
//!
//! A frame is drawn as [`Replayer::draw_frame`](crate::Replayer::draw_frame)
//! draws it, through the diff's own draws, so it hashes as a fidelity run
//! of the same scene draws it, from the very lists it was identified by
//! ([`Replayer::draw_listed`](crate::Replayer::draw_listed)): each frame's
//! lists are built, identified and drawn in turn; or, when a caller acts
//! between the two ([`Draw::listed`]), every frame's lists are built and
//! identified first, the caller acts, and then they are drawn, none built
//! again.
//!
//! Frames may also be drawn for their hashes alone (`nakkash frames
//! --hashes FILE`, `nakkash.FrameHashes.1`): [`hash_frames`] lists,
//! identifies and draws each frame as a drawing kept in a folder does, and
//! writes `FILE`, a [`FrameHashes`], naming all that [`FrameDraws`] names,
//! last and whole, and nothing else: no frame file, so nothing a run could
//! reuse, and so a hashes file of another schema than drawn frames, which
//! [`FrameDraws::read`] refuses.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use nakkash_format::{Diagnostic, Result};
use nakkash_hash::content_hash;
use nakkash_machine::MIB;
use serde::{Deserialize, Serialize};

use super::files::{sync_dir, temporary, write_taken, write_whole};
use super::pixels::Stored;
use super::plan::{FAILED, PLAN};
use super::replay::{Replayed, SCENE, open_replay};
use super::reuse::{same_folder, within_folder};
use super::sample::{RECORD, begin_folder, remove};
use super::{
    Build, Hex128, Identities, Platform, Quota, Target, Times, mask_hash, pixels_hash, write_frame,
};
use crate::{FrameLists, Session};

/// The name of the file that names a folder's drawn frames.
pub const DRAWS: &str = "draws.json";

/// The tag of the hash of a `draws.json`'s bytes ([`FrameDraws::read_pinned`]).
const PIN: &str = "nakkash.record.draws";

/// The form of a sample's draws, written first so that a reader of another
/// form refuses it rather than misreading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DrawsSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.FrameDraws.1")]
    V1,
}

/// Frames of one sample drawn again, and what drawing them cost. Not
/// comparable by `==`, as its [`Platform`] is not.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameDraws {
    /// The form of the file.
    pub schema: DrawsSchema,
    /// The sample's id, as its record or plan names it.
    pub sample: String,
    /// The machine the frames were drawn on.
    pub platform: Platform,
    /// The build that drew them, as the binary names itself.
    pub build: Build,
    /// The content hash of the bytes of the `scene.json` they were drawn
    /// from, as the sample's record or plan names it.
    pub scene: Hex128,
    /// The content hash of the bytes of the `sample.json` they were drawn
    /// with, named as `scene` is.
    pub replay: Hex128,
    /// Each frame drawn, in index order, each once.
    pub frames: Vec<DrawnFrame>,
    /// What the process cost, up to the last draw.
    pub cost: Cost,
}

/// One frame drawn again: what it drew, as a record names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawnFrame {
    /// The frame's place among the sample's compared frames, from 0.
    pub index: usize,
    /// The scene time it was drawn at, in seconds.
    pub time: f64,
    /// The identities of the lists it drew.
    pub identities: Identities,
    /// The content hash of our pixels ([`pixels_hash`]).
    pub ours_pixels: Hex128,
    /// The content hash of the coverage ([`mask_hash`]).
    pub coverage: Hex128,
    /// The content hash of the shown mask; none when no layer is ignored.
    /// Required, null or not.
    #[serde(deserialize_with = "Option::deserialize")]
    pub shown_mask: Option<Hex128>,
    /// How long its draws took.
    pub ms: Times,
}

impl From<&DrawnFrame> for Stored {
    fn from(frame: &DrawnFrame) -> Stored {
        Stored {
            index: frame.index,
            ours_pixels: frame.ours_pixels,
            coverage: frame.coverage,
            shown_mask: frame.shown_mask,
        }
    }
}

/// What a process cost, as it reports itself: so whoever runs it needs
/// neither to wait on it for its usage nor to read its stderr.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    /// How many threads it drew on ([`crate::threads`]).
    pub threads: usize,
    /// Its memory budget, in MiB ([`crate::limit_memory`]).
    pub mem_mib: u64,
    /// Time on processors in user code, in seconds.
    pub user_s: f64,
    /// Time on processors in the kernel for it, in seconds.
    pub sys_s: f64,
    /// The most memory it held resident at once, in MiB, rounded up.
    pub max_rss_mib: u64,
    /// How many times a render reached the budget.
    pub budget_hits: u64,
}

impl Cost {
    /// What this process cost so far.
    pub fn now() -> Cost {
        let usage = nakkash_machine::usage();
        let memory = crate::memory_stats();
        Cost {
            threads: crate::threads(),
            mem_mib: memory.budget / MIB,
            user_s: usage.user.as_secs_f64(),
            sys_s: usage.system.as_secs_f64(),
            max_rss_mib: usage.peak_resident.div_ceil(MIB),
            budget_hits: memory.hits,
        }
    }
}

/// The accepted form of a sample's draws.
const EXPECTED: &str = r#"drawn frames written by `nakkash frames --record`: {"schema":"nakkash.FrameDraws.1","sample":"m001",…,"frames":[{"index":0,"time":0.0,"identities":{…},…}],"cost":{…}}"#;

impl FrameDraws {
    /// Writes these draws as `draws.json` in `dir`, whole, once `quota` has
    /// room for them: to `draws.json.tmp`, flushed to disk, then renamed,
    /// and the folder flushed after it.
    ///
    /// # Errors
    /// An I/O diagnostic when `quota` has no room for them or the file
    /// cannot be written.
    pub fn write(&self, dir: &Path, quota: &Quota) -> Result<()> {
        let path = dir.join(DRAWS);
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            Diagnostic::invalid_file(&path, format!("cannot write the drawn frames: {e}"))
        })?;
        bytes.push(b'\n');
        write_whole(&path, &bytes, quota)?;
        sync_dir(dir)
    }

    /// Reads the draws in `dir`.
    ///
    /// # Errors
    /// As [`FrameDraws::read_pinned`].
    pub fn read(dir: &Path) -> Result<FrameDraws> {
        FrameDraws::read_pinned(dir).map(|(draws, _)| draws)
    }

    /// Reads the draws in `dir`, with the content hash of the bytes they
    /// were read from: what pins a reuse list to the draws its runner
    /// judged.
    ///
    /// # Errors
    /// An I/O diagnostic when `draws.json` cannot be read, or an invalid
    /// one, with its path, when it is not drawn frames of this form:
    /// another schema, a key it does not know or lacks, a value of another
    /// form, frames out of index order or drawn twice, or a frame that
    /// names a shown list without a shown mask, or a mask without a list.
    pub fn read_pinned(dir: &Path) -> Result<(FrameDraws, Hex128)> {
        let path = dir.join(DRAWS);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        let draws: FrameDraws = serde_json::from_slice(&bytes)
            .map_err(|e| Diagnostic::invalid_file(&path, e.to_string()).expected(EXPECTED))?;
        match wrong_frames(&draws.frames) {
            Some(message) => Err(Diagnostic::invalid_file(&path, message).expected(EXPECTED)),
            None => Ok((draws, Hex128(content_hash(PIN, &bytes)))),
        }
    }
}

/// What is wrong with `frames` as a file of drawn frames lists them, if
/// anything: frames out of index order or drawn twice, or a frame that
/// names a shown list without a shown mask, or a mask without a list.
fn wrong_frames(frames: &[DrawnFrame]) -> Option<String> {
    let out_of_order = (frames.windows(2))
        .find(|pair| pair[0].index >= pair[1].index)
        .map(|pair| {
            format!(
                "frame {} follows frame {}, out of index order",
                pair[1].index, pair[0].index
            )
        });
    let unmasked = || {
        (frames.iter())
            .find(|frame| frame.identities.shown.is_some() != frame.shown_mask.is_some())
            .map(|frame| {
                format!(
                    "frame {} names a shown list without its mask, or a mask without its list",
                    frame.index
                )
            })
    };
    out_of_order.or_else(unmasked)
}

/// The form of a sample's frame hashes, written first so that a reader of
/// another form, drawn frames' among them, refuses it rather than
/// misreading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HashesSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.FrameHashes.1")]
    V1,
}

/// Frames of one sample drawn again for their hashes alone, and what
/// drawing them cost: all that [`FrameDraws`] names, with no frame kept
/// beside it. Not comparable by `==`, as its [`Platform`] is not.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameHashes {
    /// The form of the file.
    pub schema: HashesSchema,
    /// The sample's id, as its record or plan names it.
    pub sample: String,
    /// The machine the frames were drawn on.
    pub platform: Platform,
    /// The build that drew them, as the binary names itself.
    pub build: Build,
    /// The content hash of the bytes of the `scene.json` they were drawn
    /// from, as the sample's record or plan names it.
    pub scene: Hex128,
    /// The content hash of the bytes of the `sample.json` they were drawn
    /// with, named as `scene` is.
    pub replay: Hex128,
    /// Each frame drawn, in index order, each once.
    pub frames: Vec<DrawnFrame>,
    /// What the process cost, up to the last draw.
    pub cost: Cost,
}

impl From<FrameDraws> for FrameHashes {
    fn from(draws: FrameDraws) -> FrameHashes {
        let FrameDraws {
            schema: DrawsSchema::V1,
            sample,
            platform,
            build,
            scene,
            replay,
            frames,
            cost,
        } = draws;
        FrameHashes {
            schema: HashesSchema::V1,
            sample,
            platform,
            build,
            scene,
            replay,
            frames,
            cost,
        }
    }
}

/// The accepted form of a sample's frame hashes.
const EXPECTED_HASHES: &str = r#"frame hashes written by `nakkash frames --hashes`: {"schema":"nakkash.FrameHashes.1","sample":"m001",…,"frames":[{"index":0,"time":0.0,"identities":{…},…}],"cost":{…}}"#;

impl FrameHashes {
    /// Writes these hashes as the file `file`, whole: to `file` with
    /// `.tmp` added, flushed to disk, then renamed, and its folder flushed
    /// after it. No quota holds it: it is a few hundred bytes a frame.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be written.
    pub fn write(&self, file: &Path) -> Result<()> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            Diagnostic::invalid_file(file, format!("cannot write the frame hashes: {e}"))
        })?;
        bytes.push(b'\n');
        write_taken(file, &bytes)?;
        sync_dir(folder_of(file))
    }

    /// Reads the frame hashes in the file `file`.
    ///
    /// # Errors
    /// An I/O diagnostic when `file` cannot be read, or an invalid one,
    /// with its path, when it is not frame hashes of this form: another
    /// schema (drawn frames' among them), a key it does not know or lacks,
    /// a value of another form, frames out of index order or drawn twice,
    /// or a frame that names a shown list without a shown mask, or a mask
    /// without a list.
    pub fn read(file: &Path) -> Result<FrameHashes> {
        let bytes = fs::read(file).map_err(|e| Diagnostic::io("read", file, &e))?;
        let hashes: FrameHashes = serde_json::from_slice(&bytes)
            .map_err(|e| Diagnostic::invalid_file(file, e.to_string()).expected(EXPECTED_HASHES))?;
        match wrong_frames(&hashes.frames) {
            Some(message) => Err(Diagnostic::invalid_file(file, message).expected(EXPECTED_HASHES)),
            None => Ok(hashes),
        }
    }
}

/// The folder the file `file` is in: `.` for a bare name.
fn folder_of(file: &Path) -> &Path {
    match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Begins writing the frame hashes of the sample in the folder `sample`
/// to the file `file`: removes `file`, and its temporary file, first, for
/// good, so a drawing that stops part way leaves no hashes file but its
/// own, which it writes last.
///
/// # Errors
/// An invalid diagnostic, with the path, when `file`'s folder is not a
/// folder that exists, when `file` is a folder, when `file` lies in the
/// sample's folder or under it, under any spelling of its path, or when
/// its folder holds a record, a plan, a failure or drawn frames: a file
/// written there would sit beside files whose readers do not expect it.
/// Otherwise an I/O one when the old file cannot be removed.
pub fn begin_hashes(file: &Path, sample: &Path) -> Result<()> {
    let folder = folder_of(file);
    if !folder.is_dir() {
        return Err(Diagnostic::invalid_file(
            folder,
            "the folder for the frame hashes is not a folder that exists",
        )
        .expected("an existing folder for the frame hashes"));
    }
    if file.is_dir() {
        return Err(Diagnostic::invalid_file(
            file,
            "the frame hashes would be written over a folder",
        )
        .expected("a file for the frame hashes"));
    }
    if within_folder(folder, sample) {
        return Err(Diagnostic::invalid_file(
            file,
            "the frame hashes would be written inside the folder they are drawn from",
        )
        .expected("a file for the frame hashes outside the sample's folder"));
    }
    if let Some(name) = [RECORD, PLAN, FAILED, DRAWS]
        .into_iter()
        .find(|name| folder.join(name).exists())
    {
        return Err(Diagnostic::invalid_file(
            folder,
            format!("the folder holds a {name}, and the frame hashes would sit beside its files"),
        )
        .expected(
            "a folder for the frame hashes apart from the records, the prepared samples and the drawn frames",
        ));
    }
    remove(file)?;
    remove(&temporary(file))?;
    sync_dir(folder)
}

/// Begins keeping frames of the sample in the folder `sample` drawn into
/// `dir`, which it makes if needed, as a recording begins its folder
/// ([`begin_sample`](super::begin_sample)): removes its
/// `draws.json` first, for good, then the frame files before it, so a
/// drawing that stops part way leaves no `draws.json` beside frames it
/// does not name.
///
/// # Errors
/// An invalid diagnostic, with the folder, when `dir` is `sample`, under
/// any spelling of its path, or holds a record, a plan or a failure:
/// beginning would remove a record's frame files, or leave frames beside a
/// plan. Otherwise an I/O one when the folder cannot be made or read, or
/// a file in it cannot be removed.
pub fn begin_draws(dir: &Path, sample: &Path) -> Result<()> {
    if same_folder(dir, sample) {
        return Err(Diagnostic::invalid_file(
            dir,
            "the frames would be kept in the folder they are drawn from",
        )
        .expected("a folder for the drawn frames apart from the sample's"));
    }
    if let Some(name) = [RECORD, PLAN, FAILED]
        .into_iter()
        .find(|name| dir.join(name).exists())
    {
        return Err(Diagnostic::invalid_file(
            dir,
            format!("the folder holds a {name}, and keeping drawn frames here would remove its files or sit beside them"),
        )
        .expected("a folder for the drawn frames apart from the records and the prepared samples"));
    }
    begin_folder(dir, DRAWS, &[])
}

/// Refuses `dir` when it holds drawn frames (`draws.json`): a recording or
/// a plan into it would remove or sit beside frames another reader takes.
///
/// # Errors
/// An invalid diagnostic, with the folder.
pub(super) fn refuse_draws(dir: &Path) -> Result<()> {
    match dir.join(DRAWS).exists() {
        true => Err(Diagnostic::invalid_file(
            dir,
            format!("the folder holds drawn frames ({DRAWS}), which writing here would remove or sit beside"),
        )
        .expected("a folder apart from the drawn frames")),
        false => Ok(()),
    }
}

/// Draws the frames `frames` lists of the sample recorded or prepared in
/// `sample`, as [`draw_frames`] draws them with neither a folder to keep
/// them in nor a caller between the phases: each frame's lists built,
/// identified and drawn in turn, one frame's held at a time. Calls `each`
/// on each frame in index order as it is drawn, then writes the frame
/// hashes, with what the process cost, to the file `file`, last
/// ([`FrameHashes::write`]); it writes nothing else.
///
/// # Errors
/// As [`begin_hashes`], before anything is read; as [`draw_frames`]; or
/// as [`FrameHashes::write`].
pub fn hash_frames(
    sample: &Path,
    frames: &BTreeSet<usize>,
    build: Build,
    file: &Path,
    each: &mut dyn FnMut(&DrawnFrame) -> Result<()>,
) -> Result<FrameHashes> {
    begin_hashes(file, sample)?;
    let draw = Draw {
        frames,
        record: None,
        build,
        listed: None,
    };
    let hashes = FrameHashes::from(draw_frames(sample, &draw, each)?);
    hashes.write(file)?;
    Ok(hashes)
}

/// How [`draw_frames`] draws.
pub struct Draw<'a> {
    /// The frames to draw, by index; each once, in index order.
    pub frames: &'a BTreeSet<usize>,
    /// Where to keep them, within its quota, if anywhere.
    pub record: Option<Target>,
    /// The build drawing them, as the binary names itself.
    pub build: Build,
    /// When given, every frame's lists are built and identified first,
    /// then this is called, once, and then the lists are drawn, none built
    /// again: where the drawing's two phases meet. When not, each frame's
    /// lists are built and drawn in turn, holding one frame's at a time.
    pub listed: Option<&'a dyn Fn() -> Result<()>>,
}

/// Draws the frames `draw` lists of the sample recorded or prepared in
/// `sample`, as its fidelity run draws them, and calls `each` on each in
/// index order as it is drawn; the frames drawn, and what the process
/// cost. With [`Draw::record`], the frames are kept in its folder
/// ([`begin_draws`], [`write_frame`]), and the draws written last
/// ([`FrameDraws::write`]).
///
/// The folder's `sample.json` and `scene.json` are read only against its
/// record or plan ([`open_replay`]), and every index is checked, before
/// any list is built. Each frame is drawn from the lists it was identified
/// by ([`Draw::listed`]).
///
/// # Errors
/// As [`begin_draws`] and [`open_replay`]; an out-of-range diagnostic for
/// an index past the sample's frames; as [`Session::replayer`], the
/// lists' builds and the draws; as [`Draw::listed`] and `each`; or an I/O
/// one when a file cannot be written within the quota.
pub fn draw_frames(
    sample: &Path,
    draw: &Draw<'_>,
    each: &mut dyn FnMut(&DrawnFrame) -> Result<()>,
) -> Result<FrameDraws> {
    if let Some(target) = &draw.record {
        begin_draws(&target.dir, sample)?;
    }
    let Replayed {
        source,
        replay,
        scene,
    } = open_replay(sample)?;
    let indices: Vec<usize> = draw.frames.iter().copied().collect();
    for &index in &indices {
        replay.time(index)?;
    }
    let session = Session::open_text(sample.join(SCENE), scene)?;
    let replayer = session.replayer(&replay)?;
    let mut frames = Vec::with_capacity(indices.len());
    let mut draw_one = |listed: FrameLists| -> Result<()> {
        let (index, time, identities) = (listed.index, listed.time, listed.identities);
        let (drawn, ms) = replayer.draw_listed(listed)?;
        if let Some(target) = &draw.record {
            write_frame(&target.dir, index, &drawn, &target.quota)?;
        }
        let (width, height) = (drawn.ours.width(), drawn.ours.height());
        let frame = DrawnFrame {
            index,
            time,
            identities,
            ours_pixels: pixels_hash(&drawn.ours),
            coverage: mask_hash(&drawn.coverage, width, height),
            shown_mask: (drawn.shown.as_ref()).map(|mask| mask_hash(mask, width, height)),
            ms,
        };
        each(&frame)?;
        frames.push(frame);
        Ok(())
    };
    match draw.listed {
        Some(listed) => {
            let lists = replayer.list_frames(&indices)?;
            listed()?;
            lists.into_iter().try_for_each(&mut draw_one)?;
        }
        None => {
            for &index in &indices {
                draw_one(replayer.list_frame(index)?)?;
            }
        }
    }
    let (scene, replay) = source.hashes();
    let draws = FrameDraws {
        schema: DrawsSchema::V1,
        sample: source.sample().to_owned(),
        platform: Platform::current(),
        build: draw.build.clone(),
        scene,
        replay,
        frames,
        cost: Cost::now(),
    };
    if let Some(target) = &draw.record {
        draws.write(&target.dir, &target.quota)?;
    }
    Ok(draws)
}

#[cfg(test)]
#[path = "../../tests/unit/record/draws.rs"]
pub(crate) mod tests;
