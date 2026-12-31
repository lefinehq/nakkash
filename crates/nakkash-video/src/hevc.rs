//! H.265 (`hvc1`, `hev1`), decoded by the operating system's decoder on
//! macOS, as H.264 is ([D431]). What its configuration record says about
//! colour, and which samples no other refers to, are read here on every
//! platform.
//!
//! [D431]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D431-h-265-footage-decodes-through-the-system-decoder.md

use nakkash_format::{Diagnostic, Kind, Result};

use crate::Decoder;
use crate::avc::{Bits, Sps, unescape, units, vui};
use crate::container::Track;

/// The NAL unit type of a sequence parameter set.
const SPS: u8 = 33;

/// Whether H.265 decodes on this platform: on macOS.
pub(crate) fn here() -> bool {
    cfg!(target_os = "macos")
}

/// A decoder for the H.265 `track`.
///
/// # Errors
/// An invalid-value diagnostic when the track has no usable `hvcC`, or its
/// colour cannot be converted; the decoder's own failure to set up for it.
#[cfg(target_os = "macos")]
pub(crate) fn decoder(track: &Track) -> Result<Box<dyn Decoder>> {
    let (body, record) = configuration(track)?;
    let colour = crate::colour::Colour::of(track, record.sps.signal, record.sps.chroma_site)?;
    let size = (track.width, track.height);
    crate::toolbox::System::hevc(body, record, size, colour)
        .map(|d| Box::new(d) as Box<dyn Decoder>)
}

/// There is no decoder for it here.
///
/// # Errors
/// Always.
#[cfg(not(target_os = "macos"))]
pub(crate) fn decoder(_: &Track) -> Result<Box<dyn Decoder>> {
    Err(unsupported_here())
}

/// The H.265 `track`'s `hvcC`, and what it says.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn configuration(track: &Track) -> Result<(&[u8], Record)> {
    let body = track
        .extensions
        .iter()
        .find(|(kind, _)| kind == b"hvcC")
        .map(|(_, body)| body.as_slice())
        .ok_or_else(|| invalid("no configuration (`hvcC`)"))?;
    Ok((body, Record::parse(body)?))
}

/// Why an H.265 clip does not decode here.
pub(crate) fn unsupported_here() -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        "video in H.265, which nakkash decodes through the operating system's decoder, \
         on macOS only",
    )
    .expected("the clip converted to H.264")
}

/// What `hvcC` says about a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct Record {
    /// Bytes of the length before each NAL unit in a sample: 1, 2 or 4.
    pub(crate) length_size: usize,
    /// How many temporal layers the stream has, 0 when it does not say.
    pub(crate) layers: u8,
    /// What its first sequence parameter set says about colour.
    pub(crate) sps: Sps,
}

impl Record {
    /// Reads `hvcC`'s body. What cannot be read of its sequence parameter
    /// set is left unset: the system's decoder reads the set itself, and
    /// most clips say their colour in a `colr` box as well.
    ///
    /// # Errors
    /// An invalid-value diagnostic when the record is cut short, or holds
    /// no sequence parameter set, as an `hev1` stream that carries them only
    /// in its samples may.
    pub(crate) fn parse(record: &[u8]) -> Result<Record> {
        let cut = || invalid("a cut-short `hvcC`");
        let (&flags, &arrays) = (
            record.get(21).ok_or_else(cut)?,
            record.get(22).ok_or_else(cut)?,
        );
        let short = |at: usize| -> Result<usize> {
            let bytes = record.get(at..at + 2).ok_or_else(cut)?;
            Ok(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
        };
        let mut at = 23;
        let mut sps = None;
        for _ in 0..arrays {
            let kind = record.get(at).ok_or_else(cut)? & 63;
            let count = short(at + 1)?;
            at += 3;
            for _ in 0..count {
                let length = short(at)?;
                let nal = record.get(at + 2..at + 2 + length).ok_or_else(cut)?;
                if kind == SPS && sps.is_none() {
                    sps = Some(colour_of(nal).unwrap_or_default());
                }
                at += 2 + length;
            }
        }
        Ok(Record {
            length_size: usize::from(flags & 3) + 1,
            layers: flags >> 3 & 7,
            sps: sps.ok_or_else(|| {
                invalid("no sequence parameter set in `hvcC` (one carried only in the samples)")
            })?,
        })
    }

    /// Whether no other picture refers to the one in `sample`: it has
    /// slices, and each is of a picture its own temporal layer does not
    /// refer to, in the highest layer, which no lower one does. A sample cut
    /// short is not one.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn disposable(&self, sample: &[u8]) -> bool {
        let mut slices = 0;
        let mut read = 0;
        for nal in units(sample, self.length_size) {
            read += self.length_size + nal.len();
            let &[first, second, ..] = nal else {
                return false;
            };
            let (kind, layer) = (first >> 1 & 63, (second & 7).saturating_sub(1));
            // Slices are types 0 to 31, those not referred to the even ones
            // below 16.
            if kind < 32 {
                let unreferred = kind < 16 && kind % 2 == 0;
                if !unreferred || self.layers == 0 || layer + 1 < self.layers {
                    return false;
                }
                slices += 1;
            }
        }
        slices > 0 && read == sample.len()
    }
}

