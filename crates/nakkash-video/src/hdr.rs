//! Footage of high dynamic range shown in the scene's colours ([D431]).
//!
//! A scene is drawn in the levels of a standard-range picture. A high-range
//! clip's levels stand for light, as its transfer says, and are shown as
//! macOS shows them when it converts such a clip to standard range, so a
//! clip looks as it does in the system's own players and exports. What it
//! does was measured on charts of greys and colours:
//!
//! - **HLG**, whose levels are the scene's light, is shown through a system
//!   gamma of 0.86, by the mean of a pixel's luminance and its brightest
//!   channel, and coded with sRGB's curve.
//! - **PQ**, whose levels are nits, is shown with its reference white, 203
//!   nits (ITU-R BT.2408), near white; what is brighter, up to 1000 nits,
//!   is rolled off under it by the curve of ITU-R BT.2390, by luminance;
//!   and it is coded with a gamma of 2.4 (ITU-R BT.1886).
//! - The colours of both are brought into BT.709's primaries, and cut
//!   where they lie outside.
//!
//! Each step is a table made once, and a pixel four square roots and a few
//! products between them.
//!
//! [D431]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D431-h-265-footage-decodes-through-the-system-decoder.md

use std::sync::LazyLock;

/// The highest level [`Light::show`] takes: twelve bits, finer than any
/// clip's own ten.
pub(crate) const TOP: u32 = 4095;

/// The light of a clip's reference white, in nits.
const WHITE: f64 = 203.0;
/// The gamma HLG's light is shown through.
const HLG_GAMMA: f64 = 0.86;
/// The share of the brightest channel, against luminance, in what HLG's
/// gamma is applied by.
const HLG_BRIGHTEST: f32 = 0.5;
/// The brightest light shown apart from what is brighter still, in nits.
const PEAK: f64 = 1000.0;
/// The light PQ's highest level stands for, in nits.
const PQ_PEAK: f64 = 10_000.0;
/// How many steps the tables of light have.
const STEPS: usize = 4096;

/// A high-range clip's transfer and primaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hdr {
    pub(crate) transfer: Transfer,
    pub(crate) primaries: Primaries,
}

/// How levels stand for light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transfer {
    /// Hybrid log-gamma (H.273 number 18), which phones record.
    Hlg,
    /// SMPTE ST 2084's perceptual quantizer (16), of HDR10.
    Pq,
}

/// The primaries a high-range clip is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Primaries {
    /// BT.2020 (H.273 number 9), and any not named here.
    Bt2020,
    /// P3 with a white of D65 (12).
    P3,
    /// BT.709 (1).
    Bt709,
}

impl Hdr {
    /// The high range H.273 numbers `transfer` and `primaries`, or `None`
    /// for a transfer of standard range.
    pub(crate) fn of(transfer: u16, primaries: u16) -> Option<Hdr> {
        let transfer = match transfer {
            16 => Transfer::Pq,
            18 => Transfer::Hlg,
            _ => return None,
        };
        let primaries = match primaries {
            1 => Primaries::Bt709,
            12 => Primaries::P3,
            _ => Primaries::Bt2020,
        };
        Some(Hdr {
            transfer,
            primaries,
        })
    }

    /// Its tables, made on the first call.
    pub(crate) fn light(self) -> Light {
        static HLG: LazyLock<[Tables; 3]> = LazyLock::new(|| Tables::each(Transfer::Hlg));
        static PQ: LazyLock<[Tables; 3]> = LazyLock::new(|| Tables::each(Transfer::Pq));
        let tables = match self.transfer {
            Transfer::Hlg => &*HLG,
            Transfer::Pq => &*PQ,
        };
        Light {
            tables: match self.primaries {
                Primaries::Bt2020 => &tables[0],
                Primaries::P3 => &tables[1],
                Primaries::Bt709 => &tables[2],
            },
        }
    }
}

/// Shows the levels of one kind of clip.
#[derive(Clone, Copy)]
pub(crate) struct Light {
    tables: &'static Tables,
}

/// The tables of one transfer and one set of primaries.
struct Tables {
    /// The light of each level, 1 for the transfer's highest.
    light: Vec<f32>,
    /// What light is multiplied by to be shown, 1 for white, by the square
    /// root of its brightness.
    gain: Vec<f32>,
    /// The 8-bit level of shown light, by its square root.
    level: Vec<u8>,
    /// The share of each channel in luminance.
    weights: [f32; 3],
    /// The share of the brightest channel in brightness; the rest is
    /// luminance's.
    brightest: f32,
    /// From the clip's primaries to BT.709's, row by row.
    matrix: [[f32; 3]; 3],
}

