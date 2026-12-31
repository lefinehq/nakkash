//! Video clips: the MP4 and QuickTime containers ([`container`]), read
//! without system libraries, a decoder per codec behind one `Decoder`
//! trait, and [`Clip`], which finds the frame showing at a time and decodes
//! it, keeping its decoder and the frames it decoded last so playing
//! forward decodes each frame once.
//!
//! FLV files are read too (`flv`), for their VP6 video, which decodes
//! through NihAV's VP6 decoder, vendored under MIT ([D313]).
//!
//! QuickTime Animation and Photo JPEG decode in this crate. H.264 decodes
//! through the operating system's decoder where there is one ([D60]): on
//! macOS, VideoToolbox, through `nakkash-videotoolbox`. Elsewhere it decodes
//! through Cisco's OpenH264 library loaded at run time, once the caller
//! offers it ([`offer_h264_library`], [D225]). The colour of its samples is
//! read here on every platform (`avc`, `colour`) and converted here
//! (`ycbcr`), so a backend only hands back planes.
//!
//! Frames come out as straight-alpha RGBA, which the caller turns into
//! whatever it draws with; this crate draws nothing.
//!
//! [D60]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D060-h-264-footage-decodes-through-the-system-decoder.md
//! [D313]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D313-vp6-footage-in-flv-files-decodes-through-nihav.md
//! [D225]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D225-h-264-footage-decodes-through-the-fetched-library-off-macos.md

mod avc;
mod colour;
pub mod container;
mod flv;
mod fragments;
mod h264;
mod hdr;
mod hevc;
mod jpeg;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod library;
mod qtrle;
#[cfg(target_os = "macos")]
mod toolbox;
mod vp6;
mod ycbcr;

use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use nakkash_format::{Diagnostic, Kind, Result};

use container::{FourCc, Track, Turn, name};
pub use h264::offer_h264_library;

/// One decoded frame: straight-alpha RGBA, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Four bytes a pixel: red, green, blue, alpha.
    pub pixels: Vec<u8>,
}

/// The side of the squares a frame is turned in, in pixels, so the rows read
/// and the rows written both stay in the processor's cache.
const SQUARE: usize = 32;

impl Frame {
    /// The frame turned as `turn` says.
    fn turned(self, turn: Turn) -> Frame {
        if turn == Turn::default() {
            return self;
        }
        let (from_width, from_height) = (self.width as usize, self.height as usize);
        let (width, height) = turn.size((self.width, self.height));
        let (across, down) = (width as usize, height as usize);
        let mut pixels = vec![0; self.pixels.len()];
        for top in (0..down).step_by(SQUARE) {
            for left in (0..across).step_by(SQUARE) {
                for y in top..(top + SQUARE).min(down) {
                    for x in left..(left + SQUARE).min(across) {
                        let u = if turn.across { across - 1 - x } else { x };
                        let v = if turn.down { down - 1 - y } else { y };
                        let (column, row) = if turn.swapped { (v, u) } else { (u, v) };
                        debug_assert!(column < from_width && row < from_height);
                        let from = (row * from_width + column) * 4;
                        let to = (y * across + x) * 4;
                        pixels[to..to + 4].copy_from_slice(&self.pixels[from..from + 4]);
                    }
                }
            }
        }
        Frame {
            width,
            height,
            pixels,
        }
    }
}

/// Turns one codec's samples into pictures, in decode order.
pub(crate) trait Decoder: Send {
    /// Forgets every frame before, so the next sample must be a sync one.
    fn reset(&mut self);
    /// Decodes the next sample into a picture, which becomes a frame only
    /// when one is asked of it: a sample decoded on the way to another
    /// costs no conversion.
    fn decode(&mut self, sample: &[u8]) -> Result<Output>;
    /// The pictures a decoder that hands them back in the order they show
    /// still holds at the end of the track, in that order.
    fn drain(&mut self) -> Result<Vec<Box<dyn Picture>>> {
        Ok(Vec::new())
    }
    /// Whether no other sample refers to `sample`, so it can go undecoded
    /// when its own frame is not wanted.
    fn disposable(&self, _sample: &[u8]) -> bool {
        false
    }
    /// Whether decoding can start again from the sync sample `sample`.
    fn starts(&self, _sample: &[u8]) -> bool {
        true
    }
}

/// What decoding a sample hands back.
pub(crate) enum Output {
    /// The sample's own picture.
    Own(Box<dyn Picture>),
    /// The pictures that are next to show, in the order they show, of the
    /// samples decoded so far, the one just decoded among them or not: a
    /// decoder that puts pictures in order holds them back until no sample
    /// still to come shows before them.
    Shown(Vec<Box<dyn Picture>>),
}

