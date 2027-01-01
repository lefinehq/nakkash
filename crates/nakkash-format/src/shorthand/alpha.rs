//! The `alpha` shorthand on `image` and `video` layers, `"premultiplied"` or
//! `"premultiplied #FFFFFF"`: how the picture's alpha channel is interpreted.

use std::str::FromStr;

use winnow::combinator::{delimited, opt, preceded};
use winnow::prelude::*;

use crate::doc::Form;
use crate::grammar::{Parsed, blank0, blank1, parse_whole, word};
use crate::units::Color;
use crate::{Diagnostic, Result};

pub(crate) const EXPECTED: &str =
    "`straight`, `premultiplied [#RGB|#RRGGBB]` or `ignore`, e.g. `premultiplied`";

/// The accepted mode names.
const MODES: [&str; 3] = ["straight", "premultiplied", "ignore"];

/// How a raster picture or video frame's alpha channel is interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MediaAlpha {
    /// Straight (unpremultiplied) RGB channels, the default.
    #[default]
    Straight,
    /// RGB channels premultiplied over a matte colour (`[r, g, b]` in
    /// `0..=255`; `[0, 0, 0]` for black).
    Premultiplied([u8; 3]),
    /// Ignore the alpha channel and treat every pixel as opaque.
    Ignore,
}

impl MediaAlpha {
    /// Whether this is the default ([`MediaAlpha::Straight`]).
    pub const fn is_default(self) -> bool {
        matches!(self, Self::Straight)
    }
}

impl FromStr for MediaAlpha {
    type Err = Diagnostic;

    /// Parses `straight`, `premultiplied [#RGB|#RRGGBB]` or `ignore`.
    fn from_str(text: &str) -> Result<MediaAlpha> {
        let (mode, colour) = parse_whole(text, alpha, "alpha", EXPECTED)?;
        match (mode, colour) {
            ("straight", None) => Ok(MediaAlpha::Straight),
            ("ignore", None) => Ok(MediaAlpha::Ignore),
            ("premultiplied", None) => Ok(MediaAlpha::Premultiplied([0, 0, 0])),
            ("premultiplied", Some(raw)) => {
                // Only opaque #RGB and #RRGGBB matte colours are valid.
                if !matches!(raw.len(), 4 | 7) {
                    return Err(Diagnostic::syntax(format!(
                        "`{raw}` is not an opaque matte colour"
                    ))
                    .expected(EXPECTED));
                }
                let color = Color::from_str(raw).map_err(|_| {
                    Diagnostic::syntax(format!("`{raw}` is not an opaque matte colour"))
                        .expected(EXPECTED)
                })?;
                Ok(MediaAlpha::Premultiplied([color.r, color.g, color.b]))
            }
            ("straight" | "ignore", Some(_)) => {
                Err(Diagnostic::syntax(format!("`{text}` is not a valid alpha")).expected(EXPECTED))
            }
            (other, _) => Err(Diagnostic::unknown("alpha", other, MODES)),
        }
    }
}

impl Form for MediaAlpha {
    const FORM: &str = EXPECTED;
}

fn alpha<'s>(input: &mut &'s str) -> Parsed<(&'s str, Option<&'s str>)> {
    delimited(blank0, (word, opt(preceded(blank1, word))), blank0).parse_next(input)
}
