//! A layer's `duck`: `"voice"`, or `"kick 12dB hold 0s release 0.15s"`
//! ([D536]).
//!
//! [D536]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D536-a-sound-ducks-under-others.md

use std::str::FromStr;

use crate::doc::Form;
use crate::units::Time;
use crate::{Diagnostic, Kind, Result};

/// How `duck` is written.
const EXPECTED: &str = r#""<layer id> [<layer id> …] [<level>dB] [above <level>dB] [attack <time>] [hold <time>] [release <time>]", e.g. "voice", "line-1 line-2 12dB" or "kick hold 0s release 0.15s""#;

/// How far a sound ducks unless it says: 10 dB, half as loud.
const BY: f64 = 10.0;

/// The most a sound ducks by, which is silence to the ear.
const MOST: f64 = 60.0;

/// The level above which a sound is heard unless it says: below speech and
/// above the noise of a room.
const ABOVE: f64 = -40.0;

/// The lowest level it may say: that of 16-bit silence.
const LEAST_ABOVE: f64 = -96.0;

/// The sounds of its own list a layer's sound comes down under while they
/// are heard, how far, and how fast. Unless it says, the times are those
/// that suit a voice.
#[derive(Debug, Clone, PartialEq)]
pub struct Duck {
    /// The ids of the layers it comes down under, each once.
    pub under: Vec<String>,
    /// How far, in dB.
    pub by: f64,
    /// The level above which they are heard, in dBFS.
    pub above: f64,
    /// How long it takes to come down, ending as they begin.
    pub attack: Time,
    /// The longest pause of theirs it stays down over.
    pub hold: Time,
    /// How long it takes to come back, from where they end.
    pub release: Time,
}

impl Duck {
    /// Under the layers `under`, as far and as fast as it goes unless it
    /// says.
    fn new(under: Vec<String>) -> Duck {
        Duck {
            under,
            by: BY,
            above: ABOVE,
            attack: Time::Seconds(0.2),
            hold: Time::Seconds(1.0),
            release: Time::Seconds(0.6),
        }
    }
}

/// Whether `word` is a level or a time. An id starts with a letter, so a
/// word that starts with a digit is not one.
fn number(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
}

/// The dB `word` says, unless they are out of `range`, of which `expected`
/// tells.
fn level(
    word: &str,
    range: impl Fn(f64) -> bool,
    what: &str,
    expected: &'static str,
) -> Result<f64> {
    let level: f64 = (word.strip_suffix("dB"))
        .and_then(|number| number.parse().ok())
        .ok_or_else(|| {
            Diagnostic::new(Kind::Syntax, format!("cannot read the level `{word}`"))
                .expected(EXPECTED)
        })?;
    match range(level) {
        true => Ok(level),
        false => {
            Err(Diagnostic::new(Kind::OutOfRange, format!("{what} `{word}`")).expected(expected))
        }
    }
}

impl FromStr for Duck {
    type Err = Diagnostic;

    /// Parses `<layer id>… [<level>dB]`, then any of the settings, each a
    /// word and its value. A layer may be called as a setting is: the word is
    /// the setting only before a value.
    fn from_str(text: &str) -> Result<Duck> {
        let wrong = || {
            Diagnostic::new(Kind::Syntax, format!("cannot read duck `{text}`")).expected(EXPECTED)
        };
        let words: Vec<&str> = text.split_whitespace().collect();
        let names = words.iter().take_while(|word| !number(word)).count();
        // The last of them names a setting when a value follows it that is
        // not the level itself, or the level of `above`.
        let setting = |at: usize| {
            let value = words.get(at + 1).filter(|value| number(value));
            value.is_some_and(|value| match words[at] {
                "above" => value.ends_with("dB"),
                "attack" | "hold" | "release" => !value.ends_with("dB"),
                _ => false,
            })
        };
        let names = match names {
            0 | 1 => names,
            names if setting(names - 1) => names - 1,
            names => names,
        };
        let (under, mut rest) = words.split_at(names);
        if under.is_empty() {
            return Err(wrong());
        }
        if let Some(twice) = (1..under.len()).find(|&i| under[..i].contains(&under[i])) {
            let id = under[twice];
            return Err(
                Diagnostic::new(Kind::Invalid, format!("`duck` names `{id}` twice"))
                    .expected("each layer once"),
            );
        }
        let mut duck = Duck::new(under.iter().map(ToString::to_string).collect());
        if let [word, after @ ..] = rest
            && number(word)
        {
            duck.by = level(
                word,
                |by| by > 0.0 && by <= MOST,
                "a sound cannot duck by",
                "more than 0dB, at most 60dB",
            )?;
            rest = after;
        }
        let mut said = Vec::new();
        while let [word, value, after @ ..] = rest {
            if said.contains(word) {
                return Err(wrong());
            }
            said.push(*word);
            match *word {
                "above" => {
                    duck.above = level(
                        value,
                        |above| (LEAST_ABOVE..=0.0).contains(&above),
                        "a sound is not heard above",
                        "a level of -96dB to 0dB, where 0dB is full scale",
                    )?;
                }
                "attack" => duck.attack = value.parse()?,
                "hold" => duck.hold = value.parse()?,
                "release" => duck.release = value.parse()?,
                _ => return Err(wrong()),
            }
            rest = after;
        }
        match rest {
            [] => Ok(duck),
            _ => Err(wrong()),
        }
    }
}

impl Form for Duck {
    const FORM: &str = EXPECTED;
}

#[cfg(test)]
#[path = "../../tests/unit/shorthand/duck.rs"]
mod tests;
