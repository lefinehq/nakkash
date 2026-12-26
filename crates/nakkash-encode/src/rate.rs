//! How many bits a video may spend ([D208]): a video aims at its quality's
//! constant quality, held under the quality's ceiling on its bitrate, in
//! bits a pixel; or, when a bitrate or a file size is asked for, at that
//! bitrate on average.
//!
//! [D208]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D208-a-video-aims-at-its-quality-under-a-bitrate-ceiling.md

use std::fmt;
use std::str::FromStr;

use nakkash_format::units::Time;
use nakkash_format::{Diagnostic, Kind, Result};

use crate::video::{Codec, VideoQuality, VideoSpec};

/// The lowest bitrate taken: below it no codec keeps a frame readable.
pub const MIN_BITRATE: u32 = 50_000;

/// The highest bitrate taken, above what any of the codecs' levels hold.
pub const MAX_BITRATE: u32 = 800_000_000;

/// Bits a second of a video's frames, sound apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bitrate(u32);

impl Bitrate {
    /// `bits` a second.
    ///
    /// # Errors
    /// An out-of-range diagnostic below [`MIN_BITRATE`] or above
    /// [`MAX_BITRATE`].
    pub fn new(bits: u64) -> Result<Bitrate> {
        match u32::try_from(bits) {
            Ok(bits) if (MIN_BITRATE..=MAX_BITRATE).contains(&bits) => Ok(Bitrate(bits)),
            _ => Err(Diagnostic::new(
                Kind::OutOfRange,
                format!(
                    "a video bitrate of {}",
                    Bitrate(bits.min(u64::from(u32::MAX)) as u32)
                ),
            )
            .expected(format!(
                "from {} to {}",
                Bitrate(MIN_BITRATE),
                Bitrate(MAX_BITRATE)
            ))),
        }
    }

    /// Bits a second.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// Bytes a second, rounded down.
    pub fn bytes(self) -> u64 {
        u64::from(self.0) / 8
    }
}

/// `2.5M`, `800k` or `4000000`: bits a second, `k`, `M` and `G` a thousand,
/// a million and a billion of them.
impl FromStr for Bitrate {
    type Err = Diagnostic;

    fn from_str(text: &str) -> Result<Bitrate> {
        let bits =
            amount(text, &[("", 1.0), ("k", 1e3), ("M", 1e6), ("G", 1e9)]).ok_or_else(|| {
                Diagnostic::syntax(format!("`{text}` is not a bitrate"))
                    .expected("bits a second, as `2.5M`, `800k` or `4000000`")
            })?;
        Bitrate::new(bits)
    }
}

/// `2.5 Mbit/s`, `800 kbit/s`: three significant digits at most.
impl fmt::Display for Bitrate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bits = f64::from(self.0);
        let (value, unit) = match bits {
            b if b >= 1e9 => (b / 1e9, "Gbit/s"),
            b if b >= 1e6 => (b / 1e6, "Mbit/s"),
            b if b >= 1e3 => (b / 1e3, "kbit/s"),
            b => (b, "bit/s"),
        };
        write!(f, "{} {unit}", significant(value))
    }
}

/// The size of a file, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileSize(u64);

impl FileSize {
    /// `bytes` bytes.
    pub fn new(bytes: u64) -> FileSize {
        FileSize(bytes)
    }

    /// Bytes.
    pub fn bytes(self) -> u64 {
        self.0
    }

    /// The bitrate that keeps a video of `frames` frames at `fps`, beside
    /// `sound` bytes of sound, within this size: what is left once the
    /// container and the sound are counted, spread over the video's length,
    /// less [`SIZE_MARGIN`] for the encoder's overshoot.
    ///
    /// # Errors
    /// An out-of-range diagnostic when the sound and the container alone
    /// fill the size, or the ceiling left is below [`MIN_BITRATE`].
    pub fn bitrate(self, frames: u64, fps: f64, sound: u64) -> Result<Bitrate> {
        let seconds = frames as f64 / fps;
        let overhead = CONTAINER_BYTES + CONTAINER_BYTES_A_FRAME * frames + sound;
        let left = self.0.saturating_sub(overhead);
        let bits = left as f64 * 8.0 * (1.0 - SIZE_MARGIN) / seconds.max(f64::MIN_POSITIVE);
        if left == 0 || !bits.is_finite() || bits < f64::from(MIN_BITRATE) {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!(
                    "a {self} file for {} s of video{}",
                    significant(seconds),
                    match sound {
                        0 => String::new(),
                        bytes => format!(" and {} of sound", FileSize(bytes)),
                    }
                ),
            )
            .expected(format!(
                "a size that leaves at least {} for the frames",
                Bitrate(MIN_BITRATE)
            )));
        }
        Bitrate::new(bits.min(f64::from(MAX_BITRATE)) as u64)
    }
}

/// What a video file holds beside its frames' and sound's bytes: the file
/// type, the index's boxes and the codec's configuration.
const CONTAINER_BYTES: u64 = 4_096;

/// The index's bytes a frame: its size, its time and, for keyframes, its
/// place among the sync samples.
const CONTAINER_BYTES_A_FRAME: u64 = 12;