/// A decoded picture, not yet in RGBA.
pub(crate) trait Picture: Send {
    /// Its frame.
    fn frame(self: Box<Self>) -> Result<Frame>;
}

/// A decoder that makes RGBA directly hands back its frame.
impl Picture for Frame {
    fn frame(self: Box<Self>) -> Result<Frame> {
        Ok(*self)
    }
}

/// A codec this crate decodes: its four-letter code, its name, whether
/// there is a decoder for it on this platform, and how to make one for a
/// track of it.
struct Codec {
    code: FourCc,
    name: &'static str,
    here: fn() -> bool,
    make: fn(&Track) -> Result<Box<dyn Decoder>>,
}

/// Every codec there is a decoder for.
const CODECS: &[Codec] = &[
    Codec {
        code: *b"rle ",
        name: "QuickTime Animation",
        here: || true,
        make: |track| {
            Ok(Box::new(qtrle::Animation::new(
                track.width,
                track.height,
                track.depth,
            )?))
        },
    },
    Codec {
        code: *b"jpeg",
        name: "Photo JPEG",
        here: || true,
        make: |_| Ok(Box::new(jpeg::Photo)),
    },
    Codec {
        code: *b"VP6F",
        name: "VP6",
        here: || true,
        make: |track| vp6::decoder(track, false),
    },
    Codec {
        code: *b"VP6A",
        name: "VP6 with alpha",
        here: || true,
        make: |track| vp6::decoder(track, true),
    },
    Codec {
        code: *b"avc1",
        name: "H.264",
        here: h264::here,
        make: h264::decoder,
    },
    Codec {
        code: *b"avc3",
        name: "H.264",
        here: h264::here,
        make: h264::decoder,
    },
    Codec {
        code: *b"hvc1",
        name: "H.265",
        here: hevc::here,
        make: hevc::decoder,
    },
    Codec {
        code: *b"hev1",
        name: "H.265",
        here: hevc::here,
        make: hevc::decoder,
    },
];

/// The name of the codec `code`, as reports say it: ours, a known one, or
/// the code itself.
pub fn codec_name(code: FourCc) -> String {
    const OTHERS: &[(FourCc, &str)] = &[
        (*b"ap4h", "ProRes 4444"),
        (*b"apch", "ProRes 422 HQ"),
        (*b"apcn", "ProRes 422"),
        (*b"mp4v", "MPEG-4 Part 2"),
        (*b"png ", "PNG"),
    ];
    CODECS
        .iter()
        .map(|c| (c.code, c.name))
        .chain(OTHERS.iter().copied())
        .find(|(c, _)| *c == code)
        .map_or_else(|| format!("`{}`", name(code)), |(_, n)| n.to_owned())
}

/// Whether there is a decoder for the codec `code` on this platform.
pub fn decodes(code: FourCc) -> bool {
    CODECS.iter().any(|c| c.code == code && (c.here)())
}

/// How many decoded pictures a clip keeps, so render workers asking for
/// nearby frames out of order find them without decoding again, and a
/// clip whose frames show in another order than they decode (B-frames)
/// finds the ones decoded early.
const KEPT: usize = 16;

/// How far, in track ticks, a time may fall short of a frame's start and
/// still show it: times come in as seconds in floating point, and a frame
/// time such as 1001/24000 s does not survive the trip exactly.
const SNAP: f64 = 1e-6;

/// A video clip, open for reading frames.
pub struct Clip {
    path: PathBuf,
    track: Track,
    /// Sample indices in the order they show, for finding a time's frame.
    shown: Vec<usize>,
    state: Mutex<State>,
}

/// What decoding has reached.
struct State {
    file: File,
    /// How the clip's pictures are turned to be shown.
    turn: Turn,
    decoder: Box<dyn Decoder>,
    /// The next sample the decoder can take without starting again.
    next: usize,
    /// The samples decoded whose pictures a decoder that puts them in order
    /// still holds back, by the time they show.
    waiting: BTreeMap<i64, usize>,
    /// When the sync sample decoding started from shows: a sample shown
    /// before it is a leading picture of its group, which refers to
    /// pictures before it, never decoded.
    from: i64,
    /// The pictures decoded last, by sample index, oldest first.
    kept: VecDeque<(usize, Arc<Kept>)>,
}

/// One kept picture, made a frame the first time it is asked for, outside
/// the clip's lock, so render workers convert frames side by side while
/// samples decode one at a time.
struct Kept {
    /// How the picture is turned to be shown.
    turn: Turn,
    /// `None` only while it converts, or after a conversion that panicked.
    slot: Mutex<Option<Slot>>,
}

enum Slot {
    Picture(Box<dyn Picture>),
    Converted(Result<Arc<Frame>>),
}

impl Kept {
    fn new(picture: Box<dyn Picture>, turn: Turn) -> Kept {
        Kept {
            turn,
            slot: Mutex::new(Some(Slot::Picture(picture))),
        }
    }

