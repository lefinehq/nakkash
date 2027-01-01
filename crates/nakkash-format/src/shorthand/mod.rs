//! Shorthand strings for layer properties, each a `winnow` grammar behind
//! `FromStr`: position, rectangle, font, behaviour, matte, duck, alpha, shutter,
//! text fit, bone, ik and the outline a layer rides.

mod along;
mod alpha;
mod behaviour;
mod bone;
mod duck;
mod fit;
mod font;
mod ik;
mod matte;
mod position;
mod rect;
mod shutter;

pub use along::Along;
pub use alpha::MediaAlpha;
pub use behaviour::Behaviour;
pub use bone::{Bone, LIMIT, Limit};
pub use duck::Duck;
pub use fit::TextFit;
pub use font::Font;
pub use ik::{BENDS, Bend, Ik, POLE, STRETCH};
pub use matte::{MATTE_MODES, Matte, MatteMode};
pub use position::{Axis, Coord, Position};
pub use rect::RectShape;
pub use shutter::Shutter;
