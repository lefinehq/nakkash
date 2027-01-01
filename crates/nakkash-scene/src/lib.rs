//! Steps 2 and 3: [`compile`] a [`nakkash_format::Scene`] into a [`SceneGraph`] in pixels
//! and frames, then [`evaluate`] it at any frame without drawing, and
//! [`walk`] every node of the frame at any depth.

mod along;
mod animate;
mod audio;
mod bloat;
mod boolean;
mod changes;
pub mod characters;
mod clock;
mod compile;
mod curve;
mod evaluate;
mod expand;
mod foot;
mod graph;
mod level;
mod light;
mod mask;
mod merge;
pub mod pin;
mod puppet;
mod random;
mod rect;
mod repeater;
mod ride;
pub mod rig;
mod round;
pub mod shadow;
mod shape;
pub mod solid;
pub mod space;
pub mod sphere;
mod state;
mod text;
mod track;
mod trim;
mod twist;
mod walk;
mod wiggle;
mod wiggle_paths;
mod zigzag;

pub use animate::{COUNTS, GlyphParts, GlyphState, Parts};
pub use audio::{Playing, Route, routes, routes_from};
pub use changes::changed_paths;
pub use compile::{compile, compile_with};
pub use curve::Ease;
pub use evaluate::{
    Moment, Need, NodeMoment, evaluate, evaluate_at, evaluate_comp, evaluate_comp_at,
    evaluate_node_at, local_transform,
};
pub use expand::grow_outward;
pub use graph::{
    Chain, CompGraph, Dip, Duck, ItemNode, Node, NodeContent, PropertyTrack, SceneGraph, Seen,
    Timing,
};
pub use level::{Hearing, Levels, hearings};
pub use light::Light;
pub use mask::mask_box;
pub use rect::content_rects;
pub use ride::{Ride, point_along};
pub use shape::{KAPPA, ShapeDraw, bezier, outline};
pub use state::{ContentState, FrameState, ItemState, NodeState};
pub use text::{
    TextNode, font_ask, set as set_text, set_as_written as set_text_as_written, turned_box,
};
pub use track::{INTEGRAL_PARTS, Integral, IntegralPiece, Key, KeySpec, PathSpan, Track};
pub use walk::{Visit, Walk, address_of, walk};