    /// Its frame, converted on the first call.
    fn frame(&self) -> Result<Arc<Frame>> {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let frame = match slot.take() {
            Some(Slot::Picture(picture)) => picture
                .frame()
                .map(|frame| Arc::new(frame.turned(self.turn))),
            Some(Slot::Converted(frame)) => frame,
            None => Err(Diagnostic::new(
                Kind::Invalid,
                "a frame whose conversion stopped part-way",
            )),
        };
        *slot = Some(Slot::Converted(frame.clone()));
        frame
    }
}

impl Clip {
    /// Opens the clip at `path` and reads its first video track.
    ///
    /// # Errors
    /// An I/O diagnostic naming the file when it cannot be read, an
    /// invalid-value one when it is not a clip, and an unsupported one
    /// naming the codec when there is no decoder for it.
    pub fn open(path: &Path) -> Result<Clip> {
        let named = |d: Diagnostic| Diagnostic {
            message: format!("`{}`: {}", path.display(), d.message),
            ..d
        };
        let mut file = File::open(path).map_err(|e| Diagnostic::io("open", path, &e))?;
        let track = container::read(&mut file).map_err(named)?;
        let codec = CODECS
            .iter()
            .find(|c| c.code == track.codec && (c.here)())
            .ok_or_else(|| {
                if CODECS.iter().any(|c| c.code == track.codec) {
                    return named(match &track.codec {
                        b"hvc1" | b"hev1" => hevc::unsupported_here(),
                        _ => h264::unsupported_here(&codec_name(track.codec)),
                    });
                }
                named(
                    Diagnostic::new(
                        Kind::Invalid,
                        format!(
                            "video in {}, which nakkash cannot decode yet",
                            codec_name(track.codec)
                        ),
                    )
                    .expected(format!("a clip in {}", here_names().join(" or "))),
                )
            })?;
        let decoder = (codec.make)(&track).map_err(named)?;
        Ok(Clip::with(path, file, track, decoder))
    }

    /// The clip at `path`, read from `file` as `track`, decoding through
    /// `decoder`.
    fn with(path: &Path, file: File, track: Track, decoder: Box<dyn Decoder>) -> Clip {
        let mut shown: Vec<usize> = (0..track.samples.len()).collect();
        shown.sort_by_key(|&i| track.samples[i].show);
        let turn = track.turn;
        Clip {
            path: path.to_path_buf(),
            track,
            shown,
            state: Mutex::new(State {
                file,
                turn,
                decoder,
                next: 0,
                waiting: BTreeMap::new(),
                from: i64::MIN,
                kept: VecDeque::new(),
            }),
        }
    }

    /// The size in pixels of a frame, turned as the clip says.
    pub fn size(&self) -> (u32, u32) {
        self.track.turn.size((self.track.width, self.track.height))
    }

    /// Its length in seconds.
    pub fn seconds(&self) -> f64 {
        self.track.seconds()
    }

    /// How many frames it shows.
    pub fn frames(&self) -> usize {
        self.shown.len()
    }

    /// The index, in the order frames show, of the frame showing `seconds`
    /// into the clip, or `None` before it starts and from its end on. A
    /// baked matte's frames go by this index ([D85]).
    ///
    /// [D85]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D085-baked-results-enter-the-scene-as-requests-on-video-layers.md
    pub fn shown_at(&self, seconds: f64) -> Option<usize> {
        let ticks = seconds * f64::from(self.track.timescale) - self.track.shift as f64;
        let ticks = match (ticks - ticks.round()).abs() < SNAP {
            true => ticks.round(),
            false => ticks,
        };
        let samples = &self.track.samples;
        // The last sample to show at or before `ticks`, if it still shows.
        let at = self
            .shown
            .partition_point(|&i| samples[i].show as f64 <= ticks)
            .checked_sub(1)?;
        let s = samples[self.shown[at]];
        (ticks < (s.show + i64::from(s.duration)) as f64).then_some(at)
    }

    /// When frame `index`, in the order frames show, starts to show, in
    /// seconds into the clip.
    ///
    /// # Panics
    /// When `index` is not below [`Clip::frames`].
    pub fn start(&self, index: usize) -> f64 {
        let sample = self.track.samples[self.shown[index]];
        (sample.show + self.track.shift) as f64 / f64::from(self.track.timescale)
    }

    /// The frame showing `seconds` into the clip, or `None` before it starts
    /// and from its end on.
    ///
    /// # Errors
    /// The decoder's diagnostic, naming the file, for a sample it cannot
    /// decode, and an I/O one when the file cannot be read.
    pub fn frame_at(&self, seconds: f64) -> Result<Option<Arc<Frame>>> {
        match self.shown_at(seconds) {
            None => Ok(None),
            Some(index) => self.frame(index).map(Some),
        }
    }

