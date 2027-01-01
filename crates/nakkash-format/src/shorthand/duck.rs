//! A layer's `duck`: `"voice"`, or `"line-1 line-2 12dB"` ([D536]).
//!
//! [D536]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D536-a-sound-ducks-under-others.md

use std::str::FromStr;

use crate::doc::Form;
use crate::{Diagnostic, Kind, Result};

/// How `duck` is written.
const EXPECTED: &str =
    r#""<layer id> [<layer id> …] [<level>dB]", e.g. "voice" or "line-1 line-2 12dB""#;

/// How far a sound ducks unless it says: 10 dB, half as loud.
const BY: f64 = 10.0;

/// The most a sound ducks by, which is silence to the ear.
const MOST: f64 = 60.0;

/// The sounds of its own list a layer's sound comes down under while they
/// are heard, and how far.
#[derive(Debug, Clone, PartialEq)]
pub struct Duck {
    /// The ids of the layers it comes down under, each once.
    pub under: Vec<String>,
    /// How far, in dB.
    pub by: f64,
}

impl FromStr for Duck {
    type Err = Diagnostic;

    /// Parses `<layer id>… [<level>dB]`.
    fn from_str(text: &str) -> Result<Duck> {
        let wrong = || {
            Diagnostic::new(Kind::Syntax, format!("cannot read duck `{text}`")).expected(EXPECTED)
        };
        let mut words: Vec<&str> = text.split_whitespace().collect();
        // An id starts with a letter, so a word that starts with a digit is
        // the level.
        let level = words
            .last()
            .filter(|word| word.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)))
            .copied();
        let by = match level {
            None => BY,
            Some(word) => {
                words.pop();
                let by = word.strip_suffix("dB").ok_or_else(wrong)?;
                by.parse::<f64>().map_err(|_| wrong())?
            }
        };
        if !(by > 0.0 && by <= MOST) {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("a sound cannot duck by `{}`", level.unwrap_or_default()),
            )
            .expected("more than 0dB, at most 60dB"));
        }
        if words.is_empty() {
            return Err(wrong());
        }
        for (i, word) in words.iter().enumerate() {
            if words[..i].contains(word) {
                return Err(
                    Diagnostic::new(Kind::Invalid, format!("`duck` names `{word}` twice"))
                        .expected("each layer once"),
                );
            }
        }
        Ok(Duck {
            under: words.into_iter().map(str::to_owned).collect(),
            by,
        })
    }
}

impl Form for Duck {
    const FORM: &str = EXPECTED;
}

#[cfg(test)]
#[path = "../../tests/unit/shorthand/duck.rs"]
mod tests;
