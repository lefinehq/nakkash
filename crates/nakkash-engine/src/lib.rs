//! The one entry point to the nakkash pipeline. A [`Session`] reads, compiles,
//! queries, edits and renders a scene, and [`import`] reads an `.aep`
//! project, running every step in a `tracing` span.
//!
//! ```
//! use nakkash_engine::Session;
//!
//! let scene = r#"{"nakkash":1,"dur":"1s","layers":[{"id":"card","rect":"100x100"}]}"#;
//! let mut session: Session = scene.parse().unwrap();
//! assert_eq!(session.check().unwrap().to_string(), "OK 2");
//! let report = session.edit("card at=\"center 2000\"").unwrap();
//! assert!(report.has_errors());
//! ```

mod admission;
mod blocks;
pub mod brief;
pub mod captions;
mod clips;
mod diff;
mod draft;
mod duck;
mod embedded;
mod export;
mod fidelity;
mod fonts;
mod footage;
pub mod frame_cache;
mod gates;
mod geometry;
#[cfg(feature = "gpu")]
pub mod gpu;
mod held;
mod import;
mod includes;
pub mod instance;
mod level;
mod mix;
mod pictures;
pub mod record;
mod relocate;
mod render;
mod session;
pub mod sheet;
mod sounds;
mod stage;
pub mod telemetry;
pub mod undrawn;
pub mod vary;

#[cfg(test)]
#[path = "../tests/unit/allocator.rs"]
mod allocator;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod test_support;

/// The build script's code generation probe, tested with the engine's
/// tests.
#[cfg(test)]
#[path = "../build/codegen.rs"]
mod codegen;

pub use diff::{
    Diff, DiffOptions, Error as DiffError, Floor, FrameCounts, FrameDiff, FrameLists, Pooled,
    RecordedDiff, Replayer, frame_counts, shown_time,
};
pub use draft::{
    Became, ClipFile, ClipSpec, ClipWriter, DraftLayer, DraftOptions, DraftReport, write_draft,
};
pub use embedded::beside as files_beside;
pub use export::export_project;
pub use fidelity::{
    Change, Device, Floors, GPU_TOLERANCE, GpuDrawn, Ledger, Manifest, Measure, MeasureOptions,
    Measured, NOISE, Recording, Rule, Sample, Scoreboard, Verdict, Window, beyond, compare,
    measure, prepare,
};
pub use fonts::{
    LOCK_EXTENSION, LayoutJudge, add_fonts_entry, add_locked, font_asks, font_names, lock_path,
    missing_fonts, unnamed_fonts,
};
pub use frame_cache::{CacheStats, FrameCache};
pub use geometry::{
    LineCheck, LineGeometry, TEXT_TOLERANCE, TextCheck, TextGeometry, box_for_breaks, check_text,
    written_text_size,
};
pub use held::frames_copied;
pub use import::{import, import_scene, measure_layouts, open as open_project, substitute_fonts};
pub use nakkash_import::export::{Change as ExportChange, Plan as ExportPlan};
pub use nakkash_raster::drawings_reused;
pub use nakkash_raster::memory::{MemoryStats, stats as memory_stats};
pub use nakkash_video::offer_h264_library;
pub use session::{BAKED_FOLDER, Session, limit_memory, limit_threads, threads};

pub use nakkash_edit::{EditValue, parse_edit};
pub use nakkash_format::Id;
pub use nakkash_format::address::{json_at, key_text};
pub use nakkash_format::roles::Role;
pub use nakkash_format::shorthand::Font;
pub use nakkash_format::slots::{SEEN, is_reference, resolved};
pub use nakkash_format::{
    Address, Content, Diagnostic, Document, Kind, Listed, Lock, Result, RoleTarget, Scene,
    repeated_keys, write_document, write_over,
};
pub use nakkash_format::{SlotType, canon, color, colors, compact, oklch, styles};
pub use nakkash_import::format::Opened;
pub use nakkash_import::map::{Import, Mapping, Options as ImportOptions, StoredText};
pub use nakkash_import::{Project, Report as ImportReport};
pub use nakkash_query::{
    Code, Measure as CheckMeasure, NoSound, Report, Severity, Unit as CheckUnit, Unseen, Violation,
};
pub use nakkash_raster::{
    Accelerator, Frame, Image, Quality, RenderOptions, Simd, Tally, decode_image,
};
pub use nakkash_scene::{ContentState, FrameState, SceneGraph};
pub use sheet::{ContactSheet, Tile, beat_names, beat_range, contact_sheet, sample_tiles};
