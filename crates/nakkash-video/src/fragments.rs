//! Fragmented MP4 ([D428]): a movie box whose sample tables are empty, or
//! hold only the start of the clip, then movie fragments (`moof`), each a
//! table of the samples in the media data beside it. Recorders write their
//! files so, to keep what they have when they are cut off, and streams are
//! cut so.
//!
//! What a fragment leaves out it takes from its track's defaults in the
//! movie box (`mvex/trex`). Only the clip's one track is read; the others
//! are passed over, but for where their data ends, which the next track's
//! data starts at in files of the older layout.
//!
//! [D428]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D428-a-video-layer-with-nothing-to-draw-is-reported.md

use nakkash_format::Result;

use crate::container::{Sample, be32, be64, boxes, child, invalid, truncated};

/// The bit of a sample's flags that says decoding cannot start at it.
const NOT_SYNC: u32 = 0x0001_0000;

/// What a track's samples are when a fragment does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Defaults {
    duration: u32,
    size: u32,
    flags: u32,
}

/// The fragments of one track, read in file order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fragments {
    /// The track's number, as its fragments name it.
    track: u32,
    defaults: Defaults,
}

impl Fragments {
    /// The fragments of track number `track` of the movie `moov`, or `None`
    /// for a movie that has no fragments.
    pub(crate) fn of(moov: &[u8], track: u32) -> Result<Option<Fragments>> {
        let Some(mvex) = child(moov, b"mvex")? else {
            return Ok(None);
        };
        let mut defaults = Defaults::default();
        for (kind, trex) in boxes(mvex)? {
            if &kind == b"trex" && be32(trex, 4)? == track {
                defaults = Defaults {
                    duration: be32(trex, 12)?,
                    size: be32(trex, 16)?,
                    flags: be32(trex, 20)?,
                };
            }
        }
        Ok(Some(Fragments { track, defaults }))
    }

    /// Adds the track's samples in the fragment `moof`, whose box starts at
    /// `at` in a file of `end` bytes, after `samples`, those before it.
    ///
    /// # Errors
    /// An invalid-value diagnostic when the fragment is cut short, or names
    /// data past the end of the file.
    pub(crate) fn read(
        &self,
        moof: &[u8],
        at: u64,
        end: u64,
        samples: &mut Vec<Sample>,
    ) -> Result<()> {
        // Where the data of the track before ends.
        let mut data = at;
        for (kind, traf) in boxes(moof)? {
            if &kind == b"traf" {
                data = self.track_fragment(traf, (at, data, end), samples)?;
            }
        }
        Ok(())
    }

    /// Reads one track's part `traf` of a fragment that starts at `moof`,
    /// in a file of `end` bytes, where the data of the part before ends at
    /// `after`, and returns where its own ends.
    fn track_fragment(
        &self,
        traf: &[u8],
        (moof, after, end): (u64, u64, u64),
        samples: &mut Vec<Sample>,
    ) -> Result<u64> {
        let tfhd = child(traf, b"tfhd")?.ok_or_else(|| invalid("a fragment without `tfhd`"))?;
        let flags = be32(tfhd, 0)?;
        let ours = be32(tfhd, 4)? == self.track;
        let mut fields = Fields { bytes: tfhd, at: 8 };
        let base = match flags & 0x01 != 0 {
            true => fields.long()?,
            // Without `default-base-is-moof`, only the first part counts
            // from the fragment's start.
            false if flags & 0x02_0000 != 0 => moof,
            false => after,
        };
        if flags & 0x02 != 0 {
            // Which sample description; the clip is read as its first.
            fields.word()?;
        }
        let own = Defaults {
            duration: fields.word_if(flags & 0x08 != 0, self.defaults.duration)?,
            size: fields.word_if(flags & 0x10 != 0, self.defaults.size)?,
            flags: fields.word_if(flags & 0x20 != 0, self.defaults.flags)?,
        };
        let mut time = match child(traf, b"tfdt")? {
            Some(tfdt) => match tfdt.first() {
                Some(1) => i64::try_from(be64(tfdt, 4)?)
                    .map_err(|_| invalid("a fragment that starts past the end of time"))?,
                _ => i64::from(be32(tfdt, 4)?),
            },
            // It follows the fragment before.
            None => samples
                .last()
                .map_or(0, |s| s.decode + i64::from(s.duration)),
        };
        let mut data = base;
        for (kind, trun) in boxes(traf)? {
            if &kind == b"trun" {
                let run = Run::of(trun, own)?;
                data = run.read(base, data, end, &mut time, ours.then_some(&mut *samples))?;
            }
        }
        Ok(data)
    }
}

