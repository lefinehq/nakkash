//! A fidelity record: what each frame of a sample drew, kept so that a later
//! run can reuse a frame instead of drawing it when nothing it draws has
//! changed, and still write the same ledger, byte for byte.
//!
//! A sample's record is a folder:
//!
//! - `record.json`, a [`SampleRecord`]: for each frame, the identities of
//!   the lists it drew, the content hashes of the pixels and masks they gave,
//!   its unrounded errors and its draw times; and the platform, build and
//!   manifest entry it was made with. A recording removes it first
//!   ([`begin_sample`]) and writes it last, whole ([`write_sample`]), so a
//!   folder holds a record only beside the frames of the recording that
//!   wrote it.
//! - for each frame, our pixels (`f0000.ours.lz4`), the coverage
//!   (`f0000.cov`) and, when layers are ignored, the shown mask
//!   (`f0000.shown`) ([`write_frame`]), each written whole. A frame is read
//!   only against the record that names it ([`read_frame`]): a file that
//!   does not hold what the record names is refused, never used.
//!
//! - `scene.json` and `sample.json`, what draws the sample's frames again
//!   from its folder alone ([`Replay`]), which the record names by the
//!   content hashes of their bytes ([`open_replay`]).
//!
//! A sample may be prepared rather than recorded: its folder then holds
//! the scene and replay beside a plan of what each frame will draw
//! ([`FramePlan`]), and nothing drawn.
//!
//! Some of a sample's frames may be drawn again and kept apart from its
//! record or plan (`nakkash frames --record`, [`FrameDraws`]), each named
//! as a record names it, with what drawing them cost.
//!
//! A run may also report every frame it measured, drawn or read
//! ([`FidelityRun`]), with the identities and hashes a record names.
//!
//! Every file a recording writes takes its bytes from the run's [`Quota`]
//! first, so a recording stops at its cap rather than fill the disk.
//!
//! Every hash is the one content hash of the rasteriser's identities
//! (`nakkash_hash`), each tagged by what it hashes. The hashes of pixels
//! and masks cover the frame's size too; those of the scene, the replay,
//! the record file and the manifest entry cover their bytes alone.
//!
//! A record names the platform it was drawn on ([`Platform`]): the target,
//! the SIMD level, the system's version and the code generation. A record
//! is reused only where each is known and equal.
//!
//! The record sits after the fidelity measure's draws: a run that records
//! writes what it drew, and a run that reuses reads it back in place of a
//! draw, then measures as always. A frame is read in place of its draw only
//! when the runner vouches for it, and the runner, the source it takes it
//! from (a record, or frames drawn since) and the run agree on what it
//! draws ([`Reusing::frame`]).

mod draws;
mod files;
mod pixels;
mod plan;
mod quota;
mod replay;
mod reuse;
mod run;
mod sample;
mod types;

use std::path::PathBuf;
use std::sync::Arc;

pub use draws::{
    Cost, DRAWS, Draw, DrawnFrame, DrawsSchema, FrameDraws, FrameHashes, HashesSchema, begin_draws,
    begin_hashes, draw_frames, hash_frames,
};
pub use pixels::{Stored, mask_hash, pixels_hash, read_frame, read_masks, read_ours, write_frame};
pub use plan::{
    FAILED, FramePlan, PLAN, PlanSchema, PlannedFrame, begin_plan, read_failed, refuse_prepared,
    write_failed,
};
pub use quota::Quota;
pub use replay::{
    REPLAY, Replay, ReplaySource, Replayed, SCENE, open_replay, write_prepared, write_scene,
};
pub use reuse::{
    DrawnFrom, FrameSource, Identities, Reuse, ReuseSchema, Reusing, SampleReuse, SourceKind,
    Vouched, begin_recording, check_recording, refuse_work_folder,
};
pub use run::{FidelityRun, FrameRun, RunSchema, SampleRun, Source};
pub use sample::{RECORD, begin_sample, read_pinned, read_sample, write_sample};
pub use types::{Build, Drawn, FrameRecord, Hex128, Platform, SampleRecord, Schema, Times};

/// Where a diff records its frames, and the room it may take.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The sample's record folder.
    pub dir: PathBuf,
    /// The run's quota, which every file written takes its bytes from.
    pub quota: Arc<Quota>,
}

#[cfg(test)]
#[path = "../../tests/unit/record/mod.rs"]
pub(crate) mod tests;
