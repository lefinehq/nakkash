//! [`FontAsk`]: what a text's style asks for before the faces are known, and
//! the one way it becomes a [`FontQuery`] against a [`FontSet`].
//!
//! A render finds the face of a text through [`FontSet::lookup`], and so does
//! `nakkash fonts fetch` among the files it downloads, so a fetch locks the
//! face the render then sets the text in ([D33], [D61]).
//!
//! [D33]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D033-text-is-shaped-from-font-assets.md
//! [D61]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md

use std::fmt;

use crate::font::Slant;
use crate::set::{FontQuery, FontSet};

/// What a text's style asks for: the name its font gives, which may be a
/// PostScript name (`IBMPlexMono-Medium`) or a family (`IBM Plex Mono`),
/// with the weight and slant the style sets.
#[derive(Debug, Clone, PartialEq)]
pub struct FontAsk {
    /// The name, as the style writes it.
    pub name: String,
    /// The weight, 1 to 1000.
    pub weight: f32,
    /// The slant.
    pub slant: Slant,
}

impl FontAsk {
    /// How a render asks `fonts` for this face: by PostScript name when a
    /// face of `fonts` has the name as its PostScript name, else by family,
    /// weight and slant. A PostScript name finds its face at any weight.
    pub fn query(&self, fonts: &FontSet) -> FontQuery {
        if fonts.faces().iter().any(|f| f.postscript_name == self.name) {
            return FontQuery::PostScript(self.name.clone());
        }
        FontQuery::Family {
            family: self.name.clone(),
            weight: self.weight,
            slant: self.slant,
        }
    }
}

/// `IBM Plex Mono 500`, with `italic` or `oblique` after a slanted one.
impl fmt::Display for FontAsk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.weight)?;
        match self.slant {
            Slant::Normal => Ok(()),
            slant => write!(f, " {}", slant.word()),
        }
    }
}

impl Slant {
    /// The slant as a word in messages: `upright`, `italic` or `oblique`.
    pub fn word(self) -> &'static str {
        match self {
            Slant::Normal => "upright",
            Slant::Italic => "italic",
            Slant::Oblique => "oblique",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/ask.rs"]
mod tests;
