//! Text layout for nakkash ([D33]): fonts from given files, shaping and line
//! breaking with Parley (HarfRust), and lines of positioned glyphs ready for
//! the renderer.
//!
//! - [`FontSet`] holds the faces text may use. They come from explicit files
//!   and folders, or the built-in Inter; never from the system or the
//!   network. A face is found by its PostScript name or by family, weight
//!   and slant ([`FontSet::lookup`] of a [`FontAsk`]); an import also finds
//!   it by the other names its font gives it ([`FontSet::named`]).
//! - [`StyledText`] is the input: text split into paragraphs by `\n`, runs of
//!   [`CharacterStyle`], a [`ParagraphStyle`] per paragraph and a
//!   [`TextFrame`] (point or box text).
//! - [`Typesetter::layout`] turns it into a [`TextLayout`]: [`Line`]s with
//!   baselines, boxes, character ranges and cumulative character advances,
//!   and [`GlyphRun`]s whose font data is the type the renderer draws with.
//!   [`Typesetter::measure`] gives only the size. A text with a [`Fit`]
//!   is laid out to fit the size given for it, scaled down or wrapped.
//!
//! A font the set does not have, or a character its font has no glyph for,
//! is a [`Diagnostic`](nakkash_format::Diagnostic); nothing falls back silently.
//! An import that was not given a font asks [`FontSet::fallback`] for the
//! face to write in its place, and reports it.
//!
//! [D33]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D033-text-is-shaped-from-font-assets.md

mod ask;
mod caps;
mod class;
mod fallback;
mod first;
mod fit;
mod font;
mod kern;
mod layout;
mod optical;
mod script;
mod set;
mod style;
mod typeset;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod test_support;

pub use ask::FontAsk;
pub use caps::{lower, upper};
pub use class::{Class, Metrics};
pub use font::{Face, Slant, name_key};
pub use layout::{CFF_OUTLINE_SCALE, Glyph, GlyphRun, Glyphs, Line, TextLayout};
pub use script::{
    glance_width, is_korean, pieces, reading_speed, reading_time, rough_width, spaced,
};
pub use set::{FontQuery, FontSet};
pub use style::{
    AUTO_LEADING, Caps, CharacterStyle, Composer, FAUX_BOLD_TRACKING, Fit, Justification, Kerning,
    Leading, MissingGlyphs, Outlines, ParagraphStyle, SMALL_CAPS_SCALE, SUBSCRIPT_SCALE,
    SUBSCRIPT_SHIFT, SUPERSCRIPT_SCALE, SUPERSCRIPT_SHIFT, Script, StyledRun, StyledText,
    TextFrame,
};
pub use typeset::Typesetter;

/// The font bytes in [`GlyphRun::font`]: the type the shaper and the
/// rasteriser share, from its own vocabulary crate, so the shaper stays
/// private ([D37]).
///
/// [D37]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D037-engines-stay-behind-our-own-types.md
pub use linebender_resource_handle::FontData;
