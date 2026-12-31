//! Reads project files of several formats and maps them into scenes.
//! [`format::open`] chooses the reader by what a file holds; each reads it
//! into a model of its own, which [`map`] turns into a scene through the one
//! layered [`Project`].
//!
//! - **`.aep`** projects and the ones inside **`.mogrt`** templates
//!   ([`template`]). The file is a RIFX chunk tree (`rifx`) of fixed binary
//!   records (`record`); [`decode`] walks it into the typed [`Project`] and
//!   keeps whatever it cannot decode yet as an opaque value with its reason,
//!   which [`Project::report`] counts.
//! - **`.prproj`** projects ([`prproj`]): compressed XML, a flat list of
//!   objects that refer to one another.
//! - **`.fcpxml`** projects ([`fcpxml`]): XML, spines of clips with others
//!   connected to them.
//! - **`.motn`** projects and **`.moti`**, **`.moef`** and **`.motr`**
//!   templates ([`motn`]): XML, objects inside one another.
//! - **`.comp`** compositions of nodes and **`.setting`** files of their tools
//!   ([`nodes`]): one table of text, read as data.
//! - **`.drp`** projects ([`drp`]): a zip archive of XML, timelines whose
//!   clips may keep compositions of nodes, and **`.drfx`** bundles
//!   ([`drfx`]) of `.setting` files.
//! - **`.json`** animations and **`.lottie`** archives of them ([`lottie`]):
//!   JSON, layers exported for a player.
//!
//! It reads bytes only: it never touches files, pixels or the scene format.
//! The layout of `.aep` follows the open format notes in `aep_parser`'s
//! [`file_format.md`](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md).

pub mod bake;
mod channel;
mod cos;
mod decode;
pub mod drfx;
pub mod drp;
mod eval;
pub mod export;
pub mod fcpxml;
pub mod format;
mod layered;
pub mod lottie;
pub mod map;
mod marks;
mod model;
pub mod motn;
pub mod nodes;
mod outline;
mod parts;
pub mod prproj;
mod record;
mod report;
mod rifx;
pub mod template;
mod timeline;
mod tree;
mod unpack;
mod xml;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod test_support;

pub use decode::decode;
pub use model::{
    AutoOrient, BaselineOption, BlendMode, Caps, CharacterStyle, Child, Color, ComposedLine,
    ComposedSegment, Composer, Composition, Control, ControlKind, ControlTarget, Ease,
    EffectDefinition, Expression, ExpressionEngine, Footage, Group, Interpolation, Item, ItemKind,
    Justification, Kerning, Keyframe, Layer, LayerKind, LeadingType, LineJoin, PanelControl,
    ParagraphStyle, Parameter, Path, PathStep, Project, Property, Reason, Renderer, Run, Source,
    Span, Spatial, Stream, Switches, TextDocument, TextFrame, TrackMatte, Value, Version, Vertex,
};
pub use report::Report;