/// What the sequence parameter set `nal`, its two header bytes first, says
/// about colour, in its VUI; `None` when it is cut short before that.
fn colour_of(nal: &[u8]) -> Option<Sps> {
    let rbsp = unescape(nal.get(2..)?);
    let bits = &mut Bits::new(&rbsp);
    bits.read(4)?; // sps_video_parameter_set_id
    let more_layers = bits.read(3)?; // sps_max_sub_layers_minus1
    bits.read(1)?; // sps_temporal_id_nesting_flag
    skip_profile(bits, more_layers)?;
    bits.golomb()?; // sps_seq_parameter_set_id
    if bits.golomb()? == 3 {
        bits.read(1)?; // separate_colour_plane_flag
    }
    bits.golomb()?; // pic_width_in_luma_samples
    bits.golomb()?; // pic_height_in_luma_samples
    if bits.read(1)? == 1 {
        skip_golombs(bits, 4)?; // conformance window offsets
    }
    skip_golombs(bits, 2)?; // bit depths
    let order_bits = bits.golomb()?.checked_add(4)?; // log2_max_pic_order_cnt_lsb_minus4
    let each = bits.read(1)?; // sps_sub_layer_ordering_info_present_flag
    skip_golombs(bits, if each == 1 { 3 * (more_layers + 1) } else { 3 })?;
    skip_golombs(bits, 6)?; // coding and transform block sizes and depths
    if bits.read(1)? == 1 && bits.read(1)? == 1 {
        skip_scaling_lists(bits)?;
    }
    bits.read(2)?; // amp_enabled_flag, sample_adaptive_offset_enabled_flag
    if bits.read(1)? == 1 {
        bits.read(8)?; // PCM bit depths
        skip_golombs(bits, 2)?; // PCM block sizes
        bits.read(1)?; // pcm_loop_filter_disabled_flag
    }
    let sets = bits.golomb()?;
    if sets > 64 {
        return None;
    }
    let mut pictures = 0;
    for set in 0..sets {
        pictures = skip_reference_set(bits, set, pictures)?;
    }
    if bits.read(1)? == 1 {
        for _ in 0..bits.golomb()? {
            bits.read(usize::try_from(order_bits).ok()?.min(32))?; // lt_ref_pic_poc_lsb_sps
            bits.read(1)?; // used_by_curr_pic_lt_sps_flag
        }
    }
    bits.read(2)?; // temporal motion vectors, strong intra smoothing
    let mut sps = Sps::default();
    if bits.read(1)? == 1 {
        // A stream cut short inside its VUI keeps what was read before.
        vui(bits, &mut sps);
    }
    Some(sps)
}

fn skip_golombs(bits: &mut Bits<'_>, count: u32) -> Option<()> {
    (0..count).try_for_each(|_| bits.golomb().map(|_| ()))
}

/// Reads past `profile_tier_level` of a stream with `more` temporal layers
/// over the first.
fn skip_profile(bits: &mut Bits<'_>, more: u32) -> Option<()> {
    let skip =
        |bits: &mut Bits<'_>, count: usize| (0..count).try_for_each(|_| bits.read(8).map(|_| ()));
    skip(bits, 12)?; // the general profile, 11 bytes, and level, 1
    let mut there = Vec::new();
    for _ in 0..more {
        there.push((bits.read(1)?, bits.read(1)?));
    }
    if more > 0 {
        bits.read(2 * (8 - more as usize))?; // reserved
    }
    for (profile, level) in there {
        skip(bits, 11 * profile as usize + level as usize)?;
    }
    Some(())
}

/// Reads past `scaling_list_data`.
fn skip_scaling_lists(bits: &mut Bits<'_>) -> Option<()> {
    for size in 0..4u32 {
        for _ in 0..if size == 3 { 2 } else { 6 } {
            if bits.read(1)? == 0 {
                bits.golomb()?; // scaling_list_pred_matrix_id_delta
                continue;
            }
            if size > 1 {
                bits.signed_golomb()?; // scaling_list_dc_coef_minus8
            }
            skip_golombs(bits, 64.min(1 << (4 + 2 * size)))?; // scaling_list_delta_coef
        }
    }
    Some(())
}

/// Reads past `st_ref_pic_set` number `set`, where the one before holds
/// `before` pictures, and returns how many it holds.
fn skip_reference_set(bits: &mut Bits<'_>, set: u32, before: u32) -> Option<u32> {
    let pictures = if set > 0 && bits.read(1)? == 1 {
        bits.read(1)?; // delta_rps_sign
        bits.golomb()?; // abs_delta_rps_minus1
        let mut kept = 0;
        for _ in 0..=before {
            // used_by_curr_pic_flag, or else use_delta_flag
            if bits.read(1)? == 1 || bits.read(1)? == 1 {
                kept += 1;
            }
        }
        kept
    } else {
        let pictures = bits.golomb()?.checked_add(bits.golomb()?)?;
        if pictures > 32 {
            return None;
        }
        for _ in 0..pictures {
            bits.golomb()?; // delta_poc_minus1
            bits.read(1)?; // used_by_curr_pic_flag
        }
        pictures
    };
    Some(pictures)
}

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, format!("H.265: {}", message.into()))
        .expected("an H.265 stream with its parameter sets in `hvcC`")
}

#[cfg(test)]
#[path = "../tests/unit/hevc.rs"]
mod tests;