/// The share of a size kept free for an encoder that spends a little over
/// what it aims at.
pub const SIZE_MARGIN: f64 = 0.04;

/// `3MB`, `800KB`, `1.5GB` or `2000000`: bytes, `KB`, `MB` and `GB` a
/// thousand, a million and a billion of them.
impl FromStr for FileSize {
    type Err = Diagnostic;

    fn from_str(text: &str) -> Result<FileSize> {
        amount(
            text,
            &[("", 1.0), ("B", 1.0), ("KB", 1e3), ("MB", 1e6), ("GB", 1e9)],
        )
        .filter(|bytes| *bytes > 0)
        .map(FileSize)
        .ok_or_else(|| {
            Diagnostic::syntax(format!("`{text}` is not a file size"))
                .expected("bytes, as `3MB`, `800KB` or `2000000`")
        })
    }
}

/// `3 MB`, `812 KB`: three significant digits at most.
impl fmt::Display for FileSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.0 as f64;
        let (value, unit) = match bytes {
            b if b >= 1e9 => (b / 1e9, "GB"),
            b if b >= 1e6 => (b / 1e6, "MB"),
            b if b >= 1e3 => (b / 1e3, "KB"),
            b => (b, "B"),
        };
        write!(f, "{} {unit}", significant(value))
    }
}

/// A positive number followed by one of `units`, as a whole count of the
/// smallest unit; `None` for anything else.
fn amount(text: &str, units: &[(&str, f64)]) -> Option<u64> {
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let scale = units.iter().find(|(name, _)| *name == unit)?.1;
    let value: f64 = number.parse().ok()?;
    let count = (value * scale).round();
    (count.is_finite() && count >= 1.0 && count < u64::MAX as f64).then_some(count as u64)
}

/// `value` to three significant digits, without trailing zeros.
fn significant(value: f64) -> String {
    let decimals = match value.abs() {
        v if v >= 100.0 => 0,
        v if v >= 10.0 => 1,
        _ => 2,
    };
    let text = format!("{value:.decimals$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

/// How a video file is encoded: its codec, its quality, and the bitrate it
/// aims at when it is not the quality's constant quality.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSettings {
    /// The codec.
    pub codec: Codec,
    /// The constant quality it aims at, and how hard the encoder works.
    pub quality: VideoQuality,
    /// The bitrate to aim at on average instead, from `--video-bitrate`
    /// or a [`FileSize`]; never spent past the quality.
    pub bitrate: Option<Bitrate>,
    /// How many frames the video will hold, when that is known before the
    /// first: an encoder that can change its rate as it goes then steers
    /// its bits so the whole video lands on [`VideoSettings::bitrate`].
    pub frames: Option<u64>,
    /// A keyframe at least this often, from `--keyframe-every`; the
    /// quality's own interval when `None`
    /// ([`VideoQuality::keyframe_seconds`]).
    pub keyframe_every: Option<Time>,
}

impl VideoSettings {
    /// `codec` at its default quality.
    pub fn new(codec: Codec) -> VideoSettings {
        VideoSettings {
            codec,
            quality: codec.default_quality(),
            bitrate: None,
            frames: None,
            keyframe_every: None,
        }
    }

    /// The most frames from one keyframe to the next at `fps` frames a
    /// second: the interval rounded down, so no gap is longer, and never
    /// under one frame.
    pub fn keyframe_interval(&self, fps: f64) -> u32 {
        let every = self
            .keyframe_every
            .unwrap_or(Time::Seconds(self.quality.keyframe_seconds()));
        // The system's encoders count frames in 31 bits.
        every.to_frames(fps).floor().clamp(1.0, f64::from(i32::MAX)) as u32
    }

    /// How the encoder of a `spec`-sized video spends its bits.
    pub fn rate_control(&self, spec: VideoSpec) -> RateControl {
        match (self.codec.has_rate_control(), self.bitrate) {
            (false, _) => RateControl::Quality { ceiling: None },
            (true, Some(bitrate)) => RateControl::Average {
                bitrate,
                frames: self.frames,
            },
            (true, None) => RateControl::Quality {
                ceiling: self.quality.ceiling(spec),
            },
        }
    }
}

/// How an encoder spends bits on one video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateControl {
    /// The quality's constant quality, held under `ceiling` when there is
    /// one: the frames may spend a [`Budget`] of the ceiling's bits a
    /// second, [`BUDGET_SECONDS`] deep, and once they overdraw it the
    /// encoder aims at the ceiling on average.
    Quality {
        /// The ceiling.
        ceiling: Option<Bitrate>,
    },
    /// A bitrate aimed at on average from the first frame, spent less on
    /// frames the quality already keeps whole; over `frames` frames, when
    /// they are known, steered by a [`Steer`] to land on it.
    Average {
        /// The bitrate.
        bitrate: Bitrate,
        /// The frames the video will hold, if known.
        frames: Option<u64>,
    },
}

/// How often, in seconds, a [`Steer`] aims its encoder again. Aiming more
/// often, and learning how far the encoder runs over its aim, was measured
/// to land no closer: the system's encoders answer a new aim within about
/// half a second.
pub const STEER_SECONDS: f64 = 0.5;

