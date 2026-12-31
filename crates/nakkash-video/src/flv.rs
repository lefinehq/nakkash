//! The FLV container ([D313]): a header, then tags one after another, each
//! a type, a size, a time in milliseconds and its data. A video tag's first
//! byte says whether its frame is a key frame and which codec it is in;
//! the rest is the frame. Only VP6 and VP6 with alpha, the codecs FLV
//! footage of the corpus is in, make a track: the frame's samples are the
//! tag data after that byte.
//!
//! [D313]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D313-vp6-footage-in-flv-files-decodes-through-nihav.md

use std::io::{Read, Seek, SeekFrom};

use nakkash_format::{Diagnostic, Kind, Result};

use crate::container::{Sample, Track, Turn};
use crate::vp6;

/// The first bytes of every FLV file.
pub(crate) const SIGNATURE: &[u8; 3] = b"FLV";

/// Ticks a second of an FLV track: tag times are in milliseconds.
const TIMESCALE: u32 = 1000;

/// How long the last frame shows when there is no frame before it to
/// measure: a frame at 25 fps.
const LONE_FRAME_MS: u32 = 40;

/// The video tag type.
const VIDEO: u8 = 9;

/// The track of the FLV file `file`: its video tags in the order they come.
pub(crate) fn read<F: Read + Seek>(file: &mut F) -> Result<Track> {
    let end = file.seek(SeekFrom::End(0)).map_err(io)?;
    let mut head = [0; 9];
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    file.read_exact(&mut head).map_err(io)?;
    if &head[..3] != SIGNATURE {
        return Err(invalid("no FLV signature"));
    }
    let header = u64::from(u32::from_be_bytes([head[5], head[6], head[7], head[8]]));
    // After the header, the size of the tag before the first: 0.
    let mut at = header + 4;
    let mut codec = None;
    let mut samples: Vec<Sample> = Vec::new();
    let mut tag = [0; 11];
    while at + 11 <= end {
        file.seek(SeekFrom::Start(at)).map_err(io)?;
        file.read_exact(&mut tag).map_err(io)?;
        let size = u32::from_be_bytes([0, tag[1], tag[2], tag[3]]);
        let time = u32::from_be_bytes([tag[7], tag[4], tag[5], tag[6]]);
        let data = at + 11;
        let next = data + u64::from(size) + 4;
        if next > end + 4 {
            // A tag cut off at the end of the file.
            break;
        }
        if tag[0] & 0x1f == VIDEO && size > 1 {
            let mut first = [0];
            file.read_exact(&mut first).map_err(io)?;
            let (kind, id) = (first[0] >> 4, first[0] & 0x0f);
            // Kind 5 is a command, not a frame.
            if kind != 5 {
                let code = match id {
                    4 => *b"VP6F",
                    5 => *b"VP6A",
                    other => {
                        return Err(Diagnostic::new(
                            Kind::Invalid,
                            format!("FLV video in codec {other}, which nakkash cannot decode yet"),
                        )
                        .expected("an FLV clip in VP6"));
                    }
                };
                if *codec.get_or_insert(code) != code {
                    return Err(invalid("FLV video whose codec changes"));
                }
                samples.push(Sample {
                    offset: data + 1,
                    size: size - 1,
                    decode: i64::from(time),
                    show: i64::from(time),
                    duration: 0,
                    sync: kind == 1,
                });
            }
        }
        at = next;
    }
    let codec = codec.ok_or_else(|| invalid("no video tags"))?;
    // Each frame shows until the next; the last as long as the one before.
    let starts: Vec<i64> = samples.iter().map(|s| s.decode).collect();
    let mut last = LONE_FRAME_MS;
    for (i, sample) in samples.iter_mut().enumerate() {
        if let Some(&next) = starts.get(i + 1) {
            last = u32::try_from(next - sample.decode)
                .ok()
                .filter(|&d| d > 0)
                .unwrap_or(last);
        }
        sample.duration = last;
    }
    let first = samples
        .iter()
        .find(|s| s.sync)
        .ok_or_else(|| invalid("no key frame"))?;
    let mut bytes = vec![0; first.size as usize];
    file.seek(SeekFrom::Start(first.offset)).map_err(io)?;
    file.read_exact(&mut bytes).map_err(io)?;
    let (width, height) = vp6::size(&bytes, codec == *b"VP6A")
        .ok_or_else(|| invalid("a key frame without a size"))?;
    let shift = -samples.iter().map(|s| s.show).min().unwrap_or(0);
    Ok(Track {
        codec,
        width,
        height,
        depth: 24,
        extensions: Vec::new(),
        timescale: TIMESCALE,
        samples,
        shift,
        turn: Turn::default(),
    })
}

fn invalid(message: &str) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message.to_owned()).expected("an FLV clip in VP6")
}

fn io(e: std::io::Error) -> Diagnostic {
    Diagnostic::new(Kind::Io, format!("reading a clip: {e}"))
}

#[cfg(test)]
#[path = "../tests/unit/flv.rs"]
mod tests;