    /// Frame `index`, in the order frames show.
    ///
    /// # Errors
    /// An out-of-range diagnostic for an index past the last frame, and as
    /// [`Clip::frame_at`].
    pub fn frame(&self, index: usize) -> Result<Arc<Frame>> {
        let Some(&sample) = self.shown.get(index) else {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!(
                    "`{}` has {} frames, so no frame {index}",
                    self.path.display(),
                    self.shown.len()
                ),
            ));
        };
        let named = |d: Diagnostic| Diagnostic {
            message: format!("`{}`: {}", self.path.display(), d.message),
            ..d
        };
        let kept = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            self.decode_to(&mut state, sample).map_err(named)?
        };
        kept.frame().map_err(named)
    }

    /// Decodes up to sample `target` and returns its picture, starting
    /// again from the sync sample it decodes from unless decoding forward
    /// reaches it, or from an earlier one when the decoder cannot start
    /// from that one. A sample on the way that would leave the kept pictures
    /// before the target is decoded only if another refers to it. A decoder
    /// that holds pictures back to put them in order is given samples past
    /// the target until the target's comes out, but none that shows before
    /// the sync sample decoding started from: those refer to pictures
    /// before it, and the target is not among them.
    fn decode_to(&self, state: &mut State, target: usize) -> Result<Arc<Kept>> {
        let found = |state: &State| {
            state
                .kept
                .iter()
                .find(|(i, _)| *i == target)
                .map(|(_, kept)| Arc::clone(kept))
        };
        if let Some(kept) = found(state) {
            return Ok(kept);
        }
        let mut bytes = Vec::new();
        let mut start = self.track.start_for(target);
        let held = state.waiting.values().any(|&i| i == target);
        // The target may be a picture passed over on the way: one that
        // shows before the sync sample decoding started from.
        let passed = self.track.samples[target].show < state.from;
        if !held && (state.next > target || state.next < start || passed) {
            while start > 0
                && !state
                    .decoder
                    .starts(self.read(&mut state.file, start, &mut bytes)?)
            {
                start = self.track.start_for(start - 1);
            }
            if state.next > target || state.next < start || passed {
                state.decoder.reset();
                state.waiting.clear();
                state.next = start;
                state.from = self.track.samples[start].show;
            }
        }
        loop {
            if let Some(kept) = found(state) {
                return Ok(kept);
            }
            let Some(&sample) = self.track.samples.get(state.next) else {
                let pictures = state.decoder.drain()?;
                Self::place(state, pictures);
                return found(state).ok_or_else(|| {
                    Diagnostic::new(Kind::Invalid, "the decoder gave no picture for a sample")
                        .expected("a picture for every sample")
                });
            };
            self.read(&mut state.file, state.next, &mut bytes)?;
            let far = target.saturating_sub(state.next) >= KEPT;
            if sample.show < state.from || far && state.decoder.disposable(&bytes) {
                state.next += 1;
                continue;
            }
            match state.decoder.decode(&bytes)? {
                Output::Own(picture) => Self::keep(state, state.next, picture),
                Output::Shown(pictures) => {
                    state.waiting.insert(sample.show, state.next);
                    Self::place(state, pictures);
                }
            }
            state.next += 1;
        }
    }

    /// Reads sample `index` into `bytes`.
    fn read<'a>(&self, file: &mut File, index: usize, bytes: &'a mut Vec<u8>) -> Result<&'a [u8]> {
        let sample = self.track.samples[index];
        bytes.resize(sample.size as usize, 0);
        file.seek(SeekFrom::Start(sample.offset))
            .and_then(|_| file.read_exact(bytes))
            .map_err(|e| Diagnostic::io("read", &self.path, &e))?;
        Ok(bytes)
    }

    /// Gives `pictures`, in the order they show, to the waiting samples
    /// that show first.
    fn place(state: &mut State, pictures: Vec<Box<dyn Picture>>) {
        for picture in pictures {
            let Some((_, index)) = state.waiting.pop_first() else {
                break;
            };
            Self::keep(state, index, picture);
        }
    }

    /// Keeps `picture` as sample `index`'s, forgetting the oldest kept
    /// picture past [`KEPT`].
    fn keep(state: &mut State, index: usize, picture: Box<dyn Picture>) {
        state
            .kept
            .push_back((index, Arc::new(Kept::new(picture, state.turn))));
        if state.kept.len() > KEPT {
            state.kept.pop_front();
        }
    }
}

/// The names of the codecs there is a decoder for on this platform.
fn here_names() -> Vec<&'static str> {
    let mut names: Vec<&str> = CODECS
        .iter()
        .filter(|c| (c.here)())
        .map(|c| c.name)
        .collect();
    names.dedup();
    names
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