/// Holds a video of a known length to its bitrate over the whole of it:
/// every [`STEER_SECONDS`] it aims the encoder at the bits left over the
/// time left, within a quarter and twice the bitrate, so an encoder that
/// spent too much early spends less later, and one that started low, as
/// the system's encoders do, makes up for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Steer {
    /// The bitrate asked for, bits a second.
    bitrate: f64,
    /// The bits the whole video may take.
    total: f64,
    /// The frames it will hold.
    length: u64,
    /// Frames a second.
    fps: f64,
    /// Frames between aims.
    every: u64,
    /// Frames taken so far.
    frames: u64,
    /// Bits spent so far.
    spent: f64,
}

impl Steer {
    /// A steer of `length` frames at `fps` onto `bitrate`, which the
    /// encoder starts aimed at.
    pub fn new(bitrate: Bitrate, length: u64, fps: f64) -> Steer {
        let bitrate = f64::from(bitrate.bits());
        Steer {
            bitrate,
            total: bitrate * length as f64 / fps,
            length,
            fps,
            every: ((fps * STEER_SECONDS).round() as u64).max(1),
            frames: 0,
            spent: 0.0,
        }
    }

    /// `bits` spent.
    pub fn spend(&mut self, bits: u64) {
        self.spent += bits as f64;
    }

    /// One more frame taken. Returns the bitrate to aim at from the next
    /// frame on when it is time to aim again.
    pub fn frame(&mut self) -> Option<u32> {
        self.frames += 1;
        let left = self
            .length
            .checked_sub(self.frames)
            .filter(|left| *left > 0)?;
        if !self.frames.is_multiple_of(self.every) {
            return None;
        }
        let needed = (self.total - self.spent) / (left as f64 / self.fps);
        let aim = needed
            .clamp(self.bitrate / 4.0, self.bitrate * 2.0)
            .clamp(f64::from(MIN_BITRATE), f64::from(MAX_BITRATE));
        Some(aim.round() as u32)
    }
}

/// How many seconds of a ceiling's bits a quality's frames may spend ahead
/// of it: a cut or a burst of motion spends some, noise in every frame all
/// of it within a third of a second.
pub const BUDGET_SECONDS: f64 = 1.0;

/// A ceiling's bits as frames earn and spend them: a bucket
/// [`BUDGET_SECONDS`] of the ceiling deep, which starts full, gains a
/// frame's share with each frame, never past full, and loses each packet's
/// bits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Budget {
    /// The bits a frame earns.
    share: f64,
    /// The most it holds.
    depth: f64,
    /// What it holds, below zero once overdrawn.
    left: f64,
}

impl Budget {
    /// A full budget of `ceiling` at `fps`.
    pub fn new(ceiling: Bitrate, fps: f64) -> Budget {
        let depth = f64::from(ceiling.bits()) * BUDGET_SECONDS;
        Budget {
            share: f64::from(ceiling.bits()) / fps,
            depth,
            left: depth,
        }
    }

    /// One more frame's share.
    pub fn frame(&mut self) {
        self.left = (self.left + self.share).min(self.depth);
    }

    /// `bits` spent.
    pub fn spend(&mut self, bits: u64) {
        self.left -= bits as f64;
    }

    /// Whether more has been spent than earned.
    pub fn overdrawn(&self) -> bool {
        self.left < 0.0
    }
}

impl VideoQuality {
    /// The longest a video at this quality goes without a keyframe, in
    /// seconds ([D430]): a player or an editor that jumps to a moment
    /// decodes from the keyframe before it.
    ///
    /// [D430]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D430-a-video-has-a-keyframe-every-so-many-seconds.md
    pub fn keyframe_seconds(self) -> f64 {
        match self {
            VideoQuality::Draft => 1.0,
            VideoQuality::Web => 2.0,
            VideoQuality::Master => 0.5,
        }
    }

    /// Bits a pixel a frame each quality's video is held under, so noise
    /// such as film grain, which no encoder can predict, cannot make a file
    /// of any size: at 1080p and 30 fps, 62.2 million pixels a second.
    /// `None` for no ceiling.
    pub fn bits_a_pixel(self) -> Option<f64> {
        match self {
            // 3.1 Mbit/s at 1080p30.
            VideoQuality::Draft => Some(0.05),
            // 9.3 Mbit/s at 1080p30.
            VideoQuality::Web => Some(0.15),
            // 37 Mbit/s at 1080p30.
            VideoQuality::Master => Some(0.6),
        }
    }

    /// The ceiling on a `spec`-sized video's bitrate at this quality.
    pub fn ceiling(self, spec: VideoSpec) -> Option<Bitrate> {
        let pixels = f64::from(spec.width) * f64::from(spec.height) * spec.fps;
        let bits = (self.bits_a_pixel()? * pixels).round();
        Some(Bitrate(
            bits.clamp(f64::from(MIN_BITRATE), f64::from(MAX_BITRATE)) as u32,
        ))
    }
}

#[cfg(test)]
#[path = "../tests/unit/rate.rs"]
mod tests;