/// A run of samples back to back in the file (`trun`).
struct Run<'a> {
    flags: u32,
    count: u32,
    /// Where it starts from its fragment's base, when it says.
    offset: Option<i32>,
    /// The first sample's flags, when they are not the others'.
    first: Option<u32>,
    defaults: Defaults,
    /// The fields each sample has of its own.
    fields: Fields<'a>,
}

impl<'a> Run<'a> {
    fn of(trun: &'a [u8], defaults: Defaults) -> Result<Run<'a>> {
        let flags = be32(trun, 0)?;
        let count = be32(trun, 4)?;
        let mut fields = Fields { bytes: trun, at: 8 };
        let offset = match flags & 0x01 != 0 {
            true => Some(fields.word()?.cast_signed()),
            false => None,
        };
        let first = match flags & 0x04 != 0 {
            true => Some(fields.word()?),
            false => None,
        };
        Ok(Run {
            flags,
            count,
            offset,
            first,
            defaults,
            fields,
        })
    }

    /// Reads the run, whose data starts from `base` or at `after`, the end
    /// of the run before, in a file of `end` bytes, and whose first sample
    /// decodes at `time`, which moves past it; adds it to `samples`, when
    /// given, and returns where its data ends.
    fn read(
        mut self,
        base: u64,
        after: u64,
        end: u64,
        time: &mut i64,
        mut samples: Option<&mut Vec<Sample>>,
    ) -> Result<u64> {
        let past = || invalid("a fragment names data past the end of the file");
        let mut at = match self.offset {
            Some(offset) => base
                .checked_add_signed(i64::from(offset))
                .ok_or_else(past)?,
            None => after,
        };
        let own = |flag: u32| self.flags & flag != 0;
        let (durations, sizes, flags, offsets) = (own(0x100), own(0x200), own(0x400), own(0x800));
        if !(durations || sizes || flags || offsets) && self.defaults.size == 0 {
            // Nothing says how long such a run is but its count.
            return match self.count {
                0 => Ok(at),
                _ => Err(invalid("a fragment whose samples have no size")),
            };
        }
        for i in 0..self.count {
            let duration = self.fields.word_if(durations, self.defaults.duration)?;
            let size = self.fields.word_if(sizes, self.defaults.size)?;
            let mut own = self.fields.word_if(flags, self.defaults.flags)?;
            if let (0, Some(first)) = (i, self.first) {
                own = first;
            }
            // Read as signed whatever the version, as `ctts` is.
            let offset = self.fields.word_if(offsets, 0)?.cast_signed();
            let next = at
                .checked_add(u64::from(size))
                .filter(|&next| next <= end)
                .ok_or_else(past)?;
            if let Some(samples) = &mut samples {
                samples.push(Sample {
                    offset: at,
                    size,
                    decode: *time,
                    show: time.saturating_add(i64::from(offset)),
                    duration,
                    sync: own & NOT_SYNC == 0,
                });
            }
            *time = time.saturating_add(i64::from(duration));
            at = next;
        }
        Ok(at)
    }
}

/// The optional fields of a box, one after another.
struct Fields<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Fields<'_> {
    fn word(&mut self) -> Result<u32> {
        let word = be32(self.bytes, self.at)?;
        self.at += 4;
        Ok(word)
    }

    fn long(&mut self) -> Result<u64> {
        let long = self
            .bytes
            .get(self.at..)
            .ok_or_else(truncated)
            .and_then(|rest| be64(rest, 0))?;
        self.at += 8;
        Ok(long)
    }

    /// The next field when it is `there`, else `default`.
    fn word_if(&mut self, there: bool, default: u32) -> Result<u32> {
        match there {
            true => self.word(),
            false => Ok(default),
        }
    }
}