impl Light {
    /// The 8-bit levels that show a pixel of these levels, each up to
    /// [`TOP`].
    #[inline]
    pub(crate) fn show(self, levels: [usize; 3]) -> [u8; 3] {
        let tables = self.tables;
        let light = levels.map(|level| tables.light[level]);
        let dot = |row: &[f32; 3]| row[0] * light[0] + row[1] * light[1] + row[2] * light[2];
        let brightest = light[0].max(light[1]).max(light[2]);
        let luminance = dot(&tables.weights);
        let brightness = luminance + (brightest - luminance) * tables.brightest;
        let place = brightness.min(1.0).sqrt() * (STEPS - 1) as f32;
        let (step, part) = (place as usize, place.fract());
        let (low, high) = (tables.gain[step], tables.gain[(step + 1).min(STEPS - 1)]);
        let gain = low + (high - low) * part;
        [0, 1, 2].map(|channel| {
            let shown = (dot(&tables.matrix[channel]) * gain).clamp(0.0, 1.0);
            tables.level[(shown.sqrt() * (STEPS - 1) as f32 + 0.5) as usize]
        })
    }
}

impl Tables {
    /// The tables of `transfer` for each of the primaries: BT.2020, P3 and
    /// BT.709.
    fn each(transfer: Transfer) -> [Tables; 3] {
        [
            (
                [0.2627, 0.678, 0.0593],
                [
                    [1.660_491, -0.587_641, -0.072_85],
                    [-0.124_55, 1.132_9, -0.008_349],
                    [-0.018_151, -0.100_579, 1.118_73],
                ],
            ),
            (
                [0.228_975, 0.691_739, 0.079_287],
                [
                    [1.224_94, -0.224_94, 0.0],
                    [-0.042_057, 1.042_057, 0.0],
                    [-0.019_638, -0.078_636, 1.098_274],
                ],
            ),
            (
                [0.2126, 0.7152, 0.0722],
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            ),
        ]
        .map(|(weights, matrix)| Tables::new(transfer, weights, matrix))
    }

    fn new(transfer: Transfer, weights: [f32; 3], matrix: [[f32; 3]; 3]) -> Tables {
        let light = (0..=TOP)
            .map(|level| {
                let level = f64::from(level) / f64::from(TOP);
                let light = match transfer {
                    Transfer::Hlg => hlg_scene(level),
                    Transfer::Pq => pq_nits(level) / PQ_PEAK,
                };
                light as f32
            })
            .collect();
        let step = |i: usize| i as f64 / (STEPS - 1) as f64;
        let gain = (0..STEPS)
            .map(|i| {
                // No light has no gain of its own: it takes its neighbour's.
                let brightness = step(i.max(1)).powi(2);
                let shown = match transfer {
                    Transfer::Hlg => brightness.powf(HLG_GAMMA),
                    Transfer::Pq => rolled_off(PQ_PEAK * brightness) / WHITE,
                };
                (shown / brightness) as f32
            })
            .collect();
        let level = (0..STEPS)
            .map(|i| {
                let shown = step(i).powi(2);
                let level = match transfer {
                    Transfer::Hlg if shown <= 0.003_130_8 => shown * 12.92,
                    Transfer::Hlg => 1.055 * shown.powf(1.0 / 2.4) - 0.055,
                    Transfer::Pq => shown.powf(1.0 / 2.4),
                };
                (level * 255.0).round() as u8
            })
            .collect();
        Tables {
            light,
            gain,
            level,
            weights,
            brightest: match transfer {
                Transfer::Hlg => HLG_BRIGHTEST,
                Transfer::Pq => 0.0,
            },
            matrix,
        }
    }
}

/// The scene's light an HLG level stands for, 0 to 1 (ITU-R BT.2100).
fn hlg_scene(level: f64) -> f64 {
    const A: f64 = 0.178_832_77;
    const B: f64 = 0.284_668_92;
    const C: f64 = 0.559_910_73;
    match level <= 0.5 {
        true => level * level / 3.0,
        false => (((level - C) / A).exp() + B) / 12.0,
    }
}

/// The constants of PQ (ITU-R BT.2100).
const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 4096.0 * 128.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 4096.0 * 32.0;
const C3: f64 = 2392.0 / 4096.0 * 32.0;

/// The light a PQ level stands for, in nits.
fn pq_nits(level: f64) -> f64 {
    let root = level.powf(1.0 / M2);
    PQ_PEAK * ((root - C1).max(0.0) / (C2 - C3 * root)).powf(1.0 / M1)
}

/// The PQ level of a light in nits.
fn pq_level(nits: f64) -> f64 {
    let power = (nits / PQ_PEAK).powf(M1);
    ((C1 + C2 * power) / (1.0 + C3 * power)).powf(M2)
}

/// A light of up to [`PEAK`] nits brought under [`WHITE`]: itself up to a
/// knee, then along a spline that ends level at white, in PQ's levels
/// (ITU-R BT.2390's electrical-electrical transfer function, its black at
/// 0).
fn rolled_off(nits: f64) -> f64 {
    let peak = pq_level(PEAK);
    let white = pq_level(WHITE) / peak;
    let knee = 1.5 * white - 0.5;
    let level = (pq_level(nits) / peak).min(1.0);
    if level <= knee {
        return nits;
    }
    let t = (level - knee) / (1.0 - knee);
    let (t2, t3) = (t * t, t * t * t);
    let level = (2.0 * t3 - 3.0 * t2 + 1.0) * knee
        + (t3 - 2.0 * t2 + t) * (1.0 - knee)
        + (3.0 * t2 - 2.0 * t3) * white;
    pq_nits(level * peak)
}

#[cfg(test)]
#[path = "../tests/unit/hdr.rs"]
mod tests;
