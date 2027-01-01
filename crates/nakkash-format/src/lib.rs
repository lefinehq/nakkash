//! The nakkash scene format: read scene JSON into a typed [`Scene`], expand its
//! shorthand strings (`"0.4s"`, `"#0B0D12"`, `"1080p"`) and write it back as
//! the author wrote it. Also home to [`Diagnostic`] and the shared [`grammar`].

pub mod address;
pub mod anim;
pub mod canon;
pub mod colors;
pub mod compact;
mod curve;
mod cutout;
mod de;
pub mod deprecated;
mod diagnostic;
mod doc;
pub mod edit_word;
pub mod grammar;
pub mod include;
pub mod item;
pub mod light;
pub mod locks;
mod number;
pub mod oklch;
pub mod overrides;
mod parse;
pub mod path;
pub mod preset;
pub mod property;
pub mod repeat;
pub mod repeated;
mod rewrite;
pub mod roles;
mod scene;
mod sequence;
mod sha256;
pub mod shorthand;
pub mod slots;
pub mod solid;
pub mod spline;
pub mod spring;
pub mod styles;
mod table;
pub mod text;
pub mod units;
mod validate;
pub mod value;
pub mod when;
mod write;

pub use address::{Address, Id, Step};
pub use curve::{BACK_OVERSHOOT, Curve, ELASTIC, FAMILIES, Family, NAMED_CURVES, SHAPES, Shape};
pub use cutout::{Anchor, Cutout, Edges, Prompt, Smooth, TrackRequest};
pub use deprecated::Deprecation;
pub use diagnostic::{Diagnostic, Kind, Place, Result};
pub use item::{Input, Item, ItemKind, Pivots, Reads, Role};
pub use locks::Lock;
pub use number::fmt_num;
pub use parse::{
    COMP_KEYS, COMP_REQUIRED, LAYER_KEYS, SCENE_KEYS, SCENE_REQUIRED, key, layer_keys,
    parse_document,
};
pub use path::{Path, Vertex};
pub use roles::RoleTarget;
pub use scene::{
    AudioContent, AutoOrient, BLEND_MODES, CameraContent, Cameras, CheckRule, Comp, CompContent,
    Content, Document, Fitted, INTENDED, ImageContent, Layer, LightContent, MediaFit, Scene,
    VideoContent,
};
pub use sequence::{SEQUENCE_RATE, Sequence};
pub use sha256::{Sha256, Sha256Hasher};
pub use shorthand::MediaAlpha;
pub use slots::{Contract, Listed, MediaKind, Overflow, Slot, SlotType, aspect_ratio};

/// Whether `value` is a colour in any form the scene writes one: `#RGB`,
/// `#RRGGBB`, `#RRGGBBAA`, or `[r, g, b, a]` with each channel 0 to 1.
pub fn is_color(value: &serde_json::Value) -> bool {
    color(value).is_some()
}

/// `value` as a colour, straight RGBA from 0 to 1, if it is one in any
/// form the scene writes one ([`is_color`]).
pub fn color(value: &serde_json::Value) -> Option<[f64; 4]> {
    text::color(value).ok()
}
pub use repeated::{Repeated, repeated_keys};
pub use rewrite::write_over;
pub use spring::Spring;
pub use validate::{CONTENT_KEYS, ONLY_ON, OnlyOn, PART_PROPS};
pub use value::{Value, ValueType};
pub use write::write_document;

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
