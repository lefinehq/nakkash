//! Picture sequences: numbered picture files a video layer plays as one
//! clip, written as one path with the range of their numbers in brackets,
//! `smoke/smoke_[0001-0120].png` ([D426]).
//!
//! [D426]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md

use std::fmt;

/// The frames a second a sequence plays at when its layer does not say.
pub const SEQUENCE_RATE: f64 = 30.0;

/// The extensions of the picture files a sequence is made of.
const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"];

/// Numbered picture files, one a frame, in the order of their numbers.
///
/// ```
/// use nakkash_format::Sequence;
///
/// let smoke = Sequence::parse("smoke/smoke_[0001-0120].png").unwrap();
/// assert_eq!(smoke.frames(), 120);
/// assert_eq!(smoke.file(1), "smoke/smoke_0002.png");
/// assert_eq!(Sequence::parse("smoke/smoke_0001.png"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sequence<'a> {
    /// What comes before the number: the folder and the start of each
    /// file's name.
    pub before: &'a str,
    /// The first file's number.
    pub first: u32,
    /// The last file's number, no less than the first.
    pub last: u32,
    /// The least digits a number is written with, zeros in front.
    pub width: usize,
    /// What comes after the number, with the extension.
    pub after: &'a str,
}

impl<'a> Sequence<'a> {
    /// The sequence `path` names, or `None` when it names one file: a
    /// sequence's file name holds `[first-last]`, two runs of digits, the
    /// first no longer and no greater than the last, and ends as a picture
    /// file does.
    pub fn parse(path: &'a str) -> Option<Self> {
        let name = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
        let open = name + path[name..].rfind('[')?;
        let close = open + path[open..].find(']')?;
        let (first, last) = path[open + 1..close].split_once('-')?;
        let number = |digits: &str| -> Option<u32> {
            let whole = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
            whole.then(|| digits.parse().ok())?
        };
        let sequence = Self {
            before: &path[..open],
            first: number(first)?,
            last: number(last)?,
            width: first.len(),
            after: &path[close + 1..],
        };
        let (_, extension) = sequence.after.rsplit_once('.')?;
        let picture = PICTURES.iter().any(|p| extension.eq_ignore_ascii_case(p));
        (picture && first.len() <= last.len() && sequence.first <= sequence.last)
            .then_some(sequence)
    }

    /// How many frames it has, one a file.
    pub fn frames(&self) -> u64 {
        u64::from(self.last - self.first) + 1
    }

    /// The path of frame `index`, counted from 0.
    pub fn file(&self, index: u32) -> String {
        let number = u64::from(self.first) + u64::from(index);
        let width = self.width;
        format!("{}{number:0width$}{}", self.before, self.after)
    }

    /// The frame showing `seconds` into the sequence at `rate` frames a
    /// second, or `None` before it starts and from its end on.
    pub fn shown_at(&self, seconds: f64, rate: f64) -> Option<u32> {
        /// How far, in frames, a time may fall short of a frame's start and
        /// still show it: a frame time such as 1001/30000 s does not
        /// survive the trip through floating point exactly.
        const SNAP: f64 = 1e-6;
        let frame = (seconds * rate + SNAP).floor();
        (frame >= 0.0 && frame < self.frames() as f64).then_some(frame as u32)
    }
}

impl fmt::Display for Sequence<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            before,
            first,
            last,
            width,
            after,
        } = *self;
        write!(f, "{before}[{first:0width$}-{last:0width$}]{after}")
    }
}

#[cfg(test)]
#[path = "../tests/unit/sequence.rs"]
mod tests;
